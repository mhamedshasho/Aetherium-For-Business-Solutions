use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CashboxEventType { OpeningBalance, Receipt, Payment, Transfer, AdjustmentIn, AdjustmentOut }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CashboxEvent {
    pub event_id: String,
    pub idempotency_key: String,
    pub event_type: CashboxEventType,
    pub cashbox_id: String,
    pub destination_cashbox_id: Option<String>,
    pub currency_code: String,
    pub amount_minor: u64,
    pub reference: String,
    pub custodian_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CashboxBalanceLine {
    pub cashbox_id: String,
    pub currency_code: String,
    pub balance_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CashboxSnapshot {
    pub event_count: usize,
    pub balances: Vec<CashboxBalanceLine>,
}

pub fn calculate_cashbox_snapshot(events: &[CashboxEvent]) -> Result<CashboxSnapshot, String> {
    let mut ids=HashSet::new();
    let mut keys=HashSet::new();
    let mut balances:BTreeMap<(String,String),i64>=BTreeMap::new();
    for event in events {
        if event.event_id.trim().is_empty() || event.idempotency_key.trim().is_empty()
            || event.cashbox_id.trim().is_empty() || event.reference.trim().is_empty() || event.amount_minor==0 {
            return Err("Cashbox events require IDs, cashbox, reference, and positive amount".into());
        }
        if event.currency_code.len()!=3 || !event.currency_code.chars().all(|c|c.is_ascii_uppercase()) {
            return Err("Cashbox currency must be a three-letter uppercase code".into());
        }
        if !ids.insert(event.event_id.trim().to_string()) { return Err(format!("Duplicate cashbox event ID: {}",event.event_id)); }
        if !keys.insert(event.idempotency_key.trim().to_string()) { return Err(format!("Duplicate cashbox idempotency key: {}",event.idempotency_key)); }
        let amount=i64::try_from(event.amount_minor).map_err(|_|"Cashbox amount exceeds supported range")?;
        let source_key=(event.cashbox_id.trim().to_string(),event.currency_code.clone());
        match event.event_type {
            CashboxEventType::OpeningBalance | CashboxEventType::Receipt | CashboxEventType::AdjustmentIn => {
                if event.destination_cashbox_id.as_ref().is_some_and(|v|!v.trim().is_empty()) {
                    return Err("Destination cashbox is only valid for a transfer".into());
                }
                let b=balances.entry(source_key).or_default();
                *b=b.checked_add(amount).ok_or("Cashbox balance overflow")?;
            }
            CashboxEventType::Payment | CashboxEventType::AdjustmentOut => {
                if event.destination_cashbox_id.as_ref().is_some_and(|v|!v.trim().is_empty()) {
                    return Err("Destination cashbox is only valid for a transfer".into());
                }
                let b=balances.entry(source_key).or_default();
                *b=b.checked_sub(amount).ok_or("Cashbox balance overflow")?;
                if *b<0 { return Err(format!("Cashbox {} would have a negative balance",event.cashbox_id)); }
            }
            CashboxEventType::Transfer => {
                let destination=event.destination_cashbox_id.as_deref().unwrap_or("").trim();
                if destination.is_empty() || destination==event.cashbox_id.trim() {
                    return Err("Transfer requires a different destination cashbox".into());
                }
                let source=balances.entry(source_key).or_default();
                *source=source.checked_sub(amount).ok_or("Cashbox transfer overflow")?;
                if *source<0 { return Err(format!("Insufficient balance in cashbox {}",event.cashbox_id)); }
                let target=balances.entry((destination.to_string(),event.currency_code.clone())).or_default();
                *target=target.checked_add(amount).ok_or("Cashbox transfer overflow")?;
            }
        }
    }
    Ok(CashboxSnapshot {
        event_count:events.len(),
        balances:balances.into_iter().map(|((cashbox_id,currency_code),balance_minor)|CashboxBalanceLine{cashbox_id,currency_code,balance_minor}).collect()
    })
}

#[cfg(test)]
mod tests {
 use super::*;
 fn e(id:&str,kind:CashboxEventType,box_id:&str,amount:u64)->CashboxEvent {
  CashboxEvent{event_id:id.into(),idempotency_key:format!("K-{id}"),event_type:kind,cashbox_id:box_id.into(),
   destination_cashbox_id:None,currency_code:"USD".into(),amount_minor:amount,reference:format!("R-{id}"),custodian_id:None}
 }
 #[test] fn tracks_receipts_payments_and_transfers(){
  let mut transfer=e("3",CashboxEventType::Transfer,"MAIN",2500);transfer.destination_cashbox_id=Some("BANK".into());
  let s=calculate_cashbox_snapshot(&[e("1",CashboxEventType::OpeningBalance,"MAIN",10000),e("2",CashboxEventType::Payment,"MAIN",2000),transfer]).unwrap();
  assert_eq!(s.balances.iter().find(|b|b.cashbox_id=="MAIN").unwrap().balance_minor,5500);
  assert_eq!(s.balances.iter().find(|b|b.cashbox_id=="BANK").unwrap().balance_minor,2500);
 }
 #[test] fn rejects_negative_balance_and_bad_transfer(){
  assert!(calculate_cashbox_snapshot(&[e("1",CashboxEventType::Payment,"MAIN",100)]).is_err());
  let mut t=e("2",CashboxEventType::Transfer,"MAIN",10);t.destination_cashbox_id=Some("MAIN".into());
  assert!(calculate_cashbox_snapshot(&[t]).is_err());
 }
 #[test] fn rejects_duplicate_ids_and_separates_currency(){
  let a=e("1",CashboxEventType::OpeningBalance,"MAIN",10);
  assert!(calculate_cashbox_snapshot(&[a.clone(),a]).is_err());
  let mut b=e("2",CashboxEventType::OpeningBalance,"MAIN",20);b.currency_code="EUR".into();
  assert_eq!(calculate_cashbox_snapshot(&[e("3",CashboxEventType::OpeningBalance,"MAIN",10),b]).unwrap().balances.len(),2);
 }
}