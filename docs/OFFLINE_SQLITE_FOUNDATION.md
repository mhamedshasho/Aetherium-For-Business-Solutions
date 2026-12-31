# Offline SQLite Storage Foundation

## Scope

The `server/sqlite` crate is the first concrete persistence component for **Aetherium Offline**. It currently provides:

- a file-backed SQLite connection opener and an in-memory test opener;
- foreign-key enforcement, a five-second busy timeout, WAL mode for file-backed databases, and normal synchronous durability;
- an ordered migration registry with an atomic initial migration;
- a tenant-scoped initial schema for local users, sessions, memberships, permissions, branches, warehouses, documents, idempotency, journal data, inventory history, serialized-unit current state, and audit events;
- database constraints and triggers for tenant-safe references, valid journal-line sides, append-only audit events and inventory movement history, and immutable journal lines.

## Important separation

This crate is not yet the complete Offline persistence adapter. The following are still required before the Offline edition can be used for real business records:

1. Implement `AuthorizationDirectory`, `BusinessStore`, and `PostingTransaction` over SQLite, including transaction rollback and re-authorization from persisted membership records.
2. Add schema migrations for the full ERP modules and all required account/product/customer/supplier/cashbox records.
3. Implement local password hashing, session token hashing, revocation, and login rate limiting.
4. Add transaction-level tests for duplicate idempotency claims, posting rollback, serialized stock concurrency, and cross-tenant access.
5. Implement safe SQLite backup/restore and integrity verification.
6. Integrate the adapter into the Tauri desktop application and test on Windows.

## Data integrity notes

- Monetary values are integer minor units; no floating-point money columns are used.
- Tenant identity is part of composite keys and foreign keys where tenant-owned records reference one another.
- Session records store a token hash field, not a raw session token. The hashing/authentication implementation is not yet included.
- Serialized-unit current state is stored separately from append-only inventory movement history. A serial can have many historical movements but only one current-state row per tenant.
- Posted accounting corrections must be represented by new reversal/correction records, not by editing journal lines.
- The initial migration is version 1. Future migrations must be additive, ordered, tested, and must not silently rewrite customer data.

## Verification

The security workflow now runs `cargo test --manifest-path server/sqlite/Cargo.toml`. A successful GitHub Actions run is still required before treating this foundation as CI-verified.
