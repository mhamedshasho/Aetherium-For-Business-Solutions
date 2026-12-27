use serde::{Deserialize, Serialize};

const MAX_ITEMS: usize = 5_000;
const MAX_QUANTITY_MILLI: u64 = 1_000_000_000;
const MAX_UNIT_PRICE_MINOR: u64 = 100_000_000_000;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceLineInput {
    pub quantity_milli: u64,
    pub unit_price_minor: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceTotals {
    pub line_totals_minor: Vec<i64>,
    pub subtotal_minor: i64,
    pub discount_minor: i64,
    pub taxable_minor: i64,
    pub tax_minor: i64,
    pub total_minor: i64,
}

fn checked_minor(value: u128, label: &str) -> Result<i64, String> {
    i64::try_from(value).map_err(|_| format!("{label} exceeds the supported invoice limit"))
}

fn round_ratio_half_up(numerator: u128, denominator: u128) -> Result<u128, String> {
    numerator.checked_add(denominator / 2)
        .ok_or_else(|| "Invoice calculation overflow".to_string())
        .map(|value| value / denominator)
}

pub fn calculate_invoice_totals(items: &[InvoiceLineInput], discount_bps: u32, tax_bps: u32) -> Result<InvoiceTotals, String> {
    if items.len() > MAX_ITEMS {
        return Err("An invoice cannot contain more than 5,000 line items".into());
    }
    if discount_bps > 10_000 || tax_bps > 10_000 {
        return Err("Discount and tax rates must be between 0% and 100%".into());
    }

    let mut line_totals = Vec::with_capacity(items.len());
    let mut subtotal = 0_u128;

    for item in items {
        if item.quantity_milli == 0 || item.quantity_milli > MAX_QUANTITY_MILLI {
            return Err("Invoice quantity is outside the supported range".into());
        }
        if item.unit_price_minor > MAX_UNIT_PRICE_MINOR {
            return Err("Invoice unit price exceeds the supported limit".into());
        }

        let product = u128::from(item.quantity_milli)
            .checked_mul(u128::from(item.unit_price_minor))
            .ok_or_else(|| "Invoice line calculation overflow".to_string())?;
        let line_total = round_ratio_half_up(product, 1_000)?;
        subtotal = subtotal.checked_add(line_total)
            .ok_or_else(|| "Invoice subtotal overflow".to_string())?;
        line_totals.push(checked_minor(line_total, "Invoice line total")?);
    }

    let discount = round_ratio_half_up(
        subtotal.checked_mul(u128::from(discount_bps))
            .ok_or_else(|| "Invoice discount overflow".to_string())?,
        10_000,
    )?;
    let taxable = subtotal.checked_sub(discount)
        .ok_or_else(|| "Invoice discount exceeds subtotal".to_string())?;
    let tax = round_ratio_half_up(
        taxable.checked_mul(u128::from(tax_bps))
            .ok_or_else(|| "Invoice tax overflow".to_string())?,
        10_000,
    )?;
    let total = taxable.checked_add(tax)
        .ok_or_else(|| "Invoice total overflow".to_string())?;

    Ok(InvoiceTotals {
        line_totals_minor: line_totals,
        subtotal_minor: checked_minor(subtotal, "Invoice subtotal")?,
        discount_minor: checked_minor(discount, "Invoice discount")?,
        taxable_minor: checked_minor(taxable, "Taxable amount")?,
        tax_minor: checked_minor(tax, "Invoice tax")?,
        total_minor: checked_minor(total, "Invoice total")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(quantity_milli: u64, unit_price_minor: u64) -> InvoiceLineInput {
        InvoiceLineInput { quantity_milli, unit_price_minor }
    }

    #[test]
    fn calculates_subtotal_discount_tax_and_total_in_minor_units() {
        let result = calculate_invoice_totals(
            &[line(1_000, 10_000), line(2_000, 2_500)],
            1_000,
            1_500,
        ).unwrap();
        assert_eq!(result.line_totals_minor, vec![10_000, 5_000]);
        assert_eq!(result.subtotal_minor, 15_000);
        assert_eq!(result.discount_minor, 1_500);
        assert_eq!(result.taxable_minor, 13_500);
        assert_eq!(result.tax_minor, 2_025);
        assert_eq!(result.total_minor, 15_525);
    }

    #[test]
    fn rounds_fractional_quantities_to_the_nearest_minor_unit() {
        let result = calculate_invoice_totals(&[line(500, 101)], 0, 0).unwrap();
        assert_eq!(result.line_totals_minor, vec![51]);
    }

    #[test]
    fn rejects_invalid_rates_and_zero_quantities() {
        assert!(calculate_invoice_totals(&[line(1_000, 100)], 10_001, 0).is_err());
        assert!(calculate_invoice_totals(&[line(0, 100)], 0, 0).is_err());
    }

    #[test]
    fn rejects_oversized_invoices_and_handles_empty_invoices() {
        let too_many = vec![line(1_000, 1); MAX_ITEMS + 1];
        assert!(calculate_invoice_totals(&too_many, 0, 0).is_err());
        let empty = calculate_invoice_totals(&[], 0, 1_500).unwrap();
        assert_eq!(empty.total_minor, 0);
    }
}
