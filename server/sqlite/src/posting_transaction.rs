//! Atomic SQLite posting transaction adapter.
//!
//! The domain applier must recalculate all effects from persisted draft data,
//! persist inventory/subledger/journal rows through the supplied transaction,
//! and return the exact journal it persisted. It must not commit independently.

use aetherium_server_core::{
    journal::JournalEntry,
    posting::{AppliedPosting, IdempotencyClaim, PostingError, PostingTransaction},
};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::Value;

pub trait SqlitePostingApplier {
    fn apply(
        &self,
        transaction: &Transaction<'_>,
        tenant_id: &str,
        document_id: &str,
    ) -> Result<AppliedPosting, PostingError>;
}

pub struct SqlitePostingTransaction<'connection, 'applier, A: SqlitePostingApplier> {
    transaction: Option<Transaction<'connection>>,
    applier: &'applier A,
}

impl<'connection, 'applier, A: SqlitePostingApplier>
    SqlitePostingTransaction<'connection, 'applier, A>
{
    pub fn begin(
        connection: &'connection mut Connection,
        applier: &'applier A,
    ) -> Result<Self, PostingError> {
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(storage)?;
        Ok(Self { transaction: Some(transaction), applier })
    }

    fn db(&self) -> Result<&Transaction<'connection>, PostingError> {
        self.transaction.as_ref().ok_or_else(|| PostingError::Storage("transaction_closed".into()))
    }

    fn require_document_access(
        &self,
        tenant_id: &str,
        actor_id: &str,
        document_id: &str,
        required_permission: &str,
        require_draft: bool,
    ) -> Result<(), PostingError> {
        let state_clause = if require_draft { " AND d.state = 'draft'" } else { " AND d.state = 'posted'" };
        let sql = format!(
            "SELECT EXISTS(
                SELECT 1
                FROM business_documents d
                INNER JOIN memberships m
                  ON m.tenant_id = d.tenant_id AND m.user_id = ?2 AND m.is_active = 1
                INNER JOIN users u
                  ON u.tenant_id = m.tenant_id AND u.user_id = m.user_id AND u.is_active = 1
                INNER JOIN membership_branches mb
                  ON mb.tenant_id = d.tenant_id AND mb.user_id = m.user_id
                 AND mb.branch_id = d.branch_id
                INNER JOIN branches b
                  ON b.tenant_id = d.tenant_id AND b.branch_id = d.branch_id AND b.is_active = 1
                INNER JOIN membership_permissions mp
                  ON mp.tenant_id = m.tenant_id AND mp.user_id = m.user_id
                 AND mp.permission_key = ?4
                INNER JOIN permission_catalog pc
                  ON pc.tenant_id = mp.tenant_id AND pc.permission_key = mp.permission_key
                WHERE d.tenant_id = ?1 AND d.document_id = ?3 {state_clause}
            )"
        );
        let allowed: bool = self.db()?.query_row(
            &sql,
            params![tenant_id, actor_id, document_id, required_permission],
            |row| row.get(0),
        ).map_err(storage)?;
        if allowed { Ok(()) } else {
            let exists: bool = self.db()?.query_row(
                "SELECT EXISTS(SELECT 1 FROM business_documents WHERE tenant_id = ?1 AND document_id = ?2)",
                params![tenant_id, document_id],
                |row| row.get(0),
            ).map_err(storage)?;
            if !exists { return Err(PostingError::NotFound); }
            Err(PostingError::Forbidden)
        }
    }
}

