use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InventoryMovementType {
    Receipt,
    Sale,
    CustomerReturn,
    Transfer,
    AdjustmentIn,
    AdjustmentOut,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventoryMovement {
    pub movement_id: String,
    pub idempotency_key: String,
    pub product_id: String,
    pub movement_type: InventoryMovementType,
    pub quantity: u64,
    pub from_warehouse_id: Option<String>,
    pub to_warehouse_id: Option<String>,
    /// Required for serialized products; one unique serial per physical unit.
    pub serial_numbers: Vec<String>,
    /// Optional cost in minor currency units. Currency and valuation policy belong to the posting layer.
    pub unit_cost_minor: Option<u64>,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventoryBalanceLine {
    pub product_id: String,
    pub warehouse_id: String,
    pub quantity: u64,
    pub serialized_units: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InventorySnapshot {
    pub movement_count: usize,
    pub balances: Vec<InventoryBalanceLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct StockKey {
    product_id: String,
    warehouse_id: String,
}

fn required(value: &Option<String>, field: &str) -> Result<String, String> {
    let value = value.as_deref().unwrap_or("").trim();
    if value.is_empty() {
        return Err(format!("{} is required for this movement", field));
    }
    Ok(value.to_string())
}

fn validate_shape(movement: &InventoryMovement) -> Result<(), String> {
    if movement.movement_id.trim().is_empty()
        || movement.idempotency_key.trim().is_empty()
        || movement.product_id.trim().is_empty()
        || movement.quantity == 0
    {
        return Err("Movement ID, idempotency key, product ID, and positive quantity are required".into());
    }
    let mut serials = HashSet::new();
    for serial in &movement.serial_numbers {
        let normalized = serial.trim().to_ascii_uppercase();
        if normalized.is_empty() || !serials.insert(normalized) {
            return Err("Serial numbers must be non-empty and unique within a movement".into());
        }
    }
    if !movement.serial_numbers.is_empty() && movement.serial_numbers.len() as u64 != movement.quantity {
        return Err("Serialized movement quantity must equal the number of serial numbers".into());
    }
    match movement.movement_type {
        InventoryMovementType::Receipt | InventoryMovementType::CustomerReturn | InventoryMovementType::AdjustmentIn => {
            required(&movement.to_warehouse_id, "Destination warehouse")?;
            if movement.from_warehouse_id.as_deref().is_some_and(|v| !v.trim().is_empty()) {
                return Err("This movement type must not specify a source warehouse".into());
            }
        }
        InventoryMovementType::Sale | InventoryMovementType::AdjustmentOut => {
            required(&movement.from_warehouse_id, "Source warehouse")?;
            if movement.to_warehouse_id.as_deref().is_some_and(|v| !v.trim().is_empty()) {
                return Err("This movement type must not specify a destination warehouse".into());
            }
        }
        InventoryMovementType::Transfer => {
            let from = required(&movement.from_warehouse_id, "Source warehouse")?;
            let to = required(&movement.to_warehouse_id, "Destination warehouse")?;
            if from == to {
                return Err("Transfer source and destination must be different warehouses".into());
            }
        }
    }
    Ok(())
}

/// Replays append-only movement events. This is a deterministic validation/calculation
/// foundation, not durable storage or a concurrent transaction processor.
pub fn calculate_inventory_snapshot(movements: &[InventoryMovement]) -> Result<InventorySnapshot, String> {
    let mut balances: BTreeMap<StockKey, u64> = BTreeMap::new();
    let mut serial_locations: HashMap<String, (String, String)> = HashMap::new();
    let mut movement_ids = HashSet::new();
    let mut idempotency_keys = HashSet::new();
    let mut product_serialization_mode: HashMap<String, bool> = HashMap::new();

    for movement in movements {
        validate_shape(movement)?;
        if !movement_ids.insert(movement.movement_id.trim().to_string()) {
            return Err(format!("Duplicate inventory movement ID: {}", movement.movement_id));
        }
        if !idempotency_keys.insert(movement.idempotency_key.trim().to_string()) {
            return Err(format!("Duplicate inventory idempotency key: {}", movement.idempotency_key));
        }

        let product = movement.product_id.trim().to_string();
        let source = movement.from_warehouse_id.as_deref().map(str::trim).filter(|v| !v.is_empty());
        let destination = movement.to_warehouse_id.as_deref().map(str::trim).filter(|v| !v.is_empty());
        let serialized = !movement.serial_numbers.is_empty();
        if let Some(previous_mode) = product_serialization_mode.insert(product.clone(), serialized) {
            if previous_mode != serialized {
                return Err(format!("Product {} cannot mix serialized and bulk inventory movements", product));
            }
        }

        if serialized {
            for serial in &movement.serial_numbers {
                let serial = serial.trim().to_ascii_uppercase();
                match movement.movement_type {
                    InventoryMovementType::Receipt | InventoryMovementType::CustomerReturn | InventoryMovementType::AdjustmentIn => {
                        if serial_locations.contains_key(&serial) {
                            return Err(format!("Serial {} already exists in available inventory", serial));
                        }
                        serial_locations.insert(serial, (product.clone(), destination.unwrap().to_string()));
                    }
                    InventoryMovementType::Sale | InventoryMovementType::AdjustmentOut => {
                        let location = serial_locations.get(&serial)
                            .ok_or_else(|| format!("Serial {} is not currently in stock", serial))?;
                        if location.0 != product || Some(location.1.as_str()) != source {
                            return Err(format!("Serial {} is not available in the specified product and warehouse", serial));
                        }
                        serial_locations.remove(&serial);
                    }
                    InventoryMovementType::Transfer => {
                        let location = serial_locations.get(&serial)
                            .ok_or_else(|| format!("Serial {} is not currently in stock", serial))?;
                        if location.0 != product || Some(location.1.as_str()) != source {
                            return Err(format!("Serial {} is not available in the transfer source warehouse", serial));
                        }
                        serial_locations.insert(serial, (product.clone(), destination.unwrap().to_string()));
                    }
                }
            }
        }

        match movement.movement_type {
            InventoryMovementType::Receipt | InventoryMovementType::CustomerReturn | InventoryMovementType::AdjustmentIn => {
                let key = StockKey { product_id: product, warehouse_id: destination.unwrap().to_string() };
                let current = balances.entry(key).or_default();
                *current = current.checked_add(movement.quantity).ok_or("Inventory quantity overflow")?;
            }
            InventoryMovementType::Sale | InventoryMovementType::AdjustmentOut => {
                let key = StockKey { product_id: product, warehouse_id: source.unwrap().to_string() };
                let current = balances.entry(key.clone()).or_default();
                *current = current.checked_sub(movement.quantity).ok_or_else(|| format!("Insufficient stock for product {} in warehouse {}", movement.product_id, key.warehouse_id))?;
            }
            InventoryMovementType::Transfer => {
                let from = StockKey { product_id: product.clone(), warehouse_id: source.unwrap().to_string() };
                let to = StockKey { product_id: product, warehouse_id: destination.unwrap().to_string() };
                let current = balances.entry(from.clone()).or_default();
                *current = current.checked_sub(movement.quantity).ok_or_else(|| format!("Insufficient stock for transfer from warehouse {}", from.warehouse_id))?;
                let target = balances.entry(to).or_default();
                *target = target.checked_add(movement.quantity).ok_or("Inventory quantity overflow")?;
            }
        }
    }

    let balances = balances.into_iter().map(|(key, quantity)| {
        let serialized_units = serial_locations.values()
            .filter(|(product, warehouse)| product == &key.product_id && warehouse == &key.warehouse_id)
            .count();
        InventoryBalanceLine { product_id: key.product_id, warehouse_id: key.warehouse_id, quantity, serialized_units }
    }).collect();

    Ok(InventorySnapshot { movement_count: movements.len(), balances })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movement(id: &str, kind: InventoryMovementType, qty: u64, from: Option<&str>, to: Option<&str>, serials: &[&str]) -> InventoryMovement {
        InventoryMovement {
            movement_id: id.into(),
            idempotency_key: format!("key-{}", id),
            product_id: "PHONE-X".into(),
            movement_type: kind,
            quantity: qty,
            from_warehouse_id: from.map(str::to_string),
            to_warehouse_id: to.map(str::to_string),
            serial_numbers: serials.iter().map(|s| s.to_string()).collect(),
            unit_cost_minor: Some(125000),
            reference: None,
        }
    }

    #[test]
    fn receives_and_sells_non_serialized_stock() {
        let events = vec![
            movement("M1", InventoryMovementType::Receipt, 10, None, Some("WH-A"), &[]),
            movement("M2", InventoryMovementType::Sale, 3, Some("WH-A"), None, &[]),
        ];
        let result = calculate_inventory_snapshot(&events).unwrap();
        assert_eq!(result.balances[0].quantity, 7);
    }

    #[test]
    fn transfers_stock_between_warehouses() {
        let events = vec![
            movement("M1", InventoryMovementType::Receipt, 8, None, Some("WH-A"), &[]),
            movement("M2", InventoryMovementType::Transfer, 5, Some("WH-A"), Some("WH-B"), &[]),
        ];
        let result = calculate_inventory_snapshot(&events).unwrap();
        assert_eq!(result.balances.iter().find(|b| b.warehouse_id == "WH-A").unwrap().quantity, 3);
        assert_eq!(result.balances.iter().find(|b| b.warehouse_id == "WH-B").unwrap().quantity, 5);
    }

    #[test]
    fn prevents_negative_stock_and_duplicate_events() {
        let events = vec![movement("M1", InventoryMovementType::Sale, 1, Some("WH-A"), None, &[])];
        assert!(calculate_inventory_snapshot(&events).unwrap_err().contains("Insufficient stock"));
        let event = movement("M2", InventoryMovementType::Receipt, 1, None, Some("WH-A"), &[]);
        assert!(calculate_inventory_snapshot(&[event.clone(), event]).unwrap_err().contains("Duplicate inventory movement ID"));
    }

    #[test]
    fn prevents_duplicate_serials_and_double_sale() {
        let receive = movement("M1", InventoryMovementType::Receipt, 1, None, Some("WH-A"), &["IMEI-1"]);
        let duplicate = movement("M2", InventoryMovementType::Receipt, 1, None, Some("WH-A"), &["imei-1"]);
        assert!(calculate_inventory_snapshot(&[receive.clone(), duplicate]).unwrap_err().contains("already exists"));
        let sale = movement("M3", InventoryMovementType::Sale, 1, Some("WH-A"), None, &["IMEI-1"]);
        let second_sale = movement("M4", InventoryMovementType::Sale, 1, Some("WH-A"), None, &["IMEI-1"]);
        assert!(calculate_inventory_snapshot(&[receive, sale, second_sale]).unwrap_err().contains("not currently in stock"));
    }

    #[test]
    fn transfer_preserves_serial_location_and_return_reintroduces_serial() {
        let events = vec![
            movement("M1", InventoryMovementType::Receipt, 1, None, Some("WH-A"), &["S-1"]),
            movement("M2", InventoryMovementType::Transfer, 1, Some("WH-A"), Some("WH-B"), &["S-1"]),
            movement("M3", InventoryMovementType::Sale, 1, Some("WH-B"), None, &["S-1"]),
            movement("M4", InventoryMovementType::CustomerReturn, 1, None, Some("WH-A"), &["S-1"]),
        ];
        let result = calculate_inventory_snapshot(&events).unwrap();
        assert_eq!(result.balances.iter().map(|b| b.quantity).sum::<u64>(), 1);
        assert_eq!(result.balances.iter().find(|b| b.warehouse_id == "WH-A").unwrap().serialized_units, 1);
    }

    #[test]
    fn rejects_invalid_transfer_and_serial_quantity() {
        let transfer = movement("M1", InventoryMovementType::Transfer, 1, Some("WH-A"), Some("WH-A"), &[]);
        assert!(calculate_inventory_snapshot(&[transfer]).unwrap_err().contains("different warehouses"));
        let bad = movement("M2", InventoryMovementType::Receipt, 2, None, Some("WH-A"), &["S-1"]);
        assert!(calculate_inventory_snapshot(&[bad]).unwrap_err().contains("must equal"));
    }
}
