# ERP Inventory Foundation

## Implemented calculation contract

The native inventory engine currently replays an ordered list of inventory movement events and returns an on-hand snapshot by product and warehouse.

Supported event types:
- Receipt into a warehouse.
- Sale out of a warehouse.
- Customer return into a warehouse.
- Transfer between two distinct warehouses.
- Positive and negative stock adjustments.

Every movement requires a movement ID, idempotency key, product ID, positive quantity, and the appropriate source/destination warehouse. Serialized movements require exactly one serial identifier per unit. Serial identifiers are normalized case-insensitively for uniqueness checks.

## Invariants enforced by the calculation engine

- Movement IDs and idempotency keys cannot repeat in the supplied event stream.
- Available stock cannot become negative.
- A serial cannot be received into available stock twice.
- A serial can only leave or transfer from the warehouse where it is currently available.
- A serial cannot be sold or issued twice without a subsequent receipt/return.
- Transfers preserve the serial and move its warehouse location.
- A product cannot mix serialized and bulk movements in the same event stream.
- Quantity arithmetic uses checked unsigned integer operations.

## Explicit limitations

This is a deterministic in-memory calculation foundation. It does not provide durable storage, concurrent transaction isolation, server-side authorization, a product catalogue, barcode/IMEI format validation, costing policy, purchase/sales document integration, or atomic posting to the general ledger.

The optional unit cost is metadata only. It is not used to calculate inventory valuation or profit. A production implementation must select and enforce a costing policy (for example, specific identification for serialized devices and a configured FIFO or weighted-average policy for bulk stock).

The event stream must be supplied in authoritative chronological/commit order by a future server-side repository. The current Tauri command must not be treated as a trusted posting endpoint for multi-user business operations.

## Next implementation steps

1. Add product and variant definitions, including model, color, capacity, SKU, barcode, and serialization mode.
2. Add cost layers and landed-cost allocation linked to purchase documents.
3. Persist movements append-only in the Business Server API and enforce idempotency with database constraints.
4. Make document posting atomic across inventory, subledgers, and general ledger.
5. Add stock counts, discrepancy approvals, valuation reports, reorder alerts, and branch permissions.
6. Add authorization tests proving workers cannot view costs or profit unless explicitly granted permission.

## Inventory costing calculation added

The provider-neutral Rust core now exposes `inventory_costing` with two explicit bulk-stock methods:

- **FIFO:** consumes oldest receipt layers first. Partial-layer issue cost uses integer minor units; the unallocated remainder stays with the remaining quantity.
- **Weighted average:** calculates issue cost proportionally from total remaining quantity and value. The remaining quantity and value are consolidated into a new balance layer.

Both methods use checked arithmetic, reject zero issue quantities, reject duplicate/invalid layer identities, reject insufficient stock, and conserve the exact total cost across issued and remaining quantities. The calculation accepts persisted cost layers as inputs; it does not decide which method a business must use.

## Integration boundary

This is a tested pure calculation primitive, not yet a production inventory valuation subsystem. The next server integration must:
1. Persist immutable receipt/cost layers and issue allocations.
2. Enforce method selection per tenant/product policy and effective date.
3. Calculate serialized devices using specific identification and immutable unit-level cost provenance.
4. Validate inventory-account totals against the general ledger in the same atomic posting transaction.
5. Keep inter-warehouse transfers value-neutral at company level while preserving warehouse-level provenance.
6. Require approved, auditable adjustment documents for count differences, damage, and write-offs.

No database provider or costing policy is selected by this change.

## Inventory-to-general-ledger reconciliation primitive

The Rust core now exposes `inventory_reconciliation`. It compares inventory valuation totals against debit-normal general-ledger balances by inventory control account.

The calculation:
- Requires tenant and functional-currency identifiers as explicit scope inputs.
- Requires the inventory and GL account sets to match exactly.
- Rejects duplicate account rows and credit-normal inventory control balances.
- Compares integer minor-unit values and reports the signed difference on mismatch.
- Supports multiple inventory control accounts independently.

This function is deliberately a pure validator. It does not query storage, prove that the supplied values belong to the stated tenant/currency, or guarantee a consistent cutoff. The production server adapter must obtain both sides from the same authorized, transactionally consistent snapshot, validate account ownership and effective dates, and prevent posting while a mismatch exists. It must also account for approved in-transit stock, goods received not invoiced, write-offs, and other explicitly configured reconciliation categories rather than silently netting them.

## Current status

Implemented calculation primitives:
- FIFO and weighted-average bulk cost consumption.
- Inventory-to-GL control-account reconciliation.

Not implemented by these primitives:
- Durable cost-layer persistence and issue allocations.
- Specific identification of serialized units.
- Atomic integration with sales, purchases, returns, transfers, and adjustments.
- A production database adapter or multi-user concurrency controls.

## Serialized-unit specific identification costing

The new `serialized_inventory_costing` module calculates issue cost from exact persisted unit records. Each requested IMEI/serial must:
- Exist exactly once in the supplied authoritative unit set.
- Be currently available.
- Belong to the requested product.
- Be located in the requested source warehouse.
- Appear only once in the issue request, case-insensitively.

The resulting allocation carries the exact serial list, product, source warehouse, quantity, and sum of the stored unit costs. It does not update unit availability itself. A production adapter must lock/revalidate those records and atomically persist the issue allocation, stock movement, journal and audit event; concurrent requests must not both issue the same unit.

