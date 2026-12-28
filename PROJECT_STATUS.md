# Aetherium — implementation status

Last reviewed: 2026-12-27

## Implemented in the repository

- Guided Supabase setup and connection check using only a Project URL and public Publishable/anon key.
- Owner email/password account creation and sign-in; owner-triggered workspace creation.
- Worker invitation creation through the deployed Edge Function, plus invitation URL/token paste-and-accept flow.
- Invitations remain single-use and time-limited; workers enter as permissionless visitors.
- Online/offline notifications and fail-closed behavior; no local business-data fallback or offline write queue.

- Arabic-first responsive business-management interface and Windows Tauri shell.
- Rust invoice calculation engine exposed through Tauri, using integer minor currency units, checked arithmetic, bounded inputs and automated unit tests; browser preview keeps a JavaScript fallback.
- Windows x64 portable executable workflow (WebView2 runtime remains a Windows dependency).
- Restrictive desktop WebView Content Security Policy.
- Accurate Open Graph and complete Twitter preview metadata; public descriptions explicitly disclose preview-only status and do not claim unavailable import/export features.
- Keyboard skip link to the main content, a programmatically focusable main landmark, and CI assertions that preserve visible focus treatment.
- `LAUNCH_READINESS.md` tracks the 20-point privacy, legal, security, accessibility and launch checklist, including current external dependencies and unverified items.
- Empty initial business collections; no seeded customer or invoice identities.
- Preview UI clearly identifies the session as disconnected, removes fabricated staff identities and activity timestamps, hides import/export controls, and locks invoice entry/printing plus server-dependent module actions until server storage exists.
- The local-only team editor remains removed; authenticated owners/admins can manage worker roles and module permissions through Supabase-backed membership updates protected by RLS and database triggers.
- Persistent in-app warnings for missing setup, browser offline state, and Supabase health-check failure; no offline business writes or queue.
- Fail-closed guards for customer creation/deletion, invoice saving, and data import while server persistence is unavailable.
- Supabase schema foundation for organizations, memberships, customers, invoices, workspace settings, invitations and typed business records.
- Row-level security policies scoped to organization membership and explicit module permissions.
- Creator identity is bound to the authenticated user on inserts; creator and organization identity cannot be changed on later updates.
- Invoice/customer relations are constrained to the same organization at the database level.
- Owner profile fields can be edited without allowing owner-role removal or unauthorized ownership transfer.
- Trigger-only guards use invoker privileges; security-definer functions use an empty search path and restricted execution grants.
- Membership guard prevents administrator self-promotion, administrator-to-administrator privilege changes, and ordinary ownership reassignment.
- Invitation Edge Function validates the caller's session and owner/admin membership, creates a random single-use token, stores only its hash, and defaults invited workers to visitor.
- Invitation CORS is restricted to an explicit server-configured origin allowlist.
- Invitation endpoint rate limit: five requests per authenticated user per minute, enforced through a private atomic database counter.
- Release workflow runs security smoke checks before compiling the desktop executable. The checks include inline JavaScript syntax, preview-state UI invariants, invitation endpoint restrictions, tenant-safe invoice relations and core function privilege checks.

## Not production-ready — work still required

1. A dedicated Aetherium Supabase project must be provisioned and the SQL schema applied. No Aetherium project is currently connected, and the schema has not been executed against a database.
2. The guided connection and account/workspace onboarding flows still need live-project verification. Staff must never see service keys or server secrets.
3. Supabase sign-up/sign-in, sign-out, invitation acceptance, and membership loading are wired into the UI but unverified against a live project; password recovery and email-delivery UX remain outstanding.
4. Customer, invoice, sales, finance, operations, alerts and reports must be migrated from local state to authenticated server reads/writes.
5. Owner/admin worker-role and module-permission controls are implemented, but business navigation and screens are not yet permission-aware; RLS still requires end-to-end integration tests.
6. A 60-second Supabase Auth health probe and browser online/offline warning are implemented; verify race conditions, request failures, and recovery on supported devices. Business operations remain fail-closed.
7. Generic API rate limiting, audit history, backup/restore and retention rules need implementation before a real business rollout.
8. Apply and test the SQL against a dedicated disposable Supabase project; verify tenant isolation, role escalation resistance, same-tenant invoice/customer references, owner profile updates, own-record deletion and authorized cross-user deletion with automated database integration tests.
9. Verify the actual Windows executable on a clean Windows machine, including WebView2 presence, launch, close/reopen and network-loss behavior.

## Release rule

Do not enter real customer, staff, invoice, financial or other business data until all production-readiness items above have been completed and verified. A successful EXE build alone does not mean the business application is production-ready.
