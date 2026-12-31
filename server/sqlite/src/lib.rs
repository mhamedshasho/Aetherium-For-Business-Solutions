use rusqlite::{Connection, OpenFlags, Result};
use std::path::Path;
use std::time::Duration;

pub mod authorization_directory;
pub mod posting_transaction;
pub mod business_store;

const INITIAL_SCHEMA: &str = include_str!("../migrations/0001_initial.sql");
const SALES_SCHEMA: &str = include_str!("../migrations/0002_sales_posting.sql");
const INVENTORY_COST_LAYER_SCHEMA: &str = include_str!("../migrations/0003_inventory_cost_layers.sql");
const SALES_RETURN_GUARDS_SCHEMA: &str = include_str!("../migrations/0004_sales_return_guards.sql");
const SALES_RETURN_COST_RESTORATION_SCHEMA: &str = include_str!("../migrations/0005_sales_return_cost_restoration.sql");
const LATEST_VERSION: i64 = 5;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "initial_business_schema", INITIAL_SCHEMA),
    (2, "sales_posting_schema", SALES_SCHEMA),
    (3, "inventory_cost_layer_schema", INVENTORY_COST_LAYER_SCHEMA),
    (4, "sales_return_guards", SALES_RETURN_GUARDS_SCHEMA),
    (5, "sales_return_cost_restoration", SALES_RETURN_COST_RESTORATION_SCHEMA),
];

/// Opens the local database with foreign-key enforcement and conservative
/// durability settings. The caller owns the returned connection.
pub fn open_database(path: impl AsRef<Path>) -> Result<Connection> {
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
    )?;
    configure(&connection)?;
    migrate(&connection)?;
    Ok(connection)
}

/// Opens an in-memory database using the exact same configuration and schema.
pub fn open_memory_database() -> Result<Connection> {
    let connection = Connection::open_in_memory()?;
    configure(&connection)?;
    migrate(&connection)?;
    Ok(connection)
}

fn configure(connection: &Connection) -> Result<()> {
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.pragma_update(None, "foreign_keys", "ON")?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    // WAL is persistent for file-backed databases. SQLite keeps in-memory
    // databases in memory mode, which is expected for unit tests.
    let _: String = connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
    Ok(())
}

