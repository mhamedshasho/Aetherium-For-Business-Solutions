# Offline SQLite Storage Foundation

## Scope

The `server/sqlite` crate is the first concrete persistence component for **Aetherium Offline**. It currently provides:

- a file-backed SQLite connection opener and an in-memory test opener;
- foreign-key enforcement, a five-second busy timeout, WAL mode for file-backed databases, and normal synchronous durability;
- an ordered migration registry with an atomic initial migration;
- a tenant-scoped initial schema for local users, sessions, memberships, permissions, branches, warehouses, documents, idempotency, journal data, inventory history, serialized-unit current state, and audit events;
- `SqliteBusinessStore`, which resolves persisted document branch scope and implements the provider-neutral `BusinessStore` contract;\n- a sales-posting adapter contract that documents the trusted input boundary, atomic persistence sequence, required relational records, and acceptance tests;
- a borrowing transaction contract: the SQLite connection is mutably borrowed for the complete posting transaction, preventing the transaction from outliving its connection;
- database constraints and triggers for tenant-safe references, valid journal-line sides, append-only audit events and inventory movement history, and immutable journal lines.

## Important separation

This crate is not yet the complete Offline persistence adapter. The following are still required before the Offline edition can be used for real business records:

1. Connect real ERP document appliers to `SqliteBusinessStore`; the current adapter still requires a module-specific `SqlitePostingApplier` to calculate and persist each document's stock, subledger, and journal effects.
2. Add schema migrations for the full ERP modules and all required account/product/customer/supplier/cashbox records.
3. Implement local password hashing, session token hashing, revocation, and login rate limiting.
4. Expand transaction-level tests for real module posting, duplicate idempotency claims, posting rollback, serialized stock concurrency, and cross-tenant access.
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

The security workflow runs the Rust engine, Business Server core, Offline SQLite foundation, and owner-license tests. The latest completed run passed before the borrowing `BusinessStore` contract and SQLite adapter were added; those new commits still require a fresh CI run.

## Application-to-SQLite integration coverage

The SQLite store now has an integration-level unit test that exercises the trusted post_as_session application entry point against an in-memory SQLite database. It verifies that session resolution, membership and branch permission checks, idempotency claim, journal persistence, document state transition, audit event, and transaction commit are connected through the same store implementation. It also repeats the same request and verifies that the stored result is replayed without a second journal or audit row.

The test applier writes a balanced journal as a test fixture only. It is not a production sales or purchase posting implementation. Production posting still requires module-specific appliers that load and validate persisted draft data, recalculate inventory and subledger effects, and write all related records within the supplied SQLite transaction.
\n## Sales adapter boundary\n\nThe sales engine's pure calculation input includes unit cost and prior inventory movements. These are not trusted posting inputs. The required SQLite adapter must reconstruct stock, cost, customer, serial, and settlement data from tenant-scoped persisted records inside the posting transaction. The detailed implementation contract is in [SQLITE_SALES_POSTING_ADAPTER.md](SQLITE_SALES_POSTING_ADAPTER.md). No production sales adapter is claimed yet.\n
## Sales schema migration v2

The SQLite migration registry now applies ordered migrations through schema version 4. Existing version-1 Offline databases are upgraded transactionally; unknown, mismatched, or non-contiguous migration metadata fails closed.

Migration `0002_sales_posting.sql` adds tenant-scoped relational foundations for customers, product variants, chart accounts, cashboxes, sales headers and lines, cost allocations, customer ledger entries, payment allocations, and original-sale return allocations. It also adds immutability guards for posted sales and append-only financial allocations.

The schema is a persistence foundation, not a completed sales posting implementation. The production applier still must validate all relationships and amounts, derive cost from persisted inventory layers, enforce remaining return quantities, create balanced journals, and write all stock/customer/cashbox effects atomically. Acceptance tests are listed in `SQLITE_SALES_POSTING_ADAPTER.md`.

The production posting boundary and required validation sequence for the next sales adapter are documented in `SQLITE_SALES_POSTING_APPLIER_CONTRACT.md`. The applier remains intentionally unimplemented until its trust, cost-layer, return-quantity, payment, and journal invariants can be tested end-to-end.


## Inventory cost-layer migration v3

Migration `0003_inventory_cost_layers.sql` adds persisted receipt cost layers with tenant, product, warehouse and source-document provenance. Each layer tracks original and remaining quantity/carrying value in integer minor units. Sales cost allocations are checked against the matching tenant/product/warehouse layer and atomically decrement its remaining balance. Layer creation automatically appends an immutable receipt event, and each issue allocation appends an immutable issue event.

The migration deliberately does not invent receipt costs or costing policy. A production purchase/receipt applier must create layers from validated posted receipt and landed-cost data. A production sales applier must choose layers according to the tenant's persisted FIFO or weighted-average policy and supply exact allocated costs. Return processing must restore cost from original sale allocations through its own explicit workflow; it must not create a fresh sale issue allocation.

The schema-level allocation guards and migration tests are foundations only. They do not replace transaction-level costing, serialized inventory checks, return caps, accounting validation, or end-to-end Windows verification.


The v3 cost-layer migration also requires each layer to originate from a posted purchase in the same tenant. Layer identity and original receipt values are immutable, remaining balances cannot be increased, and receipt/issue events are append-only. These constraints do not yet implement purchase posting or the return-restoration workflow.


## Sales return guard migration v4

Migration `0004_sales_return_guards.sql` requires each return allocation to point to a posted original sale, the same customer and warehouse, and a matching product/variant line. Draft returns may be prepared without permanently reserving the original sold quantity. The cumulative returned quantity is checked atomically when the return document transitions from draft to posted, preventing over-return across multiple return documents.

This guard only validates source linkage and quantity. The production applier must still calculate refund amounts, tax reversals, returned-item condition, restocking decisions, original sale cost restoration, and the balanced return journal.


The v4 return-posting guard also rejects customer returns without source allocations. Draft return allocations do not reserve stock-sale quantity; the aggregate cap is checked at the atomic posting transition, including all previously posted returns.

The v4 posting guard also requires every customer-return line quantity to be fully allocated to one or more original sale lines. It rejects both missing allocations and partial allocation coverage before the return can be posted.
