use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::accounting_engine::{validate_journal_entry, JournalEntryInput, JournalLineInput};
use crate::chart_of_accounts::AccountDefinition;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PostingValidation {
    pub entry_id: String,
    pub idempotency_key: String,
    pub account_count: usize,
    pub line_count: usize,
    pub total_debit_minor: i64,
    pub total_credit_minor: i64,
    pub accepted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReversalResult {
    pub source_entry_id: String,
    pub reversal_entry: JournalEntryInput,
}

pub fn validate_posting(
    accounts: &[AccountDefinition],
    entry: &JournalEntryInput,
    previously_posted_idempotency_keys: &[String],
) -> Result<PostingValidation, String> {
    let validation = validate_journal_entry(entry)?;
    if previously_posted_idempotency_keys.iter().any(|key| key == &entry.idempotency_key) {
        return Err("Duplicate idempotency key: this transaction may already have been posted".into());
    }

    let mut account_codes = HashSet::new();
    for line in &entry.lines {
        let account = accounts.iter().find(|a| a.code.trim() == line.account_code.trim())
            .ok_or_else(|| format!("Unknown account code: {}", line.account_code))?;
        if !account.active || !account.postable {
            return Err(format!("Account {} is inactive or not postable", account.code));
        }
        account_codes.insert(account.code.clone());
    }

    Ok(PostingValidation {
        entry_id: entry.entry_id.clone(),
        idempotency_key: entry.idempotency_key.clone(),
        account_count: account_codes.len(),
        line_count: validation.line_count,
        total_debit_minor: validation.total_debit_minor,
        total_credit_minor: validation.total_credit_minor,
        accepted: true,
    })
}

/// Creates a new compensating journal. It never edits or deletes the source entry.
pub fn build_reversal(
    source: &JournalEntryInput,
    reversal_entry_id: &str,
    reversal_idempotency_key: &str,
    reversal_date: &str,
    reason: &str,
) -> Result<ReversalResult, String> {
    validate_journal_entry(source)?;
    if reversal_entry_id.trim().is_empty()
        || reversal_idempotency_key.trim().is_empty()
        || reversal_date.trim().is_empty()
        || reason.trim().is_empty()
    {
        return Err("Reversal ID, idempotency key, date, and reason are required".into());
    }
    if reversal_entry_id == source.entry_id || reversal_idempotency_key == source.idempotency_key {
        return Err("Reversal must have a new entry ID and idempotency key".into());
    }

    let reversal_entry = JournalEntryInput {
        entry_id: reversal_entry_id.to_string(),
        idempotency_key: reversal_idempotency_key.to_string(),
        currency_code: source.currency_code.clone(),
        transaction_date: reversal_date.to_string(),
        description: format!("Reversal of {}: {}", source.entry_id, reason.trim()),
        lines: source.lines.iter().map(|line| JournalLineInput {
            account_code: line.account_code.clone(),
            description: Some(format!("Reversal: {}", line.description.as_deref().unwrap_or(&source.description))),
            debit_minor: line.credit_minor,
            credit_minor: line.debit_minor,
        }).collect(),
    };
    validate_journal_entry(&reversal_entry)?;

    Ok(ReversalResult {
        source_entry_id: source.entry_id.clone(),
        reversal_entry,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounting_engine::JournalLineInput;
    use crate::chart_of_accounts::{AccountType, NormalBalance};

    fn chart() -> Vec<AccountDefinition> {
        vec![
            AccountDefinition { code: "1000".into(), name: "Cash".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: None, active: true, postable: true },
            AccountDefinition { code: "4000".into(), name: "Revenue".into(), account_type: AccountType::Revenue, normal_balance: NormalBalance::Credit, parent_code: None, active: true, postable: true },
        ]
    }

    fn entry() -> JournalEntryInput {
        JournalEntryInput {
            entry_id: "JE-1".into(),
            idempotency_key: "sale-1".into(),
            currency_code: "USD".into(),
            transaction_date: "2026-12-29".into(),
            description: "Cash sale".into(),
            lines: vec![
                JournalLineInput { account_code: "1000".into(), description: None, debit_minor: 5000, credit_minor: 0 },
                JournalLineInput { account_code: "4000".into(), description: None, debit_minor: 0, credit_minor: 5000 },
            ],
        }
    }

    #[test]
    fn accepts_valid_posting() {
        let result = validate_posting(&chart(), &entry(), &[]).unwrap();
        assert!(result.accepted);
        assert_eq!(result.account_count, 2);
    }

    #[test]
    fn rejects_duplicate_idempotency_key() {
        assert!(validate_posting(&chart(), &entry(), &["sale-1".into()]).unwrap_err().contains("Duplicate idempotency"));
    }

    #[test]
    fn rejects_unknown_inactive_and_group_accounts() {
        let mut bad = entry();
        bad.lines[0].account_code = "9999".into();
        assert!(validate_posting(&chart(), &bad, &[]).is_err());
        let mut accounts = chart();
        accounts[0].active = false;
        assert!(validate_posting(&accounts, &entry(), &[]).is_err());
        accounts[0].active = true;
        accounts[0].postable = false;
        assert!(validate_posting(&accounts, &entry(), &[]).is_err());
    }

    #[test]
    fn reversal_swaps_debit_and_credit_without_mutating_source() {
        let source = entry();
        let result = build_reversal(&source, "JE-2", "reversal-1", "2026-12-30", "Customer refund").unwrap();
        assert_eq!(source.lines[0].debit_minor, 5000);
        assert_eq!(result.reversal_entry.lines[0].debit_minor, 0);
        assert_eq!(result.reversal_entry.lines[0].credit_minor, 5000);
        assert_eq!(result.reversal_entry.lines[1].debit_minor, 5000);
        assert!(result.reversal_entry.description.contains("JE-1"));
    }

    #[test]
    fn rejects_invalid_reversal_metadata_and_date() {
        let source = entry();
        assert!(build_reversal(&source, "JE-1", "new-key", "2026-12-30", "mistake").is_err());
        assert!(build_reversal(&source, "JE-2", "new-key", "bad-date", "mistake").is_err());
        assert!(build_reversal(&source, "JE-2", "new-key", "2026-12-30", "").is_err());
    }
}
