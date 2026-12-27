# Offline Owner-Controlled Activation — Design

## Product behavior

Aetherium is activated in person by the platform owner or an explicitly authorized licensing operator. The operator carries an owner-controlled activation device (phone or USB). The customer does not retain that device. After a successful activation, the customer receives a locally installed license certificate and the activation device is removed.

## Required activation flow

1. The unlicensed desktop app generates an activation request file. It contains a random request ID, app edition/version, and a device-binding public identifier. It contains no private key, password, or customer business data.
2. The owner opens the request in a separate owner-only signing tool on their phone or USB environment.
3. The owner verifies payment in person and checks the customer/account and device allowance.
4. The owner tool signs a canonical, versioned license payload with the owner's Ed25519 private key. The private key never ships in the desktop app or repository.
5. The signed license file is transferred to the customer's desktop and imported.
6. The desktop app verifies the signature using an embedded public key, validates product/edition, license ID, device binding, and schema version, then stores the certificate.
7. The owner device is removed. The installed license remains available on subsequent launches.

## Lifetime license semantics

- A lifetime license means no time-based expiration.
- The certificate still has a unique license ID, customer ID, product ID, device policy, issue timestamp, and signature.
- A local-only certificate cannot learn about later revocation while the computer remains offline. Revocation is enforceable after a signed revocation update or online check is delivered.
- If the business server is later introduced, it must also validate the signed entitlement before allowing business operations. Desktop UI checks are not authorization.

## Security boundaries

- Never embed the owner's private signing key, master password, or signing seed in the EXE, frontend assets, repository, or customer license file.
- Do not treat a normal USB file or static password as an uncopyable hardware key.
- Prefer a hardware-backed key store when available; otherwise encrypt the owner key at rest and require operator authentication each time it is used.
- Sign a canonical, versioned payload. Reject unknown schema versions, invalid signatures, mismatched device bindings, and altered fields.
- Use a random, non-secret request identifier; do not use a MAC address as the sole device identity.
- Keep activation audit records in the owner's signing tool and export or synchronize them to the licensing database when connectivity is available.
- Offline activation prevents instant remote revocation. This is an explicit trade-off, not something that can be eliminated by UI code.

## Implementation milestones

1. Settings and activation request UX.
2. Rust Ed25519 verification command with test keys and negative tests.
3. Owner-only license signing utility, separate from the customer desktop app.
4. Device binding and safe local certificate storage.
5. Optional licensing-server synchronization and revocation list.
6. Business-server entitlement verification.

No signing key has been generated or committed in this repository. No customer license can be issued until the owner signing utility and production public key are provisioned.


## Native verifier implementation status

The desktop Rust layer now contains an Ed25519 certificate verifier and a Tauri command named `verify_license_certificate`. The verifier checks the typed payload signature, product ID, schema version, lifetime license type, and device fingerprint. It obtains the current device identifier inside Rust and hashes it before comparison.

The verifier reads the **public** Ed25519 key from the build-time environment variable `AETHERIUM_LICENSE_PUBLIC_KEY_HEX`. If that variable is absent, verification fails closed. The production public key has not been provisioned yet. Never put the matching private key in this repository, build logs, frontend code, or the customer executable.

The current milestone verifies an imported certificate string but does not yet implement certificate file import UI, protected local persistence, the owner signing utility, activation request generation, key rotation, revocation synchronization, or server-side entitlement enforcement. Those remain required before activation is operational.

The signature contract is the UTF-8 JSON serialization of the typed `LicensePayload` structure in Rust field order. The owner signing utility must use the exact same schema and serialization contract; do not sign arbitrary re-serialized JSON from untrusted sources.
