# Supabase setup

Aetherium uses a customer-owned Supabase project. Each workspace owner creates a Supabase project and supplies only:

1. Project URL
2. Publishable API key (or legacy anon key)

**Never paste a secret key or legacy service_role key into Aetherium.** The browser must use the publishable key with RLS enabled.

## Database setup

1. Open the Supabase project SQL Editor.
2. Run the complete contents of [schema.sql](./schema.sql).
3. Deploy the `invite-worker` Edge Function.
4. Configure its server-side secrets:
   - `SUPABASE_URL`
   - `SUPABASE_PUBLISHABLE_KEY`
   - `SUPABASE_SECRET_KEY`
   - `AETHERIUM_APP_URL`
   - `AETHERIUM_ALLOWED_ORIGINS` (comma-separated exact browser origins; no wildcard)

The secret key is used only by the Edge Function and must never be placed in the HTML, browser storage, or invitation URL. Invitation creation is limited to five requests per user per minute by an atomic server-side database counter. Configure `AETHERIUM_ALLOWED_ORIGINS` with the exact allowed origin(s) for the deployed web app and desktop WebView. Do not use `*`.

## Worker invitation model

- The owner/admin requests an invitation for an email address.
- The Edge Function verifies the caller's Supabase Auth session and organization role.
- It creates a random, single-use invitation token and stores only its SHA-256 hash.
- The generated link is valid for seven days.
- The worker signs in with the invited email and accepts the link.
- The database assigns the worker the `visitor` role with no permissions. Membership-update triggers prevent admins from modifying owners/other admins or granting elevated roles; workspace ownership cannot be reassigned through normal profile updates.
- An owner/admin must assign the role and explicit permissions before the worker can read or change business data.

## Current implementation boundary

This folder defines the secure database foundation and invitation endpoint. The existing HTML screens still need to be migrated page-by-page from local/demo state to Supabase queries and writes before Aetherium can be described as fully server-backed. The current UI intentionally blocks business writes while this connection is absent. Do not use the app with real business information until that migration and its end-to-end RLS tests are complete.

## Owner and worker workflow

1. The owner creates their own Supabase account at `https://supabase.com`, creates a dedicated project, and retains control of its billing and credentials. Aetherium cannot create a Supabase account on the owner's behalf and must never request the owner's Supabase password.
2. In the project's SQL Editor, run `schema.sql`. Copy the Project URL and the Publishable key (or legacy anon key) into Aetherium Settings. Never use a Secret or `service_role` key in Aetherium.
3. The owner creates an Aetherium account with email/password, confirms the email if Supabase requires it, signs in, and creates the workspace. The database trigger creates the owner membership.
4. Deploy `invite-worker` and set its Edge Function secrets. The owner can then create a worker invitation; the link expires after seven days. Share it privately.
5. The worker opens Aetherium, creates an account or signs in with the invited email, pastes the full invitation link (or raw token) into the Overview join box, and accepts it. The worker joins as a `visitor` with no business permissions.
6. All users need an internet connection. Network loss must show a warning and business operations must fail closed; no offline business-data storage or write queue is supported.

For invitation links, `AETHERIUM_APP_URL` must be an HTTPS application URL reachable by workers and included exactly in `AETHERIUM_ALLOWED_ORIGINS`. A link can also be pasted into the desktop app's join box. The invitation endpoint returns a link; it does not send an email automatically.

## Guided setup in Aetherium

The Settings screen includes a guided connection panel. For the first setup, the workspace owner should:

1. Create a dedicated Supabase project and copy its Project URL and Publishable key (or legacy anon key).
2. Run the complete `schema.sql` in that project's SQL Editor.
3. Enter the Project URL and public key in Aetherium Settings, save them on the current device, and run the connection test.
4. Deploy the invitation Edge Function and configure the server-side secrets listed above before using invitations.

The URL and public key are stored in this device's browser local storage. They are not passwords; never enter a Supabase Secret key or `service_role` key. The connection test checks only whether the REST endpoint responds. It does **not** verify the schema, authentication, RLS policies, worker permissions, backups, or production readiness. Business actions remain locked in this preview build even after a successful connectivity test. Do not enter real business information until the application has completed its authentication and server-backed data implementation and the RLS integration tests pass.
