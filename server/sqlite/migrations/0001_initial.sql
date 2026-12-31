-- Initial local schema for Aetherium Offline.
-- IDs are tenant-scoped; composite foreign keys prevent cross-tenant links.

CREATE TABLE tenants (
    tenant_id TEXT NOT NULL,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id)
);

CREATE TABLE users (
    tenant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    username TEXT NOT NULL COLLATE NOCASE,
    password_hash TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, user_id),
    UNIQUE (tenant_id, username),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE local_sessions (
    tenant_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    expires_at_unix INTEGER NOT NULL,
    revoked_at_unix INTEGER,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, session_id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users(tenant_id, user_id) ON DELETE RESTRICT,
    CHECK(expires_at_unix > 0),
    CHECK(revoked_at_unix IS NULL OR revoked_at_unix > 0)
);

CREATE TABLE branches (
    tenant_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, branch_id),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE memberships (
    tenant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, user_id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES users(tenant_id, user_id) ON DELETE RESTRICT
);

CREATE TABLE membership_branches (
    tenant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    PRIMARY KEY (tenant_id, user_id, branch_id),
    FOREIGN KEY (tenant_id, user_id) REFERENCES memberships(tenant_id, user_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, branch_id) REFERENCES branches(tenant_id, branch_id) ON DELETE RESTRICT
);

CREATE TABLE permission_catalog (
    tenant_id TEXT NOT NULL,
    permission_key TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (tenant_id, permission_key),
    FOREIGN KEY (tenant_id) REFERENCES tenants(tenant_id) ON DELETE RESTRICT
);

CREATE TABLE membership_permissions (
    tenant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    permission_key TEXT NOT NULL,
    PRIMARY KEY (tenant_id, user_id, permission_key),
    FOREIGN KEY (tenant_id, user_id) REFERENCES memberships(tenant_id, user_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, permission_key) REFERENCES permission_catalog(tenant_id, permission_key) ON DELETE RESTRICT
);

CREATE TABLE warehouses (
    tenant_id TEXT NOT NULL,
    warehouse_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    name TEXT NOT NULL CHECK(length(trim(name)) > 0),
    is_active INTEGER NOT NULL DEFAULT 1 CHECK(is_active IN (0, 1)),
    PRIMARY KEY (tenant_id, warehouse_id),
    FOREIGN KEY (tenant_id, branch_id) REFERENCES branches(tenant_id, branch_id) ON DELETE RESTRICT
);

CREATE TABLE business_documents (
    tenant_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    branch_id TEXT NOT NULL,
    document_type TEXT NOT NULL,
    document_number TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'draft' CHECK(state IN ('draft', 'posted', 'cancelled')),
    payload_json TEXT NOT NULL DEFAULT '{}',
    created_by TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    posted_at TEXT,
    PRIMARY KEY (tenant_id, document_id),
    UNIQUE (tenant_id, document_type, document_number),
    FOREIGN KEY (tenant_id, branch_id) REFERENCES branches(tenant_id, branch_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, created_by) REFERENCES users(tenant_id, user_id) ON DELETE RESTRICT
);

CREATE TABLE idempotency_records (
    tenant_id TEXT NOT NULL,
    operation TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    document_id TEXT NOT NULL,
    request_fingerprint TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('processing', 'completed')),
    response_json TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    completed_at TEXT,
    PRIMARY KEY (tenant_id, operation, idempotency_key),
    FOREIGN KEY (tenant_id, document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT,
    CHECK((state = 'processing' AND response_json IS NULL AND completed_at IS NULL)
       OR (state = 'completed' AND response_json IS NOT NULL AND completed_at IS NOT NULL))
);

