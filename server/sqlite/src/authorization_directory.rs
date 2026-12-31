//! SQLite-backed authorization directory for Aetherium Offline.
//!
//! The lookup value accepted by this adapter is the SHA-256 (or stronger)
//! digest of the opaque session secret. Hashing is performed by the session
//! boundary before calling the core resolver; raw bearer secrets must never
//! be stored in SQLite or written to logs.

use aetherium_server_core::authorization::{
    AuthorizationDirectory, MembershipRecord, VerifiedSession,
};
use rusqlite::{Connection, OptionalExtension};
use std::collections::BTreeSet;

pub struct SqliteAuthorizationDirectory<'a> {
    connection: &'a Connection,
}

impl<'a> SqliteAuthorizationDirectory<'a> {
    pub fn new(connection: &'a Connection) -> Self {
        Self { connection }
    }
}

impl AuthorizationDirectory for SqliteAuthorizationDirectory<'_> {
    fn resolve_session(&self, opaque_session_id: &str) -> Result<Option<VerifiedSession>, String> {
        if opaque_session_id.trim().is_empty() {
            return Ok(None);
        }

        let session = self.connection.query_row(
            "SELECT s.tenant_id, s.user_id, s.expires_at_unix,
                    (s.revoked_at_unix IS NULL AND u.is_active = 1)
             FROM local_sessions s
             INNER JOIN users u
               ON u.tenant_id = s.tenant_id AND u.user_id = s.user_id
             WHERE s.token_hash = ?1",
            [opaque_session_id],
            |row| {
                let expires: i64 = row.get(2)?;
                let active: bool = row.get(3)?;
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, expires, active))
            },
        ).optional().map_err(|error| error.to_string())?;

        session.map(|(tenant_id, user_id, expires_at_unix, is_active)| {
            let expires_at_unix = u64::try_from(expires_at_unix)
                .map_err(|_| "invalid_session_expiry".to_string())?;
            Ok(VerifiedSession { tenant_id, user_id, is_active, expires_at_unix })
        }).transpose()
    }

    fn load_membership(
        &self,
        tenant_id: &str,
        user_id: &str,
    ) -> Result<Option<MembershipRecord>, String> {
        let active = self.connection.query_row(
            "SELECT m.is_active
             FROM memberships m
             INNER JOIN users u
               ON u.tenant_id = m.tenant_id AND u.user_id = m.user_id
             WHERE m.tenant_id = ?1 AND m.user_id = ?2 AND u.is_active = 1",
            (tenant_id, user_id),
            |row| row.get::<_, bool>(0),
        ).optional().map_err(|error| error.to_string())?;

        let Some(is_active) = active else {
            return Ok(None);
        };

        let mut branch_statement = self.connection.prepare(
            "SELECT mb.branch_id
             FROM membership_branches mb
             INNER JOIN branches b
               ON b.tenant_id = mb.tenant_id AND b.branch_id = mb.branch_id
             WHERE mb.tenant_id = ?1 AND mb.user_id = ?2 AND b.is_active = 1
             ORDER BY mb.branch_id",
        ).map_err(|error| error.to_string())?;
        let branch_ids = branch_statement.query_map((tenant_id, user_id), |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?
            .collect::<rusqlite::Result<BTreeSet<_>>>()
            .map_err(|error| error.to_string())?;

        let mut permission_statement = self.connection.prepare(
            "SELECT mp.permission_key
             FROM membership_permissions mp
             INNER JOIN permission_catalog pc
               ON pc.tenant_id = mp.tenant_id AND pc.permission_key = mp.permission_key
             WHERE mp.tenant_id = ?1 AND mp.user_id = ?2
             ORDER BY mp.permission_key",
        ).map_err(|error| error.to_string())?;
        let permissions = permission_statement.query_map((tenant_id, user_id), |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?
            .collect::<rusqlite::Result<BTreeSet<_>>>()
            .map_err(|error| error.to_string())?;

        Ok(Some(MembershipRecord { is_active, branch_ids, permissions }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_memory_database;
    use aetherium_server_core::authorization::{
        resolve_actor_context_at, ContextResolutionError,
    };

    fn seeded_database() -> Connection {
        let connection = open_memory_database().unwrap();
        connection.execute_batch(
            "INSERT INTO tenants(tenant_id, name) VALUES ('tenant-a', 'Local Business');
             INSERT INTO users(tenant_id, user_id, username, password_hash)
             VALUES ('tenant-a', 'user-a', 'owner', 'test-only-hash');
             INSERT INTO branches(tenant_id, branch_id, name)
             VALUES ('tenant-a', 'branch-a', 'Main');
             INSERT INTO memberships(tenant_id, user_id) VALUES ('tenant-a', 'user-a');
             INSERT INTO membership_branches(tenant_id, user_id, branch_id)
             VALUES ('tenant-a', 'user-a', 'branch-a');
             INSERT INTO permission_catalog(tenant_id, permission_key)
             VALUES ('tenant-a', 'sales.read'), ('tenant-a', 'sales.post');
             INSERT INTO membership_permissions(tenant_id, user_id, permission_key)
             VALUES ('tenant-a', 'user-a', 'sales.read');
             INSERT INTO local_sessions(tenant_id, session_id, user_id, token_hash, expires_at_unix)
             VALUES ('tenant-a', 'session-a', 'user-a', 'digest-of-secret', 500);",
        ).unwrap();
        connection
    }

    #[test]
    fn resolves_session_and_loads_authoritative_membership() {
        let connection = seeded_database();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        let actor = resolve_actor_context_at(&directory, "digest-of-secret", 100).unwrap();
        assert_eq!(actor.tenant_id, "tenant-a");
        assert_eq!(actor.user_id, "user-a");
        assert!(actor.branch_ids.contains("branch-a"));
        assert!(actor.permissions.contains("sales.read"));
        assert!(!actor.permissions.contains("sales.post"));
    }

    #[test]
    fn rejects_revoked_session() {
        let connection = seeded_database();
        connection.execute(
            "UPDATE local_sessions SET revoked_at_unix = 120 WHERE session_id = 'session-a'",
            [],
        ).unwrap();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        assert_eq!(
            resolve_actor_context_at(&directory, "digest-of-secret", 100),
            Err(ContextResolutionError::SessionInactive)
        );
    }

    #[test]
    fn rejects_inactive_user_session() {
        let connection = seeded_database();
        connection.execute("UPDATE users SET is_active = 0 WHERE user_id = 'user-a'", []).unwrap();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        assert_eq!(
            resolve_actor_context_at(&directory, "digest-of-secret", 100),
            Err(ContextResolutionError::SessionInactive)
        );
    }

    #[test]
    fn rejects_inactive_membership() {
        let connection = seeded_database();
        connection.execute("UPDATE memberships SET is_active = 0 WHERE user_id = 'user-a'", []).unwrap();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        assert_eq!(
            resolve_actor_context_at(&directory, "digest-of-secret", 100),
            Err(ContextResolutionError::MembershipInactive)
        );
    }

    #[test]
    fn inactive_branches_are_not_granted() {
        let connection = seeded_database();
        connection.execute("UPDATE branches SET is_active = 0 WHERE branch_id = 'branch-a'", []).unwrap();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        let actor = resolve_actor_context_at(&directory, "digest-of-secret", 100).unwrap();
        assert!(actor.branch_ids.is_empty());
    }

    #[test]
    fn unknown_session_digest_is_not_found() {
        let connection = seeded_database();
        let directory = SqliteAuthorizationDirectory::new(&connection);
        assert_eq!(
            resolve_actor_context_at(&directory, "unknown-digest", 100),
            Err(ContextResolutionError::SessionNotFound)
        );
    }
}
