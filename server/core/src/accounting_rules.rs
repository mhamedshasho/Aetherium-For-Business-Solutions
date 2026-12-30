//! Provider-neutral accounting journal builders for sales and purchases.
//! Amounts are already converted to the tenant's functional currency and
//! represented in integer minor units. Tax policy and account mapping are
//! explicit inputs; this module does not infer jurisdiction-specific rules.

use crate::journal::{validate_journal, JournalEntry, JournalLine, JournalValidationError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountingRuleError {
    MissingAccount,
    ZeroGrossAmount,
    AmountOverflow,
    AmountsDoNotReconcile,
    InvalidJournal(JournalValidationError),
}

fn account(value: &str) -> Result<String, AccountingRuleError> {
    if value.trim().is_empty() { Err(AccountingRuleError::MissingAccount) }
    else { Ok(value.to_owned()) }
}

fn line(account_id: &str, debit_minor: u64, credit_minor: u64) -> Result<JournalLine, AccountingRuleError> {
    Ok(JournalLine { account_id: account(account_id)?, debit_minor, credit_minor })
}

fn finish(tenant_id: &str, document_id: &str, lines: Vec<JournalLine>) -> Result<JournalEntry, AccountingRuleError> {
    let entry = JournalEntry { tenant_id: tenant_id.to_owned(), document_id: document_id.to_owned(), lines };
    validate_journal(&entry).map_err(AccountingRuleError::InvalidJournal)?;
    Ok(entry)
}

/// Sale settlement is the revenue plus tax. COGS is posted separately against stock.
pub struct SaleAccountingInput<'a> {
    pub tenant_id: &'a str,
    pub document_id: &'a str,
    pub settlement_account_id: &'a str,
    pub revenue_account_id: &'a str,
    pub tax_payable_account_id: Option<&'a str>,
    pub inventory_account_id: &'a str,
    pub cogs_account_id: &'a str,
    pub gross_minor: u64,
    pub revenue_minor: u64,
    pub tax_minor: u64,
    pub cogs_minor: u64,
}

