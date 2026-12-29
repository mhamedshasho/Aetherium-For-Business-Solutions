# ERP Expense and Other-Income Foundation

## Scope

This module provides deterministic calculation and validation for a single expense or other-income activity. It classifies the activity and emits the corresponding proposed cashbox event:

- Expense → cashbox payment.
- Other income → cashbox receipt.
- Landed-cost expenses are explicitly distinguished from operating, administrative, payroll, and other expense classes.

Amounts use integer minor currency units. Currency codes must be three uppercase letters. Each activity requires an ID, idempotency key, category, cashbox, date, description, and reference.

## Command

The Tauri command `calculate_financial_activity` accepts a `FinancialActivityInput` and returns a `FinancialActivityResult`, including a proposed `CashboxEvent` and a landed-cost reporting flag.

## Important boundaries

- The command does not persist, post, or authorize an activity.
- Previously posted idempotency keys are supplied by the caller for local validation. They are not an authoritative server-side uniqueness constraint.
- Cashbox existence, category existence, user permissions, and available balance must be checked by the eventual Business Server.
- The returned cashbox event must be committed atomically with the financial document and its accounting journal by the server.
- A landed-cost classification does not itself allocate the amount to purchase inventory layers. The purchase/landed-cost workflow must explicitly attach and allocate eligible costs.
- Payroll class is a classification only; employee salary, advance, deduction, and entitlement subledgers remain a separate implementation phase.
- The date check currently enforces the YYYY-MM-DD shape, not full Gregorian calendar validity.

This is an ERP calculation foundation, not a completed accounting posting service.
