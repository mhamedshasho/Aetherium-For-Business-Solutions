-- Persist exact customer-return cost provenance.
-- The trusted posting applier must insert a restoration allocation and then
-- increase the matching cost layer in the same BEGIN IMMEDIATE transaction.

CREATE TABLE sales_return_cost_allocations (
    tenant_id TEXT NOT NULL,
    return_document_id TEXT NOT NULL,
    return_line_id TEXT NOT NULL,
    original_document_id TEXT NOT NULL,
    original_line_id TEXT NOT NULL,
    original_allocation_number INTEGER NOT NULL CHECK(original_allocation_number > 0),
    cost_layer_id TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK(quantity > 0),
    restored_cost_minor INTEGER NOT NULL CHECK(restored_cost_minor >= 0),
    PRIMARY KEY (
        tenant_id, return_document_id, return_line_id,
        original_document_id, original_line_id, original_allocation_number
    ),
    FOREIGN KEY (
        tenant_id, return_document_id, return_line_id,
        original_document_id, original_line_id
    ) REFERENCES sales_return_allocations(
        tenant_id, return_document_id, return_line_id,
        original_document_id, original_line_id
    ) ON DELETE RESTRICT,
    FOREIGN KEY (
        tenant_id, original_document_id, original_line_id, original_allocation_number
    ) REFERENCES sales_cost_allocations(
        tenant_id, document_id, line_id, allocation_number
    ) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, cost_layer_id)
        REFERENCES inventory_cost_layers(tenant_id, cost_layer_id) ON DELETE RESTRICT
);

CREATE INDEX sales_return_cost_allocations_source
    ON sales_return_cost_allocations(
        tenant_id, original_document_id, original_line_id, original_allocation_number
    );

CREATE TRIGGER sales_return_cost_allocation_validate
BEFORE INSERT ON sales_return_cost_allocations
BEGIN
    SELECT CASE WHEN NOT EXISTS (
        SELECT 1
        FROM sales_documents returned
        JOIN business_documents return_state
          ON return_state.tenant_id = returned.tenant_id
         AND return_state.document_id = returned.document_id
        JOIN sales_documents original
          ON original.tenant_id = returned.tenant_id
         AND original.document_id = returned.source_sale_document_id
        JOIN business_documents original_state
          ON original_state.tenant_id = original.tenant_id
         AND original_state.document_id = original.document_id
        JOIN sales_cost_allocations source_cost
          ON source_cost.tenant_id = NEW.tenant_id
         AND source_cost.document_id = NEW.original_document_id
         AND source_cost.line_id = NEW.original_line_id
         AND source_cost.allocation_number = NEW.original_allocation_number
         AND source_cost.cost_layer_id = NEW.cost_layer_id
        JOIN sales_lines return_line
          ON return_line.tenant_id = NEW.tenant_id
         AND return_line.document_id = NEW.return_document_id
         AND return_line.line_id = NEW.return_line_id
        JOIN sales_lines original_line
          ON original_line.tenant_id = NEW.tenant_id
         AND original_line.document_id = NEW.original_document_id
         AND original_line.line_id = NEW.original_line_id
        JOIN inventory_cost_layers layer
          ON layer.tenant_id = NEW.tenant_id
         AND layer.cost_layer_id = NEW.cost_layer_id
         AND layer.product_id = original_line.product_id
         AND layer.warehouse_id = original.warehouse_id
        WHERE returned.tenant_id = NEW.tenant_id
          AND returned.document_id = NEW.return_document_id
          AND returned.document_kind = 'customer_return'
          AND returned.source_sale_document_id = NEW.original_document_id
          AND original.document_kind = 'sale'
          AND original_state.state = 'posted'
          AND return_state.state = 'draft'
          AND return_line.product_id = original_line.product_id
          AND return_line.variant_id = original_line.variant_id
    ) THEN RAISE(ABORT, 'return cost allocation does not match original sale provenance') END;

    SELECT CASE WHEN (
        SELECT COALESCE(SUM(existing.quantity), 0)
        FROM sales_return_cost_allocations existing
        JOIN business_documents existing_state
          ON existing_state.tenant_id = existing.tenant_id
         AND existing_state.document_id = existing.return_document_id
        WHERE existing.tenant_id = NEW.tenant_id
          AND existing.original_document_id = NEW.original_document_id
          AND existing.original_line_id = NEW.original_line_id
          AND existing.original_allocation_number = NEW.original_allocation_number
          AND (
              existing_state.state = 'posted'
              OR existing.return_document_id = NEW.return_document_id
          )
    ) + NEW.quantity > (
        SELECT quantity FROM sales_cost_allocations
        WHERE tenant_id = NEW.tenant_id
          AND document_id = NEW.original_document_id
          AND line_id = NEW.original_line_id
          AND allocation_number = NEW.original_allocation_number
    ) THEN RAISE(ABORT, 'return cost quantity exceeds original cost allocation') END;
END;

CREATE TRIGGER sales_return_cost_allocations_no_update
BEFORE UPDATE ON sales_return_cost_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales return cost allocations are immutable');
END;

CREATE TRIGGER sales_return_cost_allocations_no_delete
BEFORE DELETE ON sales_return_cost_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales return cost allocations are immutable');
END;

CREATE TRIGGER sales_return_cost_allocations_no_insert_after_post
BEFORE INSERT ON sales_return_cost_allocations
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.return_document_id) <> 'draft'
BEGIN
    SELECT RAISE(ABORT, 'cannot add cost restoration to a non-draft return');
END;

