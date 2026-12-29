use serde::{Deserialize, Serialize};
use crate::cashbox_engine::{CashboxEvent, CashboxEventType};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayrollInput {
    pub payroll_id: String,
    pub idempotency_key: String,
    pub employee_id: String,
    pub period_start: String,
    pub period_end: String,
    pub currency_code: String,
    pub base_salary_minor: u64,
    pub bonuses_minor: u64,
    pub deductions_minor: u64,
    pub advance_recovery_minor: u64,
    pub paid_minor: u64,
    pub cashbox_id: Option<String>,
    pub reference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PayrollResult {
    pub payroll_id: String,
    pub employee_id: String,
    pub currency_code: String,
    pub gross_earnings_minor: u64,
    pub deductions_minor: u64,
    pub advance_recovery_minor: u64,
    pub net_payable_minor: u64,
    pub paid_minor: u64,
    pub outstanding_payable_minor: u64,
    pub cashbox_event: Option<CashboxEvent>,
}

pub fn calculate_payroll(input: &PayrollInput) -> Result<PayrollResult, String> {
    for (value, field) in [
        (input.payroll_id.trim(), "Payroll ID"),
        (input.idempotency_key.trim(), "Idempotency key"),
        (input.employee_id.trim(), "Employee ID"),
        (input.period_start.trim(), "Period start"),
        (input.period_end.trim(), "Period end"),
        (input.reference.trim(), "Reference"),
    ] {
        if value.is_empty() { return Err(format!("{} is required", field)); }
    }
    for date in [&input.period_start, &input.period_end] {
        if date.len() != 10 || !date.as_bytes().iter().enumerate().all(|(i,b)| {
            if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() }
        }) {
            return Err("Payroll dates must use YYYY-MM-DD format".into());
        }
    }
    if input.period_start > input.period_end {
        return Err("Payroll period start must not be after its end".into());
    }
    if input.currency_code.len() != 3 || !input.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Payroll currency must be a three-letter uppercase code".into());
    }
    let gross = input.base_salary_minor.checked_add(input.bonuses_minor)
        .ok_or("Gross earnings overflow")?;
    let reductions = input.deductions_minor.checked_add(input.advance_recovery_minor)
        .ok_or("Payroll reductions overflow")?;
    if reductions > gross { return Err("Deductions and advance recovery cannot exceed gross earnings".into()); }
    let net = gross - reductions;
    if input.paid_minor > net { return Err("Payroll payment cannot exceed net payable".into()); }
    let outstanding = net - input.paid_minor;
    let cashbox_event = if input.paid_minor == 0 {
        None
    } else {
        let cashbox = input.cashbox_id.as_deref().unwrap_or("").trim();
        if cashbox.is_empty() { return Err("A cashbox is required when payroll is paid".into()); }
        Some(CashboxEvent {
            event_id: format!("PAYROLL:{}", input.payroll_id),
            idempotency_key: input.idempotency_key.clone(),
            event_type: CashboxEventType::Payment,
            cashbox_id: cashbox.to_string(),
            destination_cashbox_id: None,
            currency_code: input.currency_code.clone(),
            amount_minor: input.paid_minor,
            reference: input.reference.clone(),
            custodian_id: None,
        })
    };
    Ok(PayrollResult {
        payroll_id: input.payroll_id.clone(),
        employee_id: input.employee_id.clone(),
        currency_code: input.currency_code.clone(),
        gross_earnings_minor: gross,
        deductions_minor: input.deductions_minor,
        advance_recovery_minor: input.advance_recovery_minor,
        net_payable_minor: net,
        paid_minor: input.paid_minor,
        outstanding_payable_minor: outstanding,
        cashbox_event,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> PayrollInput {
        PayrollInput {
            payroll_id: "PR-DEC".into(), idempotency_key: "PR-KEY".into(),
            employee_id: "EMP-1".into(), period_start: "2026-12-01".into(),
            period_end: "2026-12-31".into(), currency_code: "USD".into(),
            base_salary_minor: 200_000, bonuses_minor: 20_000,
            deductions_minor: 10_000, advance_recovery_minor: 30_000,
            paid_minor: 100_000, cashbox_id: Some("MAIN".into()),
            reference: "PAY-DEC".into(),
        }
    }
    #[test]
    fn calculates_payroll_and_partial_payment() {
        let result = calculate_payroll(&sample()).unwrap();
        assert_eq!(result.gross_earnings_minor, 220_000);
        assert_eq!(result.net_payable_minor, 180_000);
        assert_eq!(result.outstanding_payable_minor, 80_000);
        assert_eq!(result.cashbox_event.unwrap().event_type, CashboxEventType::Payment);
    }
    #[test]
    fn supports_unpaid_payroll_without_cashbox_event() {
        let mut data = sample();
        data.paid_minor = 0;
        data.cashbox_id = None;
        assert!(calculate_payroll(&data).unwrap().cashbox_event.is_none());
    }
    #[test]
    fn rejects_overpayment_and_excessive_reductions() {
        let mut data = sample();
        data.paid_minor = 181_000;
        assert!(calculate_payroll(&data).is_err());
        data = sample();
        data.deductions_minor = 250_000;
        assert!(calculate_payroll(&data).is_err());
    }
    #[test]
    fn requires_cashbox_for_actual_payment() {
        let mut data = sample();
        data.cashbox_id = None;
        assert!(calculate_payroll(&data).unwrap_err().contains("cashbox"));
    }
}
