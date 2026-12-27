# Aetherium — implementation status

Last reviewed: 2026-12-27

## Implemented in the repository

- Arabic-first responsive business-management interface and Windows Tauri shell.
- Rust invoice calculation engine exposed through Tauri, using integer minor currency units, checked arithmetic, bounded inputs and automated unit tests; browser preview keeps a JavaScript fallback.
- Windows x64 portable executable workflow (WebView2 runtime remains a Windows dependency).
- Restrictive desktop WebView Content Security Policy.
- Accurate Open Graph and complete Twitter preview metadata; public descriptions explicitly disclose preview-only status and do not claim unavailable import/export features.
- Keyboard skip link to the main content, a programmatically focusable main landmark, and CI assertions that preserve visible focus treatment.
- `LAUNCH_READINESS.md` tracks the 20-point privacy, legal, security, accessibility and launch checklist, including current external dependencies and unverified items.
- Empty initial business collections; no seeded customer or invoice identities.
- Preview UI clearly identifies the session as disconnected, removes fabricated staff identities and activity timestamps, hides import/export controls, and locks invoice entry/printing plus server-dependent module actions until server storage exists.
- Local team-administration editor is removed; team/role management is presented as an owner/admin-only feature for the authenticated server-backed version.
- Persistent in-app warning while the backend is not configured.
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
2. The application needs a secure owner-only connection and account setup flow. Staff must never see service keys or server secrets.
3. Authentication, session refresh, sign-out, password recovery and invitation acceptance screens are not yet connected to the UI.
4. Customer, invoice, sales, finance, operations, alerts and reports must be migrated from local state to authenticated server reads/writes.
5. All screens need permission-aware navigation and controls, backed by RLS rather than UI-only hiding.
6. Realtime/server health handling must be connected so loss of connection blocks business operations immediately. Current preview mode is locked; the live connection-state lock still needs implementation.
7. Generic API rate limiting, audit history, backup/restore and retention rules need implementation before a real business rollout.
8. Apply and test the SQL against a dedicated disposable Supabase project; verify tenant isolation, role escalation resistance, same-tenant invoice/customer references, owner profile updates, own-record deletion and authorized cross-user deletion with automated database integration tests.
9. Verify the actual Windows executable on a clean Windows machine, including WebView2 presence, launch, close/reopen and network-loss behavior.

## Release rule

Do not enter real customer, staff, invoice, financial or other business data until all production-readiness items above have been completed and verified. A successful EXE build alone does not mean the business application is production-ready.
