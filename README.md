# Aetherium for Business Solutions

Aetherium is a desktop-first business management application in active development.

- [General Ledger Journal Validation](docs/GENERAL_LEDGER_JOURNAL_VALIDATION.md)
- [Sales and Purchase Accounting Rules](docs/SALES_PURCHASE_ACCOUNTING_RULES.md)

## Product identity

- **Product:** Aetherium for Business Solutions
- **Developer:** Redro Studio Team
- **Developer lead:** Mhamed Shasho

## Current foundation

- Arabic-first interface with Arabic, English, Turkish, French, Spanish, and German.
- Responsive dashboard for customers, invoicing, sales, finance, operations, reports, and settings.
- External stylesheet and a consistent responsive design system.
- Native Rust invoice calculation engine using integer minor units, checked arithmetic, bounded inputs, and unit tests.
- Device-bound offline Lifetime license certificate verification using Ed25519.
- Separate owner-side Rust license issuer; private signing keys are not embedded in the customer application.
- Local/offline Platform Owner Console utility for activation-request review and preparation of certificate issuance.
- Preview mode fails closed: business operations remain blocked until a valid license and a supported live Business Server are connected.

## Editions and persistence

The two-edition architecture is defined in [EDITIONS_OFFLINE_AND_ONLINE_ARCHITECTURE.md](docs/EDITIONS_OFFLINE_AND_ONLINE_ARCHITECTURE.md). Offline uses local PC storage (SQLite); Online uses the customer's own Supabase project. Shared domain logic and accounting invariants must remain identical across both editions, while persistence adapters and authentication boundaries remain separate. This is an architecture decision; neither production adapter is complete yet.

## ERP product scope

The comprehensive ERP requirements baseline and phased delivery plan are documented in [ERP_SCOPE_AND_IMPLEMENTATION_BLUEPRINT.md](docs/ERP_SCOPE_AND_IMPLEMENTATION_BLUEPRINT.md). Current Rust calculation foundations also cover chart of accounts, journal validation, provider-neutral sales, purchase, customer-return and supplier-return journal builders, immutable journal reversals, trial balance, inventory replay, product catalogue, landed-cost allocation, purchasing and supplier balances, sales and customer balances, cashbox movements, and expense/other-income classification. Payroll calculation (earnings, deductions, advance recovery, partial payment, and outstanding payable) is also available as a separate foundation; see [ERP_PAYROLL_FOUNDATION.md](docs/ERP_PAYROLL_FOUNDATION.md). Completed service-only job calculation (service lines, direct cost, gross contribution, cash received, and customer receivable proposals) is documented in [ERP_SERVICE_JOB_FOUNDATION.md](docs/ERP_SERVICE_JOB_FOUNDATION.md). The provider-independent server boundary, endpoint groups, authorization rules, and atomic posting protocol are specified in [BUSINESS_SERVER_API_V1.md](docs/BUSINESS_SERVER_API_V1.md). Canonical inventory, subledger, cashbox, journal, idempotency, and audit effects for every posting operation are defined in [BUSINESS_SERVER_POSTING_EFFECTS_CONTRACT.md](docs/BUSINESS_SERVER_POSTING_EFFECTS_CONTRACT.md). The first reusable server-side tenant/branch authorization policy core, including sensitive-field filtering and deny-by-default behavior, is documented in [BUSINESS_SERVER_AUTHORIZATION_CORE.md](docs/BUSINESS_SERVER_AUTHORIZATION_CORE.md) and [BUSINESS_SERVER_STORAGE_ADAPTER_CONTRACT.md](docs/BUSINESS_SERVER_STORAGE_ADAPTER_CONTRACT.md). That foundation now also includes a database-adapter posting coordinator with idempotent replay, commit-last transaction ordering, and an audit event written atomically with successful posting. Session lifecycle and append-only audit event requirements are defined in [BUSINESS_SERVER_SESSION_LIFECYCLE_CONTRACT.md](docs/BUSINESS_SERVER_SESSION_LIFECYCLE_CONTRACT.md) and [BUSINESS_SERVER_AUDIT_EVENT_CONTRACT.md](docs/BUSINESS_SERVER_AUDIT_EVENT_CONTRACT.md). See [ERP_EXPENSE_AND_INCOME_FOUNDATION.md](docs/ERP_EXPENSE_AND_INCOME_FOUNDATION.md) for the latest expense/income scope and its server-side boundaries. It covers purchasing, multi-currency landed cost, sales, serial/IMEI inventory, customers and suppliers, cash accounts, expenses, service operations, payroll, financial reporting, documents, permissions, audit, and technical delivery requirements. These are target requirements, not claims that all modules are currently implemented.

