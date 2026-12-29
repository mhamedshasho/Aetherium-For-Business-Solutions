//! Inventory subledger to general-ledger reconciliation.
//!
//! Inputs must be calculated from authoritative, posted records for the same
//! tenant, currency, and accounting cutoff. This module is a pure validator;
//! callers must enforce authorization and obtain a consistent database snapshot.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryValuation {
    pub account_id: String,
    pub value_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneralLedgerBalance {
    pub account_id: String,
    pub debit_minor: u64,
    pub credit_minor: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountReconciliation {
    pub account_id: String,
    pub inventory_value_minor: u64,
    pub general_ledger_value_minor: u64,
    /// Positive means inventory subledger exceeds the GL; negative means GL exceeds subledger.
    pub difference_minor: i128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconciliationError {
    MissingTenantOrCurrency,
    EmptyAccountId { index: usize },
    DuplicateInventoryAccount,
    DuplicateGeneralLedgerAccount,
    CreditExceedsDebit { account_id: String },
    ArithmeticOverflow,
    AccountSetMismatch { account_id: String },
    OutOfBalance { account_id: String, difference_minor: i128 },
}

/// Reconciles each inventory control account independently. The GL value is
/// debit-normal (debits minus credits); a net credit balance is rejected.
/// Account sets must match exactly so an omitted control account cannot pass.
pub fn reconcile_inventory_to_general_ledger(
    tenant_id: &str,
    functional_currency: &str,
    inventory: &[InventoryValuation],
    ledger: &[GeneralLedgerBalance],
) -> Result<Vec<AccountReconciliation>, ReconciliationError> {
    if tenant_id.trim().is_empty() || functional_currency.trim().is_empty() {
        return Err(ReconciliationError::MissingTenantOrCurrency);
    }

    let mut inventory_by_account = BTreeMap::new();
    for (index, item) in inventory.iter().enumerate() {
        if item.account_id.trim().is_empty() {
            return Err(ReconciliationError::EmptyAccountId { index });
        }
        if inventory_by_account.insert(item.account_id.as_str(), item.value_minor).is_some() {
            return Err(ReconciliationError::DuplicateInventoryAccount);
        }
    }

    let mut ledger_by_account = BTreeMap::new();
    for (index, item) in ledger.iter().enumerate() {
        if item.account_id.trim().is_empty() {
            return Err(ReconciliationError::EmptyAccountId { index });
        }
        if item.debit_minor > 0 && item.credit_minor > 0 {
            // Aggregated balances may contain both sides; net them below.
        }
        if ledger_by_account.insert(item.account_id.as_str(), item).is_some() {
            return Err(ReconciliationError::DuplicateGeneralLedgerAccount);
        }
    }

    if inventory_by_account.len() != ledger_by_account.len() {
        let missing = inventory_by_account.keys().find(|key| !ledger_by_account.contains_key(**key))
            .or_else(|| ledger_by_account.keys().find(|key| !inventory_by_account.contains_key(**key)));
        return Err(ReconciliationError::AccountSetMismatch {
            account_id: missing.map(|value| (*value).to_owned()).unwrap_or_default(),
        });
    }

    let mut results = Vec::with_capacity(inventory_by_account.len());
    for (account_id, inventory_value) in inventory_by_account {
        let balance = ledger_by_account.get(account_id).ok_or_else(|| {
            ReconciliationError::AccountSetMismatch { account_id: account_id.to_owned() }
        })?;
        if !inventory_by_account_contains(&ledger_by_account, account_id) {
            return Err(ReconciliationError::AccountSetMismatch { account_id: account_id.to_owned() });
        }
        if balance.credit_minor > balance.debit_minor {
            return Err(ReconciliationError::CreditExceedsDebit { account_id: account_id.to_owned() });
        }
        let gl_value = balance.debit_minor - balance.credit_minor;
        let difference = inventory_value as i128 - gl_value as i128;
        let row = AccountReconciliation {
            account_id: account_id.to_owned(),
            inventory_value_minor: inventory_value,
            general_ledger_value_minor: gl_value,
            difference_minor: difference,
        };
        if difference != 0 {
            return Err(ReconciliationError::OutOfBalance {
                account_id: account_id.to_owned(),
                difference_minor: difference,
            });
        }
        results.push(row);
    }
    Ok(results)
}

fn inventory_by_account_contains(
    ledger: &BTreeMap<&str, &GeneralLedgerBalance>,
    account_id: &str,
) -> bool {
    ledger.contains_key(account_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_matching_inventory_and_gl_control_account() {
        let result = reconcile_inventory_to_general_ledger(
            "tenant-a", "SYP",
            &[InventoryValuation { account_id: "inventory".into(), value_minor: 125_000 }],
            &[GeneralLedgerBalance { account_id: "inventory".into(), debit_minor: 130_000, credit_minor: 5_000 }],
        ).unwrap();
        assert_eq!(result[0].difference_minor, 0);
        assert_eq!(result[0].general_ledger_value_minor, 125_000);
    }

    #[test]
    fn rejects_inventory_value_different_from_gl() {
        let result = reconcile_inventory_to_general_ledger(
            "tenant-a", "SYP",
            &[InventoryValuation { account_id: "inventory".into(), value_minor: 125_001 }],
            &[GeneralLedgerBalance { account_id: "inventory".into(), debit_minor: 125_000, credit_minor: 0 }],
        );
        assert_eq!(result, Err(ReconciliationError::OutOfBalance {
            account_id: "inventory".into(), difference_minor: 1,
        }));
    }

    #[test]
    fn rejects_missing_or_extra_control_accounts() {
        let result = reconcile_inventory_to_general_ledger(
            "tenant-a", "SYP",
            &[InventoryValuation { account_id: "stock-a".into(), value_minor: 10 }],
            &[GeneralLedgerBalance { account_id: "stock-b".into(), debit_minor: 10, credit_minor: 0 }],
        );
        assert!(matches!(result, Err(ReconciliationError::AccountSetMismatch { .. })));
    }

    #[test]
    fn rejects_duplicate_accounts() {
        let result = reconcile_inventory_to_general_ledger(
            "tenant-a", "SYP",
            &[
                InventoryValuation { account_id: "inventory".into(), value_minor: 10 },
                InventoryValuation { account_id: "inventory".into(), value_minor: 10 },
            ],
            &[GeneralLedgerBalance { account_id: "inventory".into(), debit_minor: 10, credit_minor: 0 }],
        );
        assert_eq!(result, Err(ReconciliationError::DuplicateInventoryAccount));
    }

    #[test]
    fn rejects_credit_normal_inventory_control_account() {
        let result = reconcile_inventory_to_general_ledger(
            "tenant-a", "SYP",
            &[InventoryValuation { account_id: "inventory".into(), value_minor: 0 }],
            &[GeneralLedgerBalance { account_id: "inventory".into(), debit_minor: 0, credit_minor: 1 }],
        );
        assert_eq!(result, Err(ReconciliationError::CreditExceedsDebit { account_id: "inventory".into() }));
    }

    #[test]
    fn rejects_missing_tenant_or_currency() {
        let result = reconcile_inventory_to_general_ledger("", "SYP", &[], &[]);
        assert_eq!(result, Err(ReconciliationError::MissingTenantOrCurrency));
    }
}
