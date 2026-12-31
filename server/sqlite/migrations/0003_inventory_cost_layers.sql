-- Inventory cost-layer provenance for Offline sales posting.
-- Remaining balances are mutable projections; inventory_movements and allocation rows remain history.

CREATE TABLE inventory_cost_layers (
    tenant_id TEXT NOT NULL,
    cost_layer_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    warehouse_id TEXT NOT NULL,
    source_document_id TEXT NOT NULL,
    received_quantity INTEGER NOT NULL CHECK(received_quantity > 0),
    remaining_quantity INTEGER NOT NULL CHECK(remaining_quantity >= 0 AND remaining_quantity <= received_quantity),
    original_cost_minor INTEGER NOT NULL CHECK(original_cost_minor >= 0),
    remaining_cost_minor INTEGER NOT NULL CHECK(remaining_cost_minor >= 0 AND remaining_cost_minor <= original_cost_minor),
    received_at TEXT NOT NULL,
    PRIMARY KEY (tenant_id, cost_layer_id),
    FOREIGN KEY (tenant_id, warehouse_id) REFERENCES warehouses(tenant_id, warehouse_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, source_document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT,
    CHECK((remaining_quantity = 0 AND remaining_cost_minor = 0) OR remaining_quantity > 0)
);

CREATE TRIGGER inventory_cost_layer_source_must_be_posted_purchase
BEFORE INSERT ON inventory_cost_layers
WHEN NOT EXISTS (
    SELECT 1 FROM business_documents source
    WHERE source.tenant_id = NEW.tenant_id
      AND source.document_id = NEW.source_document_id
      AND source.document_type = 'purchase'
      AND source.state = 'posted'
)
BEGIN
    SELECT RAISE(ABORT, 'cost layer source must be a posted purchase');
END;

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
  OR NEW.remaining_quantity > OLD.remaining_quantity
  OR NEW.remaining_cost_minor > OLD.remaining_cost_minor
  OR (NEW.remaining_quantity = OLD.remaining_quantity AND NEW.remaining_cost_minor <> OLD.remaining_cost_minor)
  OR (NEW.remaining_quantity <> OLD.remaining_quantity AND NEW.remaining_cost_minor > OLD.remaining_cost_minor)
BEGIN
    SELECT RAISE(ABORT, 'cost layer identity is immutable and balances cannot increase');
END;

CREATE INDEX inventory_cost_layers_issue_order
    ON inventory_cost_layers(tenant_id, product_id, warehouse_id, received_at, cost_layer_id);

CREATE TABLE inventory_cost_layer_events (
    tenant_id TEXT NOT NULL,
    event_id TEXT NOT NULL,
    cost_layer_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    event_kind TEXT NOT NULL CHECK(event_kind IN ('receipt', 'issue', 'return', 'adjustment')),
    quantity_delta INTEGER NOT NULL CHECK(quantity_delta <> 0),
    value_delta_minor INTEGER NOT NULL,
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, event_id),
    FOREIGN KEY (tenant_id, cost_layer_id) REFERENCES inventory_cost_layers(tenant_id, cost_layer_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT
);

CREATE INDEX inventory_cost_layer_events_history
    ON inventory_cost_layer_events(tenant_id, cost_layer_id, occurred_at);

CREATE TRIGGER inventory_cost_layer_record_receipt
AFTER INSERT ON inventory_cost_layers
BEGIN
    INSERT INTO inventory_cost_layer_events
        (tenant_id, event_id, cost_layer_id, document_id, event_kind, quantity_delta, value_delta_minor)
    VALUES
        (NEW.tenant_id,
         lower(hex(randomblob(16))),
         NEW.cost_layer_id,
         NEW.source_document_id,
         'receipt',
         NEW.received_quantity,
         NEW.original_cost_minor);
END;

CREATE TRIGGER inventory_cost_layer_events_no_update
BEFORE UPDATE ON inventory_cost_layer_events
BEGIN
    SELECT RAISE(ABORT, 'inventory cost layer events are append-only');
END;

CREATE TRIGGER inventory_cost_layer_events_no_delete
BEFORE DELETE ON inventory_cost_layer_events
BEGIN
    SELECT RAISE(ABORT, 'inventory cost layer events are append-only');
END;

-- Every sale allocation must reference a matching tenant/product/warehouse layer
-- and cannot consume more than its remaining quantity or carrying value.
CREATE TRIGGER sales_cost_allocation_validate_layer
BEFORE INSERT ON sales_cost_allocations
BEGIN
    SELECT CASE WHEN NOT EXISTS (
        SELECT 1
        FROM sales_lines line
        JOIN sales_documents sale
          ON sale.tenant_id = line.tenant_id AND sale.document_id = line.document_id
        JOIN inventory_cost_layers layer
          ON layer.tenant_id = line.tenant_id
         AND layer.cost_layer_id = NEW.cost_layer_id
         AND layer.product_id = line.product_id
         AND layer.warehouse_id = sale.warehouse_id
        WHERE line.tenant_id = NEW.tenant_id
          AND line.document_id = NEW.document_id
          AND line.line_id = NEW.line_id
          AND sale.document_kind = 'sale'
          AND layer.remaining_quantity >= NEW.quantity
          AND layer.remaining_cost_minor >= NEW.allocated_cost_minor
    ) THEN RAISE(ABORT, 'invalid or insufficient inventory cost layer') END;
END;

CREATE TRIGGER sales_cost_allocation_apply_layer
AFTER INSERT ON sales_cost_allocations
BEGIN
    UPDATE inventory_cost_layers
       SET remaining_quantity = remaining_quantity - NEW.quantity,
           remaining_cost_minor = remaining_cost_minor - NEW.allocated_cost_minor
     WHERE tenant_id = NEW.tenant_id
       AND cost_layer_id = NEW.cost_layer_id;

    INSERT INTO inventory_cost_layer_events
        (tenant_id, event_id, cost_layer_id, document_id, event_kind, quantity_delta, value_delta_minor)
    VALUES
        (NEW.tenant_id,
         lower(hex(randomblob(16))),
         NEW.cost_layer_id,
         NEW.document_id,
         'issue',
         -NEW.quantity,
         -NEW.allocated_cost_minor);
END;

-- Cost-layer allocations are only valid for a draft sale. Return cost must be
-- sourced from original-sale allocations by the applier, not a new layer issue.
CREATE TRIGGER sales_cost_allocation_sale_only
BEFORE INSERT ON sales_cost_allocations
WHEN (SELECT document_kind FROM sales_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.document_id) <> 'sale'
BEGIN
    SELECT RAISE(ABORT, 'new cost-layer issue is only valid for a sale');
END;
