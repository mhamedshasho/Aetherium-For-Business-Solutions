use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseLineInput {
    pub line_id: String,
    pub variant_id: String,
    pub quantity: u64,
    pub unit_purchase_cost_minor: u64,
    pub serial_numbers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseDocumentInput {
    pub purchase_id: String,
    pub idempotency_key: String,
    pub supplier_id: String,
    pub warehouse_id: String,
    pub transaction_date: String,
    pub document_currency: String,
    pub functional_currency: String,
    /// Functional-currency minor units per one document-currency minor unit.
    pub exchange_rate_numerator: u64,
    pub exchange_rate_denominator: u64,
    pub lines: Vec<PurchaseLineInput>,
    pub freight_minor: u64,
    pub customs_minor: u64,
    pub other_landed_cost_minor: u64,
    pub paid_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseCostLayer {
    pub line_id: String,
    pub variant_id: String,
    pub warehouse_id: String,
    pub quantity: u64,
    pub serial_numbers: Vec<String>,
    pub document_currency: String,
    pub base_unit_cost_minor: u64,
    pub allocated_landed_cost_minor: u64,
    pub landed_total_minor: u64,
    pub landed_unit_cost_floor_minor: u64,
    pub landed_unit_cost_remainder_minor: u64,
    pub functional_landed_total_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseDocumentResult {
    pub purchase_id: String,
    pub supplier_id: String,
    pub document_currency: String,
    pub functional_currency: String,
    pub exchange_rate_numerator: u64,
    pub exchange_rate_denominator: u64,
    pub merchandise_total_minor: u64,
    pub landed_cost_total_minor: u64,
    pub document_total_minor: u64,
    pub functional_total_minor: u64,
    pub paid_minor: u64,
    pub supplier_payable_minor: u64,
    pub layers: Vec<PurchaseCostLayer>,
}

fn checked_sum(mut values: impl Iterator<Item = u64>, label: &str) -> Result<u64, String> {
    values.try_fold(0u64, |sum, value| sum.checked_add(value).ok_or_else(|| format!("{} overflow", label)))
}

fn proportional_allocations(weights: &[u64], total: u64, denominator: u64) -> Result<Vec<u64>, String> {
    if denominator == 0 {
        return Err("Cannot allocate landed costs over a zero-value purchase".into());
    }
    let mut allocations = Vec::with_capacity(weights.len());
    let mut remainders = Vec::with_capacity(weights.len());
    let mut allocated = 0u64;
    for (index, weight) in weights.iter().enumerate() {
        let numerator = (total as u128) * (*weight as u128);
        let share = (numerator / denominator as u128) as u64;
        allocated = allocated.checked_add(share).ok_or("Allocation total overflow")?;
        allocations.push(share);
        remainders.push((index, numerator % denominator as u128));
    }
    let residual = total.checked_sub(allocated).ok_or("Allocation residual underflow")?;
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if residual as usize > remainders.len() {
        return Err("Allocation residual exceeds line count".into());
    }
    for (index, _) in remainders.iter().take(residual as usize) {
        allocations[*index] = allocations[*index].checked_add(1).ok_or("Allocation overflow")?;
    }
    Ok(allocations)
}

fn convert_minor(amount: u64, numerator: u64, denominator: u64) -> Result<u64, String> {
    if denominator == 0 || numerator == 0 {
        return Err("Exchange rate numerator and denominator must be positive".into());
    }
    let product = (amount as u128) * (numerator as u128);
    let rounded = product.checked_add((denominator as u128) / 2)
        .ok_or("Currency conversion overflow")? / denominator as u128;
    u64::try_from(rounded).map_err(|_| "Converted amount exceeds supported range".into())
}

pub fn calculate_purchase_document(input: &PurchaseDocumentInput) -> Result<PurchaseDocumentResult, String> {
    for (value, field) in [
        (input.purchase_id.trim(), "Purchase ID"),
        (input.idempotency_key.trim(), "Idempotency key"),
        (input.supplier_id.trim(), "Supplier ID"),
        (input.warehouse_id.trim(), "Warehouse ID"),
        (input.transaction_date.trim(), "Transaction date"),
    ] {
        if value.is_empty() {
            return Err(format!("{} is required", field));
        }
    }
    for currency in [&input.document_currency, &input.functional_currency] {
        if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
            return Err("Currency codes must be three-letter uppercase codes".into());
        }
    }
    if input.exchange_rate_numerator == 0 || input.exchange_rate_denominator == 0 {
        return Err("Exchange rate numerator and denominator must be positive".into());
    }
    if input.lines.is_empty() {
        return Err("A purchase must contain at least one line".into());
    }

    let mut line_ids = HashSet::new();
    let mut serials = HashSet::new();
    let mut weights = Vec::with_capacity(input.lines.len());
    let mut merchandise_total = 0u64;

    for line in &input.lines {
        if line.line_id.trim().is_empty() || line.variant_id.trim().is_empty() || line.quantity == 0 {
            return Err("Every purchase line requires IDs and a positive quantity".into());
        }
        if !line_ids.insert(line.line_id.trim().to_string()) {
            return Err(format!("Duplicate purchase line ID: {}", line.line_id));
        }
        let line_total = line.quantity.checked_mul(line.unit_purchase_cost_minor)
            .ok_or_else(|| format!("Purchase line {} total overflow", line.line_id))?;
        if line_total == 0 {
            return Err(format!("Purchase line {} must have a positive value", line.line_id));
        }
        if !line.serial_numbers.is_empty() && line.serial_numbers.len() as u64 != line.quantity {
            return Err(format!("Serial count must equal quantity on line {}", line.line_id));
        }
        for serial in &line.serial_numbers {
            let normalized = serial.trim().to_ascii_uppercase();
            if normalized.is_empty() || !serials.insert(normalized) {
                return Err("Purchase serial numbers must be non-empty and unique across the document".into());
            }
        }
        merchandise_total = merchandise_total.checked_add(line_total).ok_or("Merchandise total overflow")?;
        weights.push(line_total);
    }

    let additional = input.freight_minor.checked_add(input.customs_minor)
        .and_then(|v| v.checked_add(input.other_landed_cost_minor))
        .ok_or("Additional landed cost total overflow")?;
    let allocations = proportional_allocations(&weights, additional, merchandise_total)?;
    let document_total = merchandise_total.checked_add(additional).ok_or("Purchase document total overflow")?;
    if input.paid_minor > document_total {
        return Err("Paid amount cannot exceed the purchase document total".into());
    }
    let functional_total = convert_minor(document_total, input.exchange_rate_numerator, input.exchange_rate_denominator)?;

    let mut layers = Vec::with_capacity(input.lines.len());
    for (index, line) in input.lines.iter().enumerate() {
        let base = weights[index];
        let landed = base.checked_add(allocations[index]).ok_or("Landed line total overflow")?;
        let functional = convert_minor(landed, input.exchange_rate_numerator, input.exchange_rate_denominator)?;
        layers.push(PurchaseCostLayer {
            line_id: line.line_id.clone(),
            variant_id: line.variant_id.clone(),
            warehouse_id: input.warehouse_id.clone(),
            quantity: line.quantity,
            serial_numbers: line.serial_numbers.clone(),
            document_currency: input.document_currency.clone(),
            base_unit_cost_minor: line.unit_purchase_cost_minor,
            allocated_landed_cost_minor: allocations[index],
            landed_total_minor: landed,
            landed_unit_cost_floor_minor: landed / line.quantity,
            landed_unit_cost_remainder_minor: landed % line.quantity,
            functional_landed_total_minor: functional,
        });
    }

    let _ = checked_sum(layers.iter().map(|l| l.landed_total_minor), "Landed layer total")?;
    Ok(PurchaseDocumentResult {
        purchase_id: input.purchase_id.clone(),
        supplier_id: input.supplier_id.clone(),
        document_currency: input.document_currency.clone(),
        functional_currency: input.functional_currency.clone(),
        exchange_rate_numerator: input.exchange_rate_numerator,
        exchange_rate_denominator: input.exchange_rate_denominator,
        merchandise_total_minor: merchandise_total,
        landed_cost_total_minor: additional,
        document_total_minor: document_total,
        functional_total_minor: functional_total,
        paid_minor: input.paid_minor,
        supplier_payable_minor: document_total - input.paid_minor,
        layers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PurchaseDocumentInput {
        PurchaseDocumentInput {
            purchase_id: "PUR-1".into(),
            idempotency_key: "purchase-1".into(),
            supplier_id: "SUP-1".into(),
            warehouse_id: "WH-1".into(),
            transaction_date: "2026-12-29".into(),
            document_currency: "USD".into(),
            functional_currency: "USD".into(),
            exchange_rate_numerator: 1,
            exchange_rate_denominator: 1,
            lines: vec![
                PurchaseLineInput { line_id: "L1".into(), variant_id: "V1".into(), quantity: 2, unit_purchase_cost_minor: 10000, serial_numbers: vec!["IMEI-1".into(), "IMEI-2".into()] },
                PurchaseLineInput { line_id: "L2".into(), variant_id: "V2".into(), quantity: 1, unit_purchase_cost_minor: 20000, serial_numbers: vec![] },
            ],
            freight_minor: 6000,
            customs_minor: 3000,
            other_landed_cost_minor: 0,
            paid_minor: 15000,
        }
    }

    #[test]
    fn checked_sum_rejects_integer_overflow() {
        assert!(checked_sum([u64::MAX, 1].into_iter(), "test total").is_err());
        assert_eq!(checked_sum([12, 30, 8].into_iter(), "test total").unwrap(), 50);
    }

    #[test]
    fn calculates_purchase_totals_layers_and_supplier_payable() {
        let result = calculate_purchase_document(&sample()).unwrap();
        assert_eq!(result.merchandise_total_minor, 40000);
        assert_eq!(result.landed_cost_total_minor, 9000);
        assert_eq!(result.document_total_minor, 49000);
        assert_eq!(result.supplier_payable_minor, 34000);
        assert_eq!(result.layers.iter().map(|l| l.allocated_landed_cost_minor).sum::<u64>(), 9000);
    }

    #[test]
    fn converts_foreign_currency_using_integer_rational_rate() {
        let mut data = sample();
        data.document_currency = "EUR".into();
        data.functional_currency = "USD".into();
        data.exchange_rate_numerator = 11;
        data.exchange_rate_denominator = 10;
        let result = calculate_purchase_document(&data).unwrap();
        assert_eq!(result.functional_total_minor, 53900);
    }

    #[test]
    fn rejects_duplicate_serials_and_invalid_serial_count() {
        let mut data = sample();
        data.lines[1].serial_numbers = vec!["imei-1".into()];
        assert!(calculate_purchase_document(&data).unwrap_err().contains("unique"));
        data = sample();
        data.lines[0].serial_numbers.pop();
        assert!(calculate_purchase_document(&data).unwrap_err().contains("count"));
    }

    #[test]
    fn rejects_overpayment_bad_rate_and_duplicate_lines() {
        let mut data = sample();
        data.paid_minor = 50000;
        assert!(calculate_purchase_document(&data).is_err());
        data = sample();
        data.exchange_rate_denominator = 0;
        assert!(calculate_purchase_document(&data).is_err());
        data = sample();
        data.lines[1].line_id = "L1".into();
        assert!(calculate_purchase_document(&data).is_err());
    }
}
