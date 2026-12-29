# Business Server Authorization Core

## Scope

`server/core` is the first reusable server-side policy module for Aetherium Business Server. It is deliberately independent of an HTTP framework and database provider. It does not create sessions, authenticate passwords, load memberships, or persist records. A future HTTP adapter must construct its actor context exclusively from a verified server session and authoritative membership records.

## Policy rules

- Deny inactive actors.
- Require non-empty tenant and user identity.
- Deny tenant mismatches before checking permissions.
- Deny access to branches not assigned to the actor.
- Require an explicit permission identifier; there is no implicit owner/admin bypass.
- Gate sensitive fields independently from document-level read permission.
- Omit unknown response fields by default. The safe-field allowlist is explicit and must be reviewed when API response schemas evolve.

Sensitive permission mapping:
- Purchase/unit cost: `inventory.view_cost`
- Gross margin/net profit: `reports.view_profit`
- Payroll and salary fields: `payroll.view_sensitive`
- Cashbox balances: `cashboxes.view_balance`

## Integration contract

The HTTP layer must:
1. Validate the session and load current membership from trusted storage.
2. Build `ActorContext` server-side, including tenant, user, branch assignments, active state, and effective permissions.
3. Build `ResourceScope` from the persisted resource, not from untrusted client scope claims.
4. Call `authorize` for every action and resource.
5. Apply `filter_sensitive_fields` before serializing any response containing optional sensitive fields.
6. Enforce database-level tenant constraints in addition to this policy module.

Never deserialize a client-supplied `ActorContext` and treat it as authenticated. This crate is a policy evaluator, not an identity provider or complete authorization service.

## Verification

The crate includes unit tests for explicit grants, cross-tenant denial, branch isolation, inactive actors, missing permissions, sensitive-field gates, and unknown-field denial. The GitHub Actions workflow runs `cargo test --manifest-path server/core/Cargo.toml`.

## Remaining work

No HTTP server, session provider, password hashing, MFA, database adapter, migrations, audit persistence, rate limiting, or production deployment is included yet. These remain separate implementation and security-review milestones.

## Atomic posting coordinator

The companion `posting` module defines a storage-adapter contract and orchestrates idempotent posting in a strict order: claim the tenant-scoped idempotency key, re-authorize and revalidate the persisted draft, apply authoritative inventory/subledger/journal effects, mark the document posted, save the replayable result, and commit last. Replays return the saved result without applying effects again, but only after the current actor is re-authorized against the persisted document scope. Idempotency records bind the key to one document as well as its canonical request fingerprint; cross-document reuse or a changed fingerprint is a conflict. The adapter must guarantee rollback when a transaction is dropped without commit and must enforce uniqueness in durable storage.

Unit tests cover ordering, replay authorization, idempotency conflicts, authorization failure, posting failure, result persistence failure, commit failure, and missing metadata. This coordinator is not a database adapter; no persistent storage or HTTP endpoint is included yet.

## Trusted actor-context resolution

`ActorContext` no longer implements `Deserialize`. The new `resolve_actor_context` flow accepts only an opaque session identifier plus the server's current Unix time, resolves its active and unexpired tenant/user identity through an `AuthorizationDirectory`, and loads active branch membership and explicit permissions from the authoritative directory. Sessions at or past their expiry timestamp are rejected. Client JSON therefore cannot directly submit an actor context or self-assign permissions. The directory remains an interface: a production adapter must validate secure, revocable sessions and load membership from trusted storage.

`PostingRequest` also intentionally does not implement `Deserialize`. The HTTP adapter must construct this internal command only after resolving the trusted `ActorContext`; tenant and actor identifiers must never be copied from untrusted request JSON. The request fingerprint must cover the canonical operation and target document payload.

## Trusted application boundary

The new application module composes session resolution, persisted document-scope lookup, explicit permission evaluation and the posting transaction coordinator. HTTP route code should call this boundary rather than constructing actor or posting contexts from request JSON. A production BusinessStore implementation must load document tenant/branch ownership from the database and provide a real transaction whose commit/rollback semantics are guaranteed by the selected database driver. The current crate contains only the adapter contract and test doubles; it does not yet contain a concrete database driver or HTTP server.
