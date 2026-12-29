use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PurchaseCostLine {
    pub line_id: String,
    pub variant_id: String,
    pub quantity: u64,
    pub unit_purchase_cost_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LandedCostAllocationInput {
    pub currency_code: String,
    pub lines: Vec<PurchaseCostLine>,
    pub additional_cost_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LandedCostLineResult {
    pub line_id: String,
    pub variant_id: String,
    pub quantity: u64,
    pub base_cost_minor: u64,
    pub allocated_additional_cost_minor: u64,
    pub landed_cost_total_minor: u64,
    pub landed_unit_cost_floor_minor: u64,
    pub unit_cost_remainder_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LandedCostAllocationResult {
    pub currency_code: String,
    pub base_total_minor: u64,
    pub additional_cost_minor: u64,
    pub landed_total_minor: u64,
    pub lines: Vec<LandedCostLineResult>,
}

pub fn allocate_landed_cost(input: &LandedCostAllocationInput) -> Result<LandedCostAllocationResult, String> {
    if input.currency_code.len() != 3 || !input.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Currency code must be a three-letter uppercase ISO-style code".into());
    }
    if input.lines.is_empty() {
        return Err("At least one purchase line is required".into());
    }

    let mut ids = std::collections::HashSet::new();
    let mut weights = Vec::with_capacity(input.lines.len());
    let mut base_total = 0u64;
    for line in &input.lines {
        if line.line_id.trim().is_empty() || line.variant_id.trim().is_empty()
            || line.quantity == 0 || !ids.insert(line.line_id.trim().to_string()) {
            return Err("Purchase lines require unique IDs, variant IDs, and positive quantities".into());
        }
        let base = line.quantity.checked_mul(line.unit_purchase_cost_minor)
            .ok_or_else(|| format!("Base cost overflow for line {}", line.line_id))?;
        if base == 0 {
            return Err(format!("Line {} must have a positive extended purchase value", line.line_id));
        }
        base_total = base_total.checked_add(base).ok_or("Purchase base total overflow")?;
        weights.push(base);
    }

    if input.additional_cost_minor > 0 && base_total == 0 {
        return Err("Cannot allocate additional costs over a zero-value purchase".into());
    }

    let mut allocations = Vec::with_capacity(input.lines.len());
    let mut allocated_total = 0u64;
    let mut remainders = Vec::with_capacity(input.lines.len());

    for (index, line) in input.lines.iter().enumerate() {
        let numerator = (input.additional_cost_minor as u128) * (weights[index] as u128);
        let denominator = base_total as u128;
        let share = (numerator / denominator) as u64;
        let remainder = numerator % denominator;
        allocated_total = allocated_total.checked_add(share).ok_or("Allocated cost overflow")?;
        allocations.push(share);
        remainders.push((index, remainder));
        let _ = line;
    }

    // Distribute rounding residuals by descending fractional remainder, stable by input order.
    let residual = input.additional_cost_minor.checked_sub(allocated_total)
        .ok_or("Allocated cost exceeded the additional cost")?;
    remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if residual as usize > remainders.len() {
        return Err("Landed cost rounding residual is unexpectedly large".into());
    }
    for (index, _) in remainders.iter().take(residual as usize) {
        allocations[*index] = allocations[*index].checked_add(1).ok_or("Allocation overflow")?;
    }

    let mut results = Vec::with_capacity(input.lines.len());
    for (index, line) in input.lines.iter().enumerate() {
        let base = weights[index];
        let landed = base.checked_add(allocations[index]).ok_or("Landed line cost overflow")?;
        results.push(LandedCostLineResult {
            line_id: line.line_id.clone(),
            variant_id: line.variant_id.clone(),
            quantity: line.quantity,
            base_cost_minor: base,
            allocated_additional_cost_minor: allocations[index],
            landed_cost_total_minor: landed,
            landed_unit_cost_floor_minor: landed / line.quantity,
            unit_cost_remainder_minor: landed % line.quantity,
        });
    }

    let landed_total = base_total.checked_add(input.additional_cost_minor).ok_or("Landed total overflow")?;
    Ok(LandedCostAllocationResult {
        currency_code: input.currency_code.clone(),
        base_total_minor: base_total,
        additional_cost_minor: input.additional_cost_minor,
        landed_total_minor: landed_total,
        lines: results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> LandedCostAllocationInput {
        LandedCostAllocationInput {
            currency_code: "USD".into(),
            lines: vec![
                PurchaseCostLine { line_id: "L1".into(), variant_id: "V1".into(), quantity: 2, unit_purchase_cost_minor: 10000 },
                PurchaseCostLine { line_id: "L2".into(), variant_id: "V2".into(), quantity: 1, unit_purchase_cost_minor: 20000 },
            ],
            additional_cost_minor: 9000,
        }
    }

    #[test]
    fn allocates_additional_cost_proportionally_by_purchase_value() {
        let result = allocate_landed_cost(&input()).unwrap();
        assert_eq!(result.base_total_minor, 40000);
        assert_eq!(result.additional_cost_minor, 9000);
        assert_eq!(result.lines[0].allocated_additional_cost_minor, 4500);
        assert_eq!(result.lines[1].allocated_additional_cost_minor, 4500);
        assert_eq!(result.landed_total_minor, 49000);
    }

    #[test]
    fn distributes_rounding_residual_without_losing_minor_units() {
        let mut data = input();
        data.lines = vec![
            PurchaseCostLine { line_id: "A".into(), variant_id: "VA".into(), quantity: 1, unit_purchase_cost_minor: 1 },
            PurchaseCostLine { line_id: "B".into(), variant_id: "VB".into(), quantity: 1, unit_purchase_cost_minor: 1 },
            PurchaseCostLine { line_id: "C".into(), variant_id: "VC".into(), quantity: 1, unit_purchase_cost_minor: 1 },
        ];
        data.additional_cost_minor = 2;
        let result = allocate_landed_cost(&data).unwrap();
        assert_eq!(result.lines.iter().map(|l| l.allocated_additional_cost_minor).sum::<u64>(), 2);
        assert_eq!(result.landed_total_minor, 5);
    }

    #[test]
    fn rejects_invalid_currency_lines_and_overflow() {
        let mut data = input();
        data.currency_code = "usd".into();
        assert!(allocate_landed_cost(&data).is_err());
        data = input();
        data.lines[0].quantity = 0;
        assert!(allocate_landed_cost(&data).is_err());
        data = input();
        data.lines[0].quantity = u64::MAX;
        data.lines[0].unit_purchase_cost_minor = 2;
        assert!(allocate_landed_cost(&data).is_err());
    }

    #[test]
    fn allocation_preserves_total_exactly() {
        let result = allocate_landed_cost(&input()).unwrap();
        assert_eq!(result.lines.iter().map(|l| l.allocated_additional_cost_minor).sum::<u64>(), result.additional_cost_minor);
        assert_eq!(result.lines.iter().map(|l| l.landed_cost_total_minor).sum::<u64>(), result.landed_total_minor);
    }
}
