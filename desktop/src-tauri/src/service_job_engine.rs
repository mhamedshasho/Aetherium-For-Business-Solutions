use serde::{Deserialize, Serialize};
use crate::cashbox_engine::{CashboxEvent, CashboxEventType};
use crate::customer_ledger::{CustomerLedgerEvent, CustomerLedgerEventType};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceJobStatus { Draft, Completed, Cancelled }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceJobLine {
    pub line_id: String,
    pub description: String,
    pub quantity: u64,
    pub unit_price_minor: u64,
    pub unit_cost_minor: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceJobInput {
    pub job_id: String,
    pub idempotency_key: String,
    pub customer_id: String,
    pub employee_id: Option<String>,
    pub currency_code: String,
    pub status: ServiceJobStatus,
    pub lines: Vec<ServiceJobLine>,
    pub paid_minor: u64,
    pub cashbox_id: Option<String>,
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServiceJobResult {
    pub job_id: String,
    pub customer_id: String,
    pub currency_code: String,
    pub revenue_minor: u64,
    pub direct_cost_minor: u64,
    pub gross_contribution_minor: i64,
    pub paid_minor: u64,
    pub receivable_minor: u64,
    pub cashbox_event: Option<CashboxEvent>,
    pub customer_events: Vec<CustomerLedgerEvent>,
}

pub fn calculate_service_job(input: &ServiceJobInput) -> Result<ServiceJobResult, String> {
    for (value, label) in [
        (input.job_id.trim(), "Job ID"),
        (input.idempotency_key.trim(), "Idempotency key"),
        (input.customer_id.trim(), "Customer ID"),
        (input.reference.trim(), "Reference"),
    ] {
        if value.is_empty() { return Err(format!("{} is required", label)); }
    }
    if input.currency_code.len() != 3 || !input.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Service job currency must be a three-letter uppercase code".into());
    }
    if input.status != ServiceJobStatus::Completed {
        return Err("Only completed service jobs can produce financial proposals".into());
    }
    if input.lines.is_empty() { return Err("A service job requires at least one line".into()); }
    let mut seen = std::collections::HashSet::new();
    let mut revenue = 0_u64;
    let mut cost = 0_u64;
    for line in &input.lines {
        if line.line_id.trim().is_empty() || line.description.trim().is_empty() || line.quantity == 0 {
            return Err("Each service line requires an ID, description, and positive quantity".into());
        }
        if !seen.insert(line.line_id.trim().to_string()) {
            return Err(format!("Duplicate service line ID: {}", line.line_id));
        }
        let line_revenue = line.quantity.checked_mul(line.unit_price_minor)
            .ok_or("Service line revenue overflow")?;
        let line_cost = line.quantity.checked_mul(line.unit_cost_minor)
            .ok_or("Service line cost overflow")?;
        revenue = revenue.checked_add(line_revenue).ok_or("Service job revenue overflow")?;
        cost = cost.checked_add(line_cost).ok_or("Service job cost overflow")?;
    }
    if revenue == 0 { return Err("Completed service job revenue must be greater than zero".into()); }
    if input.paid_minor > revenue { return Err("Payment cannot exceed service job revenue".into()); }
    let receivable = revenue - input.paid_minor;
    let contribution = i64::try_from(revenue).map_err(|_| "Service revenue exceeds supported range")?
        .checked_sub(i64::try_from(cost).map_err(|_| "Service cost exceeds supported range")?)
        .ok_or("Service contribution overflow")?;

    let cashbox_event = if input.paid_minor == 0 { None } else {
        let cashbox_id = input.cashbox_id.as_deref().unwrap_or("").trim();
        if cashbox_id.is_empty() { return Err("A cashbox is required when a service payment is received".into()); }
        Some(CashboxEvent {
            event_id: format!("SERVICE:{}:RECEIPT", input.job_id),
            idempotency_key: format!("{}:CASH", input.idempotency_key),
            event_type: CashboxEventType::Receipt,
            cashbox_id: cashbox_id.to_string(),
            destination_cashbox_id: None,
            currency_code: input.currency_code.clone(),
            amount_minor: input.paid_minor,
            reference: input.reference.clone(),
            custodian_id: input.employee_id.clone(),
        })
    };
    let mut customer_events = vec![CustomerLedgerEvent {
        event_id: format!("SERVICE:{}:SALE", input.job_id),
        idempotency_key: format!("{}:SALE", input.idempotency_key),
        customer_id: input.customer_id.clone(),
        currency_code: input.currency_code.clone(),
        event_type: CustomerLedgerEventType::Sale,
        amount_minor: revenue,
        reference: input.reference.clone(),
    }];
    if input.paid_minor > 0 {
        customer_events.push(CustomerLedgerEvent {
            event_id: format!("SERVICE:{}:RECEIPT", input.job_id),
            idempotency_key: format!("{}:RECEIPT", input.idempotency_key),
            customer_id: input.customer_id.clone(),
            currency_code: input.currency_code.clone(),
            event_type: CustomerLedgerEventType::Receipt,
            amount_minor: input.paid_minor,
            reference: input.reference.clone(),
        });
    }
    Ok(ServiceJobResult {
        job_id: input.job_id.clone(),
        customer_id: input.customer_id.clone(),
        currency_code: input.currency_code.clone(),
        revenue_minor: revenue,
        direct_cost_minor: cost,
        gross_contribution_minor: contribution,
        paid_minor: input.paid_minor,
        receivable_minor: receivable,
        cashbox_event,
        customer_events,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> ServiceJobInput {
        ServiceJobInput {
            job_id: "JOB-100".into(), idempotency_key: "JOB-KEY".into(),
            customer_id: "CUS-1".into(), employee_id: Some("EMP-2".into()),
            currency_code: "USD".into(), status: ServiceJobStatus::Completed,
            lines: vec![
                ServiceJobLine { line_id: "L1".into(), description: "Screen repair service".into(),
                    quantity: 2, unit_price_minor: 5000, unit_cost_minor: 1800 },
                ServiceJobLine { line_id: "L2".into(), description: "Diagnostics".into(),
                    quantity: 1, unit_price_minor: 2000, unit_cost_minor: 500 },
            ],
            paid_minor: 6000, cashbox_id: Some("MAIN".into()), reference: "SRV-100".into(),
        }
    }
    #[test]
    fn calculates_service_revenue_cost_and_receivable() {
        let result = calculate_service_job(&sample()).unwrap();
        assert_eq!(result.revenue_minor, 12_000);
        assert_eq!(result.direct_cost_minor, 4_100);
        assert_eq!(result.gross_contribution_minor, 7_900);
        assert_eq!(result.paid_minor, 6_000);
        assert_eq!(result.receivable_minor, 6_000);
        assert_eq!(result.customer_events.len(), 2);
        assert_eq!(result.cashbox_event.unwrap().amount_minor, 6_000);
    }
    #[test]
    fn supports_credit_service_job_without_cashbox() {
        let mut input = sample();
        input.paid_minor = 0;
        input.cashbox_id = None;
        let result = calculate_service_job(&input).unwrap();
        assert_eq!(result.receivable_minor, result.revenue_minor);
        assert!(result.cashbox_event.is_none());
        assert_eq!(result.customer_events.len(), 1);
    }
    #[test]
    fn rejects_unfinished_jobs_and_overpayment() {
        let mut input = sample();
        input.status = ServiceJobStatus::Draft;
        assert!(calculate_service_job(&input).is_err());
        input.status = ServiceJobStatus::Completed;
        input.paid_minor = 12_001;
        assert!(calculate_service_job(&input).is_err());
    }
    #[test]
    fn rejects_duplicate_lines_and_overflow() {
        let mut input = sample();
        input.lines[1].line_id = input.lines[0].line_id.clone();
        assert!(calculate_service_job(&input).is_err());
        input = sample();
        input.lines[0].quantity = u64::MAX;
        input.lines[0].unit_price_minor = 2;
        assert!(calculate_service_job(&input).is_err());
    }
    #[test]
    fn requires_cashbox_for_received_payment() {
        let mut input = sample();
        input.cashbox_id = None;
        assert!(calculate_service_job(&input).unwrap_err().contains("cashbox"));
    }
}
