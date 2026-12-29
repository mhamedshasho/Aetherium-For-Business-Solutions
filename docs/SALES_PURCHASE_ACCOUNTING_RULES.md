# Sales and Purchase Accounting Rules

The provider-neutral Rust builders in `server/core/src/accounting_rules.rs` generate balanced journal candidates using explicit account IDs and integer minor-unit amounts in the tenant's functional currency.

## Sales

A sale posts:
- Debit the selected settlement account (cash, bank, or customer receivable) for the gross amount.
- Credit revenue for the net revenue amount.
- Credit the configured tax-payable account when tax is positive.
- Debit cost of goods sold and credit inventory for the calculated cost when cost is positive.

The builder requires gross settlement to equal revenue plus tax. COGS is a separate balanced pair and does not change the customer settlement amount. Cost must come from the authoritative inventory costing calculation, not a client-provided value.

## Purchases

A purchase posts:
- Debit inventory for the purchase cost including allocated landed cost.
- Debit recoverable input tax when explicitly supplied and applicable.
- Credit the selected supplier payable or settlement account for the gross amount.

The builder requires gross amount to equal inventory cost plus recoverable tax. Freight, customs, transport, and other landed costs must be allocated into inventory cost before calling this builder. General operating expenses must not be capitalized as landed cost.

## Explicit policy boundaries

These builders do not choose tax rates, tax recoverability, account mappings, functional currency, exchange rates, inventory costing method, or recognition policy. The trusted server must calculate and validate those inputs from persisted business records. For foreign-currency documents, conversion to functional-currency minor units must retain the original currency, original amount, transaction rate, and any settlement difference in the relevant subledger and audit records.

Account IDs must be validated for tenant ownership, active status, account type, and effective-date eligibility inside the same transaction that persists the journal and business effects. Cash/credit settlement account selection must be authorized server-side.

## Integration status

These are pure journal-building functions, not a production database adapter. They are exported from the server core and include unit tests for balanced sale/purchase examples and amount reconciliation. A production posting adapter must use the generated journal as the exact journal validated by the posting coordinator and persist it atomically with stock, subledger, document, idempotency, and audit effects.

## Returns and credit notes

- Customer returns debit the sales-returns/contra-revenue account and reverse output tax where applicable, crediting the refund or customer settlement account. If returned goods are restocked, the original cost is restored to inventory and the corresponding COGS is reversed. Non-restockable goods must not create an inventory restoration.
- Supplier returns debit the supplier payable/credit balance and credit inventory for the returned goods' exact cost, including the proportional landed-cost allocation. Recoverable input tax is reversed when applicable.
- Partial returns are new immutable documents with their own calculated amounts. The original posted invoice is not edited or deleted. The return builder rejects totals that do not reconcile.
- Full reversal of an existing journal is available through the separate immutable journal reversal helper. It creates a new document identity and swaps debit/credit sides; it is not a substitute for a partial-return calculation.
