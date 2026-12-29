use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CustomerLedgerEventType { Sale, Receipt, SalesReturn, RefundPaid }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerLedgerEvent {
    pub event_id: String,
    pub idempotency_key: String,
    pub customer_id: String,
    pub currency_code: String,
    pub event_type: CustomerLedgerEventType,
    pub amount_minor: u64,
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerBalanceLine {
    pub customer_id: String,
    pub currency_code: String,
    /// Positive = customer owes the business; negative = customer credit/advance.
    pub signed_receivable_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomerLedgerSnapshot {
    pub event_count: usize,
    pub balances: Vec<CustomerBalanceLine>,
}

pub fn calculate_customer_ledger(events: &[CustomerLedgerEvent]) -> Result<CustomerLedgerSnapshot, String> {
    let mut ids = HashSet::new();
    let mut keys = HashSet::new();
    let mut balances: BTreeMap<(String, String), i64> = BTreeMap::new();
    for event in events {
        if event.event_id.trim().is_empty() || event.idempotency_key.trim().is_empty()
            || event.customer_id.trim().is_empty() || event.reference.trim().is_empty()
            || event.amount_minor == 0 {
            return Err("Customer events require IDs, customer, reference, and positive amount".into());
        }
        if event.currency_code.len() != 3 || !event.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
            return Err("Customer ledger currency must be a three-letter uppercase code".into());
        }
        if !ids.insert(event.event_id.trim().to_string()) {
            return Err(format!("Duplicate customer event ID: {}", event.event_id));
        }
        if !keys.insert(event.idempotency_key.trim().to_string()) {
            return Err(format!("Duplicate customer idempotency key: {}", event.idempotency_key));
        }
        let amount = i64::try_from(event.amount_minor).map_err(|_| "Customer amount exceeds supported range")?;
        let signed = match event.event_type {
            CustomerLedgerEventType::Sale => amount,
            CustomerLedgerEventType::Receipt | CustomerLedgerEventType::SalesReturn => amount.checked_neg().ok_or("Customer balance sign overflow")?,
            CustomerLedgerEventType::RefundPaid => amount,
        };
        let balance = balances.entry((event.customer_id.trim().to_string(), event.currency_code.clone())).or_default();
        *balance = balance.checked_add(signed).ok_or("Customer balance overflow")?;
    }
    Ok(CustomerLedgerSnapshot {
        event_count: events.len(),
        balances: balances.into_iter().map(|((customer_id, currency_code), signed_receivable_minor)| CustomerBalanceLine {
            customer_id, currency_code, signed_receivable_minor
        }).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(id: &str, kind: CustomerLedgerEventType, amount: u64) -> CustomerLedgerEvent {
        CustomerLedgerEvent { event_id:id.into(), idempotency_key:format!("K-{id}"), customer_id:"C1".into(),
            currency_code:"USD".into(), event_type:kind, amount_minor:amount, reference:format!("R-{id}") }
    }
    #[test]
    fn calculates_receivable_and_customer_credit() {
        let result = calculate_customer_ledger(&[
            e("1",CustomerLedgerEventType::Sale,5000),
            e("2",CustomerLedgerEventType::Receipt,2000),
            e("3",CustomerLedgerEventType::SalesReturn,500),
        ]).unwrap();
        assert_eq!(result.balances[0].signed_receivable_minor,2500);
        let credit = calculate_customer_ledger(&[
            e("4",CustomerLedgerEventType::SalesReturn,1000),
            e("5",CustomerLedgerEventType::RefundPaid,400),
        ]).unwrap();
        assert_eq!(credit.balances[0].signed_receivable_minor,-600);
    }
    #[test]
    fn separates_currencies_and_rejects_duplicates() {
        let mut eur=e("2",CustomerLedgerEventType::Sale,100); eur.currency_code="EUR".into();
        assert_eq!(calculate_customer_ledger(&[e("1",CustomerLedgerEventType::Sale,100),eur]).unwrap().balances.len(),2);
        let a=e("3",CustomerLedgerEventType::Sale,100);
        assert!(calculate_customer_ledger(&[a.clone(),a]).is_err());
    }
}