//! Damage quarantine and disposition workflow state machine.
//!
//! This pure state machine validates transitions only. Production services must
//! enforce permissions, persist immutable events, lock stock records and commit
//! inventory/accounting effects atomically.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageStatus {
    Available,
    Quarantined,
    UnderInspection,
    RepairPending,
    SupplierReturnPending,
    RestockPending,
    WriteOffPending,
    Restocked,
    ReturnedToSupplier,
    WrittenOff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageAction {
    Quarantine,
    BeginInspection,
    SendForRepair,
    RepairCompleted,
    ReturnToSupplier,
    SupplierReturnCompleted,
    ApproveRestock,
    CompleteRestock,
    ReleaseToAvailable,
    RequestWriteOff,
    CompleteWriteOff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageTransition {
    pub tenant_id: String,
    pub unit_or_lot_id: String,
    pub reference_id: String,
    pub reason_code: String,
    pub from: DamageStatus,
    pub to: DamageStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamageWorkflowError {
    MissingIdentity,
    MissingReason,
    InvalidTransition,
    TerminalState,
}

pub fn transition_damage_status(
    tenant_id: &str,
    unit_or_lot_id: &str,
    reference_id: &str,
    reason_code: &str,
    current: DamageStatus,
    action: DamageAction,
) -> Result<DamageTransition, DamageWorkflowError> {
    if [tenant_id, unit_or_lot_id, reference_id].iter().any(|v| v.trim().is_empty()) {
        return Err(DamageWorkflowError::MissingIdentity);
    }
    if reason_code.trim().is_empty() {
        return Err(DamageWorkflowError::MissingReason);
    }

    let next = match (current, action) {
        (DamageStatus::Available, DamageAction::Quarantine) => DamageStatus::Quarantined,
        (DamageStatus::Quarantined, DamageAction::BeginInspection) => DamageStatus::UnderInspection,
        (DamageStatus::UnderInspection, DamageAction::SendForRepair) => DamageStatus::RepairPending,
        (DamageStatus::RepairPending, DamageAction::RepairCompleted) => DamageStatus::UnderInspection,
        (DamageStatus::UnderInspection, DamageAction::ReturnToSupplier) => DamageStatus::SupplierReturnPending,
        (DamageStatus::SupplierReturnPending, DamageAction::SupplierReturnCompleted) => DamageStatus::ReturnedToSupplier,
        (DamageStatus::UnderInspection, DamageAction::ApproveRestock) => DamageStatus::RestockPending,
        (DamageStatus::RestockPending, DamageAction::CompleteRestock) => DamageStatus::Restocked,
        (DamageStatus::Restocked, DamageAction::ReleaseToAvailable) => DamageStatus::Available,
        (DamageStatus::UnderInspection, DamageAction::RequestWriteOff) => DamageStatus::WriteOffPending,
        (DamageStatus::WriteOffPending, DamageAction::CompleteWriteOff) => DamageStatus::WrittenOff,
        (DamageStatus::ReturnedToSupplier | DamageStatus::WrittenOff, _) => {
            return Err(DamageWorkflowError::TerminalState);
        }
        _ => return Err(DamageWorkflowError::InvalidTransition),
    };

    Ok(DamageTransition {
        tenant_id: tenant_id.trim().to_owned(),
        unit_or_lot_id: unit_or_lot_id.trim().to_owned(),
        reference_id: reference_id.trim().to_owned(),
        reason_code: reason_code.trim().to_owned(),
        from: current,
        to: next,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(status: DamageStatus, action: DamageAction) -> Result<DamageTransition, DamageWorkflowError> {
        transition_damage_status("tenant-1", "IMEI-1", "CASE-1", "DAMAGED", status, action)
    }

    #[test]
    fn requires_quarantine_before_inspection() {
        assert_eq!(apply(DamageStatus::Available, DamageAction::BeginInspection), Err(DamageWorkflowError::InvalidTransition));
        assert_eq!(apply(DamageStatus::Available, DamageAction::Quarantine).unwrap().to, DamageStatus::Quarantined);
    }

    #[test]
    fn inspection_can_route_to_repair_and_return_to_inspection() {
        assert_eq!(apply(DamageStatus::UnderInspection, DamageAction::SendForRepair).unwrap().to, DamageStatus::RepairPending);
        assert_eq!(apply(DamageStatus::RepairPending, DamageAction::RepairCompleted).unwrap().to, DamageStatus::UnderInspection);
    }

    #[test]
    fn inspection_can_request_supplier_return() {
        assert_eq!(apply(DamageStatus::UnderInspection, DamageAction::ReturnToSupplier).unwrap().to, DamageStatus::SupplierReturnPending);
        assert_eq!(apply(DamageStatus::SupplierReturnPending, DamageAction::SupplierReturnCompleted).unwrap().to, DamageStatus::ReturnedToSupplier);
    }

    #[test]
    fn restock_requires_approval_then_completion() {
        assert_eq!(apply(DamageStatus::UnderInspection, DamageAction::ApproveRestock).unwrap().to, DamageStatus::RestockPending);
        assert_eq!(apply(DamageStatus::RestockPending, DamageAction::CompleteRestock).unwrap().to, DamageStatus::Restocked);
    }

    #[test]
    fn restocked_units_require_explicit_release_before_becoming_available() {
        assert_eq!(apply(DamageStatus::Restocked, DamageAction::Quarantine), Err(DamageWorkflowError::InvalidTransition));
        assert_eq!(apply(DamageStatus::Restocked, DamageAction::ReleaseToAvailable).unwrap().to, DamageStatus::Available);
    }

    #[test]
    fn write_off_requires_separate_request_and_completion() {
        assert_eq!(apply(DamageStatus::UnderInspection, DamageAction::RequestWriteOff).unwrap().to, DamageStatus::WriteOffPending);
        assert_eq!(apply(DamageStatus::WriteOffPending, DamageAction::CompleteWriteOff).unwrap().to, DamageStatus::WrittenOff);
    }

    #[test]
    fn terminal_states_cannot_be_reused() {
        assert_eq!(apply(DamageStatus::WrittenOff, DamageAction::Quarantine), Err(DamageWorkflowError::TerminalState));
    }

    #[test]
    fn reason_and_identity_are_mandatory() {
        assert_eq!(transition_damage_status("t", "u", "r", " ", DamageStatus::Available, DamageAction::Quarantine), Err(DamageWorkflowError::MissingReason));
        assert_eq!(transition_damage_status(" ", "u", "r", "DAMAGED", DamageStatus::Available, DamageAction::Quarantine), Err(DamageWorkflowError::MissingIdentity));
    }
}
