# SQLite sales posting applier — implementation contract

## Status

This document defines the production implementation boundary for the SqlitePostingApplier used by SqlitePostingTransaction. The v4 schema is available, but a production sales applier is not yet implemented. The test appliers in transaction tests are fixtures only and must never be registered by the desktop application.

## Trust boundary

The applier receives only tenant and document identifiers. It must load every business value from the supplied SQLite transaction. It must not accept prices, quantities, taxes, customer IDs, warehouse IDs, cost values, serial numbers, payment amounts, account IDs, or movement history from the posting caller.

The applier must reject a document unless:
- business_documents is a draft sale/return owned by the tenant;
- exactly one matching sales_documents header exists;
- customer, warehouse, product variants, cashboxes and accounts are active and tenant-owned;
- the header and line totals reconcile using checked integer arithmetic;
- all line quantities are positive and the document has at least one line;
- the selected currency and exchange-rate policy are valid for the configured functional currency;
- the account mapping is complete and each account is active and tenant-owned.

## Required atomic algorithm

All reads that influence the posting and all writes below must happen inside the same BEGIN IMMEDIATE transaction already owned by SqlitePostingTransaction.

1. Load and validate the draft header, its lines, branch, customer, warehouse, product tracking modes and persisted accounting policy.
2. Validate unique line IDs and product/variant identity. Reject any line whose product variant is inactive or not available to the document's tenant.
3. For bulk inventory, load the authoritative v3 receipt/cost-layer history in deterministic posting order. Apply the tenant's persisted FIFO or weighted-average method using aetherium_server_core::inventory_costing::consume_cost. Persist the exact consumed layer IDs, quantities and costs in sales_cost_allocations. Never use the UI's unit_cost_minor.
4. For serialized inventory, load and lock the exact requested serial rows, verify product, warehouse and available status, and derive the cost from the stored unit-cost values. Recheck and update the rows in the same transaction. A serial must not be issued twice.
5. For customer returns, load the original posted sale and its exact original line allocations. Aggregate all earlier posted return allocations for each original line. Reject a requested cumulative return quantity greater than the original posted quantity. Verify returned serialized units against the original sale's serial allocation and current state. Derive return cost from the original sale's persisted cost allocation; never trust a return-supplied cost.
6. Recompute line subtotal, discount, tax and total from persisted line/header inputs and the tenant's effective pricing/tax policy. Use checked integer arithmetic. Reject inconsistent header totals and unsupported tax treatment. Do not assume tax is recoverable or payable without an explicit policy.
7. Validate payment allocations: each cashbox belongs to the tenant and branch policy, is active, and has the same currency or a valid persisted conversion. Sum allocations exactly to paid_minor; cash/credit/mixed settlement rules must reconcile. A credit sale must not invent a cash movement.
8. Insert append-only inventory movements, customer ledger entries, payment allocations, cost allocations and the journal entry/lines. The customer balance effect must equal the unpaid amount. Do not mutate historical movements.
9. Build the sale or return journal using the shared accounting rules. Resolve every account through tenant-owned active chart_accounts rows. Validate the exact journal before insertion and return that same persisted journal in AppliedPosting.
10. Return a deterministic result containing the document ID, journal ID, totals, cost and customer balance effect. The outer posting coordinator then marks the document posted, completes the idempotency record, appends audit, and commits.

Any error must abort the entire transaction. The applier must not commit, open a second connection, or perform external network calls.

## Schema rules and known limitations

- sales_cost_allocations is immutable. A posted sale cannot gain new cost allocations.
- customer_ledger_entries and sales_payment_allocations are append-only.
- Posted sales headers and lines are protected from direct mutation.
- The original-sale return relation records the specific original line; the applier must enforce cumulative quantity limits in the transaction because a static foreign key cannot enforce aggregate return limits.
- inventory_movements is append-only. The applier must use the existing movement model and must not update or delete old rows.
- The v3 schema adds persisted inventory cost layers with original and remaining quantity/value, tenant/product/warehouse provenance, posted-purchase source validation, immutable layer identity, sale-allocation guards, and append-only receipt/issue events. The current v3 schema is still a foundation. It does not yet encode a complete tax engine, exchange-rate history, account mapping policy, payment settlement FX, or complete purchase/receipt cost-layer creation and return-restoration workflows. Those must be added before the production applier is enabled.
- Do not treat business_documents.payload_json as the authoritative ledger. It may hold draft metadata, but posted facts must be relational and reconcilable.

## Acceptance tests before enabling the applier

1. Sale with multiple FIFO layers consumes the oldest layers and persists exact allocations.
2. Weighted-average issue conserves total carrying value exactly, including rounding remainder.
3. Serialized sale rejects missing, duplicate, wrong-product, wrong-warehouse and non-available serials.
4. Concurrent attempts cannot sell the same stock or serial twice.
5. A return exceeding the remaining original sale quantity is rejected, including two returns posted sequentially.
6. A return cannot reference a draft, cancelled, other-tenant or unrelated original sale.
7. Return cost is restored from the original sale's allocation, not caller data.
8. Cash, credit and mixed payments reconcile to the document total and customer ledger.
9. Invalid/inactive/cross-tenant account or cashbox references abort the entire transaction.
10. An unbalanced journal, failed audit insert or failed idempotency completion rolls back all document, inventory, customer and payment effects.
11. Exact idempotent replay does not invoke the applier or create duplicate rows.
12. A changed fingerprint for an existing key is rejected.
13. All reports can reconcile inventory control, customer subledger, cashbox balances and general ledger from posted records only.

