//! Inventory damage/loss write-off proposal validation.
//!
//! This module creates a proposal only. It does not change stock, approve a
//! write-off, or post a journal. The server must source cost and serialized
//! unit state from authoritative locked records at posting time.

use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryWriteOffRequest {
    pub tenant_id: String,
    pub document_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub quantity: u64,
    /// Exact carrying cost supplied by the authoritative costing engine.
    pub inventory_cost_minor: u64,
    pub reason_code: String,
    pub loss_account_id: String,
    pub inventory_account_id: String,
    /// Empty for bulk stock; one unique serial/IMEI per unit for serialized stock.
    pub serialized_unit_ids: Vec<String>,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryWriteOffProposal {
    pub tenant_id: String,
    pub document_id: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub quantity: u64,
    pub inventory_cost_minor: u64,
    pub reason_code: String,
    pub loss_account_id: String,
    pub inventory_account_id: String,
    pub serialized_unit_ids: Vec<String>,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InventoryWriteOffError {
    MissingIdentity,
    ZeroQuantity,
    ZeroCost,
    MissingReason,
    MissingAccount,
    SerializedQuantityMismatch,
    EmptySerializedUnitId,
    DuplicateSerializedUnitId,
}

pub fn build_write_off_proposal(
    request: &InventoryWriteOffRequest,
) -> Result<InventoryWriteOffProposal, InventoryWriteOffError> {
    if [request.tenant_id.as_str(), request.document_id.as_str(),
        request.product_id.as_str(), request.warehouse_id.as_str()]
        .iter().any(|value| value.trim().is_empty()) {
        return Err(InventoryWriteOffError::MissingIdentity);
    }
    if request.quantity == 0 { return Err(InventoryWriteOffError::ZeroQuantity); }
    if request.inventory_cost_minor == 0 { return Err(InventoryWriteOffError::ZeroCost); }
    if request.reason_code.trim().is_empty() { return Err(InventoryWriteOffError::MissingReason); }
    if request.loss_account_id.trim().is_empty() || request.inventory_account_id.trim().is_empty() {
        return Err(InventoryWriteOffError::MissingAccount);
    }

    if !request.serialized_unit_ids.is_empty() {
        if usize::try_from(request.quantity).ok() != Some(request.serialized_unit_ids.len()) {
            return Err(InventoryWriteOffError::SerializedQuantityMismatch);
        }
        let mut seen = HashSet::with_capacity(request.serialized_unit_ids.len());
        for serial in &request.serialized_unit_ids {
            let normalized = serial.trim().to_lowercase();
            if normalized.is_empty() { return Err(InventoryWriteOffError::EmptySerializedUnitId); }
            if !seen.insert(normalized) { return Err(InventoryWriteOffError::DuplicateSerializedUnitId); }
        }
    }

    Ok(InventoryWriteOffProposal {
        tenant_id: request.tenant_id.clone(),
        document_id: request.document_id.clone(),
        product_id: request.product_id.clone(),
        warehouse_id: request.warehouse_id.clone(),
        quantity: request.quantity,
        inventory_cost_minor: request.inventory_cost_minor,
        reason_code: request.reason_code.trim().to_owned(),
        loss_account_id: request.loss_account_id.clone(),
        inventory_account_id: request.inventory_account_id.clone(),
        serialized_unit_ids: request.serialized_unit_ids.clone(),
        requires_approval: request.requires_approval,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> InventoryWriteOffRequest {
        InventoryWriteOffRequest {
            tenant_id: "tenant-1".into(), document_id: "writeoff-1".into(),
            product_id: "SKU-1".into(), warehouse_id: "MAIN".into(),
            quantity: 2, inventory_cost_minor: 12_500,
            reason_code: "DAMAGED".into(), loss_account_id: "inventory_loss".into(),
            inventory_account_id: "inventory".into(), serialized_unit_ids: vec![],
            requires_approval: true,
        }
    }

    #[test]
    fn creates_bulk_write_off_proposal_without_posting() {
        let proposal = build_write_off_proposal(&request()).unwrap();
        assert_eq!(proposal.quantity, 2);
        assert_eq!(proposal.inventory_cost_minor, 12_500);
        assert!(proposal.requires_approval);
    }

    #[test]
    fn serialized_quantity_must_match_unit_ids() {
        let mut value = request();
        value.serialized_unit_ids = vec!["IMEI-1".into()];
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::SerializedQuantityMismatch));
    }

    #[test]
    fn serialized_unit_ids_are_unique_case_insensitively() {
        let mut value = request();
        value.quantity = 2;
        value.serialized_unit_ids = vec!["IMEI-1".into(), "imei-1".into()];
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::DuplicateSerializedUnitId));
    }

    #[test]
    fn rejects_empty_serialized_unit_id() {
        let mut value = request();
        value.quantity = 1;
        value.serialized_unit_ids = vec!["  ".into()];
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::EmptySerializedUnitId));
    }

    #[test]
    fn rejects_zero_cost_instead_of_estimating() {
        let mut value = request();
        value.inventory_cost_minor = 0;
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::ZeroCost));
    }

    #[test]
    fn requires_reason_and_accounts() {
        let mut value = request();
        value.reason_code.clear();
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::MissingReason));
        value.reason_code = "DAMAGED".into();
        value.loss_account_id.clear();
        assert_eq!(build_write_off_proposal(&value), Err(InventoryWriteOffError::MissingAccount));
    }
}
