# Aetherium Owner-Controlled Offline Activation

## Customer-side flow

1. The customer installs Aetherium.
2. Aetherium creates an activation request JSON containing product ID, request ID, timestamp, and a SHA-256 device fingerprint.
3. The owner receives that request in person by USB, phone transfer, or another offline transfer method.
4. The owner independently confirms payment and customer identity.
5. The owner issues a Lifetime certificate using the offline signing utility.
6. The certificate is transferred back to the customer.
7. Aetherium verifies the Ed25519 signature and device binding, then stores the certificate in the application data directory.
8. The owner USB/file can be removed. The installed certificate remains.

## Build the owner utility

Build the separate utility on the owner's trusted computer:

```powershell
cd tools/license-issuer
cargo build --release
```

## Generate the owner key pair

Use an encrypted USB drive. Generate the key pair directly onto it:

```powershell
.\\target\\release\\aetherium-license-issuer.exe keygen E:\\owner-vault\\aetherium-ed25519.key E:\\owner-vault\\aetherium-ed25519-public.hex
```

The private key file is created only if it does not already exist. Keep it encrypted and offline. Make a separately stored encrypted backup. The public key is not secret and is the value to configure in the desktop build as `AETHERIUM_LICENSE_PUBLIC_KEY_HEX`. Never configure or upload the private key.

## Issue a customer's Lifetime certificate

Set the private-key file path in the owner utility process:

```powershell
$env:AETHERIUM_LICENSE_PRIVATE_KEY_FILE = "E:\\owner-vault\\aetherium-ed25519.key"
```

Then issue from the activation request received from the customer:

```powershell
.\\target\\release\\aetherium-license-issuer.exe issue request.json customer.license AET-LIFE-0001 CUSTOMER-0001 business invoices,customers,reports
```

The issuer validates the request's product/schema fields and device fingerprint, then signs the exact payload schema accepted by the desktop verifier.

## Signature contract

The issuer signs UTF-8 JSON bytes of the typed `LicensePayload` structure using Rust serde field order. The desktop verifier uses the same struct and serialization contract. Changing field names, order, or types requires a schema-version migration.

## Security boundaries and known limitations

- This is offline owner-controlled issuance, not online payment processing. The owner must confirm receipt of money before issuing.
- The app verifies certificate authenticity and device binding; it cannot independently prove payment was received.
- Offline certificates cannot be remotely revoked while a device remains disconnected. Revocation requires an online check or a new owner-issued policy/certificate.
- A machine fingerprint is a practical binding signal, not hardware-backed proof. Hardware replacement can require reactivation.
- The certificate is stored in the OS user application-data directory. This is not encryption at rest; security comes from the digital signature. No signing secret is stored in the certificate.
- The activation request creation, certificate import, and local status commands exist in Rust, but the UI is not yet wired to them.
- Business features are not yet gated by installed-license status. Do not distribute this build as license-enforced until gating is completed and tested.
- The build must contain the public key matching the owner's key pair. If `AETHERIUM_LICENSE_PUBLIC_KEY_HEX` is missing, activation verification fails closed.
- Never use test keys for production. Never commit the private key, copy it into customer devices, or include it in build artifacts.
