# Aetherium Editions and Persistence Architecture

## Product decision

Aetherium will ship as two distinct editions built from the same domain rules and user experience:

1. **Aetherium Offline** — business data is stored on the customer's own Windows PC in a local SQLite database. Core business workflows must work without an internet connection after installation and activation. No cloud account or Supabase project is required.
2. **Aetherium Online** — business data is stored in a Supabase project created and owned by the customer. The customer supplies the project connection details and controls the Supabase account, billing, backups, and project lifecycle. Aetherium does not silently create or host a project for the customer.

The editions share domain engines, validation, accounting rules, document formats, and permission semantics. Persistence and authentication adapters are edition-specific. The product must clearly identify which edition is installed and must never silently switch storage backends.

## Edition comparison

| Capability | Offline | Online |
|---|---|---|
| Primary data store | Local SQLite file on the PC | Customer-owned Supabase Postgres |
| Internet required for daily business workflows | No | Yes |
| Multi-user across multiple PCs | Not in the initial local-file architecture | Yes, subject to Supabase project and network availability |
| Local single-PC use | Yes | Possible only with network access to the customer's Supabase project |
| Authentication | Local application accounts and locally verified sessions | Supabase Auth plus tenant membership and server-enforced permissions |
| Data ownership | Customer controls the local PC and database file | Customer controls their Supabase project |
| Backup responsibility | Customer-managed local backup/export; in-app backup workflow planned | Customer-managed Supabase backups plus documented export/restore |
| Cross-edition synchronization | Not included | Not included |

## Shared domain boundary

The shared domain core must not depend on SQLite, Supabase SDKs, PostgREST, browser storage, or a network client. It accepts trusted domain commands and emits validated results/effects. Both editions must run the same business invariants, including:

- tenant and branch scope validation;
- permission checks before sensitive reads and mutations;
- integer minor-unit accounting and balanced journal validation;
- atomic posting of document, stock, subledger, cash, journal, idempotency, and audit effects;
- immutable posted documents and append-only inventory/audit history;
- serialized-unit uniqueness and stock availability checks;
- deterministic inventory costing and landed-cost allocation.

Persistence adapters implement the storage contracts without changing domain behavior. Conformance tests must run against each adapter.

## Offline edition: local storage

### Initial storage model

- Use one SQLite database file in the current Windows user's application-data directory, not beside the executable or in the installation directory.
- Use SQLite transactions and foreign-key enforcement. Enable WAL mode where appropriate for local concurrency and recovery behavior.
- Keep the database schema versioned and apply ordered migrations at startup before allowing business operations.
- Store monetary values as integer minor units and preserve currency identifiers and transaction exchange-rate snapshots.
- Use tenant-scoped keys and foreign keys even in the single-PC edition so data structures remain compatible with the shared domain model.
- Use OS account permissions to restrict the database directory. Do not describe the database as encrypted unless an encryption implementation is actually selected, integrated, and tested.
- Never write business records to browser localStorage or sessionStorage.

### Offline behavior and limits

- Daily operations, search, reports, printing, and local user/role checks must not require internet connectivity.
- License activation/validation may have a separate connectivity policy; it must not make ordinary local business data inaccessible solely because the network is temporarily unavailable, subject to the agreed license terms.
- Initial Offline edition is a single-PC database. Do not open one SQLite file directly from multiple PCs over a network share.
- Multi-PC collaboration, remote access, and automatic synchronization are not Offline edition features.
- The app must show a clear local-storage status and distinguish local database errors from license errors.
- Backups must be consistent snapshots made through SQLite's backup mechanism or an equivalent safe process. Copying a live database file without handling WAL state is not an acceptable backup implementation.
- Restore must validate the database version and integrity before replacing the active database. Keep the previous database recoverable until restore validation succeeds.

## Online edition: customer-owned Supabase

### Customer setup and connection

- The customer creates and owns their Supabase project.
- Setup asks for the project URL and a public anon/publishable key. The customer must never be asked to paste a service-role key into the desktop client.
- The public key is not a secret and must not be treated as authorization. Supabase Auth identity, tenant membership, Row Level Security (RLS), and server-side business rules provide access control.
- Store connection settings using the platform's protected credential/configuration facilities where appropriate. Never print tokens or keys in logs, diagnostics, screenshots, or support bundles.
- Validate project URL format and connectivity before saving. A missing or unreachable project must produce a clear setup/connection state, not a demo workspace.
- Aetherium must not create, migrate, delete, or modify a customer project until the customer explicitly starts and approves the setup/migration operation.

### Security and transaction model

- Enable RLS on every tenant-owned table. Policies must derive tenant scope from authenticated identity and trusted membership records, not from an untrusted tenant ID supplied by the client.
- Do not rely on UI hiding or the public anon key for authorization.
- Never ship a service-role key or database password in the desktop application.
- High-integrity posting operations must execute through a trusted transactional server-side boundary (for example, narrowly scoped Postgres functions/RPC with carefully constrained grants, or a customer-controlled trusted service). The client must not perform a sequence of independent writes and then claim atomic success.
- The posting boundary must enforce idempotency, current membership/permission checks, stock locking/availability, journal balancing, and atomic audit recording.
- Supabase Edge Functions may be used for trusted orchestration where needed, but any privileged secret remains server-side and belongs to the customer's project.
- Schema migrations must be versioned, reviewed, tenant-safe, and explicitly applied to the customer's project. Migration failure must stop setup and report the failed version; it must not leave the client claiming the schema is ready.
- Test RLS with multiple tenants and roles, including denied cross-tenant reads/writes and restricted cost/profit fields.

## Edition selection and data boundaries

- Edition is selected during installation or first-run setup and is shown in About/System Information.
- Offline and Online editions use separate database connection adapters behind the same domain contracts.
- Do not silently copy local records into Supabase, or download cloud records into the local database.
- No implicit sync, merge, or conflict resolution is included. A future migration/import tool must be an explicit, user-confirmed operation with preview, validation, backup, and audit trail.
- A database from one edition must not be opened as if it belonged to the other edition.
- Licensing remains separate from business data storage. A valid product license does not grant access to a tenant or bypass local/online user permissions.

## Delivery sequence

1. Keep shared domain core and storage contracts provider-neutral.
2. Implement and test the Offline SQLite adapter first, including migrations, local identity/session handling, backup/restore, and transaction conformance.
3. Implement the Online Supabase adapter only after schema/RLS and transactional posting functions are reviewed and tested in a customer-owned development project.
4. Run the same domain conformance suite against both adapters.
5. Produce separate build profiles/installers and verify that each starts only with its configured storage mode.
6. Add explicit import/migration tooling only as a separately scoped feature.

## Not implemented / not yet verified

This decision document does not mean either production adapter is complete. At this point, the following remain implementation work:

- SQLite schema, migrations, adapter, backup/restore, and local authentication;
- Supabase schema, RLS policies, Auth integration, transactional posting functions, and adapter;
- real integration tests for both editions;
- packaging and release verification for separate Offline and Online builds.

No customer Supabase project is accessed or changed by this repository work.
