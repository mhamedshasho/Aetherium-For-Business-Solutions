-- Sales posting persistence foundation.
-- All monetary values are integer minor units in the document/functional currency.
-- This migration intentionally stores posted effects as relational records.

CREATE TABLE customers (
    tenant_id TEXT NOT NULL,
    customer_id TEXT NOT NULL,
    display_name TEXT NOT NULL CHECK(length(trim(display_name)) > 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, customer_id),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE product_variants (
    tenant_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    variant_id TEXT NOT NULL,
    sku TEXT NOT NULL COLLATE NOCASE,
    tracking_mode TEXT NOT NULL CHECK(tracking_mode IN ('bulk', 'serialized')),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, variant_id),
    UNIQUE (tenant_id, sku),
    UNIQUE (tenant_id, product_id, variant_id),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE chart_accounts (
    tenant_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    account_code TEXT NOT NULL,
    account_name TEXT NOT NULL CHECK(length(trim(account_name)) > 0),
    account_type TEXT NOT NULL CHECK(account_type IN ('asset', 'liability', 'equity', 'revenue', 'expense')),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, account_id),
    UNIQUE (tenant_id, account_code),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE cashboxes (
    tenant_id TEXT NOT NULL,
    cashbox_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    account_id TEXT NOT NULL,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    currency_code TEXT NOT NULL CHECK(length(currency_code) = 3),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, cashbox_id),
    FOREIGN KEY (tenant_id, branch_id) REFERENCES branches(tenant_id, branch_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, account_id) REFERENCES chart_accounts(tenant_id, account_id) ON DELETE RESTRICT
);

CREATE TABLE sales_documents (
    tenant_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    customer_id TEXT NOT NULL,
    warehouse_id TEXT NOT NULL,
    document_kind TEXT NOT NULL CHECK(document_kind IN ('sale', 'customer_return')),
    source_sale_document_id TEXT,
    currency_code TEXT NOT NULL CHECK(length(currency_code) = 3),
    settlement_type TEXT NOT NULL CHECK(settlement_type IN ('cash', 'credit', 'mixed')),
    subtotal_minor INTEGER NOT NULL CHECK(subtotal_minor >= 0),
    discount_minor INTEGER NOT NULL CHECK(discount_minor >= 0),
    tax_minor INTEGER NOT NULL CHECK(tax_minor >= 0),
    total_minor INTEGER NOT NULL CHECK(total_minor >= 0),
    paid_minor INTEGER NOT NULL CHECK(paid_minor >= 0 AND paid_minor <= total_minor),
    cost_of_goods_minor INTEGER NOT NULL CHECK(cost_of_goods_minor >= 0),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, document_id),
    FOREIGN KEY (tenant_id, document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers(tenant_id, customer_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, warehouse_id) REFERENCES warehouses(tenant_id, warehouse_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, source_sale_document_id) REFERENCES sales_documents(tenant_id, document_id) ON DELETE RESTRICT,
    CHECK((document_kind = 'sale' AND source_sale_document_id IS NULL) OR
          (document_kind = 'customer_return' AND source_sale_document_id IS NOT NULL))
);

CREATE TABLE sales_lines (
    tenant_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    line_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    variant_id TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK(quantity > 0),
    unit_price_minor INTEGER NOT NULL CHECK(unit_price_minor >= 0),
    line_discount_minor INTEGER NOT NULL DEFAULT 0 CHECK(line_discount_minor >= 0),
    line_tax_minor INTEGER NOT NULL DEFAULT 0 CHECK(line_tax_minor >= 0),
    line_total_minor INTEGER NOT NULL CHECK(line_total_minor >= 0),
    PRIMARY KEY (tenant_id, document_id, line_id),
    FOREIGN KEY (tenant_id, document_id) REFERENCES sales_documents(tenant_id, document_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, product_id, variant_id) REFERENCES product_variants(tenant_id, product_id, variant_id) ON DELETE RESTRICT
);

CREATE TABLE sales_cost_allocations (
    tenant_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    line_id TEXT NOT NULL,
    allocation_number INTEGER NOT NULL CHECK(allocation_number > 0),
    cost_layer_id TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK(quantity > 0),
    allocated_cost_minor INTEGER NOT NULL CHECK(allocated_cost_minor >= 0),
    PRIMARY KEY (tenant_id, document_id, line_id, allocation_number),
    FOREIGN KEY (tenant_id, document_id, line_id) REFERENCES sales_lines(tenant_id, document_id, line_id) ON DELETE RESTRICT
);

CREATE TABLE customer_ledger_entries (
    tenant_id TEXT NOT NULL,
    entry_id TEXT NOT NULL,
    customer_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    currency_code TEXT NOT NULL CHECK(length(currency_code) = 3),
    debit_minor INTEGER NOT NULL DEFAULT 0 CHECK(debit_minor >= 0),
    credit_minor INTEGER NOT NULL DEFAULT 0 CHECK(credit_minor >= 0),
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, entry_id),
    FOREIGN KEY (tenant_id, customer_id) REFERENCES customers(tenant_id, customer_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, document_id) REFERENCES sales_documents(tenant_id, document_id) ON DELETE RESTRICT,
    CHECK((debit_minor > 0 AND credit_minor = 0) OR (credit_minor > 0 AND debit_minor = 0))
);