The five unit tests cover exact cost aggregation, case-insensitive duplicate prevention, warehouse mismatch, already-issued units, and duplicate stored serials. Test execution is not claimed until CI reports a successful run.

## Warehouse transfer invariants

The `inventory_transfer` module builds paired outbound and inbound movement legs for a warehouse transfer. Both legs carry the same product, quantity, transfer identity and exact inventory cost. The plan reports zero total inventory-value change; an internal transfer is not revenue or expense.

The pure builder rejects missing identities, zero quantity and same-warehouse transfers. It does not check source availability or serialize concurrent transfers. A production adapter must lock the source balance, verify sufficient available quantity, validate destination/product/tenant ownership, and persist both legs atomically with an audit event. Serialized goods must additionally preserve each unit's identity and exact cost provenance. No journal is generated merely for an internal location transfer unless the configured accounting policy explicitly requires an inter-warehouse reclassification.

## Physical inventory count variance

The `inventory_count` module converts a counted quantity and book quantity into a signed adjustment proposal. It requires stable count/product/warehouse identities and a reason code. Surplus creates a positive quantity/value adjustment; shortage creates a negative adjustment; equal quantities produce no adjustment. The variance value is supplied by the authoritative costing engine, rather than guessed from an average price.

The proposal carries an explicit `requires_approval` flag. It does not itself approve or post a count. A production workflow must freeze or snapshot the count scope, prevent duplicate posting, require a permission-checked approval when configured, revalidate current stock at posting, and atomically append the inventory movement, balanced journal, audit event and count status. The configured policy must also decide how to handle movements occurring during a count and how to value damaged or missing serialized units.


## Damage, expiry and inventory write-offs

The `inventory_write_off` module validates a write-off proposal for bulk or serialized stock. A proposal requires tenant/document/product/warehouse identities, a positive quantity, a reason code, explicit loss and inventory accounts, and an exact carrying cost supplied by the authoritative costing engine. For serialized stock, the number of serial/IMEI identifiers must equal the quantity; identifiers must be non-empty and unique case-insensitively.

The accounting rule builder creates a balanced journal that debits the configured inventory loss/expense account and credits the inventory control account for the exact carrying value. It rejects zero cost and missing accounts. It does not infer cost, decide whether an item is salvageable, or post the journal.

Production workflow requirements:
1. Quarantine damaged goods before deciding whether to repair, return to supplier, restock, or write off.
2. For serialized units, lock and revalidate each exact unit's current product, warehouse, availability and status; prevent concurrent sale, transfer or write-off.
3. Require approval according to the configured policy, with a separate approver permission and immutable audit event.
4. Recalculate/confirm carrying cost from authoritative cost layers or unit-level cost provenance inside the posting transaction.
5. Atomically append the stock status/movement, balanced journal, idempotency result, audit event and document status; roll back all effects on failure.
6. Keep the original document immutable; corrections must use an explicit reversal or subsequent adjustment document.

This is a proposal validator and journal builder only. Durable persistence, quarantine workflow, approval enforcement, concurrency isolation and production posting integration remain unimplemented.


## Damage quarantine and disposition state machine

The `inventory_damage_workflow` module defines explicit status transitions:
- Available → Quarantined → UnderInspection.
- UnderInspection → RepairPending → UnderInspection.
- UnderInspection → SupplierReturnPending → ReturnedToSupplier.
- UnderInspection → RestockPending → Restocked → Available (explicit release).
- UnderInspection → WriteOffPending → WrittenOff.

Every transition requires tenant, unit/lot and reference identities plus a reason code. Invalid transitions are rejected, and terminal dispositions cannot be reused. The state machine deliberately separates approval/request from completion for restocking and write-off. A completed restock remains non-available until a separate `ReleaseToAvailable` action is authorized and recorded; this prevents an inspection or restock-completion event from silently making stock sellable.

The module is a pure transition validator. It does not grant permissions, record inspection evidence, communicate with suppliers, or persist stock state. Production services must authorize each action independently, retain the actor and evidence in an append-only audit trail, lock the unit/lot, and atomically commit the state transition with any required inventory movement and journal. A restock completion must revalidate condition and cost, then a separately authorized release must atomically make the unit/lot available; supplier-return completion must link to an approved supplier return; write-off completion must use the write-off proposal and balanced journal builder. No item becomes sellable merely because inspection finished.


## Stock reservation lifecycle

The `inventory_reservation` module defines provider-neutral reservation proposals and lifecycle transitions.

- A new reservation requires tenant, product, warehouse and reservation identities plus a positive quantity.
- A reservation can only use free stock (`on_hand - reserved`); a corrupt position where reserved exceeds on-hand is rejected.
- Releasing an active reservation decreases reserved quantity without changing physical on-hand stock.
- Consuming an active reservation decreases both reserved and on-hand quantities by the same amount.
- Released or consumed reservations cannot be transitioned again.

The module returns signed deltas and a next reservation state; it does not mutate stock. Production services must enforce tenant/warehouse permissions, lock the stock position and reservation record, revalidate available quantity under that lock, and atomically persist the reservation plus stock deltas. Reservation expiry, automatic release jobs, partial fulfillment, allocation priority and idempotency-key storage remain server-adapter responsibilities. A database uniqueness constraint must prevent duplicate reservation IDs within the tenant.
