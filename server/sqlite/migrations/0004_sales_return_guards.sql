-- Enforce source-linked customer return quantities before posting.
-- The posting applier still validates amounts, refunds, tax and cost restoration.

CREATE TRIGGER sales_return_allocation_validate_source_and_quantity
BEFORE INSERT ON sales_return_allocations
BEGIN
    SELECT CASE WHEN NOT EXISTS (
        SELECT 1
        FROM sales_documents returned
        JOIN sales_documents original
          ON original.tenant_id = returned.tenant_id
         AND original.document_id = returned.source_sale_document_id
        JOIN sales_lines return_line
          ON return_line.tenant_id = NEW.tenant_id
         AND return_line.document_id = NEW.return_document_id
         AND return_line.line_id = NEW.return_line_id
        JOIN sales_lines original_line
          ON original_line.tenant_id = NEW.tenant_id
         AND original_line.document_id = NEW.original_document_id
         AND original_line.line_id = NEW.original_line_id
        JOIN business_documents original_state
          ON original_state.tenant_id = original.tenant_id
         AND original_state.document_id = original.document_id
        WHERE returned.tenant_id = NEW.tenant_id
          AND returned.document_id = NEW.return_document_id
          AND returned.document_kind = 'customer_return'
          AND returned.source_sale_document_id = NEW.original_document_id
          AND original.document_kind = 'sale'
          AND original.customer_id = returned.customer_id
          AND original.warehouse_id = returned.warehouse_id
          AND original_state.state = 'posted'
          AND return_line.product_id = original_line.product_id
          AND return_line.variant_id = original_line.variant_id
          AND NEW.quantity <= original_line.quantity
    ) THEN RAISE(ABORT, 'return allocation does not match a posted source sale line') END;

    SELECT CASE WHEN (
        SELECT COALESCE(SUM(existing.quantity), 0)
        FROM sales_return_allocations existing
        JOIN sales_documents existing_return
          ON existing_return.tenant_id = existing.tenant_id
         AND existing_return.document_id = existing.return_document_id
        WHERE existing.tenant_id = NEW.tenant_id
          AND existing.original_document_id = NEW.original_document_id
          AND existing.original_line_id = NEW.original_line_id
          AND existing_return.document_kind = 'customer_return'
    ) + NEW.quantity > (
        SELECT original_line.quantity
        FROM sales_lines original_line
        WHERE original_line.tenant_id = NEW.tenant_id
          AND original_line.document_id = NEW.original_document_id
          AND original_line.line_id = NEW.original_line_id
    ) THEN RAISE(ABORT, 'cumulative return quantity exceeds original sale quantity') END;
END;
