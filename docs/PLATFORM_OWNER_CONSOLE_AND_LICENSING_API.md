# Aetherium Platform Owner Console and Licensing API

Status: architecture contract only. It is not deployed and no licensing server is connected.

## 1. System boundaries

Aetherium has two independent server planes:

- **Aetherium Licensing Service**: operated by Redro Studio. Owns customer registration approval, platform-owner administration, lifetime license records, device registrations, revocation state, and audit events.
- **Business Server**: selected and operated by each business owner. Owns that workspace's employees, business records, permissions, and business data. It implements the Aetherium Server API v1 contract and is not trusted to issue product licenses.

Changing a Business Server URL or provider must never change the customer's Aetherium license. Business servers must not receive the licensing private key or platform-owner credentials.

## 2. Current delivery boundary

The desktop client currently supports local Ed25519 verification and installation of a device-bound lifetime certificate. The owner issuer is a separate Rust CLI. There is no deployed Licensing Service, registration inbox, platform-owner login, Business Server API adapter, or persistent owner dashboard yet. Do not display seeded registrations, fake connected businesses, invented server health, or simulated license events as live data.

The first Platform Owner Console milestone is a **local owner workstation console** that imports a customer activation request, records an explicit approval decision, and invokes the existing offline issuer. It must be visibly marked local/offline and must not pretend to receive live registrations. A later hosted Licensing Service can synchronize signed and audited records.

## 3. Customer lifecycle

1. Customer opens Aetherium and selects Business owner.
2. Customer submits a registration request to the Licensing Service when it is deployed. Required fields are minimal: business display name, owner display name, chosen account identifier, requested edition, and contact method. Do not require Gmail specifically.
3. Request enters pending_review; no workspace creation or protected business operation is allowed.
4. Platform owner authenticates through a provisioned owner account with MFA and reviews the request.
5. Owner approves or rejects with an audit reason. Approval authorizes license issuance; it does not itself create a Business Server or imply that a server is online.
6. For the current manual-payment lifetime model, owner verifies payment in person outside the app, then issues a lifetime certificate for the customer's activation request/device.
7. Customer imports the certificate offline. Client verifies product, schema, lifetime type, device fingerprint, and Ed25519 signature. USB/phone media may then be removed.
8. Customer configures or connects a separate Business Server. Business operations remain blocked until a supported server adapter authenticates and authorizes each operation.

Workers are invited by a business owner and consume that workspace's licensed seat allowance. Workers do not need an individual paid Aetherium customer account or Gmail account. They still require secure workspace credentials.

## 4. Licensing Service API v1

Base path: /api/licensing/v1. All endpoints require HTTPS in hosted deployments. JSON bodies use application/json; timestamps are RFC 3339 UTC. Every mutating request accepts an idempotency key. Responses include a stable machine-readable code and request_id; never expose stack traces or database errors.

### Public/customer endpoints

- POST /registrations — create a pending customer registration; rate limited; returns request id and status only.
- GET /registrations/{request_id} — return limited status to the same authenticated requester or a high-entropy one-time status token.
- POST /devices/activation-requests — submit an activation request after customer approval; validate product id and fingerprint format.
- GET /licenses/{license_id}/status — authenticated status lookup for online check-in clients; returns server-side status and next check-in policy, not signing secrets.

### Platform-owner endpoints

- POST /owner/session — MFA-backed session creation; no public owner signup.
- GET /owner/registrations?status=pending_review — paginated registration queue.
- POST /owner/registrations/{id}/decision — approve/reject with reason and actor audit.
- GET /owner/customers/{id} — customer, business association, issued license and device summary.
- POST /owner/licenses — create a lifetime issuance record from an approved customer and validated activation request. Signing executes only in the isolated owner issuer environment; hosted API must not return or store private signing keys.
- POST /owner/licenses/{id}/suspend — record suspension for online status checks.
- POST /owner/licenses/{id}/revoke — record revocation and reason for future online status checks.
- POST /owner/licenses/{id}/reissue — issue a replacement only after explicit owner confirmation and audit.
- GET /owner/audit-events — immutable, paginated owner action history.

Owner endpoints require a dedicated platform-owner role, MFA, short-lived sessions, CSRF protection for cookie sessions, server-side authorization on every request, and audit logging. A business-owner or worker role must never be able to reach owner actions by changing client-side state.

## 5. Data model

Minimum persistent entities:

- customer_registrations: id, requested business/owner labels, account identifier, edition, status, submitted_at, reviewed_at, reviewed_by, decision_reason.
- customers: id, registration_id, display_name, account_subject, state, created_at.
- licenses: id, customer_id, product_id, license_type (lifetime), edition, entitlements JSON, status, issued_at, issued_by, replaced_by, revoked_at, revocation_reason.
- license_devices: id, license_id, activation_request_id, fingerprint_hash, device_label, first_issued_at, last_check_in_at, state.
- owner_accounts: id, auth_subject, role (fixed platform_owner), MFA_enrolled_at, disabled_at.
- audit_events: id, actor_id, action, target_type, target_id, reason, request_id, created_at, metadata with secrets excluded.
- idempotency_records: actor/scope/key, request hash, response reference, expiry.

Use database constraints for unique license IDs, one active device binding per certificate, valid state transitions, and referential integrity. Store no raw private key, signing seed, password, recovery code, or complete activation secret in database logs.

## 6. Offline lifetime certificate rules

- Sign with Ed25519. Private signing key stays in an encrypted offline owner vault/USB and is never embedded in the client, repository, CI, or customer Business Server.
- Official client contains only the matching public verification key.
- Certificate binds product id, schema version, license id, customer id, lifetime type, issue timestamp, device fingerprint hash, edition, and entitlements.
- Client rejects malformed, oversized, wrong-product, wrong-device, non-lifetime, invalid-signature, and unsupported-schema certificates.
- Local signature verification is not proof against a determined binary patcher; do not claim crack-proof protection.
- A fully offline device cannot learn about a later suspension or revocation. Revocation takes effect on a device only when it next contacts a trusted Licensing Service or receives a newer signed status/revocation package.
- Replacing a motherboard/OS or otherwise changing the machine identifier may require owner-approved reissue. Define recovery policy before commercial release.

## 7. Business Server API v1 boundary

Business Server adapters are a separate specification and implementation. At minimum, the client must negotiate API version and capabilities, authenticate a workspace member, resolve organization membership, check server-side permissions for each operation, and apply tenant-scoped data access. Client-side permission hiding is UX only and is never authorization.

Provider adapters may target Supabase, Appwrite, custom REST, or self-hosted infrastructure, but the desktop app must speak one stable Aetherium Server API v1 contract. A raw database connection alone is not a supported server because it does not provide required auth, authorization, validation, and rate limiting.

## 8. Security and operational acceptance criteria

- No public self-service creation of platform-owner accounts.
- MFA mandatory for platform owners; recovery is offline and audited.
- Registration, activation, and invitation endpoints have server-side rate limits and abuse controls.
- All state transitions are validated server-side and audited.
- Owner dashboard separates registration approval, license issuance, device status, and server connectivity; none imply the others.
- No fake metrics, placeholder registrations, synthetic activity, or fabricated online indicators.
- Logs redact tokens, credentials, activation secrets, and personal data not needed for audit.
- Backups are encrypted and restore-tested; signing-key backup is separate from database backups.
- Manual in-person payment is recorded as an owner attestation/reference, not a payment-provider integration. No payment provider is configured by this specification.
- Production status requires deployed service, secured owner authentication, database migrations, integration tests, backup/restore verification, and end-to-end certificate issuance/import tests on Windows.
