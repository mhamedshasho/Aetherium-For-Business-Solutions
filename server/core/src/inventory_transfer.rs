//! Cost-preserving warehouse transfer primitives.
//!
//! These pure rules do not persist stock. Production adapters must lock both
//! warehouse balances and append both movement legs atomically.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferRequest {
    pub transfer_id: String,
    pub product_id: String,
    pub source_warehouse_id: String,
    pub destination_warehouse_id: String,
    pub quantity: u64,
    pub cost_minor: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferDirection {
    Outbound,
    Inbound,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferMovement {
    pub transfer_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub direction: TransferDirection,
    pub quantity: u64,
    pub cost_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferPlan {
    pub outbound: TransferMovement,
    pub inbound: TransferMovement,
    pub total_inventory_value_change_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    MissingIdentity,
    SameWarehouse,
    ZeroQuantity,
}

/// Builds balanced source/destination movement legs at the same carried cost.
/// A transfer changes location, not total inventory value, and creates no
/// revenue, expense, gain, or loss by itself.
pub fn build_transfer_plan(request: &TransferRequest) -> Result<TransferPlan, TransferError> {
    if request.transfer_id.trim().is_empty()
        || request.product_id.trim().is_empty()
        || request.source_warehouse_id.trim().is_empty()
        || request.destination_warehouse_id.trim().is_empty()
    {
        return Err(TransferError::MissingIdentity);
    }
    if request.source_warehouse_id == request.destination_warehouse_id {
        return Err(TransferError::SameWarehouse);
    }
    if request.quantity == 0 {
        return Err(TransferError::ZeroQuantity);
    }

    let outbound = TransferMovement {
        transfer_id: request.transfer_id.clone(),
        product_id: request.product_id.clone(),
        warehouse_id: request.source_warehouse_id.clone(),
        direction: TransferDirection::Outbound,
        quantity: request.quantity,
        cost_minor: request.cost_minor,
    };
    let inbound = TransferMovement {
        transfer_id: request.transfer_id.clone(),
        product_id: request.product_id.clone(),
        warehouse_id: request.destination_warehouse_id.clone(),
        direction: TransferDirection::Inbound,
        quantity: request.quantity,
        cost_minor: request.cost_minor,
    };

    Ok(TransferPlan {
        outbound,
        inbound,
        total_inventory_value_change_minor: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> TransferRequest {
        TransferRequest {
            transfer_id: "TR-100".into(),
            product_id: "SKU-1".into(),
            source_warehouse_id: "MAIN".into(),
            destination_warehouse_id: "BRANCH".into(),
            quantity: 4,
            cost_minor: 275_000,
        }
    }

    #[test]
    fn transfer_preserves_quantity_and_exact_cost() {
        let plan = build_transfer_plan(&request()).unwrap();
        assert_eq!(plan.outbound.quantity, plan.inbound.quantity);
        assert_eq!(plan.outbound.cost_minor, plan.inbound.cost_minor);
        assert_eq!(plan.total_inventory_value_change_minor, 0);
        assert_eq!(plan.outbound.direction, TransferDirection::Outbound);
        assert_eq!(plan.inbound.direction, TransferDirection::Inbound);
    }

    #[test]
    fn rejects_transfer_to_same_warehouse() {
        let mut value = request();
        value.destination_warehouse_id = value.source_warehouse_id.clone();
        assert_eq!(build_transfer_plan(&value), Err(TransferError::SameWarehouse));
    }

    #[test]
    fn rejects_zero_quantity() {
        let mut value = request();
        value.quantity = 0;
        assert_eq!(build_transfer_plan(&value), Err(TransferError::ZeroQuantity));
    }

    #[test]
    fn rejects_missing_identity() {
        let mut value = request();
        value.transfer_id.clear();
        assert_eq!(build_transfer_plan(&value), Err(TransferError::MissingIdentity));
    }
}
