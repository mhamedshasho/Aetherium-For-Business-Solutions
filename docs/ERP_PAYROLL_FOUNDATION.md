# ERP Payroll Calculation Foundation

## Implemented calculation

The Rust payroll foundation accepts one payroll-period calculation and validates:
- Employee, payroll, idempotency, period, and reference identifiers.
- Start/end date ordering and YYYY-MM-DD shape.
- Three-letter uppercase currency codes.
- Checked gross earnings (base salary plus bonuses).
- Deductions and advance recovery without allowing reductions to exceed gross earnings.
- Payment not exceeding net payable.
- A cashbox identifier whenever a payment is actually made.

The result separates gross earnings, deductions, advance recovery, net payable, paid amount, and outstanding payable. When a payment is made, it proposes a cashbox Payment event; unpaid payroll does not generate a cashbox event.

## Tauri command

`calculate_payroll` accepts `PayrollInput` and returns `PayrollResult`.

## Boundaries and next work

This is a calculation foundation only. It does not create employee master records, persist payroll periods, post payroll journals, maintain an employee advance subledger, enforce permissions, or verify cashbox balances. The cashbox event is a proposal and must be committed atomically with payroll and journal records by the authenticated Business Server.

The current date validation checks the YYYY-MM-DD shape and lexical ordering, not full Gregorian validity. Tax, social insurance, overtime, leave, and jurisdiction-specific payroll rules are intentionally not assumed. These must be configured for each customer jurisdiction before production use.
