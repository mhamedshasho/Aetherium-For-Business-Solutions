use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::accounting_engine::{validate_journal_entry, JournalEntryInput, JournalLineInput};
use crate::chart_of_accounts::AccountDefinition;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpeningBalanceLineInput {
    pub account_code: String,
    /// Positive values are debit balances; negative values are credit balances.
    pub signed_balance_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpeningBalanceInput {
    pub entry_id: String,
    pub idempotency_key: String,
    pub currency_code: String,
    pub opening_date: String,
    pub description: String,
    pub lines: Vec<OpeningBalanceLineInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpeningBalanceResult {
    pub journal: JournalEntryInput,
    pub account_count: usize,
    pub total_debit_minor: i64,
    pub total_credit_minor: i64,
    pub balanced: bool,
}

pub fn build_opening_balance_journal(
    accounts: &[AccountDefinition],
    input: &OpeningBalanceInput,
) -> Result<OpeningBalanceResult, String> {
    if input.lines.is_empty() {
        return Err("At least one opening balance line is required".into());
    }
    let mut seen = HashSet::new();
    let mut journal_lines = Vec::with_capacity(input.lines.len());
    let mut total_debit = 0i64;
    let mut total_credit = 0i64;

    for line in &input.lines {
        let code = line.account_code.trim();
        if !seen.insert(code) {
            return Err(format!("Duplicate opening balance account: {}", code));
        }
        let account = accounts.iter().find(|a| a.code.trim() == code)
            .ok_or_else(|| format!("Unknown opening balance account: {}", code))?;
        if !account.active || !account.postable {
            return Err(format!("Opening balance account {} must be active and postable", code));
        }
        if line.signed_balance_minor == 0 {
            return Err(format!("Opening balance for account {} cannot be zero", code));
        }

        let (debit, credit) = if line.signed_balance_minor > 0 {
            (line.signed_balance_minor, 0)
        } else {
            (0, line.signed_balance_minor.checked_abs()
                .ok_or_else(|| format!("Opening balance magnitude overflow for {}", code))?)
        };
        total_debit = total_debit.checked_add(debit)
            .ok_or_else(|| "Opening debit total overflow".to_string())?;
        total_credit = total_credit.checked_add(credit)
            .ok_or_else(|| "Opening credit total overflow".to_string())?;
        journal_lines.push(JournalLineInput {
            account_code: account.code.clone(),
            description: Some("Opening balance".into()),
            debit_minor: debit,
            credit_minor: credit,
        });
    }

    if total_debit != total_credit {
        return Err(format!(
            "Opening balances must balance before posting: debit {} differs from credit {}",
            total_debit, total_credit
        ));
    }

    let journal = JournalEntryInput {
        entry_id: input.entry_id.clone(),
        idempotency_key: input.idempotency_key.clone(),
        currency_code: input.currency_code.clone(),
        transaction_date: input.opening_date.clone(),
        description: input.description.clone(),
        lines: journal_lines,
    };
    validate_journal_entry(&journal)?;

    Ok(OpeningBalanceResult {
        journal,
        account_count: input.lines.len(),
        total_debit_minor: total_debit,
        total_credit_minor: total_credit,
        balanced: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart_of_accounts::{AccountType, NormalBalance};

    fn chart() -> Vec<AccountDefinition> {
        vec![
            AccountDefinition { code: "1000".into(), name: "Cash".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: None, active: true, postable: true },
            AccountDefinition { code: "2000".into(), name: "Opening equity".into(), account_type: AccountType::Equity, normal_balance: NormalBalance::Credit, parent_code: None, active: true, postable: true },
        ]
    }

    fn input() -> OpeningBalanceInput {
        OpeningBalanceInput {
            entry_id: "OB-001".into(),
            idempotency_key: "opening-2026".into(),
            currency_code: "USD".into(),
            opening_date: "2026-12-29".into(),
            description: "Initial balances".into(),
            lines: vec![
                OpeningBalanceLineInput { account_code: "1000".into(), signed_balance_minor: 250000 },
                OpeningBalanceLineInput { account_code: "2000".into(), signed_balance_minor: -250000 },
            ],
        }
    }

    #[test]
    fn builds_balanced_opening_journal() {
        let result = build_opening_balance_journal(&chart(), &input()).unwrap();
        assert!(result.balanced);
        assert_eq!(result.total_debit_minor, 250000);
        assert_eq!(result.total_credit_minor, 250000);
        assert_eq!(result.journal.lines.len(), 2);
    }

    #[test]
    fn rejects_unbalanced_opening_balances() {
        let mut data = input();
        data.lines[1].signed_balance_minor = -249999;
        assert!(build_opening_balance_journal(&chart(), &data).unwrap_err().contains("must balance"));
    }

    #[test]
    fn rejects_duplicate_unknown_and_non_postable_accounts() {
        let mut data = input();
        data.lines.push(data.lines[0].clone());
        assert!(build_opening_balance_journal(&chart(), &data).unwrap_err().contains("Duplicate"));

        let mut data = input();
        data.lines[0].account_code = "9999".into();
        assert!(build_opening_balance_journal(&chart(), &data).is_err());

        let mut accounts = chart();
        accounts[0].postable = false;
        assert!(build_opening_balance_journal(&accounts, &input()).is_err());
    }

    #[test]
    fn rejects_zero_and_overflow_values() {
        let mut data = input();
        data.lines[0].signed_balance_minor = 0;
        assert!(build_opening_balance_journal(&chart(), &data).is_err());
        data.lines[0].signed_balance_minor = i64::MIN;
        data.lines[1].signed_balance_minor = i64::MAX;
        assert!(build_opening_balance_journal(&chart(), &data).is_err());
    }

    #[test]
    fn validates_currency_date_and_required_metadata() {
        let mut data = input();
        data.currency_code = "usd".into();
        assert!(build_opening_balance_journal(&chart(), &data).is_err());
        data.currency_code = "USD".into();
        data.opening_date = "bad-date".into();
        assert!(build_opening_balance_journal(&chart(), &data).is_err());
        data.opening_date = "2026-12-29".into();
        data.idempotency_key.clear();
        assert!(build_opening_balance_journal(&chart(), &data).is_err());
    }
}