/// Applies ordered schema migrations exactly once. Each migration and its
/// version record are committed atomically. Unknown or inconsistent schema
/// versions fail closed instead of opening a database with an unsafe layout.
pub fn migrate(connection: &Connection) -> Result<()> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );",
    )?;

    let user_version: i64 =
        connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let highest_recorded: i64 = connection.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    if user_version > LATEST_VERSION || highest_recorded > LATEST_VERSION
        || user_version != highest_recorded
    {
        return Err(rusqlite::Error::InvalidQuery);
    }

    // Migration records must be contiguous; never guess how to repair a gap.
    let recorded_count: i64 = connection.query_row(
        "SELECT COUNT(*) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    if recorded_count != highest_recorded {
        return Err(rusqlite::Error::InvalidQuery);
    }

    for (version, name, schema) in MIGRATIONS.iter().copied() {
        if version <= user_version {
            let recorded_name: String = connection.query_row(
                "SELECT name FROM schema_migrations WHERE version = ?1",
                [version],
                |row| row.get(0),
            )?;
            if recorded_name != name {
                return Err(rusqlite::Error::InvalidQuery);
            }
            continue;
        }

        // Each schema and its version marker commit atomically.
        let transaction = connection.unchecked_transaction()?;
        transaction.execute_batch(schema)?;
        transaction.execute(
            "INSERT INTO schema_migrations(version, name) VALUES (?1, ?2)",
            (version, name),
        )?;
        transaction.pragma_update(None, "user_version", version)?;
        transaction.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_schema_and_records_version() {
        let connection = open_memory_database().unwrap();
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, LATEST_VERSION);

        let migrations: i64 = connection
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(migrations, LATEST_VERSION);
    }

    #[test]
    fn migration_is_idempotent() {
        let connection = open_memory_database().unwrap();
        migrate(&connection).unwrap();
        migrate(&connection).unwrap();

        let migrations: i64 = connection
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |row| row.get(0))
            .unwrap();
        assert_eq!(migrations, LATEST_VERSION);
    }

    #[test]
    fn foreign_keys_are_enabled() {
        let connection = open_memory_database().unwrap();
        let enabled: i64 = connection
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(enabled, 1);
    }

    #[test]
    fn audit_events_are_append_only() {
        let connection = open_memory_database().unwrap();
        connection.execute(
            "INSERT INTO tenants(tenant_id, name) VALUES ('t1', 'Local business')",
            [],
        ).unwrap();
        connection.execute(
            "INSERT INTO users(tenant_id, user_id, username, password_hash) VALUES ('t1', 'u1', 'owner', 'test-hash')",
            [],
        ).unwrap();
        connection.execute(
            "INSERT INTO audit_events(event_id, tenant_id, actor_id, action, resource_type, resource_id, outcome)
             VALUES ('e1', 't1', 'u1', 'system.test', 'system', 'test', 'success')",
            [],
        ).unwrap();

        assert!(connection.execute("UPDATE audit_events SET outcome = 'failed' WHERE event_id = 'e1'", []).is_err());
        assert!(connection.execute("DELETE FROM audit_events WHERE event_id = 'e1'", []).is_err());
    }

    #[test]
    fn tenant_scoped_foreign_keys_reject_cross_tenant_references() {
        let connection = open_memory_database().unwrap();
        connection.execute("INSERT INTO tenants(tenant_id, name) VALUES ('t1', 'One'), ('t2', 'Two')", []).unwrap();
        connection.execute("INSERT INTO branches(tenant_id, branch_id, name) VALUES ('t1', 'b1', 'Branch')", []).unwrap();
        let result = connection.execute(
            "INSERT INTO warehouses(tenant_id, warehouse_id, branch_id, name) VALUES ('t2', 'w2', 'b1', 'Foreign branch')",
            [],
        );
        assert!(result.is_err());
    }

    #[test]
    fn rejects_a_database_from_a_newer_schema_version() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL DEFAULT ''
            );
            PRAGMA user_version = 99;",
        ).unwrap();

        assert!(matches!(migrate(&connection), Err(rusqlite::Error::InvalidQuery)));
    }

    #[test]
    fn upgrades_an_existing_v1_database_through_v5() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL DEFAULT ''
            );",
        ).unwrap();
        connection.execute_batch(INITIAL_SCHEMA).unwrap();
        connection.execute(
            "INSERT INTO schema_migrations(version, name) VALUES (1, 'initial_business_schema')",
            [],
        ).unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();

        migrate(&connection).unwrap();

        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
        let sales_table: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sales_documents'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(version, 5);
        let cost_layer_table: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='inventory_cost_layers'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(sales_table, 1);
        assert_eq!(cost_layer_table, 1);
    }

    #[test]
    fn sales_posting_schema_has_tenant_safe_relations_and_immutable_posted_lines() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','s1','b1','sale','S-1','u1');
             INSERT INTO customers(tenant_id,customer_id,display_name) VALUES ('t1','c1','Customer');
             INSERT INTO product_variants(tenant_id,product_id,variant_id,sku,tracking_mode)
             VALUES ('t1','p1','v1','SKU-1','bulk');
             INSERT INTO sales_documents(tenant_id,document_id,customer_id,warehouse_id,document_kind,currency_code,
                 settlement_type,subtotal_minor,discount_minor,tax_minor,total_minor,paid_minor,cost_of_goods_minor)
             VALUES ('t1','s1','c1','w1','sale','SYP','credit',1000,0,0,1000,0,600);
             INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','s1','l1','p1','v1',1,1000,1000);
             UPDATE business_documents SET state='posted' WHERE tenant_id='t1' AND document_id='s1';",
        ).unwrap();

        assert!(connection.execute(
            "UPDATE sales_lines SET unit_price_minor=900 WHERE tenant_id='t1' AND document_id='s1' AND line_id='l1'",
            [],
        ).is_err());
        assert!(connection.execute(
            "INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','s1','l2','p1','v1',1,1000,1000)",
            [],
        ).is_err());
    }

    #[test]
    fn cost_layer_allocation_decrements_quantity_and_value_atomically() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','p1','b1','purchase','P-1','u1'), ('t1','s1','b1','sale','S-1','u1');
             INSERT INTO customers(tenant_id,customer_id,display_name) VALUES ('t1','c1','Customer');
             INSERT INTO product_variants(tenant_id,product_id,variant_id,sku,tracking_mode)
             VALUES ('t1','prod','v1','SKU-1','bulk');
             INSERT INTO sales_documents(tenant_id,document_id,customer_id,warehouse_id,document_kind,currency_code,
                 settlement_type,subtotal_minor,discount_minor,tax_minor,total_minor,paid_minor,cost_of_goods_minor)
             VALUES ('t1','s1','c1','w1','sale','SYP','credit',1000,0,0,1000,0,600);
             INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','s1','l1','prod','v1',2,500,1000);
             UPDATE business_documents SET state='posted' WHERE tenant_id='t1' AND document_id='p1';
             INSERT INTO inventory_cost_layers(tenant_id,cost_layer_id,product_id,warehouse_id,source_document_id,
                 received_quantity,remaining_quantity,original_cost_minor,remaining_cost_minor,received_at)
             VALUES ('t1','layer1','prod','w1','p1',5,5,1500,1500,'2026-12-01T00:00:00Z');",
        ).unwrap();

        connection.execute(
            "INSERT INTO sales_cost_allocations(tenant_id,document_id,line_id,allocation_number,cost_layer_id,quantity,allocated_cost_minor)
             VALUES ('t1','s1','l1',1,'layer1',2,600)",
            [],
        ).unwrap();

        let balance: (i64, i64) = connection.query_row(
            "SELECT remaining_quantity, remaining_cost_minor FROM inventory_cost_layers
             WHERE tenant_id='t1' AND cost_layer_id='layer1'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!(balance, (3, 900));

        let event_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM inventory_cost_layer_events
             WHERE tenant_id='t1' AND cost_layer_id='layer1' AND event_kind='issue'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(event_count, 1);
    }

    #[test]
    fn cost_layer_allocation_rejects_over_issue_and_wrong_product() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','p1','b1','purchase','P-1','u1'), ('t1','s1','b1','sale','S-1','u1');
             INSERT INTO customers(tenant_id,customer_id,display_name) VALUES ('t1','c1','Customer');
             INSERT INTO product_variants(tenant_id,product_id,variant_id,sku,tracking_mode)
             VALUES ('t1','prod-a','v1','SKU-A','bulk'), ('t1','prod-b','v2','SKU-B','bulk');
             INSERT INTO sales_documents(tenant_id,document_id,customer_id,warehouse_id,document_kind,currency_code,
                 settlement_type,subtotal_minor,discount_minor,tax_minor,total_minor,paid_minor,cost_of_goods_minor)
             VALUES ('t1','s1','c1','w1','sale','SYP','credit',2000,0,0,2000,0,1000);
             INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','s1','la','prod-a','v1',2,500,1000), ('t1','s1','lb','prod-b','v2',1,1000,1000);
             UPDATE business_documents SET state='posted' WHERE tenant_id='t1' AND document_id='p1';
             INSERT INTO inventory_cost_layers(tenant_id,cost_layer_id,product_id,warehouse_id,source_document_id,
                 received_quantity,remaining_quantity,original_cost_minor,remaining_cost_minor,received_at)
             VALUES ('t1','layer-a','prod-a','w1','p1',1,1,400,400,'2026-12-01T00:00:00Z');",
        ).unwrap();

        assert!(connection.execute(
            "INSERT INTO sales_cost_allocations(tenant_id,document_id,line_id,allocation_number,cost_layer_id,quantity,allocated_cost_minor)
             VALUES ('t1','s1','la',1,'layer-a',2,800)",
            [],
        ).is_err());
        assert!(connection.execute(
            "INSERT INTO sales_cost_allocations(tenant_id,document_id,line_id,allocation_number,cost_layer_id,quantity,allocated_cost_minor)
             VALUES ('t1','s1','lb',1,'layer-a',1,400)",
            [],
        ).is_err());
    }

    #[test]
    fn cost_layer_event_history_is_append_only() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','p1','b1','purchase','P-1','u1');
             UPDATE business_documents SET state='posted' WHERE tenant_id='t1' AND document_id='p1';
             INSERT INTO inventory_cost_layers(tenant_id,cost_layer_id,product_id,warehouse_id,source_document_id,
                 received_quantity,remaining_quantity,original_cost_minor,remaining_cost_minor,received_at)
             VALUES ('t1','layer1','prod','w1','p1',1,1,100,100,'2026-12-01T00:00:00Z');
