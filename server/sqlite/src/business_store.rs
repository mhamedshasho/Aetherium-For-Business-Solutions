//! SQLite implementation of the provider-neutral business store contract.
//!
//! The store borrows one connection mutably for the full posting transaction.
//! This prevents a posting transaction from outliving its connection and lets
//! rusqlite enforce transaction rollback on drop.

use aetherium_server_core::{
    application::BusinessStore,
    authorization::{AuthorizationDirectory, MembershipRecord, ResourceScope, VerifiedSession},
};
use rusqlite::{Connection, OptionalExtension};

use crate::{
    authorization_directory::SqliteAuthorizationDirectory,
    posting_transaction::{SqlitePostingApplier, SqlitePostingTransaction},
};

pub struct SqliteBusinessStore<'connection, 'applier, A: SqlitePostingApplier> {
    connection: &'connection mut Connection,
    applier: &'applier A,
}

impl<'connection, 'applier, A: SqlitePostingApplier>
    SqliteBusinessStore<'connection, 'applier, A>
{
    pub fn new(connection: &'connection mut Connection, applier: &'applier A) -> Self {
        Self { connection, applier }
    }
}

impl<A: SqlitePostingApplier> AuthorizationDirectory
    for SqliteBusinessStore<'_, '_, A>
{
    fn resolve_session(&self, opaque_session_id: &str) -> Result<Option<VerifiedSession>, String> {
        SqliteAuthorizationDirectory::new(&*self.connection)
            .resolve_session(opaque_session_id)
    }

    fn load_membership(
        &self,
        tenant_id: &str,
        user_id: &str,
    ) -> Result<Option<MembershipRecord>, String> {
        SqliteAuthorizationDirectory::new(&*self.connection)
            .load_membership(tenant_id, user_id)
    }
}

