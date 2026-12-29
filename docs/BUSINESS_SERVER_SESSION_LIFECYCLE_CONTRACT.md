# Business Server Session Lifecycle Contract

Status: provider-neutral implementation contract. This document does not claim that production authentication is implemented.

## 1. Token model

- Issue an opaque, cryptographically random bearer token after successful authentication.
- The token must not encode tenant IDs, user IDs, roles, permissions, or other trusted claims.
- Persist only a cryptographic hash of the token. Compare presented tokens using a safe verification method; never store or log raw bearer tokens.
- Use a token length and entropy appropriate for security-sensitive session identifiers. Token generation must use an audited cryptographic random-number generator supplied by a vetted dependency or platform facility.

## 2. Session record

A server-side session record must contain at least:
- token hash (unique index),
- tenant ID and user ID,
- creation time and expiry time in UTC,
- active/revoked state,
- last rotation time where rotation is supported,
- creation metadata needed for security review, with privacy minimization.

The session's tenant and user identity must be resolved from this record, never from client-supplied tenant, user, role, or permission fields.

## 3. Expiry and revocation

- Enforce expiry on every authenticated request using server time. A session is invalid when expires_at is less than or equal to now.
- Revocation must take effect on the next request and must be checked against authoritative server-side state.
- Revoke all sessions for a user after password reset, MFA reset or material credential recovery, and employee deactivation.
- Support administrative revocation and user-visible sign-out. Sign-out must invalidate the server-side record, not merely remove a browser token.
- Session rotation must invalidate the prior token and avoid overlapping active credentials beyond a narrowly defined, documented transition.

## 4. Browser transport

For browser clients, prefer a Secure, HttpOnly, appropriately SameSite cookie over exposing bearer tokens to application JavaScript. Enforce HTTPS in production. If cookie authentication is used, implement CSRF protection for state-changing requests and validate request origin according to the deployment policy.

If a non-cookie bearer transport is required for a native client, keep the token in platform-protected credential storage where available, never in URLs, and never include it in analytics, crash reports, or application logs.

## 5. Abuse controls and audit

- Rate-limit login, recovery, token issuance, and repeated invalid-session attempts.
- Apply bounded session lifetimes and idle-timeout policy appropriate to the business risk.
- Record security events such as login success/failure, session issuance, rotation, revocation, expiry rejection, MFA changes, and account deactivation.
- Audit records must identify tenant, actor when known, event type, server timestamp, outcome, and correlation ID. Do not include raw tokens, passwords, OTP values, or recovery secrets.
- Avoid logging full IP addresses or device identifiers unless justified by a documented security and privacy requirement.

## 6. Implementation boundaries

This contract does not select a database, password hashing algorithm, MFA provider, token library, cookie framework, or deployment topology. Those choices require a separate security review and dependency assessment.

Do not implement custom cryptography. Before production use, select maintained, audited libraries and verify their configuration, secret management, rotation, backup, and incident-response procedures.

## 7. Acceptance criteria

A production adapter is not complete until automated tests demonstrate:
1. Unknown, malformed, inactive, revoked, and expired tokens are rejected.
2. Expiry is enforced at the exact boundary (expires_at <= now).
3. Tenant and user identity are loaded only from the authoritative session record.
4. Membership and permissions are reloaded from authoritative state and deactivation takes effect promptly.
5. Password/MFA recovery and employee deactivation revoke applicable sessions.
6. Raw tokens never appear in persisted records or logs.
7. Cookie deployments enforce HTTPS, secure cookie attributes, and CSRF protections.
8. Rate limits and security audit events are verified.