CREATE TABLE sales_payment_allocations (
    tenant_id TEXT NOT NULL,
    allocation_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    cashbox_id TEXT NOT NULL,
    amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
    currency_code TEXT NOT NULL CHECK(length(currency_code) = 3),
    PRIMARY KEY (tenant_id, allocation_id),
    FOREIGN KEY (tenant_id, document_id) REFERENCES sales_documents(tenant_id, document_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, cashbox_id) REFERENCES cashboxes(tenant_id, cashbox_id) ON DELETE RESTRICT
);

CREATE TABLE sales_return_allocations (
    tenant_id TEXT NOT NULL,
    return_document_id TEXT NOT NULL,
    return_line_id TEXT NOT NULL,
    original_document_id TEXT NOT NULL,
    original_line_id TEXT NOT NULL,
    quantity INTEGER NOT NULL CHECK(quantity > 0),
    PRIMARY KEY (tenant_id, return_document_id, return_line_id, original_document_id, original_line_id),
    FOREIGN KEY (tenant_id, return_document_id, return_line_id)
        REFERENCES sales_lines(tenant_id, document_id, line_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, original_document_id, original_line_id)
        REFERENCES sales_lines(tenant_id, document_id, line_id) ON DELETE RESTRICT
);

CREATE INDEX sales_documents_customer_date
    ON sales_documents(tenant_id, customer_id, created_at);
CREATE INDEX sales_lines_variant
    ON sales_lines(tenant_id, variant_id);
CREATE INDEX customer_ledger_customer_time
    ON customer_ledger_entries(tenant_id, customer_id, occurred_at);

CREATE TRIGGER sales_lines_no_update_after_post
BEFORE UPDATE ON sales_lines
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = OLD.tenant_id AND document_id = OLD.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'posted sales lines are immutable');
END;

CREATE TRIGGER sales_lines_no_delete_after_post
BEFORE DELETE ON sales_lines
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = OLD.tenant_id AND document_id = OLD.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'posted sales lines are immutable');
END;

CREATE TRIGGER sales_cost_allocations_no_update
BEFORE UPDATE ON sales_cost_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales cost allocations are immutable');
END;

CREATE TRIGGER sales_cost_allocations_no_delete
BEFORE DELETE ON sales_cost_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales cost allocations are immutable');
END;

CREATE TRIGGER customer_ledger_no_update
BEFORE UPDATE ON customer_ledger_entries
BEGIN
    SELECT RAISE(ABORT, 'customer ledger is append-only');
END;

CREATE TRIGGER customer_ledger_no_delete
BEFORE DELETE ON customer_ledger_entries
BEGIN
    SELECT RAISE(ABORT, 'customer ledger is append-only');
END;

CREATE TRIGGER sales_payment_allocations_no_update
BEFORE UPDATE ON sales_payment_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales payment allocations are immutable');
END;

CREATE TRIGGER sales_payment_allocations_no_delete
BEFORE DELETE ON sales_payment_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales payment allocations are immutable');
END;

CREATE TRIGGER sales_documents_no_update_after_post
BEFORE UPDATE ON sales_documents
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = OLD.tenant_id AND document_id = OLD.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'posted sales document is immutable');
END;

CREATE TRIGGER sales_documents_no_delete_after_post
BEFORE DELETE ON sales_documents
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = OLD.tenant_id AND document_id = OLD.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'posted sales document is immutable');
END;

CREATE TRIGGER sales_lines_no_insert_after_post
BEFORE INSERT ON sales_lines
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'cannot add lines to a posted sale');
END;

CREATE TRIGGER sales_return_allocations_no_update
BEFORE UPDATE ON sales_return_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales return allocations are immutable');
END;

CREATE TRIGGER sales_return_allocations_no_delete
BEFORE DELETE ON sales_return_allocations
BEGIN
    SELECT RAISE(ABORT, 'sales return allocations are immutable');
END;

CREATE TRIGGER sales_return_allocations_no_insert_after_post
BEFORE INSERT ON sales_return_allocations
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.return_document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'cannot change a posted return');
END;

CREATE TRIGGER sales_cost_allocations_no_insert_after_post
BEFORE INSERT ON sales_cost_allocations
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'cannot add cost allocations to a posted sale');
END;

CREATE TRIGGER customer_ledger_no_insert_after_post
BEFORE INSERT ON customer_ledger_entries
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'cannot add ledger entries to a posted sale');
END;

CREATE TRIGGER sales_payment_allocations_no_insert_after_post
BEFORE INSERT ON sales_payment_allocations
WHEN (SELECT state FROM business_documents
      WHERE tenant_id = NEW.tenant_id AND document_id = NEW.document_id) = 'posted'
BEGIN
    SELECT RAISE(ABORT, 'cannot add payments to a posted sale');
END;
