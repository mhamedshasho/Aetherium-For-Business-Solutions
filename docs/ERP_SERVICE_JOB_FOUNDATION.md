# ERP Service Job Calculation Foundation

This module calculates completed service-only jobs without requiring a linked purchase or sales invoice. It is intended for repair, shipping, handling, and other service workflows where the business records the service delivered, its direct cost, and customer settlement separately from merchandise purchasing.

## Current calculation contract

- A service job has a customer, currency, unique job/idempotency identifiers, reference, optional assigned employee, and one or more service lines.
- Each line records a description, quantity, unit selling price, and direct unit cost.
- Only jobs in the `completed` state produce financial proposals. Draft and cancelled jobs are rejected.
- Revenue and direct cost are calculated with checked integer minor-unit arithmetic.
- The result includes gross contribution, amount received, and remaining customer receivable.
- When a payment is recorded, the engine proposes a cashbox receipt and a customer receipt event. It also proposes the full customer sale/charge event so the customer subledger can derive the remaining receivable.
- Credit-only jobs can be calculated without a cashbox. A cashbox is required whenever a positive payment is supplied.
- Currency is isolated per job; mixing currencies within one job is not supported.

## Example

Two service lines can produce revenue of 12,000 minor units and direct cost of 4,100. If 6,000 is received, the calculation returns gross contribution of 7,900 and customer receivable of 6,000. These are illustrative test values, not live business data.

## Production boundary

This is a pure calculation/proposal engine exposed through a Tauri command. It does not create or persist service jobs, verify customer/employee/cashbox records, authorize users, reserve inventory, post journal entries, or atomically commit customer and cashbox ledgers. The future Business Server must validate permissions and references, enforce idempotency against authoritative persisted data, and commit the service job, customer ledger, cashbox, and general-ledger postings in one database transaction. Posted records must be immutable and corrected through linked reversal/adjustment documents.

No shipping carrier, tracking integration, tax jurisdiction, or accounting recognition policy is assumed here.
