use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::cashbox_engine::{CashboxEvent, CashboxEventType};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FinancialActivityType {
    Expense,
    OtherIncome,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExpenseClass {
    Operating,
    LandedCost,
    Administrative,
    Payroll,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinancialActivityInput {
    pub activity_id: String,
    pub idempotency_key: String,
    pub activity_type: FinancialActivityType,
    pub expense_class: ExpenseClass,
    pub category_id: String,
    pub cashbox_id: String,
    pub transaction_date: String,
    pub currency_code: String,
    pub amount_minor: u64,
    pub description: String,
    pub reference: String,
    pub related_party_id: Option<String>,
    pub employee_id: Option<String>,
    /// Keys from authoritative posted activities; this is a caller-supplied
    /// validation input until a server-side persistence layer is implemented.
    pub previously_posted_idempotency_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FinancialActivityResult {
    pub activity_id: String,
    pub activity_type: FinancialActivityType,
    pub expense_class: ExpenseClass,
    pub category_id: String,
    pub currency_code: String,
    pub amount_minor: u64,
    pub cashbox_event: CashboxEvent,
    pub affects_landed_cost_reporting: bool,
}

pub fn calculate_financial_activity(
    input: &FinancialActivityInput,
) -> Result<FinancialActivityResult, String> {
    for (value, field) in [
        (input.activity_id.trim(), "Activity ID"),
        (input.idempotency_key.trim(), "Idempotency key"),
        (input.category_id.trim(), "Category ID"),
        (input.cashbox_id.trim(), "Cashbox ID"),
        (input.transaction_date.trim(), "Transaction date"),
        (input.description.trim(), "Description"),
        (input.reference.trim(), "Reference"),
    ] {
        if value.is_empty() {
            return Err(format!("{} is required", field));
        }
    }
    if input.transaction_date.len() != 10
        || !input.transaction_date.as_bytes().iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() }
        })
    {
        return Err("Transaction date must use YYYY-MM-DD format".into());
    }
    if input.currency_code.len() != 3
        || !input.currency_code.chars().all(|c| c.is_ascii_uppercase())
    {
        return Err("Currency code must be three uppercase letters".into());
    }
    if input.amount_minor == 0 {
        return Err("Activity amount must be greater than zero".into());
    }
    i64::try_from(input.amount_minor).map_err(|_| "Activity amount exceeds supported range")?;

    let mut keys = HashSet::new();
    for key in &input.previously_posted_idempotency_keys {
        if key.trim().is_empty() || !keys.insert(key.trim().to_string()) {
            return Err("Previously posted idempotency keys contain an empty or duplicate value".into());
        }
    }
    if keys.contains(input.idempotency_key.trim()) {
        return Err("This financial activity idempotency key has already been posted".into());
    }

    if input.activity_type == FinancialActivityType::OtherIncome
        && input.expense_class != ExpenseClass::Other
    {
        return Err("Other income must use the Other expense class".into());
    }
    if input.activity_type == FinancialActivityType::Expense
        && input.expense_class == ExpenseClass::Other
    {
        // Other is permitted for expenses, but the category must make its meaning explicit.
        if input.category_id.trim().is_empty() {
            return Err("Other expenses require a category".into());
        }
    }

    let (event_type, prefix) = match input.activity_type {
        FinancialActivityType::Expense => (CashboxEventType::Payment, "EXP"),
        FinancialActivityType::OtherIncome => (CashboxEventType::Receipt, "INC"),
    };
    let cashbox_event = CashboxEvent {
        event_id: format!("{}:{}", prefix, input.activity_id),
        idempotency_key: input.idempotency_key.clone(),
        event_type,
        cashbox_id: input.cashbox_id.clone(),
        destination_cashbox_id: None,
        currency_code: input.currency_code.clone(),
        amount_minor: input.amount_minor,
        reference: input.reference.clone(),
        custodian_id: None,
    };

    Ok(FinancialActivityResult {
        activity_id: input.activity_id.clone(),
        activity_type: input.activity_type,
        expense_class: input.expense_class,
        category_id: input.category_id.clone(),
        currency_code: input.currency_code.clone(),
        amount_minor: input.amount_minor,
        cashbox_event,
        affects_landed_cost_reporting: input.activity_type == FinancialActivityType::Expense
            && input.expense_class == ExpenseClass::LandedCost,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> FinancialActivityInput {
        FinancialActivityInput {
            activity_id: "A-1".into(),
            idempotency_key: "KEY-1".into(),
            activity_type: FinancialActivityType::Expense,
            expense_class: ExpenseClass::Operating,
            category_id: "RENT".into(),
            cashbox_id: "MAIN".into(),
            transaction_date: "2026-12-29".into(),
            currency_code: "USD".into(),
            amount_minor: 125_000,
            description: "Monthly rent".into(),
            reference: "VOUCHER-1".into(),
            related_party_id: None,
            employee_id: None,
            previously_posted_idempotency_keys: vec![],
        }
    }

    #[test]
    fn creates_payment_event_for_operating_expense() {
        let result = calculate_financial_activity(&input()).unwrap();
        assert_eq!(result.cashbox_event.event_type, CashboxEventType::Payment);
        assert!(!result.affects_landed_cost_reporting);
    }

    #[test]
    fn separates_landed_cost_from_general_expense() {
        let mut data = input();
        data.expense_class = ExpenseClass::LandedCost;
        let result = calculate_financial_activity(&data).unwrap();
        assert!(result.affects_landed_cost_reporting);
    }

    #[test]
    fn creates_receipt_event_for_other_income() {
        let mut data = input();
        data.activity_type = FinancialActivityType::OtherIncome;
        data.expense_class = ExpenseClass::Other;
        let result = calculate_financial_activity(&data).unwrap();
        assert_eq!(result.cashbox_event.event_type, CashboxEventType::Receipt);
    }

    #[test]
    fn rejects_invalid_amount_currency_and_duplicate_key() {
        let mut data = input();
        data.amount_minor = 0;
        assert!(calculate_financial_activity(&data).is_err());
        data = input();
        data.currency_code = "usd".into();
        assert!(calculate_financial_activity(&data).is_err());
        data = input();
        data.previously_posted_idempotency_keys = vec!["KEY-1".into()];
        assert!(calculate_financial_activity(&data).unwrap_err().contains("already been posted"));
    }
}
