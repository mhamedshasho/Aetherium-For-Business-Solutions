# Aetherium for Business Solutions

Aetherium is a lightweight business-management application in active development.

## Product identity
- **Product:** Aetherium for Business Solutions
- **Developer:** Redro Studio Team
- **Developer lead:** Mhamed Shasho

## Current foundation
- Arabic-first interface with Arabic, English, Turkish, French, Spanish and German language options.
- External `styles.css` stylesheet separated from `index.html` for maintainable visual styling.
- Six-language interface translations with automatic RTL for Arabic and LTR for English, Turkish, French, Spanish and German, including dynamically inserted text and accessibility attributes.
- Responsive dashboard views for customers, invoicing, sales, finance, operations, reports and alerts.
- Native Rust invoice calculation engine using integer minor units, checked arithmetic, bounded inputs and unit tests.
- Theme selection and workspace identity controls.
- Supabase database schema with organization membership, row-level security policies and visitor-first invitation acceptance.
- Supabase Edge Function source for creating worker invitations, restricted CORS origins and server-side invitation rate limiting.
- Database guards against membership-role escalation, workspace-owner reassignment, and creator/tenant identity tampering.
- Invoice-to-customer foreign keys enforce same-organization relationships.
- Trigger functions use invoker privileges where possible; privileged functions use restricted execution grants and locked search paths.
- The disconnected preview UI removes fabricated staff identities and timestamps and keeps server-dependent data transfer disabled.

## Windows portable direction
The desktop target is a **portable Windows executable** built with Tauri 2. It is intended to run without a traditional application installation. The executable uses the Microsoft WebView2 runtime provided by Windows; the runtime is a platform dependency and is not embedded in the small application executable. The GitHub Actions workflow builds a Windows x64 executable artifact.

The portable executable is a delivery format, not an offline mode. Aetherium is designed to require a live connection to its configured Supabase server for business operations.

## Data and access principles
- A workspace must have a verified server connection and authenticated membership before business views are unlocked.
- Workers begin with the `visitor` role and no business-data permissions until an owner/admin assigns explicit permissions.
- The database must enforce access using Supabase Row Level Security; hiding controls in the UI is not authorization.
- Users may modify or delete only records allowed by their server-enforced role and record ownership rules.
- If the server becomes unreachable, business actions must be blocked and a visible connection warning shown. No offline write queue or local business-data fallback is allowed.
- Supabase secret/service-role keys must never be shipped in the executable or exposed to the browser. A browser client may use only a publishable key with correctly configured RLS.

## Build
The Windows portable build workflow is in `.github/workflows/build-portable-windows.yml`. It compiles the Tauri shell and uploads the resulting executable as a workflow artifact.

## Launch readiness

See [LAUNCH_READINESS.md](LAUNCH_READINESS.md) for the privacy, security, accessibility, legal, and production release checklist. The application remains preview-only until the listed backend and launch gates are verified.

## Important implementation status
This repository is **not yet production-ready**. The Settings screen provides a guided Supabase project-key setup, and the Overview includes account sign-up/sign-in, owner workspace creation, invitation-link creation, and invitation acceptance. No dedicated Aetherium Supabase project is connected, and these flows have not been end-to-end tested against a live project. Business CRUD, permission-aware business screens, backups, audit history, password recovery, live-project verification, and RLS integration tests remain incomplete. The owner/admin team editor and periodic health check are present but have not been tested against a live Supabase project. Business-data actions stay locked and must not be used for real customer or financial information until these production gates are implemented and verified. The portable Windows build is a packaging target, not evidence of backend readiness.

## License
No license has been specified yet. All rights remain with the project owner unless a license is added.
