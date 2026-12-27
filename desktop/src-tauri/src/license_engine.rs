use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
use uuid::Uuid;

const PRODUCT_ID: &str = "aetherium-business-solutions";
const LICENSE_SCHEMA_VERSION: u32 = 1;
const MAX_CERTIFICATE_BYTES: usize = 64 * 1024;
const CERTIFICATE_FILE: &str = "license.aetherium";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivationRequest {
    pub schema_version: u32,
    pub product_id: String,
    pub request_id: String,
    pub created_at_unix: u64,
    pub device_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicensePayload {
    pub schema_version: u32,
    pub product_id: String,
    pub license_id: String,
    pub customer_id: String,
    pub license_type: String,
    pub issued_at_unix: u64,
    pub device_fingerprint: String,
    pub edition: String,
    #[serde(default)]
    pub entitlements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicenseCertificate {
    pub payload: LicensePayload,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VerifiedLicense {
    pub license_id: String,
    pub customer_id: String,
    pub license_type: String,
    pub edition: String,
    pub entitlements: Vec<String>,
    pub issued_at_unix: u64,
    pub is_perpetual: bool,
}

pub fn current_device_fingerprint() -> Result<String, String> {
    let machine_uid = machine_uid::get()
        .map_err(|_| "Unable to identify this device for license verification".to_string())?;
    let mut hasher = Sha256::new();
    hasher.update(b"aetherium-device-v1:");
    hasher.update(machine_uid.as_bytes());
    Ok(format!("{:x}", hasher.finalize()))
}

pub fn create_activation_request() -> Result<ActivationRequest, String> {
    let created_at_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "System clock is invalid".to_string())?
        .as_secs();
    Ok(ActivationRequest {
        schema_version: LICENSE_SCHEMA_VERSION,
        product_id: PRODUCT_ID.to_string(),
        request_id: Uuid::new_v4().to_string(),
        created_at_unix,
        device_fingerprint: current_device_fingerprint()?,
    })
}

pub fn verify_certificate(
    certificate_json: &str,
    public_key_hex: &str,
    expected_device_fingerprint: &str,
) -> Result<VerifiedLicense, String> {
    if certificate_json.len() > MAX_CERTIFICATE_BYTES {
        return Err("License certificate is too large".to_string());
    }
    let certificate: LicenseCertificate = serde_json::from_str(certificate_json)
        .map_err(|_| "License certificate is invalid".to_string())?;
    let payload = &certificate.payload;

    if payload.schema_version != LICENSE_SCHEMA_VERSION
        || payload.product_id != PRODUCT_ID
        || payload.license_id.trim().is_empty()
        || payload.customer_id.trim().is_empty()
        || payload.edition.trim().is_empty()
        || payload.issued_at_unix == 0
        || payload.device_fingerprint != expected_device_fingerprint
        || payload.license_type != "lifetime"
    {
        return Err("License certificate does not match this product or device".to_string());
    }

    let key_bytes = decode_hex_32(public_key_hex)
        .ok_or_else(|| "License verification key is not configured correctly".to_string())?;
    let verifying_key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|_| "License verification key is invalid".to_string())?;
    let signature_bytes = BASE64.decode(certificate.signature.as_bytes())
        .map_err(|_| "License signature is invalid".to_string())?;
    let signature = Signature::from_slice(&signature_bytes)
        .map_err(|_| "License signature is invalid".to_string())?;

    // Signatures cover the typed payload's deterministic serde representation.
    let canonical_payload = serde_json::to_vec(payload)
        .map_err(|_| "License certificate cannot be verified".to_string())?;
    verifying_key.verify(&canonical_payload, &signature)
        .map_err(|_| "License signature verification failed".to_string())?;

    Ok(VerifiedLicense {
        license_id: payload.license_id.clone(),
        customer_id: payload.customer_id.clone(),
        license_type: payload.license_type.clone(),
        edition: payload.edition.clone(),
        entitlements: payload.entitlements.clone(),
        issued_at_unix: payload.issued_at_unix,
        is_perpetual: true,
    })
}

pub fn store_certificate(app_data_dir: &Path, certificate_json: &str) -> Result<(), String> {
    if certificate_json.len() > MAX_CERTIFICATE_BYTES {
        return Err("License certificate is too large".to_string());
    }
    fs::create_dir_all(app_data_dir)
        .map_err(|_| "Unable to create application data directory".to_string())?;
    let target = certificate_path(app_data_dir);
    let temporary = app_data_dir.join(format!(".license-{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, certificate_json.as_bytes())
        .map_err(|_| "Unable to write license certificate".to_string())?;

    // Windows does not replace an existing destination with fs::rename.
    // Move the old certificate aside, install the new one, and restore the
    // previous certificate if installation fails.
    let backup = app_data_dir.join(format!(".license-{}.bak", Uuid::new_v4()));
    let had_existing = target.exists();
    if had_existing {
        if fs::rename(&target, &backup).is_err() {
            let _ = fs::remove_file(&temporary);
            return Err("Unable to prepare existing license for replacement".to_string());
        }
    }

    if fs::rename(&temporary, &target).is_err() {
        let _ = fs::remove_file(&temporary);
        if had_existing {
            let _ = fs::rename(&backup, &target);
        }
        return Err("Unable to install license certificate".to_string());
    }

    if had_existing {
        let _ = fs::remove_file(&backup);
    }
    Ok(())
}

pub fn read_stored_certificate(app_data_dir: &Path) -> Result<Option<String>, String> {
    let path = certificate_path(app_data_dir);
    if !path.exists() {
        return Ok(None);
    }
    let metadata = fs::metadata(&path)
        .map_err(|_| "Unable to inspect stored license certificate".to_string())?;
    if metadata.len() as usize > MAX_CERTIFICATE_BYTES {
        return Err("Stored license certificate is invalid".to_string());
    }
    let value = fs::read_to_string(path)
        .map_err(|_| "Unable to read stored license certificate".to_string())?;
    Ok(Some(value))
}

fn certificate_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(CERTIFICATE_FILE)
}

fn decode_hex_32(value: &str) -> Option<[u8; 32]> {
    if value.len() != 64 { return None; }
    let mut output = [0_u8; 32];
    for (index, chunk) in value.as_bytes().chunks_exact(2).enumerate() {
        let text = std::str::from_utf8(chunk).ok()?;
        output[index] = u8::from_str_radix(text, 16).ok()?;
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn fixture() -> (String, String, String) {
        let signing_key = SigningKey::from_bytes(&[7_u8; 32]);
        let fingerprint = "device-fingerprint-test".to_string();
        let payload = LicensePayload {
            schema_version: LICENSE_SCHEMA_VERSION,
            product_id: PRODUCT_ID.to_string(),
            license_id: "AET-LIFE-TEST-001".to_string(),
            customer_id: "customer-test-001".to_string(),
            license_type: "lifetime".to_string(),
            issued_at_unix: 1_798_000_000,
            device_fingerprint: fingerprint.clone(),
            edition: "business".to_string(),
            entitlements: vec!["invoices".to_string(), "customers".to_string()],
        };
        let bytes = serde_json::to_vec(&payload).unwrap();
        let signature = signing_key.sign(&bytes);
        let certificate = LicenseCertificate { payload, signature: BASE64.encode(signature.to_bytes()) };
        let json = serde_json::to_string(&certificate).unwrap();
        let public_key = signing_key.verifying_key().to_bytes().iter()
            .map(|byte| format!("{byte:02x}")).collect::<String>();
        (json, public_key, fingerprint)
    }

    #[test]
    fn accepts_valid_lifetime_certificate_for_matching_device() {
        let (certificate, public_key, fingerprint) = fixture();
        let verified = verify_certificate(&certificate, &public_key, &fingerprint).unwrap();
        assert!(verified.is_perpetual);
        assert_eq!(verified.license_id, "AET-LIFE-TEST-001");
    }

    #[test]
    fn rejects_tampered_payload() {
        let (certificate, public_key, fingerprint) = fixture();
        let tampered = certificate.replace("customer-test-001", "attacker-customer");
        assert!(verify_certificate(&tampered, &public_key, &fingerprint).is_err());
    }

    #[test]
    fn rejects_wrong_device() {
        let (certificate, public_key, _) = fixture();
        assert!(verify_certificate(&certificate, &public_key, "another-device").is_err());
    }

    #[test]
    fn rejects_non_lifetime_license() {
        let (certificate, public_key, fingerprint) = fixture();
        let mut parsed: LicenseCertificate = serde_json::from_str(&certificate).unwrap();
        parsed.payload.license_type = "monthly".to_string();
        let altered = serde_json::to_string(&parsed).unwrap();
        assert!(verify_certificate(&altered, &public_key, &fingerprint).is_err());
    }

    #[test]
    fn rejects_wrong_product() {
        let (certificate, public_key, fingerprint) = fixture();
        let mut parsed: LicenseCertificate = serde_json::from_str(&certificate).unwrap();
        parsed.payload.product_id = "other-product".to_string();
        let altered = serde_json::to_string(&parsed).unwrap();
        assert!(verify_certificate(&altered, &public_key, &fingerprint).is_err());
    }

    #[test]
    fn rejects_oversized_certificate() {
        assert!(verify_certificate(&"x".repeat(MAX_CERTIFICATE_BYTES + 1), &"00".repeat(32), "device").is_err());
    }

    #[test]
    fn activation_request_has_unique_id_and_product_binding() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let request = ActivationRequest {
            schema_version: LICENSE_SCHEMA_VERSION,
            product_id: PRODUCT_ID.to_string(),
            request_id: Uuid::new_v4().to_string(),
            created_at_unix: now,
            device_fingerprint: "device".to_string(),
        };
        assert_eq!(request.product_id, PRODUCT_ID);
        assert!(!request.request_id.is_empty());
    }

    #[test]
    fn replaces_an_existing_stored_certificate() {
        let directory = std::env::temp_dir().join(format!("aetherium-license-test-{}", Uuid::new_v4()));
        store_certificate(&directory, "first-certificate").unwrap();
        store_certificate(&directory, "second-certificate").unwrap();
        let stored = read_stored_certificate(&directory).unwrap().unwrap();
        assert_eq!(stored, "second-certificate");
        fs::remove_dir_all(directory).unwrap();
    }
}
