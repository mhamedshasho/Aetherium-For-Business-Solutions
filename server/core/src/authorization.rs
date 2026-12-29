use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActorContext {
    pub tenant_id: String,
    pub user_id: String,
    pub branch_ids: BTreeSet<String>,
    pub permissions: BTreeSet<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceScope {
    pub tenant_id: String,
    pub branch_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveField {
    PurchaseCost,
    UnitCost,
    GrossMargin,
    NetProfit,
    Payroll,
    AccountBalance,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationDecision {
    pub allowed: bool,
    pub reason: String,
}

fn deny(reason: &str) -> AuthorizationDecision {
    AuthorizationDecision { allowed: false, reason: reason.to_string() }
}

fn allow() -> AuthorizationDecision {
    AuthorizationDecision { allowed: true, reason: "authorized".to_string() }
}

/// Server-side policy evaluator. Callers must build ActorContext from a verified
/// server session, never from request JSON or client-supplied role claims.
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

/// Sensitive fields are independently permission-gated even when the actor
/// may read the surrounding business document.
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

/// Filters a requested field list against server-authorized permissions.
/// This returns allowed field names only; API serializers must omit denied
/// fields rather than returning placeholder values.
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
    fn permission_context_serializes_without_role_shortcuts() {
        let serialized = serde_json::to_string(&actor()).unwrap();
        assert!(serialized.contains("sales.read"));
        assert!(!serialized.contains("owner"));
    }
}
