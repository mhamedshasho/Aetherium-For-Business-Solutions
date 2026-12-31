use rusqlite::{Connection, OpenFlags, Result};
use std::path::Path;
use std::time::Duration;

pub mod authorization_directory;
pub mod posting_transaction;
pub mod business_store;

const INITIAL_SCHEMA: &str = include_str!("../migrations/0001_initial.sql");
const SALES_SCHEMA: &str = include_str!("../migrations/0002_sales_posting.sql");
const LATEST_VERSION: i64 = 2;

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (1, "initial_business_schema", INITIAL_SCHEMA),
    (2, "sales_posting_schema", SALES_SCHEMA),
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

