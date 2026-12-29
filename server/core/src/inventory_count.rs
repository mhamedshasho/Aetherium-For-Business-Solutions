//! Inventory count variance and adjustment validation.
//!
//! The authoritative costing engine must supply the variance value. This
//! module never estimates a shortage/surplus value from an average unit price.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryCountLine {
    pub count_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub book_quantity: u64,
    pub counted_quantity: u64,
    /// Absolute variance value, calculated by the configured costing engine.
    pub variance_value_minor: u64,
    pub reason_code: String,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdjustmentDirection {
    Increase,
    Decrease,
    NoChange,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryAdjustment {
    pub count_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub direction: AdjustmentDirection,
    pub quantity_delta: i128,
    pub value_delta_minor: i128,
    pub reason_code: String,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryCountError {
    MissingIdentity,
    MissingReason,
    QuantityOverflow,
    ValueOverflow,
    NonZeroValueWithoutQuantityVariance,
}

/// Converts a reviewed count line into an explicit, signed adjustment.
/// Positive values increase inventory; negative values decrease it.
/// Approval and posting remain separate server-authorized operations.
pub fn build_inventory_adjustment(
    line: &InventoryCountLine,
) -> Result<InventoryAdjustment, InventoryCountError> {
    if line.count_id.trim().is_empty()
        || line.product_id.trim().is_empty()
        || line.warehouse_id.trim().is_empty()
    {
        return Err(InventoryCountError::MissingIdentity);
    }
    if line.reason_code.trim().is_empty() {
        return Err(InventoryCountError::MissingReason);
    }

    let quantity_delta = i128::from(line.counted_quantity)
        .checked_sub(i128::from(line.book_quantity))
        .ok_or(InventoryCountError::QuantityOverflow)?;

    if quantity_delta == 0 && line.variance_value_minor != 0 {
        return Err(InventoryCountError::NonZeroValueWithoutQuantityVariance);
    }

    let signed_value = i128::from(line.variance_value_minor);
    let (direction, value_delta_minor) = match quantity_delta.cmp(&0) {
        std::cmp::Ordering::Greater => (AdjustmentDirection::Increase, signed_value),
        std::cmp::Ordering::Less => (AdjustmentDirection::Decrease, -signed_value),
        std::cmp::Ordering::Equal => (AdjustmentDirection::NoChange, 0),
    };

    Ok(InventoryAdjustment {
        count_id: line.count_id.clone(),
        product_id: line.product_id.clone(),
        warehouse_id: line.warehouse_id.clone(),
        direction,
        quantity_delta,
        value_delta_minor,
        reason_code: line.reason_code.clone(),
        requires_approval: line.requires_approval,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(book: u64, counted: u64, value: u64) -> InventoryCountLine {
        InventoryCountLine {
            count_id: "COUNT-1".into(),
            product_id: "SKU-1".into(),
            warehouse_id: "MAIN".into(),
            book_quantity: book,
            counted_quantity: counted,
            variance_value_minor: value,
            reason_code: "COUNT_VARIANCE".into(),
            requires_approval: true,
        }
    }

    #[test]
    fn shortage_creates_negative_quantity_and_value() {
        let adjustment = build_inventory_adjustment(&line(10, 8, 450)).unwrap();
        assert_eq!(adjustment.direction, AdjustmentDirection::Decrease);
        assert_eq!(adjustment.quantity_delta, -2);
        assert_eq!(adjustment.value_delta_minor, -450);
        assert!(adjustment.requires_approval);
    }

    #[test]
    fn surplus_creates_positive_quantity_and_value() {
        let adjustment = build_inventory_adjustment(&line(8, 10, 500)).unwrap();
        assert_eq!(adjustment.direction, AdjustmentDirection::Increase);
        assert_eq!(adjustment.quantity_delta, 2);
        assert_eq!(adjustment.value_delta_minor, 500);
    }

    #[test]
    fn equal_count_has_no_adjustment() {
        let adjustment = build_inventory_adjustment(&line(8, 8, 0)).unwrap();
        assert_eq!(adjustment.direction, AdjustmentDirection::NoChange);
        assert_eq!(adjustment.quantity_delta, 0);
        assert_eq!(adjustment.value_delta_minor, 0);
    }

    #[test]
    fn rejects_value_variance_without_quantity_variance() {
        assert_eq!(
            build_inventory_adjustment(&line(8, 8, 1)),
            Err(InventoryCountError::NonZeroValueWithoutQuantityVariance)
        );
    }

    #[test]
    fn requires_a_reason_code() {
        let mut value = line(8, 7, 100);
        value.reason_code.clear();
        assert_eq!(build_inventory_adjustment(&value), Err(InventoryCountError::MissingReason));
    }

    #[test]
    fn rejects_missing_identity() {
        let mut value = line(8, 7, 100);
        value.warehouse_id.clear();
        assert_eq!(build_inventory_adjustment(&value), Err(InventoryCountError::MissingIdentity));
    }
}
