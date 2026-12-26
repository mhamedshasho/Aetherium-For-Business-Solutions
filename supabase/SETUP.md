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
