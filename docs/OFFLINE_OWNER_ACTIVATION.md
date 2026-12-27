# Aetherium Owner-Controlled Offline Activation

## Customer-side flow

1. The customer installs Aetherium.
2. Aetherium creates an activation request JSON containing product ID, request ID, timestamp, and a SHA-256 device fingerprint.
3. The owner receives that request in person by USB, phone transfer, or another offline transfer method.
4. After independently confirming payment and customer identity, the owner issues a Lifetime certificate using the private-key utility.
5. The certificate is transferred back to the customer.
6. Aetherium verifies the Ed25519 signature and device binding, then stores the certificate in the app data directory.
7. The owner USB/file can be removed. The certificate remains installed.

## Owner signing utility

The source lives in `tools/license-issuer`. Build it on the owner's trusted computer:

```powershell
cd tools/license-issuer
cargo build --release
```

Keep the 32-byte Ed25519 seed as 64 hexadecimal characters in a protected file on the owner's encrypted USB. Never put that file in the repository, customer device, issue tracker, build logs, or application package.

Set the key file path only in the owner process environment:

```powershell
$env:AETHERIUM_LICENSE_PRIVATE_KEY_FILE = "E:\\owner-vault\\aetherium-ed25519.key"
```

Issue a certificate from a customer request:

```powershell
.\\target\\release\\aetherium-license-issuer.exe request.json customer.license AET-LIFE-0001 CUSTOMER-0001 business invoices,customers,reports
```

The issuer does not generate or reveal private keys. Key generation and backup ceremony must be completed separately on the owner's trusted machine. Keep at least one encrypted offline backup. Do not use a sample/test key for production.

## Signature contract

The issuer signs UTF-8 JSON bytes of the typed `LicensePayload` structure using Rust serde field order. The desktop verifier uses the same struct and serialization contract. Changing field names, order, or types requires a schema-version migration.

## Security boundaries and known limitations

- This is offline owner-controlled issuance, not online payment processing.
- The application verifies authenticity and device binding; it cannot independently prove that the owner received money. The owner must confirm payment before issuing.
- Offline certificates cannot be remotely revoked while the device remains disconnected. Revocation requires an online check or a new owner-issued policy/certificate.
- A machine fingerprint is a practical binding signal, not hardware-backed proof. Hardware replacement can require reactivation.
- The certificate file is stored under the OS user app-data directory. This is not encryption at rest; its security comes from the digital signature. Do not store secrets in the certificate.
- The current UI is not yet wired to create/export requests or import certificates, and business features are not yet gated by the installed-license status.
- The build must be configured with `AETHERIUM_LICENSE_PUBLIC_KEY_HEX` matching the owner's public key. The private key must never be used as a build variable.
