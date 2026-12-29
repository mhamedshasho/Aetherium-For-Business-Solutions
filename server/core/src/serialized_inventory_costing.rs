//! Specific-identification cost allocation for serialized inventory.
//!
//! The caller supplies authoritative unit records loaded under a locked,
//! tenant-scoped transaction. This module never invents or changes unit cost.

use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerializedUnitCost {
    pub serial: String,
    pub product_id: String,
    pub warehouse_id: String,
    pub unit_cost_minor: u64,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerializedIssueAllocation {
    pub serials: Vec<String>,
    pub product_id: String,
    pub source_warehouse_id: String,
    pub quantity: u64,
    pub total_cost_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SerializedCostError {
    EmptyIdentity,
    EmptySerial { index: usize },
    DuplicateRequestedSerial,
    DuplicateStoredSerial,
    UnitNotFound { serial: String },
    UnitUnavailable { serial: String },
    ProductMismatch { serial: String },
    WarehouseMismatch { serial: String },
    ArithmeticOverflow,
}

/// Allocates exact persisted unit costs to a serialized issue.
/// A serial can occur only once in the request and must be available in the
/// requested product and source warehouse. The caller must atomically mark
/// those exact units unavailable and persist this allocation with the issue.
pub fn allocate_serialized_issue(
    product_id: &str,
    source_warehouse_id: &str,
    requested_serials: &[String],
    units: &[SerializedUnitCost],
) -> Result<SerializedIssueAllocation, SerializedCostError> {
    if product_id.trim().is_empty() || source_warehouse_id.trim().is_empty() || requested_serials.is_empty() {
        return Err(SerializedCostError::EmptyIdentity);
    }

    let mut stored = std::collections::BTreeMap::new();
    for (index, unit) in units.iter().enumerate() {
        if unit.serial.trim().is_empty() || unit.product_id.trim().is_empty() || unit.warehouse_id.trim().is_empty() {
            return Err(SerializedCostError::EmptySerial { index });
        }
        let key = unit.serial.to_ascii_lowercase();
        if stored.insert(key, unit).is_some() {
            return Err(SerializedCostError::DuplicateStoredSerial);
        }
    }

    let mut requested = BTreeSet::new();
    let mut total_cost_minor = 0_u64;
    for serial in requested_serials {
        if serial.trim().is_empty() {
            return Err(SerializedCostError::EmptyIdentity);
        }
        let key = serial.to_ascii_lowercase();
        if !requested.insert(key.clone()) {
            return Err(SerializedCostError::DuplicateRequestedSerial);
        }
        let unit = stored.get(&key).ok_or_else(|| SerializedCostError::UnitNotFound { serial: serial.clone() })?;
        if !unit.available {
            return Err(SerializedCostError::UnitUnavailable { serial: serial.clone() });
        }
        if unit.product_id != product_id {
            return Err(SerializedCostError::ProductMismatch { serial: serial.clone() });
        }
        if unit.warehouse_id != source_warehouse_id {
            return Err(SerializedCostError::WarehouseMismatch { serial: serial.clone() });
        }
        total_cost_minor = total_cost_minor.checked_add(unit.unit_cost_minor)
            .ok_or(SerializedCostError::ArithmeticOverflow)?;
    }

    Ok(SerializedIssueAllocation {
        serials: requested_serials.to_vec(),
        product_id: product_id.to_owned(),
        source_warehouse_id: source_warehouse_id.to_owned(),
        quantity: requested_serials.len() as u64,
        total_cost_minor,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units() -> Vec<SerializedUnitCost> {
        vec![
            SerializedUnitCost { serial: "IMEI-A".into(), product_id: "phone-x".into(), warehouse_id: "main".into(), unit_cost_minor: 100_000, available: true },
            SerializedUnitCost { serial: "IMEI-B".into(), product_id: "phone-x".into(), warehouse_id: "main".into(), unit_cost_minor: 125_000, available: true },
            SerializedUnitCost { serial: "IMEI-C".into(), product_id: "phone-x".into(), warehouse_id: "branch".into(), unit_cost_minor: 130_000, available: true },
        ]
    }

    #[test]
    fn allocates_exact_unit_costs_by_serial() {
        let allocation = allocate_serialized_issue("phone-x", "main", &vec!["imei-a".into(), "IMEI-B".into()], &units()).unwrap();
        assert_eq!(allocation.quantity, 2);
        assert_eq!(allocation.total_cost_minor, 225_000);
    }

    #[test]
    fn rejects_duplicate_serial_even_with_different_case() {
        let result = allocate_serialized_issue("phone-x", "main", &vec!["IMEI-A".into(), "imei-a".into()], &units());
        assert_eq!(result, Err(SerializedCostError::DuplicateRequestedSerial));
    }

    #[test]
    fn rejects_serial_from_another_warehouse() {
        let result = allocate_serialized_issue("phone-x", "main", &vec!["IMEI-C".into()], &units());
        assert_eq!(result, Err(SerializedCostError::WarehouseMismatch { serial: "IMEI-C".into() }));
    }

    #[test]
    fn rejects_already_issued_unit() {
        let mut records = units();
        records[0].available = false;
        let result = allocate_serialized_issue("phone-x", "main", &vec!["IMEI-A".into()], &records);
        assert_eq!(result, Err(SerializedCostError::UnitUnavailable { serial: "IMEI-A".into() }));
    }

    #[test]
    fn rejects_duplicate_serial_in_storage() {
        let mut records = units();
        records.push(records[0].clone());
        let result = allocate_serialized_issue("phone-x", "main", &vec!["IMEI-A".into()], &records);
        assert_eq!(result, Err(SerializedCostError::DuplicateStoredSerial));
    }
}