## Enablement gate

Do not wire a production instance into Tauri commands until all acceptance tests run against a file-backed SQLite database, migrations from supported existing versions pass, and the app's Windows build and restore/backup workflow have been verified. Until then, the Offline sales posting endpoint must remain unavailable rather than falling back to UI-provided totals or a fixture applier.

## v3 cost-layer persistence contract

The v3 migration creates `inventory_cost_layers` and `inventory_cost_layer_events`. A layer records its source document, product, warehouse, received quantity and original carrying value, plus remaining quantity and value. Inserting a `sales_cost_allocations` row is guarded by a trigger that verifies the line's product, the sale's warehouse, tenant identity, and available layer quantity/value. The trigger decrements the layer projection and appends an immutable issue event in the same SQLite transaction.

The trigger does not choose FIFO or weighted average and cannot prove that an allocation is the correct amount for a given costing policy. The applier remains responsible for deterministic layer selection, exact rounding conservation, validating the source receipt's posted state, and creating layers only from trusted posted purchase/landed-cost records. Return restoration needs a separate explicit applier path tied to original sale allocations; the sale-issue trigger intentionally rejects customer-return documents.


Layer creation is accepted only when its source document is a posted purchase in the same tenant. Cost-layer identity and receipt facts cannot be rewritten, and remaining balances cannot be increased. These database guards are defense in depth; they do not replace authorization or trusted purchase posting.


## v4 sales return source and quantity guards

Return allocation rows must link to a posted original sale for the same customer and warehouse and to a matching product/variant line. Draft returns do not reserve quantity indefinitely. Instead, the database checks cumulative allocations across already-posted returns plus the candidate return atomically at the draft-to-posted transition. The applier still owns refund/tax calculations, restocking and original cost restoration, and journal generation.


A customer return cannot transition to posted without at least one source allocation. The aggregate quantity guard runs at the document state transition used by the posting transaction, so draft preparation does not permanently reserve the original sale quantity.

For each customer-return line, the sum of source-line allocation quantities must equal the return line quantity exactly. This is checked at the posting boundary, alongside the cumulative per-original-line return cap.

## Provider-neutral return cost restoration core

The shared core now exposes `sales_return_costing::allocate_return_cost`. It accepts original sale cost allocations, cumulative prior posted restorations, and the current return quantities. It allocates returned quantity across original allocations in deterministic allocation-number order and returns exact per-layer quantity/value restoration proposals.

For each original allocation, cumulative restored value is calculated with integer proportional apportionment. A full restoration receives the exact remaining minor-unit remainder. Prior restorations must match the same cumulative apportionment and must form a prefix of the original allocation order. This prevents a later layer from being restored while an earlier source allocation remains outstanding. Duplicate source allocations, inconsistent prior values, zero quantities and over-returns are rejected.

This is a pure calculation module, not a persistence adapter. The production applier must still:
- load original allocations and prior posted restorations from the same `BEGIN IMMEDIATE` transaction;
- verify source sale, return line, tenant, product, warehouse and serialized-unit provenance;
- persist each restoration against its original allocation and return line;
- atomically restore the exact original cost layer quantity and value and append a corresponding return event;
- prevent cumulative restored quantity/value from exceeding the original issue allocation;
- build and validate the return journal using the exact restored cost.

No SQLite migration or automatic cost-layer balance-increase path is included in this change. The existing v3 guard still rejects cost-layer balance increases. Do not bypass it or enable customer-return posting until a dedicated, transactionally enforced restoration authorization and persistence workflow is implemented.

## v5 return cost restoration persistence

The v5 migration adds `sales_return_cost_allocations`. Each row links a customer-return line to one exact original sale cost allocation and its original cost layer. The schema checks source-sale provenance, tenant/product/warehouse matching, draft status, and cumulative restored quantity per original cost allocation.

A cost-layer balance increase is no longer categorically forbidden: it is permitted only when the exact quantity and value increase is backed by a matching draft-return cost allocation. The same update appends an immutable `return` event in the transaction. Other identity changes, unsupported balance increases, and balance/value direction mismatches remain rejected.

The trusted applier must insert the restoration allocation before applying the matching layer balance increase, and must do both in the existing posting transaction. The core calculation remains responsible for exact proportional apportionment and cumulative rounding; SQL does not independently prove that the supplied restored minor-unit value is the correct proportional amount. The applier must also ensure each restoration allocation is applied once, that the return line's total restored quantity matches its source allocations, and that journal cost equals the exact restored cost.

The v5 schema is a persistence guard, not a completed sales-return applier. No production posting path is enabled by this migration.
