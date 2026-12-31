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
