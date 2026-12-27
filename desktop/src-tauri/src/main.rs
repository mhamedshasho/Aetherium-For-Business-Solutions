#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod invoice_engine;

#[tauri::command]
fn calculate_invoice_totals(
    items: Vec<invoice_engine::InvoiceLineInput>,
    discount_bps: u32,
    tax_bps: u32,
) -> Result<invoice_engine::InvoiceTotals, String> {
    invoice_engine::calculate_invoice_totals(&items, discount_bps, tax_bps)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![calculate_invoice_totals])
        .run(tauri::generate_context!())
        .expect("failed to launch Aetherium");
}
