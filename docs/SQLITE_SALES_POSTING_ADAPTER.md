# SQLite Sales Posting Adapter — Implementation Contract

## Status

This document defines the production boundary for the first module-specific `SqlitePostingApplier`. It is a design contract, not a claim that the sales adapter is implemented.

## Trusted input boundary

The desktop sales engine currently accepts `unit_cost_minor` and `prior_inventory_movements` as fields in `SalesDocumentInput`. Those values are useful for pure calculation and tests, but they must not be accepted as authoritative values from a desktop request when posting a real sale.

The SQLite adapter must load the persisted draft and reconstruct all calculation inputs from tenant-scoped records inside the posting transaction. In particular:

- Product, variant, customer, branch, and warehouse identity must be loaded from the database and checked for active status and tenant ownership.
- Current stock and inventory cost must be reconstructed from authoritative persisted movements/cost layers, not from caller-supplied prior movements.
- Unit cost must be derived by the configured costing policy (FIFO or weighted average) and persisted as an immutable allocation for the posted sale.
- Serialized units must be locked/revalidated in the same write transaction; each requested serial must be available for the expected product and warehouse and must not be allocated twice.
- Prices, discounts, tax, paid amount, currency, and settlement method must be read from the persisted draft or validated against explicit server-side policy. A request fingerprint is not a substitute for validation.
- A customer return must reference a posted original sale and may not return more quantity/value than the remaining eligible original sale lines.

## Required atomic posting sequence

Within the `Transaction<'_>` supplied by `SqlitePostingTransaction`:

1. Load the document by `tenant_id + document_id`; require a draft sale/return.
2. Load and validate all related records using tenant-scoped queries.
3. Rebuild inventory movements and costing allocations from persisted data.
4. Run the sales calculation and the shared accounting rule builder using server-derived amounts and configured account mappings.
5. Persist sale lines and their immutable cost allocations.
6. Persist inventory movement rows and update serialized-unit current state where applicable.
7. Persist customer subledger entries and payment/cashbox effects, if the document contains a settlement.
8. Persist the balanced journal and return that exact `JournalEntry` in `AppliedPosting`.
9. Let the shared posting coordinator validate journal identity/balance, mark the document posted, save the idempotent result, append the audit event, and commit.

Any error before commit must roll back every effect, including inventory, serial state, customer balance, cashbox balance, journal, document state, and idempotency claim.

## Required persistence model before implementation

The current SQLite v1 schema does not yet contain the full sales persistence model. Add additive, versioned migrations for at least:

- sales document header fields that are not safely represented by the generic document payload;
- sales lines with stable line IDs, variant IDs, quantities, prices, discounts, tax treatment, and currency;
- per-line cost allocations and costing-layer references;
- customer subledger entries and source-document references;
- cashbox/payment allocations for cash and mixed settlements;
- a durable relation between original sale lines and customer-return quantities;
- account mapping/configuration and the chart of accounts.

Do not treat JSON payloads as the only accounting record. They may preserve a draft snapshot, but posted financial, stock, and subledger effects need queryable relational records and constraints.

## Accounting invariants

- Sale: debit the actual settlement account for paid value and customer receivable for unpaid value; credit revenue and applicable tax; debit COGS and credit inventory using authoritative cost.
- Customer return: reverse the appropriate revenue/tax and receivable/refund effects; reverse COGS/inventory only for quantities actually restocked and valued by the costing policy.
- Journal totals must balance in functional currency.
- Customer subledger totals must reconcile to the customer control account.
- Cashbox/payment allocations must equal the amount treated as paid.
- A posted sale or return is immutable. Corrections use a reversal or a new credit/debit document.
- The same idempotency key and fingerprint must replay the stored receipt without reapplying stock, balances, or journal rows.

## Acceptance tests

The production adapter is not complete until tests cover:

1. A valid cash sale, credit sale, and mixed settlement.
2. Insufficient stock and inactive/wrong-tenant product, customer, or warehouse.
3. Serialized sale with missing, duplicated, wrong-location, or already-issued serials.
4. Cost-layer depletion and exact integer cost conservation.
5. Customer return limited to the unreturned quantity of the original posted sale.
6. Restocked versus non-restocked return accounting.
7. Full rollback when any persistence step fails after an earlier write.
8. Idempotent replay and fingerprint conflict.
9. Customer subledger, cashbox, inventory valuation, and GL reconciliation.
10. Permission checks for posting, refunds, and any approval threshold.

## Explicit non-goals

Do not implement a test applier that writes fixed amounts and label it as a sales adapter. Do not trust cost, stock history, customer balances, or account IDs supplied by the UI. Do not commit inside the module applier. Do not add cross-edition synchronization; Offline remains local SQLite and Online remains the customer's Supabase project.
