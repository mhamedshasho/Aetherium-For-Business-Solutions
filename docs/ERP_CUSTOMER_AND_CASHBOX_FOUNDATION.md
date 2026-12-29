# Customer Ledger and Cashbox Foundations

## Customer subledger

Customer balances are grouped by customer and currency. A positive signed balance means the customer owes the business; a negative balance means the customer has an advance or credit.

Event effects:
- Sale: increases receivable.
- Receipt: reduces receivable.
- Sales return: reduces receivable / creates customer credit.
- Refund paid: reduces an outstanding customer credit.

Event and idempotency identifiers must be unique in the supplied stream. Amounts use integer minor units and currencies are never combined.

## Cashbox and bank-account foundation

Cashbox balances are grouped by cashbox and currency. Supported events:
- Opening balance, receipt, payment.
- Cashbox-to-cashbox or cashbox-to-bank transfer.
- Positive and negative adjustments.

Transfers are represented as one event and update both source and destination in the same calculation. The source cannot become negative. A transfer must have a distinct destination. Currency balances remain separate. Custodian IDs can be carried with events for later accountability and reporting.

## Sales engine hardening

The sales calculation now replays proposed sale movements against the supplied inventory history, including serialized-unit and warehouse provenance checks. Customer return movements are also replayed before returning the calculation result. This does not yet prove that the return references a posted sale or enforce cumulative return limits.

## Production boundaries

These engines are pure in-memory calculations. They do not persist events, authenticate users, enforce tenant boundaries, connect receipts/payments to invoices, reconcile bank statements, or post general-ledger journals. The supplied event streams must be authoritative and contain posted events only.

Production must atomically commit the source document, customer/supplier subledger event, cashbox event, inventory event where applicable, and balanced general-ledger journal. It must enforce idempotency in the database, prevent unauthorized cross-tenant references, and preserve immutable audit history. Cashbox transfers must be posted as a balanced pair in the accounting ledger, while remaining one logical transfer in the business workflow.

No bank/e-wallet/Instapay provider integration is implied by this foundation. Those integrations and reconciliation formats require separate provider-specific decisions.