",
        ).unwrap();

        assert!(connection.execute(
            "UPDATE inventory_cost_layer_events SET value_delta_minor=200
             WHERE tenant_id='t1' AND cost_layer_id='layer1' AND event_kind='receipt'",
            [],
        ).is_err());
        assert!(connection.execute(
            "DELETE FROM inventory_cost_layer_events WHERE tenant_id='t1' AND cost_layer_id='layer1' AND event_kind='receipt'",
            [],
        ).is_err());
    }

    #[test]
    fn sales_return_allocation_requires_matching_posted_source_sale() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO customers(tenant_id,customer_id,display_name) VALUES ('t1','c1','Customer');
             INSERT INTO product_variants(tenant_id,product_id,variant_id,sku,tracking_mode)
             VALUES ('t1','p1','v1','SKU-1','bulk');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by,state)
             VALUES ('t1','sale1','b1','sale','S-1','u1','posted'),
                    ('t1','return1','b1','customer_return','R-1','u1','draft');
             INSERT INTO sales_documents(tenant_id,document_id,customer_id,warehouse_id,document_kind,source_sale_document_id,
                 currency_code,settlement_type,subtotal_minor,discount_minor,tax_minor,total_minor,paid_minor,cost_of_goods_minor)
             VALUES ('t1','sale1','c1','w1','sale',NULL,'SYP','credit',1000,0,0,1000,0,600),
                    ('t1','return1','c1','w1','customer_return','sale1','SYP','cash',500,0,0,500,0,0);
             INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','sale1','sl1','p1','v1',2,500,1000),
                    ('t1','return1','rl1','p1','v1',1,500,500);",
        ).unwrap();

        connection.execute(
            "INSERT INTO sales_return_allocations(tenant_id,return_document_id,return_line_id,original_document_id,original_line_id,quantity)
             VALUES ('t1','return1','rl1','sale1','sl1',1)",
            [],
        ).unwrap();

        let total: i64 = connection.query_row(
            "SELECT SUM(quantity) FROM sales_return_allocations
             WHERE tenant_id='t1' AND original_document_id='sale1' AND original_line_id='sl1'",
            [],
            |row| row.get(0),
        ).unwrap();
        assert_eq!(total, 1);
    }

    #[test]
    fn sales_return_allocation_rejects_cumulative_over_return() {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO warehouses(tenant_id,warehouse_id,branch_id,name) VALUES ('t1','w1','b1','Stock');
             INSERT INTO customers(tenant_id,customer_id,display_name) VALUES ('t1','c1','Customer');
             INSERT INTO product_variants(tenant_id,product_id,variant_id,sku,tracking_mode)
             VALUES ('t1','p1','v1','SKU-1','bulk');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by,state)
             VALUES ('t1','sale1','b1','sale','S-1','u1','posted'),
                    ('t1','return1','b1','customer_return','R-1','u1','draft');
             INSERT INTO sales_documents(tenant_id,document_id,customer_id,warehouse_id,document_kind,source_sale_document_id,
                 currency_code,settlement_type,subtotal_minor,discount_minor,tax_minor,total_minor,paid_minor,cost_of_goods_minor)
             VALUES ('t1','sale1','c1','w1','sale',NULL,'SYP','credit',1000,0,0,1000,0,600),
                    ('t1','return1','c1','w1','customer_return','sale1','SYP','cash',1500,0,0,1500,0,0);
             INSERT INTO sales_lines(tenant_id,document_id,line_id,product_id,variant_id,quantity,unit_price_minor,line_total_minor)
             VALUES ('t1','sale1','sl1','p1','v1',2,500,1000),
                    ('t1','return1','rl1','p1','v1',3,500,1500);
             INSERT INTO sales_return_allocations(tenant_id,return_document_id,return_line_id,original_document_id,original_line_id,quantity)
             VALUES ('t1','return1','rl1','sale1','sl1',2);",
        ).unwrap();

        // An incomplete allocation must not be postable.
        assert!(connection.execute(
            "UPDATE business_documents SET state='posted'
             WHERE tenant_id='t1' AND document_id='return1'",
            [],
        ).is_err());

        connection.execute(
            "INSERT INTO sales_return_allocations(tenant_id,return_document_id,return_line_id,original_document_id,original_line_id,quantity)
             VALUES ('t1','return1','rl1','sale1','sl1',1)",
            [],
        ).unwrap();

        // Draft return allocations are allowed, but the cumulative cap is
        // enforced atomically when the document transitions to posted.
        assert!(connection.execute(
            "UPDATE business_documents SET state='posted'
             WHERE tenant_id='t1' AND document_id='return1'",
            [],
        ).is_err());
    }

    #[test]
    fn v5_return_cost_restoration_schema_is_registered() {
        let connection = open_memory_database().unwrap();
        let table: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='sales_return_cost_allocations'",
            [], |row| row.get(0),
        ).unwrap();
        let guard: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name='inventory_cost_layer_identity_immutable'",
            [], |row| row.get(0),
        ).unwrap();
        let event_trigger: i64 = connection.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='trigger' AND name='inventory_cost_layer_record_return'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(table, 1);
        assert_eq!(guard, 1);
        assert_eq!(event_trigger, 1);
    }

    #[test]
    fn rejects_inconsistent_migration_metadata() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "CREATE TABLE schema_migrations (
                version INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL DEFAULT ''
            );
            INSERT INTO schema_migrations(version, name) VALUES (1, 'initial_business_schema');",
        ).unwrap();

        assert!(matches!(migrate(&connection), Err(rusqlite::Error::InvalidQuery)));
    }
}

