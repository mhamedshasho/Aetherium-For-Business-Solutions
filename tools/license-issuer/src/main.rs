use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};
use std::{env, fs, fs::OpenOptions, io::Write, path::Path, time::{SystemTime, UNIX_EPOCH}};
use zeroize::Zeroize;

const PRODUCT_ID: &str = "aetherium-business-solutions";
const SCHEMA_VERSION: u32 = 1;

#[derive(Deserialize)]
struct ActivationRequest {
    schema_version: u32,
    product_id: String,
    request_id: String,
    created_at_unix: u64,
    device_fingerprint: String,
}

#[derive(Serialize)]
struct LicensePayload {
    schema_version: u32,
    product_id: String,
    license_id: String,
    customer_id: String,
    license_type: String,
    issued_at_unix: u64,
    device_fingerprint: String,
    edition: String,
    entitlements: Vec<String>,
}

#[derive(Serialize)]
struct LicenseCertificate {
    payload: LicensePayload,
    signature: String,
}

fn decode_seed(hex: &str) -> Result<[u8; 32], String> {
    if hex.len() != 64 { return Err("Private key file must contain exactly 64 hexadecimal characters".into()); }
    let mut seed = [0_u8; 32];
    for (index, pair) in hex.as_bytes().chunks_exact(2).enumerate() {
        let pair = std::str::from_utf8(pair).map_err(|_| "Private key encoding is invalid")?;
        seed[index] = u8::from_str_radix(pair, 16).map_err(|_| "Private key must be hexadecimal")?;
    }
    Ok(seed)
}

fn write_new_private_key(path: &Path, value: &str) -> Result<(), String> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|_| "Private key file already exists or cannot be created".to_string())?;
    file.write_all(value.as_bytes()).map_err(|_| "Unable to write private key file".to_string())?;
    file.sync_all().map_err(|_| "Unable to flush private key file".to_string())?;
    Ok(())
}

fn generate_keypair(private_path: &Path, public_path: &Path) -> Result<(), String> {
    let mut seed = [0_u8; 32];
    getrandom::getrandom(&mut seed).map_err(|_| "Secure random generator failed".to_string())?;
    let signing_key = SigningKey::from_bytes(&seed);
    let public_hex = signing_key.verifying_key().to_bytes().iter()
        .map(|byte| format!("{byte:02x}")).collect::<String>();
    let mut private_hex = seed.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    let result = write_new_private_key(private_path, &private_hex);
    private_hex.zeroize();
    seed.zeroize();
    result?;
    fs::write(public_path, public_hex).map_err(|_| "Private key was created, but public key could not be written".to_string())?;
    println!("Key pair generated. Keep the private key encrypted and offline.");
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().collect();
    if args.get(1).map(String::as_str) == Some("keygen") && args.len() == 4 {
        return generate_keypair(Path::new(&args[2]), Path::new(&args[3]));
    }
    if args.get(1).map(String::as_str) != Some("issue") || args.len() < 7 {
        return Err("Commands: keygen <private.key> <public.hex> | issue <request.json> <output.license> <license-id> <customer-id> <edition> [entitlements]".into());
    }
    let request_text = fs::read_to_string(&args[2]).map_err(|_| "Unable to read activation request")?;
    let request: ActivationRequest = serde_json::from_str(&request_text).map_err(|_| "Activation request JSON is invalid")?;
    if request.schema_version != SCHEMA_VERSION
        || request.product_id != PRODUCT_ID
        || request.request_id.trim().is_empty()
        || request.device_fingerprint.len() != 64
        || !request.device_fingerprint.bytes().all(|b| b.is_ascii_hexdigit())
        || request.created_at_unix == 0
    {
        return Err("Activation request does not match Aetherium schema or product".into());
    }

    let key_path = env::var("AETHERIUM_LICENSE_PRIVATE_KEY_FILE")
        .map_err(|_| "Set AETHERIUM_LICENSE_PRIVATE_KEY_FILE to the owner-only key file on your secure USB".to_string())?;
    let mut key_hex = fs::read_to_string(Path::new(&key_path))
        .map_err(|_| "Unable to read owner private key file".to_string())?;
    let mut trimmed = key_hex.trim().to_owned();
    key_hex.zeroize();
    let decoded = decode_seed(&trimmed);
    trimmed.zeroize();
    let mut seed = decoded?;
    let signing_key = SigningKey::from_bytes(&seed);
    seed.zeroize();

    let issued_at_unix = SystemTime::now().duration_since(UNIX_EPOCH)
        .map_err(|_| "System clock is invalid")?.as_secs();
    let entitlements = args.get(7).map(|v| v.split(',')
        .map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect())
        .unwrap_or_default();
    let payload = LicensePayload {
        schema_version: SCHEMA_VERSION,
        product_id: PRODUCT_ID.to_string(),
        license_id: args[4].clone(),
        customer_id: args[5].clone(),
        license_type: "lifetime".to_string(),
        issued_at_unix,
        device_fingerprint: request.device_fingerprint,
        edition: args[6].clone(),
        entitlements,
    };
    if payload.license_id.trim().is_empty() || payload.customer_id.trim().is_empty() || payload.edition.trim().is_empty() {
        return Err("License ID, customer ID, and edition are required".into());
    }

    // Keep this serialization contract in sync with desktop/src-tauri/src/license_engine.rs.
    let payload_bytes = serde_json::to_vec(&payload).map_err(|_| "Unable to serialize license payload")?;
    let signature = signing_key.sign(&payload_bytes);
    let certificate = LicenseCertificate {
        payload,
        signature: BASE64.encode(signature.to_bytes()),
    };
    let output = serde_json::to_vec_pretty(&certificate).map_err(|_| "Unable to serialize license certificate")?;
    fs::write(&args[3], output).map_err(|_| "Unable to write license certificate")?;
    println!("Lifetime license certificate created: {}", args[3]);
    println!("The private signing key was not copied into the certificate.");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("License issuance failed: {error}");
        std::process::exit(1);
    }
}
