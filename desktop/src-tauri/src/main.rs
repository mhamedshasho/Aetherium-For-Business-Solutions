#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounting_engine;
mod chart_of_accounts;
mod invoice_engine;
mod inventory_engine;
mod landed_cost_engine;
mod product_catalogue;
mod purchase_engine;
mod supplier_ledger;
mod sales_engine;
mod customer_ledger;
mod cashbox_engine;
mod financial_activity_engine;
mod payroll_engine;
mod service_job_engine;
mod ledger_engine;
mod opening_balance_engine;
mod posting_engine;
mod license_engine;

use tauri::Manager;

#[tauri::command]
fn validate_journal_entry(
    entry: accounting_engine::JournalEntryInput,
) -> Result<accounting_engine::JournalValidation, String> {
    accounting_engine::validate_journal_entry(&entry)
}

#[tauri::command]
fn validate_chart_of_accounts(
    accounts: Vec<chart_of_accounts::AccountDefinition>,
) -> Result<chart_of_accounts::ChartValidation, String> {
    chart_of_accounts::validate_chart_of_accounts(&accounts)
}

#[tauri::command]
fn calculate_trial_balance(
    accounts: Vec<chart_of_accounts::AccountDefinition>,
    journals: Vec<ledger_engine::LedgerJournal>,
    currency_code: String,
) -> Result<ledger_engine::TrialBalance, String> {
    ledger_engine::calculate_trial_balance(&accounts, &journals, &currency_code)
}

#[tauri::command]
fn build_opening_balance_journal(
    accounts: Vec<chart_of_accounts::AccountDefinition>,
    input: opening_balance_engine::OpeningBalanceInput,
) -> Result<opening_balance_engine::OpeningBalanceResult, String> {
    opening_balance_engine::build_opening_balance_journal(&accounts, &input)
}

#[tauri::command]
fn validate_posting(
    accounts: Vec<chart_of_accounts::AccountDefinition>,
    entry: accounting_engine::JournalEntryInput,
    previously_posted_idempotency_keys: Vec<String>,
) -> Result<posting_engine::PostingValidation, String> {
    posting_engine::validate_posting(&accounts, &entry, &previously_posted_idempotency_keys)
}

#[tauri::command]
fn build_reversal(
    source: accounting_engine::JournalEntryInput,
    reversal_entry_id: String,
    reversal_idempotency_key: String,
    reversal_date: String,
    reason: String,
) -> Result<posting_engine::ReversalResult, String> {
    posting_engine::build_reversal(
        &source,
        &reversal_entry_id,
        &reversal_idempotency_key,
        &reversal_date,
        &reason,
    )
}

#[tauri::command]
fn calculate_customer_ledger(
    events: Vec<customer_ledger::CustomerLedgerEvent>,
) -> Result<customer_ledger::CustomerLedgerSnapshot, String> {
    customer_ledger::calculate_customer_ledger(&events)
}

#[tauri::command]
fn calculate_cashbox_snapshot(
    events: Vec<cashbox_engine::CashboxEvent>,
) -> Result<cashbox_engine::CashboxSnapshot, String> {
    cashbox_engine::calculate_cashbox_snapshot(&events)
}

#[tauri::command]
fn calculate_service_job(
    input: service_job_engine::ServiceJobInput,
) -> Result<service_job_engine::ServiceJobResult, String> {
    service_job_engine::calculate_service_job(&input)
}

#[tauri::command]
fn calculate_payroll(
    input: payroll_engine::PayrollInput,
) -> Result<payroll_engine::PayrollResult, String> {
    payroll_engine::calculate_payroll(&input)
}

#[tauri::command]
fn calculate_financial_activity(
    input: financial_activity_engine::FinancialActivityInput,
) -> Result<financial_activity_engine::FinancialActivityResult, String> {
    financial_activity_engine::calculate_financial_activity(&input)
}

#[tauri::command]
fn calculate_sales_document(
    input: sales_engine::SalesDocumentInput,
) -> Result<sales_engine::SalesDocumentResult, String> {
    sales_engine::calculate_sales_document(&input)
}

#[tauri::command]
fn calculate_supplier_ledger(
    events: Vec<supplier_ledger::SupplierLedgerEvent>,
) -> Result<supplier_ledger::SupplierLedgerSnapshot, String> {
    supplier_ledger::calculate_supplier_ledger(&events)
}