impl<A: SqlitePostingApplier> PostingTransaction for SqlitePostingTransaction<'_, '_, A> {
    fn claim_idempotency(
        &mut self, tenant_id: &str, operation: &str, key: &str,
        document_id: &str, fingerprint: &str,
    ) -> Result<IdempotencyClaim, PostingError> {
        let existing: Option<(String, String, String, Option<String>)> = self.db()?.query_row(
            "SELECT document_id, request_fingerprint, state, response_json
             FROM idempotency_records
             WHERE tenant_id = ?1 AND operation = ?2 AND idempotency_key = ?3",
            params![tenant_id, operation, key],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional().map_err(storage)?;

        if let Some((saved_document, saved_fingerprint, state, response)) = existing {
            if saved_document != document_id || saved_fingerprint != fingerprint {
                return Err(PostingError::IdempotencyConflict);
            }
            return match (state.as_str(), response) {
                ("completed", Some(json)) => serde_json::from_str(&json)
                    .map(IdempotencyClaim::Replay)
                    .map_err(|error| PostingError::Storage(format!("invalid_saved_result: {error}"))),
                ("processing", None) => Err(PostingError::Storage("idempotency_operation_incomplete".into())),
                _ => Err(PostingError::Storage("invalid_idempotency_record".into())),
            };
        }

        self.db()?.execute(
            "INSERT INTO idempotency_records
             (tenant_id, operation, idempotency_key, document_id, request_fingerprint, state)
             VALUES (?1, ?2, ?3, ?4, ?5, 'processing')",
            params![tenant_id, operation, key, document_id, fingerprint],
        ).map_err(|error| {
            if matches!(error, rusqlite::Error::SqliteFailure(ref code, _)
                if code.code == rusqlite::ErrorCode::ConstraintViolation)
            { PostingError::IdempotencyConflict } else { storage(error) }
        })?;
        Ok(IdempotencyClaim::New)
    }

    fn authorize_document_access(
        &mut self, tenant_id: &str, actor_id: &str, document_id: &str,
        _operation: &str, required_permission: &str,
    ) -> Result<(), PostingError> {
        self.require_document_access(tenant_id, actor_id, document_id, required_permission, false)
    }

    fn authorize_and_validate_draft(
        &mut self, tenant_id: &str, actor_id: &str, document_id: &str,
        _operation: &str, required_permission: &str,
    ) -> Result<(), PostingError> {
        self.require_document_access(tenant_id, actor_id, document_id, required_permission, true)
    }

    fn apply_posting(&mut self, tenant_id: &str, document_id: &str)
        -> Result<AppliedPosting, PostingError> {
        self.applier.apply(self.db()?, tenant_id, document_id)
    }

    fn mark_posted(&mut self, tenant_id: &str, document_id: &str) -> Result<(), PostingError> {
        let changed = self.db()?.execute(
            "UPDATE business_documents
             SET state = 'posted', posted_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE tenant_id = ?1 AND document_id = ?2 AND state = 'draft'",
            params![tenant_id, document_id],
        ).map_err(storage)?;
        if changed == 1 { Ok(()) } else { Err(PostingError::InvalidState) }
    }

    fn save_idempotent_result(
        &mut self, tenant_id: &str, operation: &str, key: &str,
        document_id: &str, fingerprint: &str, result: &Value,
    ) -> Result<(), PostingError> {
        let json = serde_json::to_string(result).map_err(storage)?;
        let changed = self.db()?.execute(
            "UPDATE idempotency_records
             SET state = 'completed', response_json = ?6,
                 completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
             WHERE tenant_id = ?1 AND operation = ?2 AND idempotency_key = ?3
               AND document_id = ?4 AND request_fingerprint = ?5 AND state = 'processing'",
            params![tenant_id, operation, key, document_id, fingerprint, json],
        ).map_err(storage)?;
        if changed == 1 { Ok(()) } else { Err(PostingError::IdempotencyConflict) }
    }

    fn append_audit_event(
        &mut self, tenant_id: &str, actor_id: &str, action: &str,
        resource_type: &str, resource_id: &str, outcome: &str,
    ) -> Result<(), PostingError> {
        self.db()?.execute(
            "INSERT INTO audit_events
             (event_id, tenant_id, actor_id, action, resource_type, resource_id, outcome)
             VALUES (lower(hex(randomblob(16))), ?1, ?2, ?3, ?4, ?5, ?6)",
            params![tenant_id, actor_id, action, resource_type, resource_id, outcome],
        ).map_err(storage)?;
        Ok(())
    }

    fn commit(&mut self) -> Result<(), PostingError> {
        let transaction = self.transaction.take()
            .ok_or_else(|| PostingError::Storage("transaction_closed".into()))?;
        transaction.commit().map_err(storage)
    }
}

fn storage(error: impl std::fmt::Display) -> PostingError {
    PostingError::Storage(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_memory_database;
    use aetherium_server_core::journal::{JournalEntry, JournalLine};
    use serde_json::json;

    struct TestApplier { fail: bool }
    impl SqlitePostingApplier for TestApplier {
        fn apply(&self, transaction: &Transaction<'_>, tenant_id: &str, document_id: &str)
            -> Result<AppliedPosting, PostingError> {
            if self.fail { return Err(PostingError::Validation("test_failure".into())); }
            transaction.execute(
                "INSERT INTO journal_entries(tenant_id, journal_id, document_id, entry_date, currency_code)
                 VALUES (?1, 'journal-1', ?2, '2026-12-31', 'SYP')",
                params![tenant_id, document_id],
            ).map_err(storage)?;
            transaction.execute(
                "INSERT INTO journal_lines(tenant_id, journal_id, line_number, account_id, debit_minor, credit_minor)
                 VALUES (?1, 'journal-1', 1, 'cash', 100, 0),
                        (?1, 'journal-1', 2, 'sales', 0, 100)",
                [tenant_id],
            ).map_err(storage)?;
            Ok(AppliedPosting {
                result: json!({"journal_id":"journal-1"}),
                journal: JournalEntry { tenant_id: tenant_id.into(), document_id: document_id.into(),
                    lines: vec![
                        JournalLine { account_id: "cash".into(), debit_minor: 100, credit_minor: 0 },
                        JournalLine { account_id: "sales".into(), debit_minor: 0, credit_minor: 100 },
                    ] },
            })
        }
    }

    fn seeded() -> Connection {
        let c = open_memory_database().unwrap();
        c.execute_batch(
            "INSERT INTO tenants(tenant_id, name) VALUES ('t1','Business');
             INSERT INTO users(tenant_id,user_id,username,password_hash) VALUES ('t1','u1','owner','test');
             INSERT INTO branches(tenant_id,branch_id,name) VALUES ('t1','b1','Main');
             INSERT INTO memberships(tenant_id,user_id) VALUES ('t1','u1');
             INSERT INTO membership_branches(tenant_id,user_id,branch_id) VALUES ('t1','u1','b1');
             INSERT INTO permission_catalog(tenant_id,permission_key) VALUES ('t1','sales.post');
             INSERT INTO membership_permissions(tenant_id,user_id,permission_key) VALUES ('t1','u1','sales.post');
             INSERT INTO business_documents(tenant_id,document_id,branch_id,document_type,document_number,created_by)
             VALUES ('t1','d1','b1','sale','S-1','u1');"
        ).unwrap();
        c
    }

    #[test]
    fn claim_and_save_result_replay_without_duplicate_rows() {
        let mut c = seeded();
        let applier = TestApplier { fail: false };
        {
            let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
            assert_eq!(tx.claim_idempotency("t1","sales.post","k1","d1","fp1").unwrap(), IdempotencyClaim::New);
            tx.authorize_and_validate_draft("t1","u1","d1","sales.post","sales.post").unwrap();
            let applied = tx.apply_posting("t1","d1").unwrap();
            tx.mark_posted("t1","d1").unwrap();
            tx.save_idempotent_result("t1","sales.post","k1","d1","fp1",&applied.result).unwrap();
            tx.append_audit_event("t1","u1","sales.post","business_document","d1","success").unwrap();
            tx.commit().unwrap();
        }
        let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
        assert_eq!(tx.claim_idempotency("t1","sales.post","k1","d1","fp1").unwrap(),
            IdempotencyClaim::Replay(json!({"journal_id":"journal-1"})));
        tx.authorize_document_access("t1","u1","d1","sales.post","sales.post").unwrap();
        let count: i64 = tx.db().unwrap().query_row("SELECT COUNT(*) FROM journal_entries", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn failed_applier_rolls_back_idempotency_claim() {
        let mut c = seeded();
        let applier = TestApplier { fail: true };
        {
            let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
            tx.claim_idempotency("t1","sales.post","k2","d1","fp2").unwrap();
            assert!(tx.apply_posting("t1","d1").is_err());
        }
        let count: i64 = c.query_row("SELECT COUNT(*) FROM idempotency_records", [], |r| r.get(0)).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn denies_wrong_branch_or_missing_permission() {
        let mut c = seeded();
        let applier = TestApplier { fail: false };
        let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
        assert_eq!(tx.authorize_and_validate_draft("t1","u1","d1","sales.post","sales.approve"), Err(PostingError::Forbidden));
        assert_eq!(tx.authorize_and_validate_draft("t1","u2","d1","sales.post","sales.post"), Err(PostingError::Forbidden));
    }

    #[test]
    fn rejects_idempotency_key_reuse_with_different_fingerprint() {
        let mut c = seeded();
        let applier = TestApplier { fail: false };
        let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
        tx.claim_idempotency("t1", "sales.post", "same-key", "d1", "fingerprint-a").unwrap();
        assert_eq!(
            tx.claim_idempotency("t1", "sales.post", "same-key", "d1", "fingerprint-b"),
            Err(PostingError::IdempotencyConflict)
        );
    }

    #[test]
    fn replay_access_requires_posted_document_state() {
        let mut c = seeded();
        let applier = TestApplier { fail: false };
        let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
        assert_eq!(
            tx.authorize_document_access("t1", "u1", "d1", "sales.post", "sales.post"),
            Err(PostingError::Forbidden)
        );
    }

    #[test]
    fn rejects_second_post_after_state_change() {
        let mut c = seeded();
        let applier = TestApplier { fail: false };
        let mut tx = SqlitePostingTransaction::begin(&mut c, &applier).unwrap();
        tx.authorize_and_validate_draft("t1","u1","d1","sales.post","sales.post").unwrap();
        tx.mark_posted("t1","d1").unwrap();
        assert_eq!(tx.mark_posted("t1","d1"), Err(PostingError::InvalidState));
    }
}