pub fn build_sale_journal(input: SaleAccountingInput<'_>) -> Result<JournalEntry, AccountingRuleError> {
    if input.gross_minor == 0 { return Err(AccountingRuleError::ZeroGrossAmount); }
    if input.revenue_minor == 0 { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let expected = input.revenue_minor.checked_add(input.tax_minor).ok_or(AccountingRuleError::AmountOverflow)?;
    if expected != input.gross_minor { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let mut lines = vec![
        line(input.settlement_account_id, input.gross_minor, 0)?,
        line(input.revenue_account_id, 0, input.revenue_minor)?,
    ];
    if input.tax_minor > 0 {
        lines.push(line(input.tax_payable_account_id.ok_or(AccountingRuleError::MissingAccount)?, 0, input.tax_minor)?);
    }
    if input.cogs_minor > 0 {
        lines.push(line(input.cogs_account_id, input.cogs_minor, 0)?);
        lines.push(line(input.inventory_account_id, 0, input.cogs_minor)?);
    }
    finish(input.tenant_id, input.document_id, lines)
}

/// Inventory cost includes allocated landed cost. Recoverable tax is explicit
/// and excluded from inventory cost.
pub struct PurchaseAccountingInput<'a> {
    pub tenant_id: &'a str,
    pub document_id: &'a str,
    pub payable_account_id: &'a str,
    pub inventory_account_id: &'a str,
    pub recoverable_tax_account_id: Option<&'a str>,
    pub gross_minor: u64,
    pub inventory_cost_minor: u64,
    pub recoverable_tax_minor: u64,
}

pub fn build_purchase_journal(input: PurchaseAccountingInput<'_>) -> Result<JournalEntry, AccountingRuleError> {
    if input.gross_minor == 0 { return Err(AccountingRuleError::ZeroGrossAmount); }
    if input.inventory_cost_minor == 0 { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let expected = input.inventory_cost_minor.checked_add(input.recoverable_tax_minor).ok_or(AccountingRuleError::AmountOverflow)?;
    if expected != input.gross_minor { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let mut lines = vec![
        line(input.inventory_account_id, input.inventory_cost_minor, 0)?,
        line(input.payable_account_id, 0, input.gross_minor)?,
    ];
    if input.recoverable_tax_minor > 0 {
        lines.push(line(input.recoverable_tax_account_id.ok_or(AccountingRuleError::MissingAccount)?, input.recoverable_tax_minor, 0)?);
    }
    finish(input.tenant_id, input.document_id, lines)
}



/// Partial or full customer return. Refund amount is revenue returned plus
/// associated output tax. Restocked goods reverse the original COGS/inventory
/// amount; non-restockable goods must not set restock_cost_minor.
pub struct SalesReturnAccountingInput<'a> {
    pub tenant_id: &'a str, pub document_id: &'a str,
    pub refund_account_id: &'a str, pub sales_returns_account_id: &'a str,
    pub tax_payable_account_id: Option<&'a str>, pub inventory_account_id: &'a str,
    pub cogs_account_id: &'a str, pub gross_refund_minor: u64,
    pub revenue_return_minor: u64, pub tax_reversal_minor: u64, pub restock_cost_minor: u64,
}

pub fn build_sales_return_journal(input: SalesReturnAccountingInput<'_>) -> Result<JournalEntry, AccountingRuleError> {
    if input.gross_refund_minor == 0 { return Err(AccountingRuleError::ZeroGrossAmount); }
    if input.revenue_return_minor == 0 { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let expected = input.revenue_return_minor.checked_add(input.tax_reversal_minor).ok_or(AccountingRuleError::AmountOverflow)?;
    if expected != input.gross_refund_minor { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let mut lines = vec![
        line(input.sales_returns_account_id, input.revenue_return_minor, 0)?,
        line(input.refund_account_id, 0, input.gross_refund_minor)?,
    ];
    if input.tax_reversal_minor > 0 {
        lines.push(line(input.tax_payable_account_id.ok_or(AccountingRuleError::MissingAccount)?, input.tax_reversal_minor, 0)?);
    }
    if input.restock_cost_minor > 0 {
        lines.push(line(input.inventory_account_id, input.restock_cost_minor, 0)?);
        lines.push(line(input.cogs_account_id, 0, input.restock_cost_minor)?);
    }
    finish(input.tenant_id, input.document_id, lines)
}

/// Supplier return reverses payable and exact inventory/tax values allocated
/// to returned goods. Caller supplies proportional landed-cost reversals.
pub struct PurchaseReturnAccountingInput<'a> {
    pub tenant_id: &'a str, pub document_id: &'a str,
    pub payable_account_id: &'a str, pub inventory_account_id: &'a str,
    pub recoverable_tax_account_id: Option<&'a str>, pub supplier_credit_minor: u64,
    pub inventory_cost_reversal_minor: u64, pub recoverable_tax_reversal_minor: u64,
}

pub fn build_purchase_return_journal(input: PurchaseReturnAccountingInput<'_>) -> Result<JournalEntry, AccountingRuleError> {
    if input.supplier_credit_minor == 0 { return Err(AccountingRuleError::ZeroGrossAmount); }
    if input.inventory_cost_reversal_minor == 0 { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let expected = input.inventory_cost_reversal_minor.checked_add(input.recoverable_tax_reversal_minor).ok_or(AccountingRuleError::AmountOverflow)?;
    if expected != input.supplier_credit_minor { return Err(AccountingRuleError::AmountsDoNotReconcile); }
    let mut lines = vec![
        line(input.payable_account_id, input.supplier_credit_minor, 0)?,
        line(input.inventory_account_id, 0, input.inventory_cost_reversal_minor)?,
    ];
    if input.recoverable_tax_reversal_minor > 0 {
        lines.push(line(input.recoverable_tax_account_id.ok_or(AccountingRuleError::MissingAccount)?, 0, input.recoverable_tax_reversal_minor)?);
    }
    finish(input.tenant_id, input.document_id, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sale_posts_settlement_revenue_tax_and_cogs() {
        let entry = build_sale_journal(SaleAccountingInput {
            tenant_id: "t1", document_id: "sale1", settlement_account_id: "ar",
            revenue_account_id: "revenue", tax_payable_account_id: Some("tax"),
            inventory_account_id: "inventory", cogs_account_id: "cogs",
            gross_minor: 11500, revenue_minor: 10000, tax_minor: 1500, cogs_minor: 6000,
        }).unwrap();
        let totals = validate_journal(&entry).unwrap();
        assert_eq!(totals.total_debit, 17500);
        assert_eq!(totals.total_credit, 17500);
    }

    #[test]
    fn purchase_posts_landed_inventory_cost_tax_and_payable() {
        let entry = build_purchase_journal(PurchaseAccountingInput {
            tenant_id: "t1", document_id: "purchase1", payable_account_id: "ap",
            inventory_account_id: "inventory", recoverable_tax_account_id: Some("input_tax"),
            gross_minor: 12500, inventory_cost_minor: 10000, recoverable_tax_minor: 2500,
        }).unwrap();
        let totals = validate_journal(&entry).unwrap();
        assert_eq!(totals.total_debit, 12500);
        assert_eq!(totals.total_credit, 12500);
    }

    #[test]
    fn rejects_sale_when_revenue_and_tax_do_not_equal_gross() {
        let result = build_sale_journal(SaleAccountingInput {
            tenant_id: "t1", document_id: "sale1", settlement_account_id: "cash",
            revenue_account_id: "revenue", tax_payable_account_id: None,
            inventory_account_id: "inventory", cogs_account_id: "cogs",
            gross_minor: 100, revenue_minor: 90, tax_minor: 0, cogs_minor: 0,
        });
        assert_eq!(result, Err(AccountingRuleError::AmountsDoNotReconcile));
    }

    #[test]
    fn sales_return_reverses_revenue_tax_and_restocked_cogs() {
        let entry = build_sales_return_journal(SalesReturnAccountingInput {
            tenant_id: "t1", document_id: "return-sale-1", refund_account_id: "cash",
            sales_returns_account_id: "sales_returns", tax_payable_account_id: Some("tax"),
            inventory_account_id: "inventory", cogs_account_id: "cogs",
            gross_refund_minor: 5750, revenue_return_minor: 5000,
            tax_reversal_minor: 750, restock_cost_minor: 3000,
        }).unwrap();
        let totals = validate_journal(&entry).unwrap();
        assert_eq!(totals.total_debit, 8750);
        assert_eq!(totals.total_credit, 8750);
    }

    #[test]
    fn purchase_return_reverses_payable_inventory_and_tax() {
        let entry = build_purchase_return_journal(PurchaseReturnAccountingInput {
            tenant_id: "t1", document_id: "return-purchase-1", payable_account_id: "ap",
            inventory_account_id: "inventory", recoverable_tax_account_id: Some("input_tax"),
            supplier_credit_minor: 6250, inventory_cost_reversal_minor: 5000,
            recoverable_tax_reversal_minor: 1250,
        }).unwrap();
        let totals = validate_journal(&entry).unwrap();
        assert_eq!(totals.total_debit, 6250);
        assert_eq!(totals.total_credit, 6250);
    }

    #[test]
    fn purchase_return_rejects_non_reconciling_amounts() {
        let result = build_purchase_return_journal(PurchaseReturnAccountingInput {
            tenant_id: "t1", document_id: "return-purchase-1", payable_account_id: "ap",
            inventory_account_id: "inventory", recoverable_tax_account_id: None,
            supplier_credit_minor: 100, inventory_cost_reversal_minor: 90,
            recoverable_tax_reversal_minor: 0,
        });
        assert_eq!(result, Err(AccountingRuleError::AmountsDoNotReconcile));
    }
}


/// Damage, expiry or loss write-off. The exact carrying value is supplied by
/// the authoritative inventory costing engine; this builder never estimates it.
pub struct InventoryWriteOffAccountingInput<'a> {
    pub tenant_id: &'a str,
    pub document_id: &'a str,
    pub loss_account_id: &'a str,
    pub inventory_account_id: &'a str,
    pub inventory_cost_minor: u64,
}

pub fn build_inventory_write_off_journal(
    input: InventoryWriteOffAccountingInput<'_>,
) -> Result<JournalEntry, AccountingRuleError> {
    if input.inventory_cost_minor == 0 {
        return Err(AccountingRuleError::AmountsDoNotReconcile);
    }
    finish(input.tenant_id, input.document_id, vec![
        line(input.loss_account_id, input.inventory_cost_minor, 0)?,
        line(input.inventory_account_id, 0, input.inventory_cost_minor)?,
    ])
}

#[cfg(test)]
mod inventory_write_off_tests {
    use super::*;

    #[test]
    fn write_off_debits_loss_and_credits_inventory_at_exact_cost() {
        let entry = build_inventory_write_off_journal(InventoryWriteOffAccountingInput {
            tenant_id: "t1",
            document_id: "writeoff-1",
            loss_account_id: "inventory_loss",
            inventory_account_id: "inventory",
            inventory_cost_minor: 12_500,
        }).unwrap();
        let totals = validate_journal(&entry).unwrap();
        assert_eq!(totals.total_debit, 12_500);
        assert_eq!(totals.total_credit, 12_500);
        assert_eq!(entry.lines[0].account_id, "inventory_loss");
        assert_eq!(entry.lines[1].account_id, "inventory");
    }

    #[test]
    fn write_off_rejects_zero_cost() {
        let result = build_inventory_write_off_journal(InventoryWriteOffAccountingInput {
            tenant_id: "t1",
            document_id: "writeoff-1",
            loss_account_id: "inventory_loss",
            inventory_account_id: "inventory",
            inventory_cost_minor: 0,
        });
        assert_eq!(result, Err(AccountingRuleError::AmountsDoNotReconcile));
    }

    #[test]
    fn write_off_requires_both_accounts() {
        let result = build_inventory_write_off_journal(InventoryWriteOffAccountingInput {
            tenant_id: "t1",
            document_id: "writeoff-1",
            loss_account_id: "",
            inventory_account_id: "inventory",
            inventory_cost_minor: 500,
        });
        assert_eq!(result, Err(AccountingRuleError::MissingAccount));
    }
}
