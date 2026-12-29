# Business Server Posting Effects Contract

Status: provider-neutral domain and transaction contract. This document does not claim that a persistent Business Server or production posting adapter exists.

## 1. Single posting boundary

All operations that change posted financial, inventory, receivable, payable, or cash balances must enter through the trusted posting application boundary. Feature modules may prepare and validate drafts, but they must not write posted balances, journal entries, inventory movements, or audit success events directly.

The trusted route selects a stable operation identifier and required permission. The server resolves actor and tenant from the verified session. The adapter reloads the document and its current scope, checks authorization again inside the transaction, and calculates effects from persisted draft and master data.

A successful posting transaction includes, as applicable: idempotency claim and fingerprint binding; persisted draft and reference validation; inventory movement and serialized-unit state changes; customer/supplier subledger entries; cashbox movements; balanced general-ledger journal and lines; posted document state; stored idempotent response; append-only success audit event; and atomic commit.

Any failure before commit aborts all effects. The API must not report success until commit is confirmed.

## 2. Canonical operation identifiers

The operation field passed to the posting coordinator is also the canonical audit action. It must be a stable, namespaced identifier selected by trusted server routing, not arbitrary client text.

Examples: sales.document.posted; sales.return.posted; purchases.document.posted; purchases.return.posted; inventory.transfer.posted; inventory.adjustment.posted; cashbox.transfer.posted; expenses.document.posted; payroll.run.posted; service_job.completed; journal_entry.posted; business_document.reversed.

The operation identifier and permission identifier are distinct values. For example, an operation may be sales.document.posted while the required permission is sales.post.

## 3. Domain effect matrix

| Operation | Inventory effect | Subledger effect | Cashbox effect | General ledger |
|---|---|---|---|---|
| Purchase receipt/post | Increase received stock using authoritative quantities and cost layers | Supplier payable/advance as applicable | Only actual payment | Balanced purchase, inventory/expense, tax and payable lines per tenant policy |
| Purchase return | Decrease eligible stock; reference original receipt | Reduce supplier payable or record refund receivable | Only actual refund/payment | Reverse or credit original accounting treatment |
| Sale/post | Decrease eligible stock and record cost of goods sold | Customer receivable or settlement | Only actual cash/bank receipt | Revenue, tax, receivable/cash, and cost-of-sales/inventory lines |
| Sales return | Restore only eligible return quantities and condition | Reduce customer balance or create refund payable | Only actual refund | Linked credit/reversal and inventory valuation treatment |
| Cashbox transfer | None | None | Equal debit/credit movement across source and destination | Transfer between cash/bank asset accounts; never income or expense |
| Expense/post | None unless explicitly classified as inventory landed cost | Payable if unpaid | Only actual payment | Expense/asset and cash/payable according to classification |
| Payroll/post | None | Employee payable/advance settlement | Only actual salary payment | Payroll expense, deductions/payables and cash/payable |
| Inventory transfer | Move stock between authorized locations; preserve unit/lot provenance | None | None | Normally no P&L effect; valuation remains traceable |
| Inventory adjustment | Explicit append-only gain/loss movement with reason and approval | None | None | Adjustment account and inventory asset according to approved policy |
| Service completion | Only explicitly consumed or returned tracked stock | Customer receivable/settlement | Only actual receipt | Service revenue, direct costs and related settlement |
| Journal entry/post | No direct stock mutation | No automatic subledger mutation unless supported by a dedicated control-account workflow | No cashbox mutation unless represented by a cashbox document | Balanced journal only; control accounts require specialized workflows |

This matrix describes required effect categories, not account numbers or tax policy. The tenant's approved accounting configuration determines exact accounts, recognition, tax and valuation treatment.

## 4. Inventory invariants

- Inventory movements are append-only and reference a source document and source line.
- Every movement carries tenant, product, warehouse, branch where applicable, quantity, unit, effective date, and a traceable cost basis.
- Serialized units have one authoritative current state and location. A serial/IMEI cannot be received, transferred, reserved, or sold into conflicting states concurrently.
- Stock availability and valuation are checked inside the posting transaction, not only during draft preview.
- A sale cannot consume more available quantity than policy allows. Negative stock requires an explicit tenant policy and permission; it must never be silently allowed.
- Returns reference the original posted sale or purchase and cannot exceed the remaining eligible quantity.
- Corrections use linked reversal or adjustment movements; historical movements are never edited in place.
- Landed cost is allocated once to eligible receipt lines using a recorded allocation basis. Reallocation requires an explicit adjustment trail.

## 5. Accounting invariants

- Every posted financial document creates a balanced journal in the tenant's functional currency. The core posting coordinator validates journal identity against the requested tenant/document and validates line structure, integer totals and debit/credit equality before it permits the document to be marked posted.
- A journal identity mismatch or validation failure aborts the posting flow before the posted state, idempotency result, success audit event or commit can be written. The adapter must persist the exact validated journal within the same transaction; it must not substitute a different journal after validation.
- Journal lines use integer minor units; calculations must use checked arithmetic and must not use binary floating point.
- Foreign currency records retain original currency/amount, transaction rate, functional amount, and settlement differences.
- Customer and supplier subledger totals reconcile to their general-ledger control accounts.
- Cashbox movement totals reconcile to their corresponding cash/bank control accounts.
- Internal transfers do not create revenue or expense.
- Posted journal entries and source documents are immutable through ordinary update APIs. Corrections use linked reversals or credit/debit documents.
- Draft documents do not affect posted balances, inventory valuation, or financial reports.

## 6. Concurrency and idempotency

- Enforce uniqueness for tenant + canonical operation + idempotency key.
- Bind each idempotency key to one document and one canonical request fingerprint.
- Replays return the stored result only after current access authorization is rechecked.
- Lock or conditionally update documents and affected stock/serialized-unit/cashbox aggregates within the transaction.
- Use deterministic lock ordering for multi-aggregate operations.
- A retry after an uncertain network result must reuse the same idempotency key.
- A failed posting must not leave a successful idempotency result or success audit event.

## 7. Audit consistency

The success audit event is appended in the same transaction as the posting effects. Its action is the canonical operation identifier. Tenant, actor, resource identity, outcome, event ID and timestamps are derived or generated by trusted server-side components. The event must not contain credentials, raw tokens, or unrestricted request payloads.

An audit failure aborts the posting transaction. Replayed requests do not repeat business effects; adapters may separately record a replay/access event under their audit policy without modifying the original success event.

## 8. Adapter conformance tests

A production adapter must demonstrate: each failure point rolls back all earlier writes; duplicate concurrent posting produces one committed business operation; idempotency conflicts reject a changed document or fingerprint; current tenant, branch and permission scope is checked inside the transaction; duplicate serial/IMEI transitions are prevented under concurrency; inventory movement totals reconcile to stock projections; customer/supplier subledgers reconcile to GL control accounts; cashbox movements reconcile to cash/bank control accounts; every posted financial document has a balanced journal; posted documents and movements cannot be edited in place; audit success events commit exactly with successful posting; a failed audit write prevents commit; and reports use only posted, tenant-scoped and permission-filtered records.

## 9. Implementation boundary

The Rust posting coordinator validates the journal returned by the adapter before marking the document posted. The adapter must persist that same journal within the transaction. The coordinator does not itself implement a database, inventory transaction, subledger persistence, journal persistence, or production audit store. A concrete adapter and integration tests remain necessary. No database provider, account mapping, costing method, tax jurisdiction, or hosting service is selected by this contract.
