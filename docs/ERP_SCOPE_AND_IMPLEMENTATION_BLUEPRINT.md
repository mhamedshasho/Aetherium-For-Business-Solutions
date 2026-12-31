# Aetherium ERP Scope and Implementation Blueprint

**Status:** Product requirements baseline — architecture and implementation plan, not a claim that these modules are already implemented.

## Product objective

Aetherium for Business Solutions is intended to grow into a provider-independent, multi-tenant ERP platform integrating purchasing, sales, inventory, customer and supplier accounts, cash management, accounting, shipping services, employees, reporting, documents, and access control.

A module is not complete merely because a screen exists: its workflows, data model, authorization, accounting effects, audit trail, failure handling, and tests must work together.

## 1. Functional modules

### 1.1 Purchasing and suppliers
- Purchase orders/receipts and supplier invoices; record payment allocations and partial payments.
- Product attributes: item, model, color, storage/capacity, serial number, IMEI, barcode, and batch/lot.
- Multi-currency purchase amounts with an immutable exchange-rate snapshot per transaction.
- Allocate freight, customs, transport, insurance, and other landed costs to received units using explicit allocation methods (quantity, value, weight, or manual allocation).
- Calculate landed unit cost and preserve source components for audit.
- Supplier ledgers, payable balances, payments, credit notes, returns, and supplier statements.

### 1.2 Sales
- Wholesale and retail; cash, credit, and split-tender sales.
- Sell traceable units from identified receipt batches; show available quantity and authorized cost information.
- Discounts, returns, exchanges, customer receipts, and printable invoices.
- Calculate gross margin and net transaction contribution using the configured cost method and allocated costs. Never expose cost or margin to unauthorized roles.

### 1.3 Inventory
- Near-real-time stock by item, model, color, capacity, batch, serial/IMEI, warehouse, and branch.
- Barcode and serial/IMEI lookup; trace purchase, transfer, sale, return, and adjustment history for each serialized unit.
- Inventory valuation at cost, stock counts, approved adjustments, reorder alerts, and slow-moving stock reporting.
- Multiple warehouses and branches, transfers with dispatch/receipt states, and in-transit stock.
- Negative stock is blocked by default; any exception requires explicit policy and elevated permission.

### 1.4 Customers and traders
- Individual customer/trader profiles and complete account statements.
- Sales, receipts, payments, opening balances, credit/debit balances, advance deposits, partial refunds, and transaction history.
- Printable/shareable detailed and summarized statements and invoices.

### 1.5 Cashboxes and financial accounts
- Configurable cashboxes, bank accounts, and supported electronic-wallet/payment accounts.
- Assign custodians; record deposits, withdrawals, transfers, opening balances, and reconciliations.
- Link receipts, supplier payments, payroll, expenses, and other cash movements to the actual account.
- Transfers create linked source and destination entries and do not change total cash across accounts.

### 1.6 Expenses and other income
- Configurable expense and income categories.
- Operating and administrative expenses, payroll, rent, freight, transport, customs, and other costs.
- Distinguish inventory landed costs from period expenses; prevent double counting.
- Record paying account, date, counterparty, attachments, approval, and audit history.
- Record non-sales income separately from product sales.

### 1.7 Shipping and service operations
- Service-only shipping jobs that do not require a device purchase or sale.
- Customer/trader, service items, quantities, service price, related expenses, collection/payable status, and responsible employee.
- Calculate service revenue, costs, and contribution; link customer account and cash account movements.

### 1.8 Employees and payroll
- Employee records, roles, branch/work assignment, salary rules, advances, deductions, bonuses, and entitlements.
- Employee ledger and payroll periods with approval and payment tracking.
- Granular permissions and separation of duties.

### 1.9 Dashboard and reports
- Purchasing, sales, collections, payables, expenses, other income, inventory value, and cash/bank balances.
- Gross profit, net profit, equity/capital, cash-flow reports, and profitability by item, customer, and period.
- Daily, monthly, and annual reporting; income statement and balance sheet.
- Export to Excel and PDF with permission-aware fields.
- Clearly label date ranges, currency, accounting basis, and whether figures are posted, pending, or estimated.

### 1.10 Documents and printing
- Purchase and sales invoices; cash receipt/payment vouchers; receipt and payment notes; customer/supplier statements.
- Barcode labels for tracked devices.
- Company-configurable logo, legal/business details, tax fields, numbering, and templates.
- Thermal and standard printer layouts, print preview, and PDF output.

### 1.11 Security and administration
- Individual user accounts and workspace membership.
- Server-enforced granular permissions for read, create, edit, delete, approve, export, and view-cost/view-profit.
- Field-level protection for costs, margins, payroll, and sensitive financial data.
- Append-only audit events identifying actor, action, entity, timestamp, and before/after change summary.
- MFA for privileged accounts, secure sessions, rate limits, and account recovery controls.
- Automated backups, tested restore procedures, and retention policy.
- Posted financial transactions are never silently overwritten or deleted. Corrections use linked reversal/credit/debit documents and preserve original audit history.

## 2. Technical and commercial requirements

- Responsive online web application for desktop, tablet, and mobile.
- Arabic-first RTL with complete LTR support and consistent localization.
- Multi-user, multi-branch, multi-warehouse, and tenant isolation.
- Fast search, filtering, sorting, pagination, and bulk import from validated Excel templates.
- Secure relational data model, documented API, migrations, and versioned integration contracts.
- Two editions share the same domain core and Business Server contracts: Offline uses a local SQLite database on the customer's PC; Online uses a Supabase project created and owned by the customer. Persistence adapters remain separated from domain rules.
- Deliver source code, database schema/migrations, deployment documentation, and agreed intellectual-property rights.
- Define support, maintenance, backup responsibility, update policy, and service-level expectations in the customer agreement.

