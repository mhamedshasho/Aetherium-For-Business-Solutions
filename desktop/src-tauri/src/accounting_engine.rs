use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JournalLineInput {
    pub account_code: String,
    pub description: Option<String>,
    /// Amount in the journal's functional currency, in minor units (for example cents).
    pub debit_minor: i64,
    pub credit_minor: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JournalEntryInput {
    pub entry_id: String,
    pub idempotency_key: String,
    pub currency_code: String,
    pub transaction_date: String,
    pub description: String,
    pub lines: Vec<JournalLineInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JournalValidation {
    pub entry_id: String,
    pub currency_code: String,
    pub total_debit_minor: i64,
    pub total_credit_minor: i64,
    pub line_count: usize,
    pub balanced: bool,
}

pub fn is_valid_calendar_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' { return false; }
    if !bytes.iter().enumerate().all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit()) { return false; }
    let year = match value[0..4].parse::<u32>() { Ok(v) => v, Err(_) => return false };
    let month = match value[5..7].parse::<u32>() { Ok(v) => v, Err(_) => return false };
    let day = match value[8..10].parse::<u32>() { Ok(v) => v, Err(_) => return false };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1|3|5|7|8|10|12 => 31,
        4|6|9|11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    day >= 1 && day <= days
}

pub fn validate_journal_entry(entry: &JournalEntryInput) -> Result<JournalValidation, String> {
    if entry.entry_id.trim().is_empty() || entry.idempotency_key.trim().is_empty() {
        return Err("Entry ID and idempotency key are required".into());
    }
    if entry.description.trim().is_empty() {
        return Err("Journal description is required".into());
    }
    if entry.currency_code.len() != 3 || !entry.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Currency code must be a three-letter uppercase ISO-style code".into());
    }
    if !is_valid_calendar_date(&entry.transaction_date) {
        return Err("Transaction date must be a valid calendar date in YYYY-MM-DD format".into());
    }
    if entry.lines.len() < 2 {
        return Err("A journal entry must contain at least two lines".into());
    }

    let mut total_debit: i64 = 0;
    let mut total_credit: i64 = 0;

    for line in &entry.lines {
        if line.account_code.trim().is_empty() {
            return Err("Every journal line must reference an account".into());
        }
        if line.debit_minor < 0 || line.credit_minor < 0 {
            return Err("Journal amounts cannot be negative".into());
        }
        let has_debit = line.debit_minor > 0;
        let has_credit = line.credit_minor > 0;
        if has_debit == has_credit {
            return Err("Each journal line must contain either a debit or a credit, not both or neither".into());
        }
        total_debit = total_debit.checked_add(line.debit_minor)
            .ok_or_else(|| "Debit total exceeds supported amount".to_string())?;
        total_credit = total_credit.checked_add(line.credit_minor)
            .ok_or_else(|| "Credit total exceeds supported amount".to_string())?;
    }

    if total_debit != total_credit {
        return Err(format!(
            "Journal entry is not balanced: debit {} does not equal credit {}",
            total_debit, total_credit
        ));
    }

    Ok(JournalValidation {
        entry_id: entry.entry_id.clone(),
        currency_code: entry.currency_code.clone(),
        total_debit_minor: total_debit,
        total_credit_minor: total_credit,
        line_count: entry.lines.len(),
        balanced: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_entry() -> JournalEntryInput {
        JournalEntryInput {
            entry_id: "JE-0001".into(),
            idempotency_key: "sale-0001-post".into(),
            currency_code: "USD".into(),
            transaction_date: "2026-12-29".into(),
            description: "Cash sale".into(),
            lines: vec![
                JournalLineInput { account_code: "1000".into(), description: None, debit_minor: 12500, credit_minor: 0 },
                JournalLineInput { account_code: "4000".into(), description: None, debit_minor: 0, credit_minor: 12500 },
            ],
        }
    }

    #[test]
    fn accepts_balanced_entry() {
        let result = validate_journal_entry(&valid_entry()).unwrap();
        assert!(result.balanced);
        assert_eq!(result.total_debit_minor, 12500);
        assert_eq!(result.total_credit_minor, 12500);
    }

    #[test]
    fn rejects_unbalanced_entry() {
        let mut entry = valid_entry();
        entry.lines[1].credit_minor = 12499;
        assert!(validate_journal_entry(&entry).unwrap_err().contains("not balanced"));
    }

    #[test]
    fn rejects_line_with_both_sides_or_neither() {
        let mut entry = valid_entry();
        entry.lines[0].credit_minor = 1;
        assert!(validate_journal_entry(&entry).is_err());
        entry.lines[0].credit_minor = 0;
        entry.lines[0].debit_minor = 0;
        assert!(validate_journal_entry(&entry).is_err());
    }

    #[test]
    fn rejects_negative_amounts() {
        let mut entry = valid_entry();
        entry.lines[0].debit_minor = -1;
        assert!(validate_journal_entry(&entry).is_err());
    }

    #[test]
    fn rejects_invalid_currency_and_date() {
        let mut entry = valid_entry();
        entry.currency_code = "usd".into();
        assert!(validate_journal_entry(&entry).is_err());
        entry.currency_code = "USD".into();
        entry.transaction_date = "29/12/2026".into();
        assert!(validate_journal_entry(&entry).is_err());
        entry.transaction_date = "2026-02-30".into();
        assert!(validate_journal_entry(&entry).is_err());
        entry.transaction_date = "2024-02-29".into();
        assert!(validate_journal_entry(&entry).is_ok());
    }

    #[test]
    fn rejects_single_line_entry() {
        let mut entry = valid_entry();
        entry.lines.pop();
        assert!(validate_journal_entry(&entry).is_err());
    }

    #[test]
    fn rejects_missing_idempotency_key() {
        let mut entry = valid_entry();
        entry.idempotency_key.clear();
        assert!(validate_journal_entry(&entry).is_err());
    }

    #[test]
    fn checked_totals_prevent_integer_overflow() {
        let mut entry = valid_entry();
        entry.lines[0].debit_minor = i64::MAX;
        entry.lines[1].credit_minor = i64::MAX;
        entry.lines.push(JournalLineInput {
            account_code: "1010".into(), description: None, debit_minor: 1, credit_minor: 0
        });
        assert!(validate_journal_entry(&entry).is_err());
    }
}
