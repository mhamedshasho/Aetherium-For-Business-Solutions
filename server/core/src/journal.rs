//! Provider-independent validation for balanced general-ledger journals.
//!
//! Amounts are integer minor units in the tenant's functional currency.
//! Currency conversion and account authorization happen before this boundary.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalLine {
    pub account_id: String,
    pub debit_minor: u64,
    pub credit_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub tenant_id: String,
    pub document_id: String,
    pub lines: Vec<JournalLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JournalValidationError {
    MissingIdentity,
    TooFewLines,
    MissingAccount { line: usize },
    InvalidLineSides { line: usize },
    ZeroAmount { line: usize },
    AmountOverflow,
    Unbalanced { total_debit: u64, total_credit: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalTotals {
    pub total_debit: u64,
    pub total_credit: u64,
}

/// Validates structural and arithmetic invariants without accessing storage.
/// The caller must separately verify that accounts exist, are active, belong
/// to the tenant, and are permitted for the document's posting date.
pub fn validate_journal(entry: &JournalEntry) -> Result<JournalTotals, JournalValidationError> {
    if entry.tenant_id.trim().is_empty() || entry.document_id.trim().is_empty() {
        return Err(JournalValidationError::MissingIdentity);
    }
    if entry.lines.len() < 2 {
        return Err(JournalValidationError::TooFewLines);
    }

    let mut total_debit = 0_u64;
    let mut total_credit = 0_u64;

    for (index, line) in entry.lines.iter().enumerate() {
        if line.account_id.trim().is_empty() {
            return Err(JournalValidationError::MissingAccount { line: index });
        }
        let has_debit = line.debit_minor > 0;
        let has_credit = line.credit_minor > 0;
        if !has_debit && !has_credit {
            return Err(JournalValidationError::ZeroAmount { line: index });
        }
        if has_debit && has_credit {
            return Err(JournalValidationError::InvalidLineSides { line: index });
        }
        total_debit = total_debit.checked_add(line.debit_minor)
            .ok_or(JournalValidationError::AmountOverflow)?;
        total_credit = total_credit.checked_add(line.credit_minor)
            .ok_or(JournalValidationError::AmountOverflow)?;
    }

    if total_debit != total_credit {
        return Err(JournalValidationError::Unbalanced { total_debit, total_credit });
    }

    Ok(JournalTotals { total_debit, total_credit })
}



/// Build a full accounting reversal under a new source document identifier.
/// The original journal is never mutated or deleted. Partial returns must use
/// a separately calculated credit-note journal rather than this full reversal.
pub fn reverse_journal(
    original: &JournalEntry,
    reversal_document_id: &str,
) -> Result<JournalEntry, JournalValidationError> {
    if reversal_document_id.trim().is_empty() {
        return Err(JournalValidationError::MissingIdentity);
    }
    validate_journal(original)?;
    let reversal = JournalEntry {
        tenant_id: original.tenant_id.clone(),
        document_id: reversal_document_id.to_owned(),
        lines: original.lines.iter().map(|line| JournalLine {
            account_id: line.account_id.clone(),
            debit_minor: line.credit_minor,
            credit_minor: line.debit_minor,
        }).collect(),
    };
    validate_journal(&reversal)?;
    Ok(reversal)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balanced() -> JournalEntry {
        JournalEntry {
            tenant_id: "tenant-a".into(),
            document_id: "sale-42".into(),
            lines: vec![
                JournalLine { account_id: "cash".into(), debit_minor: 12_500, credit_minor: 0 },
                JournalLine { account_id: "sales".into(), debit_minor: 0, credit_minor: 12_500 },
            ],
        }
    }

    #[test]
    fn accepts_balanced_integer_minor_unit_entry() {
        assert_eq!(validate_journal(&balanced()), Ok(JournalTotals { total_debit: 12_500, total_credit: 12_500 }));
    }

    #[test]
    fn rejects_unbalanced_entry() {
        let mut entry = balanced();
        entry.lines[1].credit_minor = 12_499;
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::Unbalanced { total_debit: 12_500, total_credit: 12_499 }));
    }

    #[test]
    fn rejects_line_with_both_debit_and_credit() {
        let mut entry = balanced();
        entry.lines[0].credit_minor = 1;
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::InvalidLineSides { line: 0 }));
    }

    #[test]
    fn rejects_zero_value_line() {
        let mut entry = balanced();
        entry.lines[0].debit_minor = 0;
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::ZeroAmount { line: 0 }));
    }

    #[test]
    fn rejects_empty_account_id() {
        let mut entry = balanced();
        entry.lines[0].account_id = "  ".into();
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::MissingAccount { line: 0 }));
    }

    #[test]
    fn rejects_less_than_two_lines() {
        let mut entry = balanced();
        entry.lines.pop();
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::TooFewLines));
    }

    #[test]
    fn rejects_overflow_in_totals() {
        let entry = JournalEntry {
            tenant_id: "tenant-a".into(), document_id: "large-entry".into(),
            lines: vec![
                JournalLine { account_id: "a".into(), debit_minor: u64::MAX, credit_minor: 0 },
                JournalLine { account_id: "b".into(), debit_minor: 1, credit_minor: 0 },
                JournalLine { account_id: "c".into(), debit_minor: 0, credit_minor: u64::MAX },
            ],
        };
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::AmountOverflow));
    }

    #[test]
    fn rejects_missing_tenant_or_document_identity() {
        let mut entry = balanced();
        entry.tenant_id.clear();
        assert_eq!(validate_journal(&entry), Err(JournalValidationError::MissingIdentity));
    }

    #[test]
    fn reversal_swaps_debits_and_credits_without_mutating_original() {
        let original = balanced();
        let reversed = reverse_journal(&original, "credit-note-42").unwrap();
        assert_eq!(original.lines[0].debit_minor, 12_500);
        assert_eq!(reversed.document_id, "credit-note-42");
        assert_eq!(reversed.lines[0].credit_minor, 12_500);
        assert_eq!(reversed.lines[1].debit_minor, 12_500);
        assert_eq!(validate_journal(&reversed).unwrap().total_debit, 12_500);
    }

    #[test]
    fn reversal_rejects_invalid_original_and_empty_reversal_identity() {
        let mut invalid = balanced();
        invalid.lines[1].credit_minor = 1;
        assert!(reverse_journal(&invalid, "credit-note-1").is_err());
        assert_eq!(reverse_journal(&balanced(), "  "), Err(JournalValidationError::MissingIdentity));
    }
}
