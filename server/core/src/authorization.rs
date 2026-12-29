use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ActorContext {
    pub tenant_id: String,
    pub user_id: String,
    pub branch_ids: BTreeSet<String>,
    pub permissions: BTreeSet<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceScope {
    pub tenant_id: String,
    pub branch_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveField {
    PurchaseCost,
    UnitCost,
    GrossMargin,
    NetProfit,
    Payroll,
    AccountBalance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AuthorizationDecision {
    pub allowed: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedSession {
    pub tenant_id: String,
    pub user_id: String,
    pub is_active: bool,
    /// Unix timestamp after which the session is no longer valid.
    pub expires_at_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembershipRecord {
    pub is_active: bool,
    pub branch_ids: BTreeSet<String>,
    pub permissions: BTreeSet<String>,
}

/// Implement this interface using the authoritative session and membership
/// store. Never implement it by trusting tenant/user/permission fields from
/// an HTTP request body or query string.
pub trait AuthorizationDirectory {
    fn resolve_session(&self, opaque_session_id: &str)
        -> Result<Option<VerifiedSession>, String>;

    fn load_membership(
        &self,
        tenant_id: &str,
        user_id: &str,
    ) -> Result<Option<MembershipRecord>, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextResolutionError {
    InvalidSession,
    SessionNotFound,
    SessionInactive,
    SessionExpired,
    MembershipNotFound,
    MembershipInactive,
    DirectoryUnavailable(String),
}

/// Builds the actor context exclusively from a verified session and the
/// authoritative membership directory. ActorContext intentionally does not
/// implement Deserialize, so request JSON cannot directly instantiate it.
pub fn resolve_actor_context_at<D: AuthorizationDirectory>(
    directory: &D,
    opaque_session_id: &str,
    now_unix: u64,
) -> Result<ActorContext, ContextResolutionError> {
    if opaque_session_id.trim().is_empty() {
        return Err(ContextResolutionError::InvalidSession);
    }

    let session = directory
        .resolve_session(opaque_session_id)
        .map_err(ContextResolutionError::DirectoryUnavailable)?
        .ok_or(ContextResolutionError::SessionNotFound)?;

    if !session.is_active {
        return Err(ContextResolutionError::SessionInactive);
    }
    if session.expires_at_unix <= now_unix {
        return Err(ContextResolutionError::SessionExpired);
    }
    if session.tenant_id.trim().is_empty() || session.user_id.trim().is_empty() {
        return Err(ContextResolutionError::InvalidSession);
    }

    let membership = directory
        .load_membership(&session.tenant_id, &session.user_id)
        .map_err(ContextResolutionError::DirectoryUnavailable)?
        .ok_or(ContextResolutionError::MembershipNotFound)?;

    if !membership.is_active {
        return Err(ContextResolutionError::MembershipInactive);
    }

    Ok(ActorContext {
        tenant_id: session.tenant_id,
        user_id: session.user_id,
        branch_ids: membership.branch_ids,
        permissions: membership.permissions,
        is_active: true,
    })
}

fn deny(reason: &str) -> AuthorizationDecision {
    AuthorizationDecision { allowed: false, reason: reason.to_string() }
}

fn allow() -> AuthorizationDecision {
    AuthorizationDecision { allowed: true, reason: "authorized".to_string() }
}

/// Server-side policy evaluator. ActorContext must originate from
/// resolve_actor_context or an equivalent trusted server-side resolver.
pub fn authorize(
    actor: &ActorContext,
    resource: &ResourceScope,
    required_permission: &str,
) -> AuthorizationDecision {
    if !actor.is_active {
        return deny("actor_inactive");
    }
    if actor.tenant_id.trim().is_empty() || actor.user_id.trim().is_empty() {
        return deny("invalid_actor_context");
    }
    if resource.tenant_id != actor.tenant_id {
        return deny("tenant_scope_mismatch");
    }
    if let Some(branch_id) = &resource.branch_id {
        if !actor.branch_ids.contains(branch_id) {
            return deny("branch_scope_mismatch");
        }
    }
    if required_permission.trim().is_empty() {
        return deny("permission_required");
    }
    if !actor.permissions.contains(required_permission) {
        return deny("permission_denied");
    }
    allow()
}

pub fn can_view_sensitive_field(
    actor: &ActorContext,
    resource: &ResourceScope,
    field: SensitiveField,
) -> AuthorizationDecision {
    let permission = match field {
        SensitiveField::PurchaseCost | SensitiveField::UnitCost => "inventory.view_cost",
        SensitiveField::GrossMargin | SensitiveField::NetProfit => "reports.view_profit",
        SensitiveField::Payroll => "payroll.view_sensitive",
        SensitiveField::AccountBalance => "cashboxes.view_balance",
    };
    authorize(actor, resource, permission)
}

pub fn filter_sensitive_fields(
    actor: &ActorContext,
    resource: &ResourceScope,
    requested: &[String],
) -> Vec<String> {
    requested.iter().filter(|field| {
        let policy = match field.as_str() {
            "purchase_cost" => Some(SensitiveField::PurchaseCost),
            "unit_cost" => Some(SensitiveField::UnitCost),
            "gross_margin" => Some(SensitiveField::GrossMargin),
            "net_profit" => Some(SensitiveField::NetProfit),
            "payroll" | "salary" | "advance_balance" => Some(SensitiveField::Payroll),
            "cashbox_balance" => Some(SensitiveField::AccountBalance),
            _ => None,
        };
        match policy {
            Some(sensitive) => can_view_sensitive_field(actor, resource, sensitive).allowed,
            None => matches!(
                field.as_str(),
                "product_name" | "product_sku" | "product_barcode" |
                "document_number" | "document_date" | "quantity" |
                "customer_name" | "supplier_name" | "status"
            ),
        }
    }).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor() -> ActorContext {
        ActorContext {
            tenant_id: "tenant-a".into(),
            user_id: "user-1".into(),
            branch_ids: ["branch-1".to_string()].into_iter().collect(),
            permissions: ["sales.read".to_string()].into_iter().collect(),
            is_active: true,
        }
    }

    fn scope() -> ResourceScope {
        ResourceScope { tenant_id: "tenant-a".into(), branch_id: Some("branch-1".into()) }
    }

    struct FakeDirectory {
        session: Option<VerifiedSession>,
        membership: Option<MembershipRecord>,
    }

    impl AuthorizationDirectory for FakeDirectory {
        fn resolve_session(&self, _: &str) -> Result<Option<VerifiedSession>, String> {
            Ok(self.session.clone())
        }
        fn load_membership(&self, _: &str, _: &str) -> Result<Option<MembershipRecord>, String> {
            Ok(self.membership.clone())
        }
    }

    fn directory() -> FakeDirectory {
        FakeDirectory {
            session: Some(VerifiedSession {
                tenant_id: "tenant-a".into(),
                user_id: "user-1".into(),
                is_active: true,
                expires_at_unix: 100,
            }),
            membership: Some(MembershipRecord {
                is_active: true,
                branch_ids: ["branch-1".to_string()].into_iter().collect(),
                permissions: ["sales.read".to_string()].into_iter().collect(),
            }),
        }
    }

    #[test]
    fn resolves_actor_from_session_and_membership_store() {
        let resolved = resolve_actor_context_at(&directory(), "opaque-session", 1).unwrap();
        assert_eq!(resolved.tenant_id, "tenant-a");
        assert!(resolved.permissions.contains("sales.read"));
    }

    #[test]
    fn rejects_empty_session_identifier() {
        assert_eq!(
            resolve_actor_context_at(&directory(), " ", 1),
            Err(ContextResolutionError::InvalidSession)
        );
    }

    #[test]
    fn rejects_inactive_session() {
        let mut source = directory();
        source.session.as_mut().unwrap().is_active = false;
        assert_eq!(
            resolve_actor_context_at(&source, "opaque-session", 1),
            Err(ContextResolutionError::SessionInactive)
        );
    }

    #[test]
    fn rejects_expired_session_at_exact_expiry_boundary() {
        assert_eq!(
            resolve_actor_context_at(&directory(), "opaque-session", 100),
            Err(ContextResolutionError::SessionExpired)
        );
    }

    #[test]
    fn rejects_inactive_membership() {
        let mut source = directory();
        source.membership.as_mut().unwrap().is_active = false;
        assert_eq!(
            resolve_actor_context(&source, "opaque-session"),
            Err(ContextResolutionError::MembershipInactive)
        );
    }

    #[test]
    fn grants_only_explicit_permission_in_matching_scope() {
        assert!(authorize(&actor(), &scope(), "sales.read").allowed);
        assert!(!authorize(&actor(), &scope(), "sales.post").allowed);
    }

    #[test]
    fn denies_cross_tenant_access_before_permission_check() {
        let mut resource = scope();
        resource.tenant_id = "tenant-b".into();
        assert_eq!(authorize(&actor(), &resource, "sales.read").reason, "tenant_scope_mismatch");
    }

    #[test]
    fn denies_unassigned_branch() {
        let mut resource = scope();
        resource.branch_id = Some("branch-2".into());
        assert_eq!(authorize(&actor(), &resource, "sales.read").reason, "branch_scope_mismatch");
    }

    #[test]
    fn denies_inactive_actor() {
        let mut inactive = actor();
        inactive.is_active = false;
        assert_eq!(authorize(&inactive, &scope(), "sales.read").reason, "actor_inactive");
    }

    #[test]
    fn denies_empty_permission() {
        assert_eq!(authorize(&actor(), &scope(), " ").reason, "permission_required");
    }

    #[test]
    fn sensitive_fields_are_hidden_without_explicit_permission() {
        let requested = vec!["product_name".into(), "unit_cost".into(), "net_profit".into()];
        assert_eq!(filter_sensitive_fields(&actor(), &scope(), &requested), vec!["product_name"]);
    }

    #[test]
    fn sensitive_fields_require_their_own_permissions() {
        let mut manager = actor();
        manager.permissions.extend(["inventory.view_cost".into(), "reports.view_profit".into()]);
        let requested = vec!["unit_cost".into(), "net_profit".into(), "payroll".into()];
        assert_eq!(
            filter_sensitive_fields(&manager, &scope(), &requested),
            vec!["unit_cost", "net_profit"]
        );
    }

    #[test]
    fn unknown_fields_are_denied_by_default() {
        let requested = vec!["internal_secret".into(), "product_name".into()];
        assert_eq!(filter_sensitive_fields(&actor(), &scope(), &requested), vec!["product_name"]);
    }

    #[test]
    fn actor_context_is_not_deserializable_from_client_json() {
        let payload = r#"{"tenant_id":"tenant-x","user_id":"attacker","branch_ids":[],"permissions":["owner.all"],"is_active":true}"#;
        assert!(serde_json::from_str::<ActorContext>(payload).is_err());
    }

    #[test]
    fn permission_context_serializes_without_role_shortcuts() {
        let serialized = serde_json::to_string(&actor()).unwrap();
        assert!(serialized.contains("sales.read"));
        assert!(!serialized.contains("owner"));
    }
}
