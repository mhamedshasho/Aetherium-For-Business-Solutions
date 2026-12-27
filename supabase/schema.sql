-- Aetherium for Business Solutions — initial multi-tenant schema
-- Run this file in the Supabase SQL Editor for the project connected to Aetherium.
-- Never add a Supabase secret/service_role key to the browser application.

create extension if not exists pgcrypto with schema extensions;

create table if not exists public.organizations (
  id uuid primary key default gen_random_uuid(),
  name text not null check (length(trim(name)) between 1 and 120),
  owner_id uuid not null references auth.users(id) on delete restrict,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.organization_members (
  id uuid primary key default gen_random_uuid(),
  organization_id uuid not null references public.organizations(id) on delete cascade,
  user_id uuid not null references auth.users(id) on delete cascade,
  display_name text not null default '',
  job_title text not null default '',
  role text not null default 'visitor'
    check (role in ('owner','admin','manager','member','visitor')),
  status text not null default 'active'
    check (status in ('invited','active','suspended')),
  permissions jsonb not null default '{}'::jsonb,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (organization_id, user_id)
);

create table if not exists public.organization_invitations (
  id uuid primary key default gen_random_uuid(),
  organization_id uuid not null references public.organizations(id) on delete cascade,
  email text not null,
  token_hash text not null unique,
  invited_by uuid not null references auth.users(id),
  status text not null default 'pending'
    check (status in ('pending','accepted','revoked','expired')),
  expires_at timestamptz not null default (now() + interval '7 days'),
  accepted_at timestamptz,
  created_at timestamptz not null default now()
);

create table if not exists public.workspace_settings (
  organization_id uuid primary key references public.organizations(id) on delete cascade,
  settings jsonb not null default '{}'::jsonb,
  updated_at timestamptz not null default now()
);

create table if not exists public.customers (
  id uuid primary key default gen_random_uuid(),
  organization_id uuid not null references public.organizations(id) on delete cascade,
  name text not null,
  email text not null default '',
  address text not null default '',
  phone text not null default '',
  created_by uuid not null default auth.uid() references auth.users(id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

create table if not exists public.invoices (
  id uuid primary key default gen_random_uuid(),
  organization_id uuid not null references public.organizations(id) on delete cascade,
  customer_id uuid references public.customers(id) on delete set null,
  invoice_number text not null,
  issue_date date not null default current_date,
  due_date date,
  currency text not null default 'USD',
  subtotal numeric(14,2) not null default 0 check (subtotal >= 0),
  discount numeric(14,2) not null default 0 check (discount >= 0),
  tax numeric(14,2) not null default 0 check (tax >= 0),
  total numeric(14,2) not null default 0 check (total >= 0),
  status text not null default 'draft'
    check (status in ('draft','sent','paid','overdue','cancelled')),
  items jsonb not null default '[]'::jsonb,
  notes text not null default '',
  created_by uuid not null default auth.uid() references auth.users(id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (organization_id, invoice_number)
);

-- Flexible, organization-scoped records for sales, finance, operations, alerts and reports.
create table if not exists public.business_records (
  id uuid primary key default gen_random_uuid(),
  organization_id uuid not null references public.organizations(id) on delete cascade,
  record_type text not null
    check (record_type in ('sale','finance_entry','operation','alert','report','inventory_item')),
  title text not null default '',
  payload jsonb not null default '{}'::jsonb,
  created_by uuid not null default auth.uid() references auth.users(id),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);

-- A customer referenced by an invoice must belong to that same organization.
create unique index if not exists customers_org_id_uidx
  on public.customers(organization_id, id);

alter table public.invoices
  drop constraint if exists invoices_customer_id_fkey;
alter table public.invoices
  drop constraint if exists invoices_customer_org_fkey;
alter table public.invoices
  add constraint invoices_customer_org_fkey
  foreign key (organization_id, customer_id)
  references public.customers(organization_id, id)
  on delete set null (customer_id);

create index if not exists organization_members_user_idx on public.organization_members(user_id, status);
create index if not exists customers_org_created_idx on public.customers(organization_id, created_at desc);
create index if not exists invoices_org_date_idx on public.invoices(organization_id, issue_date desc);
create index if not exists business_records_org_type_idx on public.business_records(organization_id, record_type, created_at desc);
create index if not exists invitations_org_status_idx on public.organization_invitations(organization_id, status);

-- Private server-side rate-limit buckets (not readable by browser clients).
create table if not exists public.aetherium_rate_limits (
  bucket_key text primary key,
  window_started_at timestamptz not null,
  request_count integer not null check (request_count >= 0)
);
alter table public.aetherium_rate_limits enable row level security;
revoke all on public.aetherium_rate_limits from public, anon, authenticated;

create or replace function public.aetherium_consume_rate_limit(
  p_bucket_key text,
  p_limit integer,
  p_window_seconds integer
)
returns boolean
language plpgsql
security definer
set search_path = ''
as $rate$
declare
  v_started timestamptz;
  v_count integer;
begin
  if p_bucket_key is null or length(p_bucket_key) < 3 or length(p_bucket_key) > 180
     or p_limit < 1 or p_limit > 1000
     or p_window_seconds < 1 or p_window_seconds > 86400 then
    raise exception 'Invalid rate-limit parameters';
  end if;

  insert into public.aetherium_rate_limits(bucket_key, window_started_at, request_count)
  values (p_bucket_key, now(), 1)
  on conflict (bucket_key) do update
  set window_started_at = case
        when public.aetherium_rate_limits.window_started_at
          + make_interval(secs => p_window_seconds) <= now()
        then now()
        else public.aetherium_rate_limits.window_started_at
      end,
      request_count = case
        when public.aetherium_rate_limits.window_started_at
          + make_interval(secs => p_window_seconds) <= now()
        then 1
        else public.aetherium_rate_limits.request_count + 1
      end
  returning window_started_at, request_count into v_started, v_count;

  return v_count <= p_limit;
end;
$rate$;

revoke all on function public.aetherium_consume_rate_limit(text, integer, integer) from public, anon, authenticated;
grant execute on function public.aetherium_consume_rate_limit(text, integer, integer) to service_role;

-- New workspace owners are the only users who can create an organization.
alter table public.organizations enable row level security;
alter table public.organization_members enable row level security;
alter table public.organization_invitations enable row level security;
alter table public.workspace_settings enable row level security;
alter table public.customers enable row level security;
alter table public.invoices enable row level security;
alter table public.business_records enable row level security;

create or replace function public.aetherium_has_permission(p_org uuid, p_permission text default null)
returns boolean
language sql
stable
security definer
set search_path = ''
as $function$
  select exists (
    select 1
    from public.organization_members m
    where m.organization_id = p_org
      and m.user_id = (select auth.uid())
      and m.status = 'active'
      and m.role <> 'visitor'
      and (
        m.role in ('owner','admin')
        or (p_permission is not null and m.permissions ->> p_permission = 'true')
      )
  );
$function$;

-- Create the first membership row atomically when an owner creates a workspace.
create or replace function public.aetherium_add_workspace_owner()
returns trigger
language plpgsql
security definer
set search_path = ''
as $function$
begin
  if (select auth.uid()) is null
     or new.owner_id is distinct from (select auth.uid()) then
    raise exception 'Workspace owner must be the authenticated user';
  end if;
  insert into public.organization_members
    (organization_id, user_id, display_name, role, status, permissions)
  values
    (new.id, new.owner_id, '', 'owner', 'active',
     pg_catalog.jsonb_build_object('customers', true, 'invoices', true, 'sale', true,
       'finance_entry', true, 'operation', true, 'alert', true, 'report', true,
       'inventory_item', true));
  return new;
end;
$function$;

drop trigger if exists aetherium_workspace_owner_after_insert on public.organizations;
create trigger aetherium_workspace_owner_after_insert
after insert on public.organizations
for each row execute function public.aetherium_add_workspace_owner();

-- Prevent client-side role escalation and ownership reassignment.
create or replace function public.aetherium_guard_membership_update()
returns trigger
language plpgsql
security invoker
set search_path = ''
as $guard$
declare
  v_actor_role text;
begin
  if new.organization_id <> old.organization_id or new.user_id <> old.user_id then
    raise exception 'Membership identity cannot be changed';
  end if;

  if old.role = 'owner' and (new.role <> 'owner' or new.status <> 'active') then
    raise exception 'The workspace owner role and active status are protected';
  end if;

  select m.role into v_actor_role
  from public.organization_members m
  where m.organization_id = old.organization_id
    and m.user_id = (select auth.uid())
    and m.status = 'active';

  if v_actor_role is null or v_actor_role not in ('owner', 'admin') then
    raise exception 'Only an owner or admin can update memberships';
  end if;

  if old.role = 'owner' and v_actor_role <> 'owner' then
    raise exception 'Only the workspace owner can update owner profile details';
  end if;

  if v_actor_role = 'admin'
     and (old.role = 'admin' or new.role in ('owner', 'admin')) then
    raise exception 'Admins cannot modify administrators or grant elevated roles';
  end if;

  if new.role = 'owner' and old.role <> 'owner' then
    raise exception 'Ownership transfer must use a dedicated verified process';
  end if;

  new.updated_at := now();
  return new;
end;
$guard$;

drop trigger if exists aetherium_guard_membership_update_before on public.organization_members;
create trigger aetherium_guard_membership_update_before
before update on public.organization_members
for each row execute function public.aetherium_guard_membership_update();

create or replace function public.aetherium_guard_organization_owner()
returns trigger
language plpgsql
security invoker
set search_path = ''
as $guard$
begin
  if new.owner_id <> old.owner_id then
    raise exception 'Workspace ownership cannot be reassigned through a normal update';
  end if;
  new.updated_at := now();
  return new;
end;
$guard$;

drop trigger if exists aetherium_guard_organization_owner_before on public.organizations;
create trigger aetherium_guard_organization_owner_before
before update on public.organizations
for each row execute function public.aetherium_guard_organization_owner();

revoke all on function public.aetherium_guard_membership_update() from public, anon, authenticated;
revoke all on function public.aetherium_guard_organization_owner() from public, anon, authenticated;

-- Record ownership and tenant identity are immutable after creation.
create or replace function public.aetherium_guard_business_record_identity()
returns trigger
language plpgsql
security invoker
set search_path = ''
as $guard$
begin
  if new.organization_id <> old.organization_id
     or new.created_by <> old.created_by then
    raise exception 'Record organization and creator cannot be changed';
  end if;
  new.updated_at := now();
  return new;
end;
$guard$;

drop trigger if exists aetherium_guard_customer_identity on public.customers;
create trigger aetherium_guard_customer_identity
before update on public.customers
for each row execute function public.aetherium_guard_business_record_identity();

drop trigger if exists aetherium_guard_invoice_identity on public.invoices;
create trigger aetherium_guard_invoice_identity
before update on public.invoices
for each row execute function public.aetherium_guard_business_record_identity();

drop trigger if exists aetherium_guard_business_record_identity on public.business_records;
create trigger aetherium_guard_business_record_identity
before update on public.business_records
for each row execute function public.aetherium_guard_business_record_identity();

revoke all on function public.aetherium_guard_business_record_identity() from public, anon, authenticated;

revoke all on function public.aetherium_has_permission(uuid, text) from public, anon;
grant execute on function public.aetherium_has_permission(uuid, text) to authenticated;
revoke all on function public.aetherium_add_workspace_owner() from public, anon, authenticated;

create policy "org members can view their organizations"
on public.organizations for select to authenticated
using (exists (
  select 1 from public.organization_members m
  where m.organization_id = id and m.user_id = (select auth.uid())
    and m.status = 'active'
));

create policy "users can create their own organization"
on public.organizations for insert to authenticated
with check (owner_id = (select auth.uid()));

create policy "owners and admins can update organization"
on public.organizations for update to authenticated
using (public.aetherium_has_permission(id, null))
with check (public.aetherium_has_permission(id, null));

create policy "members can view permitted membership rows"
on public.organization_members for select to authenticated
using (
  user_id = (select auth.uid())
  or public.aetherium_has_permission(organization_id, null)
);

create policy "owners and admins can manage memberships"
on public.organization_members for update to authenticated
using (public.aetherium_has_permission(organization_id, null))
with check (public.aetherium_has_permission(organization_id, null));

create policy "owners and admins can view invitations"
on public.organization_invitations for select to authenticated
using (public.aetherium_has_permission(organization_id, null));

create policy "members can read workspace settings"
on public.workspace_settings for select to authenticated
using (public.aetherium_has_permission(organization_id, null));

create policy "owners and admins can update workspace settings"
on public.workspace_settings for all to authenticated
using (public.aetherium_has_permission(organization_id, null))
with check (public.aetherium_has_permission(organization_id, null));

create policy "permitted members can read customers"
on public.customers for select to authenticated
using (public.aetherium_has_permission(organization_id, 'customers'));

create policy "permitted members can create customers"
on public.customers for insert to authenticated
with check (
  public.aetherium_has_permission(organization_id, 'customers')
  and created_by = (select auth.uid())
);

create policy "permitted members can update customers"
on public.customers for update to authenticated
using (public.aetherium_has_permission(organization_id, 'customers'))
with check (public.aetherium_has_permission(organization_id, 'customers'));

create policy "members can delete own or explicitly authorized customers"
on public.customers for delete to authenticated
using (
  public.aetherium_has_permission(organization_id, 'customers')
  and (
    created_by = (select auth.uid())
    or public.aetherium_has_permission(organization_id, 'customers.delete')
  )
);

create policy "permitted members can read invoices"
on public.invoices for select to authenticated
using (public.aetherium_has_permission(organization_id, 'invoices'));

create policy "permitted members can create invoices"
on public.invoices for insert to authenticated
with check (
  public.aetherium_has_permission(organization_id, 'invoices')
  and created_by = (select auth.uid())
);

create policy "permitted members can update invoices"
on public.invoices for update to authenticated
using (public.aetherium_has_permission(organization_id, 'invoices'))
with check (public.aetherium_has_permission(organization_id, 'invoices'));

create policy "members can delete own or explicitly authorized invoices"
on public.invoices for delete to authenticated
using (
  public.aetherium_has_permission(organization_id, 'invoices')
  and (
    created_by = (select auth.uid())
    or public.aetherium_has_permission(organization_id, 'invoices.delete')
  )
);

create policy "permitted members can read business records"
on public.business_records for select to authenticated
using (public.aetherium_has_permission(organization_id, record_type));

create policy "permitted members can create business records"
on public.business_records for insert to authenticated
with check (
  public.aetherium_has_permission(organization_id, record_type)
  and created_by = (select auth.uid())
);

create policy "permitted members can update business records"
on public.business_records for update to authenticated
using (public.aetherium_has_permission(organization_id, record_type))
with check (public.aetherium_has_permission(organization_id, record_type));

create policy "members can delete own or explicitly authorized business records"
on public.business_records for delete to authenticated
using (
  public.aetherium_has_permission(organization_id, record_type)
  and (
    created_by = (select auth.uid())
    or public.aetherium_has_permission(organization_id, record_type || '.delete')
  )
);

-- Accept an invitation only when the signed-in account email matches the invitation.
-- The invited user always joins as a visitor; an owner/admin must assign permissions later.
create or replace function public.accept_aetherium_invitation(p_token text)
returns uuid
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_invitation public.organization_invitations%rowtype;
  v_user_id uuid := auth.uid();
  v_email text := lower(coalesce(auth.jwt() ->> 'email', ''));
  v_hash text;
begin
  if v_user_id is null or v_email = '' or length(coalesce(p_token,'')) < 32 then
    raise exception 'A valid signed-in account and invitation token are required';
  end if;

  v_hash := encode(extensions.digest(convert_to(p_token, 'UTF8'), 'sha256'), 'hex');

  select * into v_invitation
  from public.organization_invitations
  where token_hash = v_hash
    and status = 'pending'
    and expires_at > now()
    and lower(email) = v_email
  for update;

  if not found then
    raise exception 'Invitation is invalid, expired, already used, or belongs to another email';
  end if;

  insert into public.organization_members
    (organization_id, user_id, display_name, role, status, permissions)
  values
    (v_invitation.organization_id, v_user_id, split_part(v_email, '@', 1), 'visitor', 'active', '{}'::jsonb)
  on conflict (organization_id, user_id) do nothing;

  update public.organization_invitations
  set status = 'accepted', accepted_at = now()
  where id = v_invitation.id;

  return v_invitation.organization_id;
end;
$$;

revoke all on function public.accept_aetherium_invitation(text) from public, anon;
grant execute on function public.accept_aetherium_invitation(text) to authenticated;

grant select, insert, update, delete on public.organizations to authenticated;
grant select, insert, update, delete on public.organization_members to authenticated;
grant select on public.organization_invitations to authenticated;
grant select, insert, update, delete on public.workspace_settings to authenticated;
grant select, insert, update, delete on public.customers to authenticated;
grant select, insert, update, delete on public.invoices to authenticated;
grant select, insert, update, delete on public.business_records to authenticated;
