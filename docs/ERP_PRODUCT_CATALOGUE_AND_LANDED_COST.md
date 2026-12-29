# Product Catalogue and Landed Cost Foundation

## Product and variant catalogue

The native catalogue validator models a product separately from its sellable variants. A product has a required category and at least one variant. Each variant carries a SKU, optional barcode, model, optional color/capacity, active status, and an explicit tracking mode (bulk or serialized).

The validator rejects duplicate product IDs, variant IDs, SKUs (case-insensitive), and non-empty barcodes. It does not persist catalogue records or enforce database-level uniqueness under concurrent writes.

## Landed cost allocation

The landed-cost allocator distributes additional purchase costs (such as freight, customs, and transport) proportionally to each purchase line's extended purchase value:

line weight = quantity × unit purchase cost

line allocation = total additional cost × line weight ÷ total purchase base value

Rounding residual minor units are distributed by descending fractional remainder, with input order as a deterministic tie-breaker. The result preserves the exact additional-cost total and reports per-line landed total plus unit-cost quotient and remainder.

All monetary values are integer minor units and allocations are performed with a 128-bit intermediate product to avoid multiplication overflow. A single currency code is required for the allocation. Foreign-currency conversion and exchange-difference accounting remain separate concerns.

## Production boundaries

These engines validate and calculate data only. They do not save products, create purchase documents, post inventory movements, create accounting journals, or perform atomic database transactions. They also do not select a tax regime, currency base, or inventory valuation policy.

A future server-side purchase posting workflow must atomically:
1. Validate supplier, purchase lines, warehouse, currency, and exchange rate.
2. Allocate landed costs and preserve source amounts and allocation method.
3. Create inventory cost layers and stock receipt movements.
4. Create supplier payable and cash/bank settlement subledger entries.
5. Create balanced general-ledger entries.
6. Commit the full operation once, guarded by a database-enforced idempotency key.

For serialized goods, specific identification should preserve the actual unit acquisition and allocated landed cost. Bulk goods need a business-approved FIFO or weighted-average policy before valuation and profit reports can be considered authoritative.