impl<'connection, 'applier, A: SqlitePostingApplier> BusinessStore
    for SqliteBusinessStore<'connection, 'applier, A>
{
    type Transaction<'a> = SqlitePostingTransaction<'a, 'applier, A>
    where
        Self: 'a;

    fn load_document_scope(
        &self,
        tenant_id: &str,
        document_id: &str,
    ) -> Result<Option<ResourceScope>, String> {
        self.connection
            .query_row(
                "SELECT tenant_id, branch_id
                 FROM business_documents
                 WHERE tenant_id = ?1 AND document_id = ?2",
                (tenant_id, document_id),
                |row| {
                    Ok(ResourceScope {
                        tenant_id: row.get(0)?,
                        branch_id: Some(row.get(1)?),
                    })
                },
            )
            .optional()
            .map_err(|error| error.to_string())
    }

    fn begin_posting(&mut self) -> Result<Self::Transaction<'_>, String> {
        SqlitePostingTransaction::begin(self.connection, self.applier)
            .map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_memory_database;

    struct NoopApplier;

    impl SqlitePostingApplier for NoopApplier {
        fn apply(
            &self,
            _transaction: &rusqlite::Transaction<'_>,
            _tenant_id: &str,
            _document_id: &str,
        ) -> Result<aetherium_server_core::posting::AppliedPosting, aetherium_server_core::posting::PostingError> {
            Err(aetherium_server_core::posting::PostingError::Validation(
                "not_used_in_scope_test".into(),
            ))
        }
    }

    struct PostingApplier;

    impl SqlitePostingApplier for PostingApplier {
        fn apply(
            &self,
            transaction: &rusqlite::Transaction<'_>,
            tenant_id: &str,
            document_id: &str,
        ) -> Result<aetherium_server_core::posting::AppliedPosting, aetherium_server_core::posting::PostingError> {
            use aetherium_server_core::journal::{JournalEntry, JournalLine};
            use aetherium_server_core::posting::{AppliedPosting, PostingError};
            use rusqlite::params;
            use serde_json::json;

            transaction.execute(
                "INSERT INTO journal_entries(tenant_id, journal_id, document_id, entry_date, currency_code)
                 VALUES (?1, 'journal-post-1', ?2, '2026-12-31', 'SYP')",
                params![tenant_id, document_id],
            ).map_err(|error| PostingError::Storage(error.to_string()))?;
            transaction.execute(
                "INSERT INTO journal_lines(tenant_id, journal_id, line_number, account_id, debit_minor, credit_minor)
                 VALUES (?1, 'journal-post-1', 1, 'cash', 100, 0),
                        (?1, 'journal-post-1', 2, 'sales', 0, 100)",
                [tenant_id],
            ).map_err(|error| PostingError::Storage(error.to_string()))?;

            Ok(AppliedPosting {
                result: json!({"journal_id": "journal-post-1"}),
                journal: JournalEntry {
                    tenant_id: tenant_id.to_string(),
                    document_id: document_id.to_string(),
                    lines: vec![
                        JournalLine { account_id: "cash".into(), debit_minor: 100, credit_minor: 0 },
                        JournalLine { account_id: "sales".into(), debit_minor: 0, credit_minor: 100 },
                    ],
                },
            })
        }
    }

    #[test]
    fn application_posts_through_the_real_sqlite_store_transaction() {
        use aetherium_server_core::application::post_as_session;

        let mut connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','test');
             INSERT INTO local_sessions(tenant_id,session_id,user_id,token_hash,expires_at_unix)
             VALUES ('t1','s1','u1','digest-1',900);
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO memberships(tenant_id,user_id) VALUES ('t1','u1');
             INSERT INTO membership_branches(tenant_id,user_id,branch_id) VALUES ('t1','u1','b1');
             INSERT INTO permission_catalog(tenant_id,permission_key) VALUES ('t1','sales.post');
             INSERT INTO membership_permissions(tenant_id,user_id,permission_key) VALUES ('t1','u1','sales.post');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','d1','b1','sale','S-1','u1');",
        ).unwrap();

        let applier = PostingApplier;
        let mut store = SqliteBusinessStore::new(&mut connection, &applier);
        let receipt = post_as_session(
            &mut store, "digest-1", "d1", "sales.post", "sales.post",
            "idempotency-1", "fingerprint-1", 100,
        ).unwrap();
        assert_eq!(receipt.state, "posted");
        assert!(!receipt.replayed);

        // Repeating the exact request must return the stored result without
        // invoking the applier, inserting another journal, or appending audit.
        let replay = post_as_session(
            &mut store, "digest-1", "d1", "sales.post", "sales.post",
            "idempotency-1", "fingerprint-1", 100,
        ).unwrap();
        assert_eq!(replay.state, "posted");
        assert!(replay.replayed);
        assert_eq!(replay.result, receipt.result);

        let state: String = connection.query_row(
            "SELECT state FROM business_documents WHERE tenant_id='t1' AND document_id='d1'",
            [], |row| row.get(0),
        ).unwrap();
        let journal_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM journal_entries WHERE tenant_id='t1' AND document_id='d1'",
            [], |row| row.get(0),
        ).unwrap();
        let audit_count: i64 = connection.query_row(
            "SELECT COUNT(*) FROM audit_events WHERE tenant_id='t1' AND resource_id='d1' AND outcome='success'",
            [], |row| row.get(0),
        ).unwrap();
        assert_eq!(state, "posted");
        assert_eq!(journal_count, 1);
        assert_eq!(audit_count, 1);
    }

    #[test]
    fn loads_document_scope_only_inside_requested_tenant() {
        let mut connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id,name) VALUES ('t1','One'),('t2','Two');
             INSERT INTO users(tenant_id,user_id,username,password_hash)
             VALUES ('t1','u1','owner','hash');
             INSERT INTO branches(tenant_id,branch_id,name)
             VALUES ('t1','b1','Main');
             INSERT INTO business_documents
               (tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','d1','b1','sale','S-1','u1');",
        ).unwrap();

        let applier = NoopApplier;
        let store = SqliteBusinessStore::new(&mut connection, &applier);
        let scope = store.load_document_scope("t1", "d1").unwrap().unwrap();
        assert_eq!(scope.tenant_id, "t1");
        assert_eq!(scope.branch_id.as_deref(), Some("b1"));
        assert!(store.load_document_scope("t2", "d1").unwrap().is_none());
        assert!(store.load_document_scope("t1", "missing").unwrap().is_none());
    }
}
