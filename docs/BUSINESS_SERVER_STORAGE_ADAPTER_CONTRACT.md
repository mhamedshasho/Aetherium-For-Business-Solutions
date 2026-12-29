# Business Server Storage Adapter Contract

## Status

This document defines the persistence boundary required by the provider-independent Business Server core. It is not a database implementation and does not select a vendor.

## Required transaction guarantees

A concrete adapter must provide a single transaction boundary for each posted document. These effects must commit together or roll back together: idempotency claim and stored response; document state transition; inventory movements and serialized-unit location changes; customer/supplier subledger entries; cashbox movements; balanced general-ledger journal and lines; and an audit event.

The adapter must not report success before the database confirms commit.

## Tenant isolation

- Every tenant-owned table must carry a non-null tenant identifier.
- Primary and unique keys must include tenant scope where IDs are tenant-local.
- Foreign keys between tenant-owned records must include tenant ID, preventing cross-tenant references.
- Every read and write must be tenant-scoped.
- Branch-scoped records must additionally enforce branch membership from trusted server-side membership records. The posting transaction must re-read the document scope and re-check the route-selected permission against current persisted membership inside the transaction; the earlier application-layer check is only an early rejection and must not be the final authorization boundary.
- Never accept tenant ID, actor ID, role, branch membership or permissions as authoritative client fields.

## Idempotency

Required uniqueness: tenant_id + operation + idempotency_key. Each record must also bind the key to exactly one document_id; a retry that presents a different document must conflict even if its payload fingerprint happens to match.

Store the canonical request fingerprint, document_id, processing state, response payload, and created/completed timestamps.

- Same key, document, and fingerprint returns the stored response only after the current actor is re-authorized to access that document.
- Same key with a different document or fingerprint returns conflict.
- Replay authorization must be checked against current tenant/branch membership and permissions; never expose a stored response merely because an idempotency key matches.
- Concurrent claims must serialize through a database uniqueness constraint or equivalent atomic primitive.
- A failed transaction must not leave a permanently successful-looking claim.
- Retention must cover the maximum client retry window.

## Suggested logical tables

| Table | Purpose |
|---|---|
| tenants | Business workspace and configuration |
| users | Login identities |
| sessions | Hashed opaque session tokens, expiry, revocation |
| memberships | User-to-tenant membership and active state |
| membership_branches | Branch membership |
| permissions | Explicit permission catalog |
| membership_permissions | Granted permissions |
| branches | Tenant branches |
| warehouses | Tenant warehouses and branch ownership |
| documents | Draft/posted/cancelled state and source metadata |
| idempotency_records | Unique replay protection |
| inventory_movements | Append-only stock event history |
| serialized_units | Current authoritative serialized-unit identity/location |
| customer_ledger_entries | Customer subledger |
| supplier_ledger_entries | Supplier subledger |
| cashbox_movements | Cash and bank movement history |
| journal_entries | Journal headers |
| journal_lines | Balanced debit/credit lines |
| audit_events | Append-only security and business audit trail |

This is a logical model, not an approved final migration. Exact columns, indexes, foreign keys and partitioning depend on the selected database and tenancy scale.

## Concurrency controls

- Lock or conditionally update the source document so two requests cannot post it concurrently.
- Prevent the same serial/IMEI from being available in multiple locations.
- Use unique constraints for serial/IMEI identity within the tenant.
- Validate stock availability inside the same transaction that writes the sale.
- Use deterministic lock ordering for multi-row transfers to reduce deadlocks.
- Retry only known transient transaction failures, with the same idempotency key.
- Never retry a business validation failure as if it were transient.

## Session storage

- Store only a cryptographic hash of opaque session tokens.
- Enforce expiry and revocation server-side.
- Rotate session identifiers after authentication and privilege changes.
- Apply rate limits to authentication and recovery endpoints.
- Session lookup must return verified tenant/user identity; permissions and branch membership must be loaded from authoritative records.

## Adapter conformance tests

Every adapter must prove:
- rollback after failure at each posting stage,
- concurrent duplicate idempotency requests produce one posting,
- same key/different fingerprint is rejected,
- cross-tenant reads and writes fail,
- branch membership is checked against persisted records,
- duplicate serial/IMEI assignment fails under concurrency,
- a document cannot be posted twice,
- inventory, subledger, cashbox and general-ledger effects reconcile,
- posted documents cannot be edited in place,
- audit records are committed atomically with the business operation.

## Not implemented yet

No SQL migrations, database driver, session-token hashing, HTTP server, production adapter, backup job, or deployment is included by this contract. Selecting and configuring a database remains a separate decision.