CREATE TABLE journal_entries (
    tenant_id TEXT NOT NULL,
    journal_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    entry_date TEXT NOT NULL,
    currency_code TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (tenant_id, journal_id),
    UNIQUE (tenant_id, document_id),
    FOREIGN KEY (tenant_id, document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT
);

CREATE TABLE journal_lines (
    tenant_id TEXT NOT NULL,
    journal_id TEXT NOT NULL,
    line_number INTEGER NOT NULL CHECK(line_number > 0),
    account_id TEXT NOT NULL,
    debit_minor INTEGER NOT NULL DEFAULT 0 CHECK(debit_minor >= 0),
    credit_minor INTEGER NOT NULL DEFAULT 0 CHECK(credit_minor >= 0),
    PRIMARY KEY (tenant_id, journal_id, line_number),
    FOREIGN KEY (tenant_id, journal_id) REFERENCES journal_entries(tenant_id, journal_id) ON DELETE RESTRICT,
    CHECK((debit_minor > 0 AND credit_minor = 0) OR (credit_minor > 0 AND debit_minor = 0))
);

CREATE TABLE inventory_movements (
    tenant_id TEXT NOT NULL,
    movement_id TEXT NOT NULL,
    document_id TEXT NOT NULL,
    product_id TEXT NOT NULL,
    warehouse_id TEXT NOT NULL,
    quantity_delta INTEGER NOT NULL CHECK(quantity_delta <> 0),
    value_delta_minor INTEGER NOT NULL,
    serial_number TEXT,
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, movement_id),
    FOREIGN KEY (tenant_id, document_id) REFERENCES business_documents(tenant_id, document_id) ON DELETE RESTRICT,
    FOREIGN KEY (tenant_id, warehouse_id) REFERENCES warehouses(tenant_id, warehouse_id) ON DELETE RESTRICT
);

CREATE INDEX inventory_movements_product_history
    ON inventory_movements(tenant_id, product_id, warehouse_id, occurred_at);

-- Current serialized-unit state is separate from immutable movement history.
-- The same serial can appear in many historical movements but has one current row.
CREATE TABLE serialized_units (
    tenant_id TEXT NOT NULL,
    serial_number TEXT NOT NULL,
    product_id TEXT NOT NULL,
    warehouse_id TEXT NOT NULL,
    unit_cost_minor INTEGER NOT NULL CHECK(unit_cost_minor >= 0),
    status TEXT NOT NULL CHECK(status IN ('available', 'quarantined', 'under_inspection', 'repair_pending', 'restock_pending', 'write_off_pending', 'returned', 'written_off')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (tenant_id, serial_number),
    FOREIGN KEY (tenant_id, warehouse_id) REFERENCES warehouses(tenant_id, warehouse_id) ON DELETE RESTRICT
);

CREATE INDEX serialized_units_product_location
    ON serialized_units(tenant_id, product_id, warehouse_id, status);

CREATE TRIGGER inventory_movements_no_update
BEFORE UPDATE ON inventory_movements
BEGIN
    SELECT RAISE(ABORT, 'inventory_movements are append-only');
END;

CREATE TRIGGER inventory_movements_no_delete
BEFORE DELETE ON inventory_movements
BEGIN
    SELECT RAISE(ABORT, 'inventory_movements are append-only');
END;

CREATE TRIGGER journal_lines_no_update
BEFORE UPDATE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines are immutable');
END;

CREATE TRIGGER journal_lines_no_delete
BEFORE DELETE ON journal_lines
BEGIN
    SELECT RAISE(ABORT, 'journal_lines are immutable');
END;

CREATE TABLE audit_events (
    event_id TEXT NOT NULL PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    actor_id TEXT NOT NULL,
    action TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    outcome TEXT NOT NULL CHECK(outcome IN ('success', 'denied', 'failed')),
    occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    FOREIGN KEY (tenant_id, actor_id) REFERENCES users(tenant_id, user_id) ON DELETE RESTRICT
);

CREATE INDEX audit_events_tenant_time ON audit_events(tenant_id, occurred_at);

CREATE TRIGGER audit_events_no_update
BEFORE UPDATE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events are append-only');
END;

CREATE TRIGGER audit_events_no_delete
BEFORE DELETE ON audit_events
BEGIN
    SELECT RAISE(ABORT, 'audit_events are append-only');
END;
