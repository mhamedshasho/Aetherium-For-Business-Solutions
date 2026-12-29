use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::accounting_engine::{validate_journal_entry, JournalEntryInput};
use crate::chart_of_accounts::{validate_chart_of_accounts, AccountDefinition, NormalBalance};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JournalState {
    Draft,
    Posted,
    Reversed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LedgerJournal {
    pub state: JournalState,
    pub entry: JournalEntryInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrialBalanceLine {
    pub account_code: String,
    pub account_name: String,
    pub normal_balance: NormalBalance,
    pub total_debit_minor: i64,
    pub total_credit_minor: i64,
    pub closing_debit_minor: i64,
    pub closing_credit_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrialBalance {
    pub currency_code: String,
    pub included_posted_entries: usize,
    pub excluded_non_posted_entries: usize,
    pub total_debit_minor: i64,
    pub total_credit_minor: i64,
    pub balanced: bool,
    pub lines: Vec<TrialBalanceLine>,
}

pub fn calculate_trial_balance(
    accounts: &[AccountDefinition],
    journals: &[LedgerJournal],
    currency_code: &str,
) -> Result<TrialBalance, String> {
    validate_chart_of_accounts(accounts)?;
    if currency_code.len() != 3 || !currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Currency code must be a three-letter uppercase ISO-style code".into());
    }

    let account_map: BTreeMap<&str, &AccountDefinition> = accounts
        .iter()
        .map(|account| (account.code.trim(), account))
        .collect();

    let mut totals: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    let mut included = 0usize;
    let mut excluded = 0usize;

    for journal in journals {
        if journal.state != JournalState::Posted {
            excluded += 1;
            continue;
        }
        if journal.entry.currency_code != currency_code {
            return Err(format!(
                "Posted entry {} uses {}, expected {}. Convert currencies before combining trial balances.",
                journal.entry.entry_id, journal.entry.currency_code, currency_code
            ));
        }
        validate_journal_entry(&journal.entry)?;
        included += 1;

        for line in &journal.entry.lines {
            let account = account_map.get(line.account_code.trim())
                .ok_or_else(|| format!("Journal {} references unknown account {}", journal.entry.entry_id, line.account_code))?;
            if !account.active || !account.postable {
                return Err(format!("Journal {} references inactive or non-postable account {}", journal.entry.entry_id, account.code));
            }
            let current = totals.entry(account.code.clone()).or_insert((0, 0));
            current.0 = current.0.checked_add(line.debit_minor)
                .ok_or_else(|| format!("Debit total overflow for account {}", account.code))?;
            current.1 = current.1.checked_add(line.credit_minor)
                .ok_or_else(|| format!("Credit total overflow for account {}", account.code))?;
        }
    }

    let mut lines = Vec::new();
    let mut grand_debit = 0i64;
    let mut grand_credit = 0i64;

    for account in accounts.iter().filter(|a| a.postable) {
        let (debit, credit) = totals.get(&account.code)
            .copied()
            .unwrap_or((0, 0));
        let net_debit = debit.checked_sub(credit)
            .ok_or_else(|| format!("Net balance overflow for account {}", account.code))?;
        let (closing_debit, closing_credit) = if net_debit >= 0 {
            (net_debit, 0)
        } else {
            (0, net_debit.checked_abs().ok_or_else(|| format!("Balance overflow for account {}", account.code))?)
        };
        grand_debit = grand_debit.checked_add(closing_debit)
            .ok_or_else(|| "Trial balance debit total overflow".to_string())?;
        grand_credit = grand_credit.checked_add(closing_credit)
            .ok_or_else(|| "Trial balance credit total overflow".to_string())?;

        lines.push(TrialBalanceLine {
            account_code: account.code.clone(),
            account_name: account.name.clone(),
            normal_balance: account.normal_balance,
            total_debit_minor: debit,
            total_credit_minor: credit,
            closing_debit_minor: closing_debit,
            closing_credit_minor: closing_credit,
        });
    }

    Ok(TrialBalance {
        currency_code: currency_code.to_string(),
        included_posted_entries: included,
        excluded_non_posted_entries: excluded,
        total_debit_minor: grand_debit,
        total_credit_minor: grand_credit,
        balanced: grand_debit == grand_credit,
        lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounting_engine::JournalLineInput;
    use crate::chart_of_accounts::{AccountType, NormalBalance};

    fn chart() -> Vec<AccountDefinition> {
        vec![
            AccountDefinition { code: "1000".into(), name: "Assets".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: None, active: true, postable: false },
            AccountDefinition { code: "1100".into(), name: "Cash".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: Some("1000".into()), active: true, postable: true },
            AccountDefinition { code: "4000".into(), name: "Sales".into(), account_type: AccountType::Revenue, normal_balance: NormalBalance::Credit, parent_code: None, active: true, postable: true },
        ]
    }

    fn journal(state: JournalState, id: &str, currency: &str, debit: i64, credit: i64) -> LedgerJournal {
        LedgerJournal {
            state,
            entry: JournalEntryInput {
                entry_id: id.into(),
                idempotency_key: format!("{}-post", id),
                currency_code: currency.into(),
                transaction_date: "2026-12-29".into(),
                description: "Test posted transaction".into(),
                lines: vec![
                    JournalLineInput { account_code: "1100".into(), description: None, debit_minor: debit, credit_minor: 0 },
                    JournalLineInput { account_code: "4000".into(), description: None, debit_minor: 0, credit_minor: credit },
                ],
            },
        }
    }

    #[test]
    fn computes_balances_from_posted_entries_only() {
        let journals = vec![
            journal(JournalState::Posted, "P1", "USD", 10000, 10000),
            journal(JournalState::Draft, "D1", "USD", 5000, 5000),
            journal(JournalState::Reversed, "R1", "USD", 3000, 3000),
        ];
        let result = calculate_trial_balance(&chart(), &journals, "USD").unwrap();
        assert_eq!(result.included_posted_entries, 1);
        assert_eq!(result.excluded_non_posted_entries, 2);
        assert_eq!(result.total_debit_minor, 10000);
        assert_eq!(result.total_credit_minor, 10000);
        assert!(result.balanced);
    }

    #[test]
    fn rejects_currency_mixing() {
        let journals = vec![journal(JournalState::Posted, "P1", "EUR", 100, 100)];
        assert!(calculate_trial_balance(&chart(), &journals, "USD").unwrap_err().contains("Convert currencies"));
    }

    #[test]
    fn rejects_unknown_and_non_postable_accounts() {
        let mut entry = journal(JournalState::Posted, "P1", "USD", 100, 100);
        entry.entry.lines[0].account_code = "9999".into();
        assert!(calculate_trial_balance(&chart(), &[entry], "USD").is_err());

        let mut entry = journal(JournalState::Posted, "P2", "USD", 100, 100);
        entry.entry.lines[0].account_code = "1000".into();
        assert!(calculate_trial_balance(&chart(), &[entry], "USD").unwrap_err().contains("non-postable"));
    }

    #[test]
    fn returns_zero_lines_for_unused_postable_accounts() {
        let result = calculate_trial_balance(&chart(), &[], "USD").unwrap();
        assert_eq!(result.lines.len(), 2);
        assert_eq!(result.total_debit_minor, 0);
        assert_eq!(result.total_credit_minor, 0);
    }

    #[test]
    fn rejects_invalid_posted_journal() {
        let mut entry = journal(JournalState::Posted, "P1", "USD", 100, 99);
        assert!(calculate_trial_balance(&chart(), &[entry.clone()], "USD").is_err());
        entry.state = JournalState::Draft;
        assert!(calculate_trial_balance(&chart(), &[entry], "USD").is_ok());
    }
}