## 3. Cross-module accounting invariants

1. Every posted financial document has a balanced journal entry; debits equal credits.
2. Draft documents do not affect posted stock, balances, or financial reports.
3. Posting is atomic: document, stock movements, subledger entries, and journal entries either all commit or none commit.
4. Every posted document has an idempotency key to prevent duplicate posting after retries.
5. Posted documents are immutable. Corrections are reversal and replacement documents, not destructive edits.
6. Inventory movements are append-only and traceable to source documents; serialized units cannot be sold twice or exist in two available locations simultaneously.
7. Landed costs are allocated once and reconciled to the receipt; later adjustments use explicit cost-adjustment entries.
8. Foreign-currency documents retain original currency, original amount, transaction rate, functional-currency amount, and later settlement/realized exchange difference.
9. Customer and supplier subledger balances reconcile to their respective control accounts.
10. Cash account balances reconcile to posted cash movements; internal transfers net to zero across all cash accounts.
11. Returns reference original sale/receipt where possible and reverse the correct stock, receivable/payable, tax, and cost effects.
12. Reports derive from posted, authorized data; no fabricated demo values may appear as live business data.

## 4. Recommended domain model

Core entities include:
- tenants, workspaces, branches, warehouses, users, roles, permissions, role_permissions, memberships
- products, product_variants, serialized_units, barcodes, units_of_measure
- suppliers, customers, employees
- purchase_documents, purchase_lines, goods_receipts, landed_costs, supplier_payments, purchase_returns
- sales_documents, sales_lines, sales_allocations, customer_receipts, sales_returns
- stock_movements, stock_counts, stock_adjustments, warehouse_transfers
- cash_accounts, cash_movements, cash_transfers, reconciliations
- expense_categories, expenses, income_categories, other_income
- service_jobs, service_job_lines, service_job_costs
- payroll_periods, payroll_items, employee_advances, employee_transactions
- journal_entries, journal_lines, accounting_periods, currencies, exchange_rates
- documents, attachments, number_sequences, audit_events, idempotency_records, backup_records

All tenant-owned records must carry a tenant/workspace scope and be protected by server-side authorization and database constraints. Exact table design is subject to migration and accounting review before implementation.

## 5. Delivery sequence

### Phase 0 — Foundation and architecture
- Confirm tenant/workspace boundaries, user and role model, Business Server API v1, currency model, accounting basis, document numbering, audit, and migration strategy.
- Define chart of accounts, fiscal periods, tax treatment, rounding rules, inventory costing policy, and localization.
- Establish automated tests, security checks, and reproducible development environments.

### Phase 1 — Master data and accounting core
- Tenants/workspaces, branches, warehouses, users, roles, customers, suppliers, employees, products, currencies.
- Chart of accounts, journal engine, posting/reversal workflow, audit log, document sequences.

### Phase 2 — Purchasing and inventory
- Purchase receipts, batches/serialized units, landed-cost allocation, supplier ledger, stock movements, counts, transfers, and valuation.

### Phase 3 — Sales and customer accounts
- Wholesale/retail sales, batch/serial allocation, invoices, returns, collections, customer statements, and margin calculation.

### Phase 4 — Cash, expenses, and services
- Cash accounts, transfers, reconciliations, expenses, other income, shipping/service jobs, and employee financial transactions.

### Phase 5 — Payroll, reporting, and documents
- Payroll, financial statements, operational reports, Excel/PDF exports, barcode labels, thermal/standard printing.

### Phase 6 — Hardening and rollout
- MFA, permission matrix tests, tenant isolation tests, concurrency/idempotency tests, backup/restore drills, performance tests, accessibility, security review, and real end-to-end acceptance tests.

## 6. Acceptance gates

A module is accepted only when:
- Its workflows are implemented for allowed and denied roles.
- Server-side authorization is tested; hiding UI controls alone is insufficient.
- Success, validation, conflict, timeout, offline, and retry states are handled.
- Stock, subledger, cash, and general-ledger effects reconcile.
- Audit events are complete and sensitive fields are redacted.
- Automated unit, integration, and permission tests pass.
- Reports reconcile to underlying posted records.
- No demo or fabricated data is represented as live data.

## 7. Decisions that must be confirmed before production accounting

The following are configurable business/accounting decisions, not safe assumptions:
- Functional/base currency per tenant and permitted transaction currencies.
- Tax/VAT and invoice compliance rules for each operating jurisdiction.
- Inventory costing method (specific identification for serialized devices, FIFO, weighted average, or a documented hybrid).
- Recognition rules for landed costs, returns, discounts, and shipping service revenue.
- Fiscal year, period closing, retained earnings, and opening-balance migration.
- Whether branches share stock and customer/supplier ledgers or maintain scoped balances.
- Supported payment channels and reconciliation/import formats.
- Data residency, backup retention, recovery objectives, and support commitments.

## 8. Relationship to licensing and server architecture

The Aetherium Licensing Service remains separate from business data storage. Product licensing controls entitlement to use Aetherium; it does not replace workspace authentication or business permissions.

Aetherium has two storage editions: Offline stores data in a local SQLite database on the customer's PC and must support ordinary business workflows without internet access; Online stores data in the customer's own Supabase project, which the customer creates and controls. The desktop client must never contain a Supabase service-role key. Online authorization relies on authenticated identity, tenant membership, RLS, and a trusted transactional posting boundary. The editions do not automatically synchronize or silently migrate data between each other.

See `docs/EDITIONS_OFFLINE_AND_ONLINE_ARCHITECTURE.md` for the detailed edition boundary, setup, security, backup, and delivery requirements. These are architecture decisions, not claims that either production adapter is already implemented.
