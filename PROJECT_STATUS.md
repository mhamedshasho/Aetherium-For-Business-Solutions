# Aetherium — implementation status

Last reviewed: 2026-12-26

## Implemented in the repository

- Arabic-first responsive business-management interface and Windows Tauri shell.
- Windows x64 portable executable workflow (WebView2 runtime remains a Windows dependency).
- Restrictive desktop WebView Content Security Policy.
- Empty initial business collections; no seeded customer or invoice identities.
- Persistent in-app warning while the backend is not configured.
- Fail-closed guards for customer creation/deletion, invoice saving, and data import while server persistence is unavailable.
- Supabase schema foundation for organizations, memberships, customers, invoices, workspace settings, invitations and typed business records.
- Row-level security policies scoped to organization membership and explicit module permissions.
- Creator identity is bound to the authenticated user on inserts; creator and organization identity cannot be changed on later updates.
- Membership guard prevents administrator self-promotion, administrator-to-administrator privilege changes, and ordinary ownership reassignment.
- Invitation Edge Function validates the caller's session and owner/admin membership, creates a random single-use token, stores only its hash, and defaults invited workers to visitor.
- Invitation CORS is restricted to an explicit server-configured origin allowlist.
- Invitation endpoint rate limit: five requests per authenticated user per minute, enforced through a private atomic database counter.
- Release workflow runs security smoke checks before compiling the desktop executable.

## Not production-ready — work still required

1. A real Supabase project must be provisioned and the SQL schema applied. No project has been deployed or tested from this repository workflow.
2. The application needs a secure owner-only connection and account setup flow. Staff must never see service keys or server secrets.
3. Authentication, session refresh, sign-out, password recovery and invitation acceptance screens are not yet connected to the UI.
4. Customer, invoice, sales, finance, operations, alerts and reports must be migrated from local state to authenticated server reads/writes.
5. All screens need permission-aware navigation and controls, backed by RLS rather than UI-only hiding.
6. Realtime/server health handling must be connected so loss of connection blocks business operations immediately.
7. Generic API rate limiting, audit history, backup/restore and retention rules need implementation before a real business rollout.
8. Apply and test the SQL against a disposable Supabase project; verify tenant isolation, role escalation resistance, own-record deletion and authorized cross-user deletion with automated integration tests.
9. Verify the actual Windows executable on a clean Windows machine, including WebView2 presence, launch, close/reopen and network-loss behavior.

## Release rule

Do not enter real customer, staff, invoice, financial or other business data until all production-readiness items above have been completed and verified. A successful EXE build alone does not mean the business application is production-ready.