-- Cost-layer balances may increase only by an exact, not-yet-applied return
-- allocation. The AFTER trigger records the immutable event in the same txn.
DROP TRIGGER inventory_cost_layer_identity_immutable;

CREATE TRIGGER inventory_cost_layer_identity_immutable
BEFORE UPDATE ON inventory_cost_layers
WHEN NEW.tenant_id <> OLD.tenant_id
  OR NEW.cost_layer_id <> OLD.cost_layer_id
  OR NEW.product_id <> OLD.product_id
  OR NEW.warehouse_id <> OLD.warehouse_id
  OR NEW.source_document_id <> OLD.source_document_id
  OR NEW.received_quantity <> OLD.received_quantity
  OR NEW.original_cost_minor <> OLD.original_cost_minor
  OR NEW.received_at <> OLD.received_at
  OR NEW.remaining_quantity > OLD.received_quantity
  OR NEW.remaining_cost_minor > OLD.original_cost_minor
  OR (NEW.remaining_quantity < OLD.remaining_quantity AND NEW.remaining_cost_minor > OLD.remaining_cost_minor)
  OR (NEW.remaining_quantity > OLD.remaining_quantity AND NEW.remaining_cost_minor < OLD.remaining_cost_minor)
  OR (NEW.remaining_quantity = OLD.remaining_quantity AND NEW.remaining_cost_minor <> OLD.remaining_cost_minor)
  OR (NEW.remaining_quantity <> OLD.remaining_quantity AND NEW.remaining_cost_minor = OLD.remaining_cost_minor)
  OR (
      NEW.remaining_quantity > OLD.remaining_quantity
      AND NOT EXISTS (
          SELECT 1
          FROM sales_return_cost_allocations allocation
          JOIN business_documents returned
            ON returned.tenant_id = allocation.tenant_id
           AND returned.document_id = allocation.return_document_id
          WHERE allocation.tenant_id = OLD.tenant_id
            AND allocation.cost_layer_id = OLD.cost_layer_id
            AND returned.state = 'draft'
            AND allocation.quantity = NEW.remaining_quantity - OLD.remaining_quantity
            AND allocation.restored_cost_minor = NEW.remaining_cost_minor - OLD.remaining_cost_minor
            AND (
                SELECT COUNT(*)
                FROM sales_return_cost_allocations candidate
                JOIN business_documents candidate_state
                  ON candidate_state.tenant_id = candidate.tenant_id
                 AND candidate_state.document_id = candidate.return_document_id
                WHERE candidate.tenant_id = allocation.tenant_id
                  AND candidate.return_document_id = allocation.return_document_id
                  AND candidate.cost_layer_id = allocation.cost_layer_id
                  AND candidate.quantity = allocation.quantity
                  AND candidate.restored_cost_minor = allocation.restored_cost_minor
                  AND candidate_state.state = 'draft'
            ) > (
                SELECT COUNT(*)
                FROM inventory_cost_layer_events event
                WHERE event.tenant_id = allocation.tenant_id
                  AND event.document_id = allocation.return_document_id
                  AND event.cost_layer_id = allocation.cost_layer_id
                  AND event.event_kind = 'return'
                  AND event.quantity_delta = allocation.quantity
                  AND event.value_delta_minor = allocation.restored_cost_minor
            )
      )
  )
BEGIN
    SELECT RAISE(ABORT, 'cost layer balance change is not backed by an exact return allocation');
END;

CREATE TRIGGER inventory_cost_layer_record_return
AFTER UPDATE ON inventory_cost_layers
WHEN NEW.remaining_quantity > OLD.remaining_quantity
BEGIN
    INSERT INTO inventory_cost_layer_events
        (tenant_id, event_id, cost_layer_id, document_id, event_kind, quantity_delta, value_delta_minor)
    SELECT
        allocation.tenant_id,
        lower(hex(randomblob(16))),
        allocation.cost_layer_id,
        allocation.return_document_id,
        'return',
        allocation.quantity,
        allocation.restored_cost_minor
    FROM sales_return_cost_allocations allocation
    JOIN business_documents returned
      ON returned.tenant_id = allocation.tenant_id
     AND returned.document_id = allocation.return_document_id
    WHERE allocation.tenant_id = OLD.tenant_id
      AND allocation.cost_layer_id = OLD.cost_layer_id
      AND returned.state = 'draft'
      AND allocation.quantity = NEW.remaining_quantity - OLD.remaining_quantity
      AND allocation.restored_cost_minor = NEW.remaining_cost_minor - OLD.remaining_cost_minor
      AND (
          SELECT COUNT(*)
          FROM sales_return_cost_allocations candidate
          JOIN business_documents candidate_state
            ON candidate_state.tenant_id = candidate.tenant_id
           AND candidate_state.document_id = candidate.return_document_id
          WHERE candidate.tenant_id = allocation.tenant_id
            AND candidate.return_document_id = allocation.return_document_id
            AND candidate.cost_layer_id = allocation.cost_layer_id
            AND candidate.quantity = allocation.quantity
            AND candidate.restored_cost_minor = allocation.restored_cost_minor
            AND candidate_state.state = 'draft'
      ) > (
          SELECT COUNT(*)
          FROM inventory_cost_layer_events event
          WHERE event.tenant_id = allocation.tenant_id
            AND event.document_id = allocation.return_document_id
            AND event.cost_layer_id = allocation.cost_layer_id
            AND event.event_kind = 'return'
            AND event.quantity_delta = allocation.quantity
            AND event.value_delta_minor = allocation.restored_cost_minor
      )
    LIMIT 1;
END;
