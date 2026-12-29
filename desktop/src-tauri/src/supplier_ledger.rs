use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SupplierLedgerEventType {
    Purchase,
    Payment,
    PurchaseReturn,
    SupplierRefund,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierLedgerEvent {
    pub event_id: String,
    pub idempotency_key: String,
    pub supplier_id: String,
    pub currency_code: String,
    pub event_type: SupplierLedgerEventType,
    pub amount_minor: u64,
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierBalanceLine {
    pub supplier_id: String,
    pub currency_code: String,
    /// Positive = amount payable to supplier; negative = supplier advance/credit.
    pub signed_payable_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SupplierLedgerSnapshot {
    pub event_count: usize,
    pub balances: Vec<SupplierBalanceLine>,
}

pub fn calculate_supplier_ledger(events: &[SupplierLedgerEvent]) -> Result<SupplierLedgerSnapshot, String> {
    let mut ids = HashSet::new();
    let mut keys = HashSet::new();
    let mut balances: BTreeMap<(String, String), i64> = BTreeMap::new();

    for event in events {
        if event.event_id.trim().is_empty() || event.idempotency_key.trim().is_empty()
            || event.supplier_id.trim().is_empty() || event.reference.trim().is_empty()
            || event.amount_minor == 0 {
            return Err("Supplier ledger events require IDs, supplier, reference, and positive amount".into());
        }
        if event.currency_code.len() != 3 || !event.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err("Supplier ledger currency must be a three-letter uppercase code".into());
        }
        if !ids.insert(event.event_id.trim().to_string()) {
            return Err(format!("Duplicate supplier ledger event ID: {}", event.event_id));
        }
        if !keys.insert(event.idempotency_key.trim().to_string()) {
            return Err(format!("Duplicate supplier ledger idempotency key: {}", event.idempotency_key));
        }

        let amount = i64::try_from(event.amount_minor)
            .map_err(|_| "Supplier ledger amount exceeds supported signed range")?;
        let signed = match event.event_type {
            SupplierLedgerEventType::Purchase => amount,
            SupplierLedgerEventType::Payment | SupplierLedgerEventType::PurchaseReturn | SupplierLedgerEventType::SupplierRefund => {
                amount.checked_neg().ok_or("Supplier ledger sign overflow")?
            }
        };
        let key = (event.supplier_id.trim().to_string(), event.currency_code.clone());
        let balance = balances.entry(key).or_default();
        *balance = balance.checked_add(signed).ok_or("Supplier balance overflow")?;
    }

    Ok(SupplierLedgerSnapshot {
        event_count: events.len(),
        balances: balances.into_iter().map(|((supplier_id, currency_code), signed_payable_minor)| {
            SupplierBalanceLine { supplier_id, currency_code, signed_payable_minor }
        }).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, kind: SupplierLedgerEventType, amount: u64) -> SupplierLedgerEvent {
        SupplierLedgerEvent {
            event_id: id.into(),
            idempotency_key: format!("key-{}", id),
            supplier_id: "SUP-1".into(),
            currency_code: "USD".into(),
            event_type: kind,
            amount_minor: amount,
            reference: format!("REF-{}", id),
        }
    }

    #[test]
    fn calculates_supplier_payable_and_advance() {
        let events = vec![
            event("E1", SupplierLedgerEventType::Purchase, 50000),
            event("E2", SupplierLedgerEventType::Payment, 20000),
            event("E3", SupplierLedgerEventType::PurchaseReturn, 5000),
        ];
        let result = calculate_supplier_ledger(&events).unwrap();
        assert_eq!(result.balances[0].signed_payable_minor, 25000);

        let advance = calculate_supplier_ledger(&[
            event("E4", SupplierLedgerEventType::Purchase, 10000),
            event("E5", SupplierLedgerEventType::Payment, 15000),
        ]).unwrap();
        assert_eq!(advance.balances[0].signed_payable_minor, -5000);
    }

    #[test]
    fn keeps_currency_balances_separate() {
        let mut eur = event("E2", SupplierLedgerEventType::Purchase, 100);
        eur.currency_code = "EUR".into();
        let result = calculate_supplier_ledger(&[event("E1", SupplierLedgerEventType::Purchase, 200), eur]).unwrap();
        assert_eq!(result.balances.len(), 2);
    }

    #[test]
    fn rejects_duplicate_events_and_invalid_values() {
        let e = event("E1", SupplierLedgerEventType::Purchase, 100);
        assert!(calculate_supplier_ledger(&[e.clone(), e]).unwrap_err().contains("Duplicate supplier ledger event ID"));
        let mut invalid = event("E2", SupplierLedgerEventType::Purchase, 0);
        assert!(calculate_supplier_ledger(&[invalid.clone()]).is_err());
        invalid.amount_minor = u64::MAX;
        assert!(calculate_supplier_ledger(&[invalid]).is_err());
    }
}