#[tauri::command]
fn calculate_purchase_document(
    input: purchase_engine::PurchaseDocumentInput,
) -> Result<purchase_engine::PurchaseDocumentResult, String> {
    purchase_engine::calculate_purchase_document(&input)
}

#[tauri::command]
fn validate_product_catalogue(
    products: Vec<product_catalogue::ProductDefinition>,
) -> Result<product_catalogue::ProductCatalogueValidation, String> {
    product_catalogue::validate_product_catalogue(&products)
}

#[tauri::command]
fn allocate_landed_cost(
    input: landed_cost_engine::LandedCostAllocationInput,
) -> Result<landed_cost_engine::LandedCostAllocationResult, String> {
    landed_cost_engine::allocate_landed_cost(&input)
}

#[tauri::command]
fn calculate_inventory_snapshot(
    movements: Vec<inventory_engine::InventoryMovement>,
) -> Result<inventory_engine::InventorySnapshot, String> {
    inventory_engine::calculate_inventory_snapshot(&movements)
}

#[tauri::command]
fn calculate_invoice_totals(
    items: Vec<invoice_engine::InvoiceLineInput>,
    discount_bps: u32,
    tax_bps: u32,
) -> Result<invoice_engine::InvoiceTotals, String> {
    invoice_engine::calculate_invoice_totals(&items, discount_bps, tax_bps)
}

#[tauri::command]
fn create_activation_request() -> Result<license_engine::ActivationRequest, String> {
    license_engine::create_activation_request()
}

#[tauri::command]
fn verify_license_certificate(certificate_json: String) -> Result<license_engine::VerifiedLicense, String> {
    let device_fingerprint = license_engine::current_device_fingerprint()?;
    let public_key_hex = option_env!("AETHERIUM_LICENSE_PUBLIC_KEY_HEX")
        .ok_or_else(|| "License verification is not configured for this build".to_string())?;
    license_engine::verify_certificate(&certificate_json, public_key_hex, &device_fingerprint)
}

#[tauri::command]
fn install_license_certificate(
    app: tauri::AppHandle,
    certificate_json: String,
) -> Result<license_engine::VerifiedLicense, String> {
    let device_fingerprint = license_engine::current_device_fingerprint()?;
    let public_key_hex = option_env!("AETHERIUM_LICENSE_PUBLIC_KEY_HEX")
        .ok_or_else(|| "License verification is not configured for this build".to_string())?;
    let verified = license_engine::verify_certificate(
        &certificate_json,
        public_key_hex,
        &device_fingerprint,
    )?;
    let app_data_dir = app.path().app_data_dir()
        .map_err(|_| "Unable to access application data directory".to_string())?;
    license_engine::store_certificate(&app_data_dir, &certificate_json)?;
    Ok(verified)
}

#[tauri::command]
fn get_license_status(app: tauri::AppHandle) -> Result<Option<license_engine::VerifiedLicense>, String> {
    let app_data_dir = app.path().app_data_dir()
        .map_err(|_| "Unable to access application data directory".to_string())?;
    let certificate_json = match license_engine::read_stored_certificate(&app_data_dir)? {
        Some(value) => value,
        None => return Ok(None),
    };
    let device_fingerprint = license_engine::current_device_fingerprint()?;
    let public_key_hex = option_env!("AETHERIUM_LICENSE_PUBLIC_KEY_HEX")
        .ok_or_else(|| "License verification is not configured for this build".to_string())?;
    license_engine::verify_certificate(&certificate_json, public_key_hex, &device_fingerprint)
        .map(Some)
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            validate_journal_entry,
            validate_chart_of_accounts,
            calculate_trial_balance,
            calculate_inventory_snapshot,
            validate_product_catalogue,
            calculate_purchase_document,
            calculate_supplier_ledger,
            calculate_sales_document,
            calculate_customer_ledger,
            calculate_cashbox_snapshot,
            calculate_financial_activity,
            calculate_payroll,
            calculate_service_job,
            allocate_landed_cost,
            build_opening_balance_journal,
            validate_posting,
            build_reversal,
            calculate_invoice_totals,
            create_activation_request,
            verify_license_certificate,
            install_license_certificate,
            get_license_status
        ])
        .run(tauri::generate_context!())
        .expect("failed to launch Aetherium");
}
