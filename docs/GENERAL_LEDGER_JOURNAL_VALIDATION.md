# General Ledger Journal Validation Core

The Rust server core exposes a provider-independent journal validator in `server/core/src/journal.rs`.

## Enforced invariants

- Every journal identifies a tenant and source document.
- A journal contains at least two lines.
- Every line references a non-empty account identifier.
- Each line has exactly one positive side: debit or credit. A line cannot be zero-valued or carry both sides.
- Amounts are unsigned integer minor units; floating-point monetary values are not accepted by this interface.
- Debit and credit totals use checked arithmetic. Overflow is rejected rather than wrapped.
- Total debits must equal total credits exactly.

## Deliberate boundaries

This validator is a pure structural and arithmetic check. It does not query storage and does not prove that an account exists, is active, belongs to the tenant, permits posting on the effective date, or is compatible with the selected currency. The production posting adapter must validate those facts against authoritative persisted records inside the same atomic transaction that writes the journal and all related business effects.

The validator also does not generate accounting entries or decide tax, recognition, inventory valuation, or foreign-exchange policy. Those remain explicit domain-policy responsibilities; the validator only rejects structurally invalid or unbalanced output.

## Integration requirement

A production implementation of `PostingTransaction::apply_posting` must call this validator on the final server-calculated journal before persisting it. A validation error must abort the entire posting transaction, including inventory movements, subledger updates, document state changes, idempotency results, and audit events.

No database provider or production adapter is selected by this module.
