# Sales and Customer Return Foundation

## Sales calculation

The sales calculation engine supports retail/wholesale pricing as caller-provided line prices, cash/credit/mixed settlement labels, invoice-level discount and tax rates, and a selected warehouse. It calculates:
- Invoice subtotal, discount, taxable amount, tax, and total using the shared integer-minor-unit invoice calculator.
- Cost of goods sold from the supplied unit-cost basis.
- Gross profit as invoice total less cost of goods sold.
- Customer receivable after the supplied immediate payment.
- Proposed inventory sale movements with document and idempotency references.

Before calculating a sale, it replays the supplied prior inventory movement stream and checks available quantity in the selected warehouse. It then checks requested quantities against the calculated balance. Serialized line quantities must match the supplied serial count; the inventory engine validates serial availability when the proposed movements are replayed by the authoritative posting layer.

## Customer returns

The engine can calculate a customer return referencing an original sale and produces customer-return inventory movements. Return amounts reverse the customer receivable and gross-profit contribution. Serialized returns require one serial number per returned unit.

## Production boundaries and known constraints

This is a deterministic calculation foundation, not an authoritative sales workflow. It does not persist or post documents, verify customer/product/variant/warehouse records, prove that a return's source sale was posted or that returned units belong to that sale, cap cumulative returns against original sold quantities, or verify that the supplied unit cost matches an immutable inventory cost layer. The caller must supply trusted posted inventory history and the correct cost basis. Cashbox receipt/refund, customer subledger, inventory, and general-ledger posting are not connected.

A production server transaction must validate tenant and permissions, enforce document and idempotency uniqueness, validate original-sale returnable quantities and serial provenance, select authoritative cost layers, and atomically persist the sales document, customer balance, inventory movements, cash settlement, and balanced journal entry. Posted documents must be corrected through linked reversal/credit documents rather than edited in place.

Tax treatment, whether prices include tax, return valuation policy, and the jurisdiction-specific invoice rules must be configured before production use.