## Two independent server planes

Aetherium is designed around two separate services:

1. **Aetherium Licensing Service** — operated by Redro Studio. It will manage customer registrations, owner approvals, licenses, device records, and licensing audit events.
2. **Business Server** — selected by each business owner. It will store workspace data and enforce employee permissions through the provider-independent Aetherium Server API v1.

Aetherium is delivered in two editions. **Offline** stores business data in a local SQLite database on the customer's Windows PC and supports local business workflows without internet access. **Online** stores business data in a Supabase project created and owned by the customer. The Online edition uses authenticated tenant membership, RLS, and a trusted transactional posting boundary; the desktop client must never contain a service-role key. Changing storage edition does not invalidate the Aetherium product license. The editions do not silently synchronize or migrate data.

## Offline Lifetime licensing

The current activation foundation supports a signed, device-bound Lifetime certificate. The owner generates the signing key separately and keeps the private key in an encrypted offline location. The customer application contains only the public verification key.

A fully offline installation cannot receive remote revocation or suspension updates until it checks in with a trusted Licensing Service or receives a newer signed status package. Device fingerprinting is practical device binding, not hardware-backed anti-tamper protection.

## Local Platform Owner Console

The first owner utility is deliberately local/offline and does not pretend to be a hosted admin dashboard:

- Open [tools/owner-console/index.html](tools/owner-console/index.html) in a desktop browser.
- Follow [its README](tools/owner-console/README.md) for activation request review and issuer workflow.
- Approval/audit records in this utility are session-local and must be exported if a local record is needed.
- It does not receive remote customer registrations, authenticate platform owners, or manage a central database.

The hosted Platform Owner Dashboard and Licensing Service remain future implementation milestones. Their architecture is described in [PLATFORM_OWNER_CONSOLE_AND_LICENSING_API.md](docs/PLATFORM_OWNER_CONSOLE_AND_LICENSING_API.md).

## Windows portable direction

The desktop target is a portable Windows x64 executable built with Tauri 2. It is intended to run without a traditional application installer. Microsoft WebView2 Runtime is required on Windows and is not embedded in the small application executable.

The latest Windows portable build is produced by [build-portable-windows.yml](.github/workflows/build-portable-windows.yml). Build artifacts are available from GitHub Actions and expire according to the workflow retention policy.

## Security and data principles

- Workers do not need an individual paid Aetherium customer account or Gmail account; they are invited into a business workspace and require secure workspace credentials.
- Client-side permission hiding is UX only. Every business operation must be authorized server-side by the selected Business Server.
- Offline edition business data is persisted in its local SQLite database; Online edition business data is persisted only in the configured customer-owned Supabase project.
- An unconfigured or unreachable Online project must block business operations clearly; it must never fall back to fake data or silently write to local storage.
- Offline and Online editions must not silently switch storage backends.
- No fake registrations, customers, activity, server health, or dashboard metrics.
- Platform Owner access must be provisioned separately, protected by MFA, and never granted through public signup or a client-side role selector.
- The licensing private key must never be shipped in the customer executable, repository, CI, or Business Server.
- No customer Supabase project is configured or accessed by this repository's current implementation. No hosted licensing service or payment provider is configured.

## Build and verification

- Windows portable build: `.github/workflows/build-portable-windows.yml`
- Security and native Rust tests: `.github/workflows/verify-security.yml`
- Owner license issuer: `tools/license-issuer/`
- Local owner console: `tools/owner-console/`

## Launch readiness

See [LAUNCH_READINESS.md](LAUNCH_READINESS.md) and the licensing architecture document for remaining privacy, security, accessibility, legal, backend, and production release gates.

## Current implementation status

**This project is not production-ready.** The desktop preview, local activation workflow, and Rust license verification/issuer foundations exist. There is no deployed Aetherium Licensing Service, no authenticated hosted Platform Owner Dashboard, and no provider-independent Business Server API adapter connected to the desktop client. No live customer workspace or production database has been provisioned. Real business data must not be entered until the backend, authorization, integration tests, backups, and end-to-end Windows activation workflow are implemented and verified.

## License

No open-source license has been specified. All rights remain with the project owner unless a license is added.


### Offline SQLite storage foundation

The initial local SQLite crate and schema are documented in [Offline SQLite Storage Foundation](docs/OFFLINE_SQLITE_FOUNDATION.md). This is the database bootstrap/schema foundation only; the complete SQLite business-store adapter, local authentication, backup/restore, and Windows integration remain in progress.
