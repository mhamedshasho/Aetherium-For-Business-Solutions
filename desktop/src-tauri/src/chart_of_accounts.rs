use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Revenue,
    Expense,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum NormalBalance {
    Debit,
    Credit,
}

impl AccountType {
    pub fn expected_normal_balance(self) -> NormalBalance {
        match self {
            Self::Asset | Self::Expense => NormalBalance::Debit,
            Self::Liability | Self::Equity | Self::Revenue => NormalBalance::Credit,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountDefinition {
    pub code: String,
    pub name: String,
    pub account_type: AccountType,
    pub normal_balance: NormalBalance,
    pub parent_code: Option<String>,
    pub active: bool,
    pub postable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChartValidation {
    pub account_count: usize,
    pub active_account_count: usize,
    pub postable_account_count: usize,
    pub valid: bool,
}

pub fn validate_chart_of_accounts(accounts: &[AccountDefinition]) -> Result<ChartValidation, String> {
    if accounts.is_empty() {
        return Err("Chart of accounts cannot be empty".into());
    }

    let mut by_code: HashMap<&str, &AccountDefinition> = HashMap::new();
    for account in accounts {
        let code = account.code.trim();
        if code.is_empty() || code.len() > 32 || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.') {
            return Err(format!("Invalid account code: {}", account.code));
        }
        if account.name.trim().is_empty() {
            return Err(format!("Account {} must have a name", code));
        }
        if account.normal_balance != account.account_type.expected_normal_balance() {
            return Err(format!("Account {} has a normal balance inconsistent with its account type", code));
        }
        if by_code.insert(code, account).is_some() {
            return Err(format!("Duplicate account code: {}", code));
        }
    }

    for account in accounts {
        if let Some(parent_code) = account.parent_code.as_deref() {
            let parent = by_code.get(parent_code.trim())
                .ok_or_else(|| format!("Parent account {} for {} does not exist", parent_code, account.code))?;
            if parent.code.trim() == account.code.trim() {
                return Err(format!("Account {} cannot be its own parent", account.code));
            }
            if parent.postable {
                return Err(format!("Parent account {} cannot be postable", parent_code));
            }
            if parent.account_type != account.account_type {
                return Err(format!("Account {} must use the same account type as parent {}", account.code, parent_code));
            }
            if account.active && !parent.active {
                return Err(format!("Active account {} cannot have an inactive parent", account.code));
            }
        }
    }

    // Detect cycles even in non-postable grouping accounts.
    for account in accounts {
        let mut visited = HashSet::new();
        let mut current = account;
        while let Some(parent_code) = current.parent_code.as_deref() {
            if !visited.insert(current.code.trim()) {
                return Err(format!("Account hierarchy contains a cycle at {}", current.code));
            }
            current = by_code.get(parent_code.trim())
                .ok_or_else(|| format!("Parent account {} does not exist", parent_code))?;
            if visited.contains(current.code.trim()) {
                return Err(format!("Account hierarchy contains a cycle at {}", current.code));
            }
        }
    }

    Ok(ChartValidation {
        account_count: accounts.len(),
        active_account_count: accounts.iter().filter(|a| a.active).count(),
        postable_account_count: accounts.iter().filter(|a| a.postable).count(),
        valid: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_chart() -> Vec<AccountDefinition> {
        vec![
            AccountDefinition { code: "1000".into(), name: "Assets".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: None, active: true, postable: false },
            AccountDefinition { code: "1100".into(), name: "Cash".into(), account_type: AccountType::Asset, normal_balance: NormalBalance::Debit, parent_code: Some("1000".into()), active: true, postable: true },
            AccountDefinition { code: "2000".into(), name: "Liabilities".into(), account_type: AccountType::Liability, normal_balance: NormalBalance::Credit, parent_code: None, active: true, postable: false },
            AccountDefinition { code: "2100".into(), name: "Suppliers".into(), account_type: AccountType::Liability, normal_balance: NormalBalance::Credit, parent_code: Some("2000".into()), active: true, postable: true },
        ]
    }

    #[test]
    fn accepts_valid_hierarchical_chart() {
        let result = validate_chart_of_accounts(&sample_chart()).unwrap();
        assert_eq!(result.account_count, 4);
        assert_eq!(result.postable_account_count, 2);
    }

    #[test]
    fn rejects_duplicate_codes() {
        let mut chart = sample_chart();
        chart.push(chart[1].clone());
        assert!(validate_chart_of_accounts(&chart).unwrap_err().contains("Duplicate"));
    }

    #[test]
    fn rejects_missing_parent_and_self_parent() {
        let mut chart = sample_chart();
        chart[1].parent_code = Some("9999".into());
        assert!(validate_chart_of_accounts(&chart).is_err());
        chart[1].parent_code = Some("1100".into());
        assert!(validate_chart_of_accounts(&chart).is_err());
    }

    #[test]
    fn rejects_postable_parent() {
        let mut chart = sample_chart();
        chart[0].postable = true;
        assert!(validate_chart_of_accounts(&chart).unwrap_err().contains("cannot be postable"));
    }

    #[test]
    fn rejects_type_or_normal_balance_mismatch() {
        let mut chart = sample_chart();
        chart[1].account_type = AccountType::Expense;
        assert!(validate_chart_of_accounts(&chart).is_err());
        chart[1].account_type = AccountType::Asset;
        chart[1].normal_balance = NormalBalance::Credit;
        assert!(validate_chart_of_accounts(&chart).is_err());
    }

    #[test]
    fn rejects_inactive_parent_of_active_child() {
        let mut chart = sample_chart();
        chart[0].active = false;
        assert!(validate_chart_of_accounts(&chart).unwrap_err().contains("inactive parent"));
    }

    #[test]
    fn accepts_parent_codes_with_surrounding_whitespace() {
        let mut chart = sample_chart();
        chart[1].parent_code = Some(" 1000 ".into());
        assert!(validate_chart_of_accounts(&chart).is_ok());
    }

    #[test]
    fn rejects_hierarchy_cycles() {
        let mut chart = sample_chart();
        chart[0].parent_code = Some("1100".into());
        // Both nodes must be grouping accounts so the cycle check, rather
        // than the postable-parent guard, is the invariant under test.
        chart[1].postable = false;
        assert!(validate_chart_of_accounts(&chart).unwrap_err().contains("cycle"));
    }

    #[test]
    fn rejects_empty_chart_and_invalid_codes() {
        assert!(validate_chart_of_accounts(&[]).is_err());
        let mut chart = sample_chart();
        chart[0].code = "10 00".into();
        assert!(validate_chart_of_accounts(&chart).is_err());
    }
}
