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


END;


-- Draft returns do not reserve sold quantity indefinitely. The cumulative
-- limit is enforced atomically when a return is posted.
CREATE TRIGGER business_document_sales_return_post_guard
BEFORE UPDATE OF state ON business_documents
WHEN NEW.state = 'posted'
 AND OLD.state = 'draft'
 AND NEW.document_type = 'customer_return'
BEGIN
    SELECT CASE WHEN NOT EXISTS (
        SELECT 1 FROM sales_return_allocations allocation
        WHERE allocation.tenant_id = NEW.tenant_id
          AND allocation.return_document_id = NEW.document_id
    ) THEN RAISE(ABORT, 'customer return requires at least one source allocation') END;

    SELECT CASE WHEN EXISTS (
        SELECT 1
        FROM sales_lines return_line
        WHERE return_line.tenant_id = NEW.tenant_id
          AND return_line.document_id = NEW.document_id
          AND (
              SELECT COALESCE(SUM(allocation.quantity), 0)
              FROM sales_return_allocations allocation
              WHERE allocation.tenant_id = return_line.tenant_id
                AND allocation.return_document_id = return_line.document_id
                AND allocation.return_line_id = return_line.line_id
          ) <> return_line.quantity
    ) THEN RAISE(ABORT, 'return line quantity must be fully allocated to source sale lines') END;

    SELECT CASE WHEN EXISTS (
        SELECT 1
        FROM sales_return_allocations allocation
        JOIN sales_documents current_return
          ON current_return.tenant_id = allocation.tenant_id
         AND current_return.document_id = allocation.return_document_id
        JOIN sales_lines original_line
          ON original_line.tenant_id = allocation.tenant_id
         AND original_line.document_id = allocation.original_document_id
         AND original_line.line_id = allocation.original_line_id
        WHERE allocation.tenant_id = NEW.tenant_id
          AND allocation.return_document_id = NEW.document_id
          AND (
              SELECT COALESCE(SUM(all_returns.quantity), 0)
              FROM sales_return_allocations all_returns
              JOIN business_documents return_state
                ON return_state.tenant_id = all_returns.tenant_id
               AND return_state.document_id = all_returns.return_document_id
              WHERE all_returns.tenant_id = allocation.tenant_id
                AND all_returns.original_document_id = allocation.original_document_id
                AND all_returns.original_line_id = allocation.original_line_id
                AND (
                    return_state.state = 'posted'
                    OR all_returns.return_document_id = NEW.document_id
                )
          ) > original_line.quantity
    ) THEN RAISE(ABORT, 'cumulative posted return quantity exceeds original sale quantity') END;
END;
