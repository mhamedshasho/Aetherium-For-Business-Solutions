# Purchase and Supplier Ledger Foundation

## Purchase document calculation

The purchase engine validates a purchase document and calculates:
- Merchandise total in the document currency.
- Freight, customs, and other landed-cost total.
- Proportional landed-cost allocation by each line's extended purchase value.
- Per-line cost-layer metadata, including quantity, variant, warehouse, serial identifiers, landed total, unit-cost quotient, and remainder.
- Functional-currency total using an explicit rational exchange rate.
- Amount paid and remaining supplier payable in document currency.

All money is represented as integer minor units. Exchange rates are represented as numerator/denominator, not floating-point values. The conversion uses rounded integer arithmetic.

## Supplier subledger

The supplier ledger calculation keeps each supplier and currency balance separate. A positive signed balance represents an amount payable to the supplier; a negative balance represents an advance or credit balance.

Supported events:
- Purchase increases payable.
- Payment reduces payable.
- Purchase return reduces payable.
- Supplier refund reduces payable/advance exposure.

Event IDs and idempotency keys must be unique in the supplied event stream. The engine rejects invalid currency codes, zero amounts, and arithmetic overflow.

## Production boundaries

These are pure calculation engines. They do not persist purchase documents, supplier ledger events, or inventory cost layers. They do not verify that a supplier, variant, or warehouse exists, and they do not post cash movements or general-ledger journals.

The purchase engine's output is a calculation result, not a posted document. The supplier balance engine must receive authoritative posted events only. Draft purchase documents and draft payments must not affect balances.

Before production, a server-side transaction must atomically save the purchase, supplier subledger events, inventory receipt, cost layers, cash/bank settlement, and balanced general-ledger journal. It must enforce tenant isolation, role permissions, unique idempotency keys, and immutable posted records. Exchange-rate source and approval policy, tax handling, and base-currency rules remain tenant configuration decisions.
