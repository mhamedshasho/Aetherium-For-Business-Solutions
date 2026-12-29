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
