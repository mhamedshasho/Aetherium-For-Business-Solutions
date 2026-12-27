#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod invoice_engine;
mod license_engine;

#[tauri::command]
fn calculate_invoice_totals(
    items: Vec<invoice_engine::InvoiceLineInput>,
    discount_bps: u32,
    tax_bps: u32,
) -> Result<invoice_engine::InvoiceTotals, String> {
    invoice_engine::calculate_invoice_totals(&items, discount_bps, tax_bps)
}

#[tauri::command]
fn verify_license_certificate(certificate_json: String) -> Result<license_engine::VerifiedLicense, String> {
    let device_fingerprint = license_engine::current_device_fingerprint()?;
    let public_key_hex = option_env!("AETHERIUM_LICENSE_PUBLIC_KEY_HEX")
        .ok_or_else(|| "License verification is not configured for this build".to_string())?;
    license_engine::verify_certificate(&certificate_json, public_key_hex, &device_fingerprint)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![calculate_invoice_totals, verify_license_certificate])
        .run(tauri::generate_context!())
        .expect("failed to launch Aetherium");
}
