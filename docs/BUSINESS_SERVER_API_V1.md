# Business Server API v1 — Contract and Transaction Boundaries

## Status

This document defines the first provider-independent HTTP contract for the Aetherium Business Server. It is a design contract, not a deployed service or a claim that database persistence already exists. The desktop application must treat the server as authoritative for business records, permissions, stock, balances, and posting.

## 1. Trust boundaries

- The desktop client is untrusted. Tenant, user, role, branch, permissions, prices, costs, stock availability, balances, and posting state supplied by a client must be revalidated by the server.
- Every authenticated request resolves an immutable server-side context: tenant, user, active workspace, assigned branches, and effective permissions.
- A worker must never receive owner/platform administration routes, licensing private material, server secrets, database credentials, or other tenants' records.
- Tenant identifiers in request bodies are not authoritative. The server derives tenant scope from the authenticated session and verifies all referenced records belong to that tenant.
- Business Server authentication and authorization are separate from the offline device license. A valid desktop license does not grant access to a workspace.

## 2. Common HTTP conventions

Base path: `/api/v1`.

Requests and responses use UTF-8 JSON. Monetary values are integer minor units with an explicit ISO-style uppercase currency code; never use binary floating point for money.

Every write request must include:
- `Idempotency-Key`: a client-generated opaque key unique within tenant and operation scope.
- `X-Request-Id`: optional correlation identifier. If absent, the server generates one.

Standard success envelope:

```json
{
  "data": {},
  "meta": { "request_id": "server-generated", "version": 1 }
}
```

Standard error envelope:

```json
{
  "error": {
    "code": "validation_failed",
    "message": "The request could not be processed.",
    "details": [{ "field": "currency_code", "reason": "unsupported" }]
  },
  "meta": { "request_id": "server-generated", "version": 1 }
}
```

Use appropriate HTTP status codes: 400 malformed request, 401 unauthenticated, 403 forbidden, 404 missing or out-of-scope resource, 409 idempotency/state conflict, 422 domain validation failure, 429 rate limited, and 5xx unexpected server failure. Do not expose SQL, stack traces, secrets, or cross-tenant existence details.

## 3. Initial endpoint groups

### Session and workspace

- `POST /auth/sessions` — authenticate a workspace user.
- `DELETE /auth/sessions/current` — revoke current session.
- `GET /me` — return the current user's profile, workspace, assigned branches, and effective permission identifiers.
- `GET /branches` — list branches visible to the current user.

No public platform-owner registration endpoint is defined. Platform administration must use a separate private control plane with MFA and explicit provisioning.

### Master data

- `GET|POST /products`
- `GET|POST /customers`
- `GET|POST /suppliers`
- `GET|POST /employees`
- `GET|POST /cashboxes`
- `GET|POST /warehouses`
- `GET|POST /accounts`

Update and archive operations must enforce permissions and preserve references used by posted records. Do not hard-delete entities referenced by posted documents.

### Business documents

- `POST /purchases` and `POST /purchases/{id}/post`
- `POST /sales` and `POST /sales/{id}/post`
- `POST /service-jobs` and `POST /service-jobs/{id}/complete`
- `POST /expenses` and `POST /expenses/{id}/post`
- `POST /payroll-runs` and `POST /payroll-runs/{id}/post`
- `POST /cashbox-transfers` and `POST /cashbox-transfers/{id}/post`
- `POST /journal-entries` and `POST /journal-entries/{id}/post`
- `POST /documents/{id}/reverse` — create a linked compensating document; never mutate a posted document in place.

Draft creation must not change inventory, customer/supplier balances, cashbox balances, or posted reports.

## 4. Atomic posting protocol

A post operation is one database transaction. Within that transaction the server must:

1. Authenticate and authorize the actor for the action, branch, and every sensitive field involved.
2. Resolve tenant scope and lock or otherwise concurrency-protect affected aggregates (stock lots/serials, cashboxes, document state, and relevant ledger sequence).
3. Claim the idempotency key under a unique tenant + operation constraint. A replay with the same key and same request fingerprint returns the original result; reuse with a different payload returns 409.
4. Revalidate the draft and all master-data references against current persisted state.
5. Calculate authoritative amounts server-side, including taxes, discounts, exchange rates, landed costs, inventory cost layers, and settlement amounts according to tenant policy.
6. Append inventory/subledger events and create balanced general-ledger journals.
7. Update materialized balances or projections only within the same transaction, or rebuild them safely from immutable events.
8. Mark the source document posted and store the response associated with the idempotency key.
9. Commit all changes together. Any failure rolls back the entire operation.

A client-calculated preview is informational only. The server recalculates before posting and returns the authoritative posted result.

## 5. Accounting and inventory invariants

- Every posted financial document creates balanced journal entries in the tenant's functional currency.
- Original foreign amount, currency, transaction rate, functional amount, and settlement differences remain traceable.
- Customer and supplier subledgers reconcile to their general-ledger control accounts.
- Cashbox transfers debit one cashbox and credit another for the same amount and currency; they do not create income or expense.
- Inventory events are append-only. Corrections are explicit reversal/adjustment events linked to their source.
- A serialized unit may have only one available location and cannot be sold twice.
- A sale return must reference a posted sale and cannot exceed the remaining returnable quantity/value.
- Landed costs are allocated once according to a configured allocation policy and remain traceable to the purchase and cost source.
- Posted documents cannot be edited or deleted. Corrections require linked reversal/credit/debit documents.
- Reports use posted, tenant-scoped, permission-filtered records only.

## 6. Authorization model

Permission checks are server-side and deny by default. Suggested permission identifiers include:
- `sales.read`, `sales.create`, `sales.edit_draft`, `sales.post`, `sales.reverse`
- `purchases.read`, `purchases.create`, `purchases.post`, `purchases.reverse`
- `inventory.read`, `inventory.adjust`, `inventory.transfer`, `inventory.view_cost`
- `customers.read`, `customers.manage`, `suppliers.read`, `suppliers.manage`
- `cashboxes.read`, `cashboxes.transact`, `cashboxes.reconcile`
- `reports.read`, `reports.view_profit`, `reports.export`
- `employees.read`, `payroll.prepare`, `payroll.post`
- `settings.manage_users`, `settings.manage_roles`, `settings.manage_workspace`

Cost, margin, and profit fields must be omitted from worker responses unless the effective permission explicitly allows them. UI hiding is not an authorization control.

## 7. Audit and operational requirements

Record actor, tenant, branch, action, resource, timestamp, request ID, idempotency key, and before/after references for sensitive changes. Avoid storing secrets or unnecessary personal data in logs.

The server must enforce rate limits, session expiry/revocation, secure password handling, backup encryption, tested restore procedures, and database-level tenant isolation. Backups and audit records must have documented retention and access controls.

## 8. Decisions required before production

The API must not silently assume:
- tenant functional currency and supported currencies;
- tax jurisdiction, tax-inclusive/exclusive pricing, and invoice numbering rules;
- inventory costing method and landed-cost allocation basis;
- fiscal calendar, closing policy, and accounting recognition rules;
- branch/warehouse sharing rules;
- user identity verification, MFA policy, and session lifetime;
- backup region, retention, restore objectives, and data residency;
- payment, bank, e-wallet, or carrier integrations.

## 9. Implementation boundary

The existing Rust engines are calculation and validation foundations. They are not yet connected to a persistent Business Server, database transaction manager, authoritative authorization service, or production HTTP API. Implementing these endpoints requires selecting and explicitly configuring the hosting/database provider and defining tenant policy. This document intentionally does not provision infrastructure or connect an existing customer database.
