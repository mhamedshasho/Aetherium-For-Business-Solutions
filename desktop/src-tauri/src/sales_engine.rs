use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::inventory_engine::{calculate_inventory_snapshot, InventoryMovement, InventoryMovementType};
use crate::invoice_engine::{calculate_invoice_totals, InvoiceLineInput};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SalesDocumentType {
    Sale,
    CustomerReturn,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SalesSettlementType {
    Cash,
    Credit,
    Mixed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesLineInput {
    pub line_id: String,
    pub product_id: String,
    pub variant_id: String,
    pub quantity: u64,
    pub unit_price_minor: u64,
    pub unit_cost_minor: u64,
    pub serial_numbers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesDocumentInput {
    pub document_id: String,
    pub idempotency_key: String,
    pub document_type: SalesDocumentType,
    pub source_sale_id: Option<String>,
    pub customer_id: String,
    pub warehouse_id: String,
    pub transaction_date: String,
    pub currency_code: String,
    pub settlement_type: SalesSettlementType,
    pub paid_minor: u64,
    pub discount_bps: u32,
    pub tax_bps: u32,
    pub lines: Vec<SalesLineInput>,
    /// Existing authoritative inventory movements, supplied in replay order.
    pub prior_inventory_movements: Vec<InventoryMovement>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalesDocumentResult {
    pub document_id: String,
    pub document_type: SalesDocumentType,
    pub customer_id: String,
    pub currency_code: String,
    pub subtotal_minor: i64,
    pub discount_minor: i64,
    pub tax_minor: i64,
    pub total_minor: i64,
    pub cost_of_goods_minor: u64,
    pub gross_profit_minor: i64,
    pub paid_minor: u64,
    pub customer_receivable_minor: i64,
    pub stock_movements: Vec<InventoryMovement>,
}

pub fn calculate_sales_document(input: &SalesDocumentInput) -> Result<SalesDocumentResult, String> {
    for (value, field) in [
        (input.document_id.trim(), "Document ID"),
        (input.idempotency_key.trim(), "Idempotency key"),
        (input.customer_id.trim(), "Customer ID"),
        (input.warehouse_id.trim(), "Warehouse ID"),
        (input.transaction_date.trim(), "Transaction date"),
    ] {
        if value.is_empty() {
            return Err(format!("{} is required", field));
        }
    }
    if input.currency_code.len() != 3 || !input.currency_code.chars().all(|c| c.is_ascii_uppercase()) {
        return Err("Currency code must be three uppercase letters".into());
    }
    if input.lines.is_empty() {
        return Err("A sales document must contain at least one line".into());
    }
    match input.document_type {
        SalesDocumentType::Sale if input.source_sale_id.as_ref().is_some_and(|v| !v.trim().is_empty()) => {
            return Err("A sale cannot reference a source sale".into());
        }
        SalesDocumentType::CustomerReturn if input.source_sale_id.as_deref().unwrap_or("").trim().is_empty() => {
            return Err("A customer return must reference its original sale".into());
        }
        _ => {}
    }

    let mut line_ids = HashSet::new();
    let mut invoice_lines = Vec::with_capacity(input.lines.len());
    let mut cost_of_goods = 0u64;
    let mut movements = input.prior_inventory_movements.clone();

    if input.document_type == SalesDocumentType::Sale {
        let snapshot = calculate_inventory_snapshot(&input.prior_inventory_movements)?;
        let mut available: HashMap<(String, String), u64> = snapshot.balances.into_iter()
            .map(|line| ((line.product_id, line.warehouse_id), line.quantity))
            .collect();

        for line in &input.lines {
            if line.line_id.trim().is_empty() || line.product_id.trim().is_empty()
                || line.variant_id.trim().is_empty() || line.quantity == 0 {
                return Err("Every sales line requires IDs and a positive quantity".into());
            }
            if !line_ids.insert(line.line_id.trim().to_string()) {
                return Err(format!("Duplicate sales line ID: {}", line.line_id));
            }
            if !line.serial_numbers.is_empty() && line.serial_numbers.len() as u64 != line.quantity {
                return Err(format!("Serial count must equal quantity on line {}", line.line_id));
            }
            let key = (line.product_id.trim().to_string(), input.warehouse_id.trim().to_string());
            let stock = available.get_mut(&key).ok_or_else(|| format!("No stock record for product {} in warehouse {}", line.product_id, input.warehouse_id))?;
            if *stock < line.quantity {
                return Err(format!("Insufficient stock for product {}: requested {}, available {}", line.product_id, line.quantity, *stock));
            }
            *stock -= line.quantity;
            cost_of_goods = cost_of_goods.checked_add(line.quantity.checked_mul(line.unit_cost_minor).ok_or("Cost of goods overflow")?)
                .ok_or("Cost of goods total overflow")?;
            invoice_lines.push(InvoiceLineInput {
                quantity_milli: line.quantity.checked_mul(1_000).ok_or("Invoice quantity overflow")?,
                unit_price_minor: line.unit_price_minor,
            });
            movements.push(InventoryMovement {
                movement_id: format!("{}:{}", input.document_id, line.line_id),
                idempotency_key: format!("{}:{}", input.idempotency_key, line.line_id),
                product_id: line.product_id.clone(),
                movement_type: InventoryMovementType::Sale,
                quantity: line.quantity,
                from_warehouse_id: Some(input.warehouse_id.clone()),
                to_warehouse_id: None,
                serial_numbers: line.serial_numbers.clone(),
                unit_cost_minor: Some(line.unit_cost_minor),
                reference: Some(input.document_id.clone()),
            });
            // Replay the proposed movement immediately so serialized IDs and warehouse
            // provenance are checked, not only aggregate quantity.
            calculate_inventory_snapshot(&movements)?;
        }
    } else {
        for line in &input.lines {
            if line.line_id.trim().is_empty() || line.product_id.trim().is_empty()
                || line.variant_id.trim().is_empty() || line.quantity == 0 {
                return Err("Every return line requires IDs and a positive quantity".into());
            }
            if !line_ids.insert(line.line_id.trim().to_string()) {
                return Err(format!("Duplicate return line ID: {}", line.line_id));
            }
            if line.serial_numbers.len() as u64 != line.quantity {
                return Err(format!("Return requires one serial number per unit on line {}", line.line_id));
            }
            cost_of_goods = cost_of_goods.checked_add(line.quantity.checked_mul(line.unit_cost_minor).ok_or("Returned inventory cost overflow")?)
                .ok_or("Returned inventory cost total overflow")?;
            invoice_lines.push(InvoiceLineInput {
                quantity_milli: line.quantity.checked_mul(1_000).ok_or("Invoice quantity overflow")?,
                unit_price_minor: line.unit_price_minor,
            });
            movements.push(InventoryMovement {
                movement_id: format!("{}:{}", input.document_id, line.line_id),
                idempotency_key: format!("{}:{}", input.idempotency_key, line.line_id),
                product_id: line.product_id.clone(),
                movement_type: InventoryMovementType::CustomerReturn,
                quantity: line.quantity,
                from_warehouse_id: None,
                to_warehouse_id: Some(input.warehouse_id.clone()),
                serial_numbers: line.serial_numbers.clone(),
                unit_cost_minor: Some(line.unit_cost_minor),
                reference: Some(input.source_sale_id.clone().unwrap_or_default()),
            });
        }
    }

    if input.document_type == SalesDocumentType::CustomerReturn {
        calculate_inventory_snapshot(&movements)?;
    }

    let totals = calculate_invoice_totals(&invoice_lines, input.discount_bps, input.tax_bps)?;
    let total = totals.total_minor;
    let total_abs = u64::try_from(total).map_err(|_| "Invalid negative invoice total")?;
    if input.paid_minor > total_abs {
        return Err("Paid amount cannot exceed the document total".into());
    }
    match input.settlement_type {
        SalesSettlementType::Cash if input.paid_minor != total_abs => return Err("Cash sale must be fully paid".into()),
        SalesSettlementType::Credit if input.paid_minor != 0 => return Err("Credit sale cannot include an immediate payment".into()),
        _ => {}
    }

    let (signed_cost, signed_profit, receivable) = match input.document_type {
        SalesDocumentType::Sale => {
            let cogs = i64::try_from(cost_of_goods).map_err(|_| "Cost of goods exceeds supported range")?;
            (cogs, total.checked_sub(cogs).ok_or("Gross profit overflow")?, total.checked_sub(i64::try_from(input.paid_minor).map_err(|_| "Paid amount too large")?).ok_or("Receivable overflow")?)
        }
        SalesDocumentType::CustomerReturn => {
            let credit = i64::try_from(cost_of_goods).map_err(|_| "Returned cost exceeds supported range")?;
            (-credit, total.checked_neg().ok_or("Return total overflow")?.checked_add(credit).ok_or("Return gross profit overflow")?, total.checked_neg().ok_or("Return receivable overflow")?.checked_add(i64::try_from(input.paid_minor).map_err(|_| "Refund amount too large")?).ok_or("Return receivable overflow")?)
        }
    };

    Ok(SalesDocumentResult {
        document_id: input.document_id.clone(),
        document_type: input.document_type,
        customer_id: input.customer_id.clone(),
        currency_code: input.currency_code.clone(),
        subtotal_minor: totals.subtotal_minor,
        discount_minor: totals.discount_minor,
        tax_minor: totals.tax_minor,
        total_minor: total,
        cost_of_goods_minor: signed_cost.unsigned_abs(),
        gross_profit_minor: signed_profit,
        paid_minor: input.paid_minor,
        customer_receivable_minor: receivable,
        stock_movements: movements.into_iter().skip(input.prior_inventory_movements.len()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt() -> InventoryMovement {
        InventoryMovement {
            movement_id: "IN-1".into(), idempotency_key: "IN-1".into(),
            product_id: "P1".into(), movement_type: InventoryMovementType::Receipt,
            quantity: 5, from_warehouse_id: None, to_warehouse_id: Some("WH1".into()),
            serial_numbers: vec![], unit_cost_minor: Some(600), reference: None,
        }
    }

    fn sale() -> SalesDocumentInput {
        SalesDocumentInput {
            document_id: "S-1".into(), idempotency_key: "S-1".into(),
            document_type: SalesDocumentType::Sale, source_sale_id: None,
            customer_id: "C1".into(), warehouse_id: "WH1".into(),
            transaction_date: "2026-12-29".into(), currency_code: "USD".into(),
            settlement_type: SalesSettlementType::Credit, paid_minor: 0,
            discount_bps: 0, tax_bps: 0,
            lines: vec![SalesLineInput {
                line_id: "L1".into(), product_id: "P1".into(), variant_id: "V1".into(),
                quantity: 2, unit_price_minor: 1_000, unit_cost_minor: 600,
                serial_numbers: vec![],
            }],
            prior_inventory_movements: vec![receipt()],
        }
    }

    #[test]
    fn calculates_credit_sale_profit_receivable_and_stock_movement() {
        let result = calculate_sales_document(&sale()).unwrap();
        assert_eq!(result.total_minor, 2_000);
        assert_eq!(result.cost_of_goods_minor, 1_200);
        assert_eq!(result.gross_profit_minor, 800);
        assert_eq!(result.customer_receivable_minor, 2_000);
        assert_eq!(result.stock_movements.len(), 1);
        assert_eq!(result.stock_movements[0].movement_type, InventoryMovementType::Sale);
    }

    #[test]
    fn rejects_insufficient_stock_and_invalid_cash_settlement() {
        let mut data = sale();
        data.lines[0].quantity = 6;
        assert!(calculate_sales_document(&data).unwrap_err().contains("Insufficient stock"));
        data = sale();
        data.settlement_type = SalesSettlementType::Cash;
        assert!(calculate_sales_document(&data).unwrap_err().contains("fully paid"));
    }

    #[test]
    fn builds_serialized_customer_return_movement() {
        let mut data = sale();
        data.document_type = SalesDocumentType::CustomerReturn;
        data.source_sale_id = Some("S-ORIGINAL".into());
        data.lines[0].serial_numbers = vec!["SN-1".into(), "SN-2".into()];
        let mut serialized_receipt = receipt();
        serialized_receipt.quantity = 2;
        serialized_receipt.serial_numbers = vec!["SN-1".into(), "SN-2".into()];
        let original_sale = InventoryMovement {
            movement_id: "S-ORIGINAL:L1".into(),
            idempotency_key: "S-ORIGINAL:L1".into(),
            product_id: "P1".into(),
            movement_type: InventoryMovementType::Sale,
            quantity: 2,
            from_warehouse_id: Some("WH1".into()),
            to_warehouse_id: None,
            serial_numbers: vec!["SN-1".into(), "SN-2".into()],
            unit_cost_minor: Some(600),
            reference: Some("S-ORIGINAL".into()),
        };
        data.prior_inventory_movements = vec![serialized_receipt, original_sale];
        let result = calculate_sales_document(&data).unwrap();
        assert_eq!(result.stock_movements[0].movement_type, InventoryMovementType::CustomerReturn);
        assert_eq!(result.customer_receivable_minor, -2_000);
    }
}
