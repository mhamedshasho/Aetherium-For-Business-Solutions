use crate::authorization::{authorize, resolve_actor_context_at, AuthorizationDirectory, AuthorizationDecision, ContextResolutionError, ResourceScope};
use crate::posting::{post_document, PostingReceipt, PostingRequest, PostingTransaction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplicationError { Context(ContextResolutionError), ScopeLookup(String), Storage(String), Authorization(AuthorizationDecision), Posting(crate::posting::PostingError) }

/// Database adapter contract. Document scope must come from persisted data.
pub trait BusinessStore: AuthorizationDirectory {
    type Transaction<'a>: PostingTransaction where Self: 'a;
    fn load_document_scope(&self, tenant_id: &str, document_id: &str) -> Result<Option<ResourceScope>, String>;
    fn begin_posting(&mut self) -> Result<Self::Transaction<'_>, String>;
}

/// Trusted entry point. Identity and branch scope are resolved server-side;
/// the route must supply a server-selected permission constant.
pub fn post_as_session<S: BusinessStore>(store: &mut S, opaque_session_id: &str, document_id: &str, operation: &str, required_permission: &str, idempotency_key: &str, request_fingerprint: &str, now_unix: u64) -> Result<PostingReceipt, ApplicationError> {
    let actor = resolve_actor_context_at(store, opaque_session_id, now_unix).map_err(ApplicationError::Context)?;
    let scope = store.load_document_scope(&actor.tenant_id, document_id).map_err(ApplicationError::ScopeLookup)?.ok_or_else(|| ApplicationError::Posting(crate::posting::PostingError::NotFound))?;
    let decision = authorize(&actor, &scope, required_permission);
    if !decision.allowed { return Err(ApplicationError::Authorization(decision)); }
    let request = PostingRequest { tenant_id: actor.tenant_id, document_id: document_id.to_string(), operation: operation.to_string(), idempotency_key: idempotency_key.to_string(), request_fingerprint: request_fingerprint.to_string(), actor_id: actor.user_id, required_permission: required_permission.to_string() };
    let mut transaction = store.begin_posting().map_err(ApplicationError::Storage)?;
    post_document(&mut transaction, &request).map_err(ApplicationError::Posting)
}

#[cfg(test)] mod tests {
 use super::*; use crate::journal::{JournalEntry, JournalLine}; use crate::posting::AppliedPosting; use crate::authorization::{MembershipRecord, VerifiedSession}; use crate::posting::{IdempotencyClaim, PostingError}; use serde_json::{json, Value}; use std::collections::BTreeSet;
 #[derive(Default)] struct Tx { events: Vec<&'static str>, committed: bool }
 impl PostingTransaction for Tx {
  fn claim_idempotency(&mut self,_:&str,_:&str,_:&str,_:&str,_:&str)->Result<IdempotencyClaim,PostingError>{self.events.push("claim");Ok(IdempotencyClaim::New)}
  fn authorize_document_access(&mut self,_:&str,_:&str,_:&str,_:&str,_:&str)->Result<(),PostingError>{self.events.push("replay_authorize");Ok(())}
  fn authorize_and_validate_draft(&mut self,_:&str,_:&str,_:&str,_:&str,_:&str)->Result<(),PostingError>{self.events.push("validate");Ok(())}
  fn apply_posting(&mut self,tenant_id:&str,document_id:&str)->Result<AppliedPosting,PostingError>{self.events.push("apply");Ok(AppliedPosting{result:json!({"posted":true}),journal:JournalEntry{tenant_id:tenant_id.into(),document_id:document_id.into(),lines:vec![JournalLine{account_id:"cash".into(),debit_minor:1,credit_minor:0},JournalLine{account_id:"sales".into(),debit_minor:0,credit_minor:1}]}})}
  fn mark_posted(&mut self,_:&str,_:&str)->Result<(),PostingError>{self.events.push("mark");Ok(())}
  fn save_idempotent_result(&mut self,_:&str,_:&str,_:&str,_:&str,_:&str,_:&Value)->Result<(),PostingError>{self.events.push("save");Ok(())}
  fn append_audit_event(&mut self,_:&str,_:&str,_:&str,_:&str,_:&str,_:&str)->Result<(),PostingError>{self.events.push("audit");Ok(())}
  fn commit(&mut self)->Result<(),PostingError>{self.events.push("commit");self.committed=true;Ok(())}
 }
 struct Store { scope: Option<ResourceScope>, tx: Tx, begun: bool }
 impl AuthorizationDirectory for Store {
  fn resolve_session(&self,s:&str)->Result<Option<VerifiedSession>,String>{Ok((s=="valid-session").then(||VerifiedSession{tenant_id:"tenant-a".into(),user_id:"user-a".into(),is_active:true,expires_at_unix:100}))}
  fn load_membership(&self,t:&str,u:&str)->Result<Option<MembershipRecord>,String>{Ok((t=="tenant-a"&&u=="user-a").then(||MembershipRecord{is_active:true,branch_ids:["branch-a".to_string()].into_iter().collect::<BTreeSet<_>>(),permissions:["sales.post".to_string()].into_iter().collect::<BTreeSet<_>>() }))}
 }
 impl BusinessStore for Store { type Transaction<'a> = Tx where Self: 'a; fn load_document_scope(&self,t:&str,_:&str)->Result<Option<ResourceScope>,String>{Ok(self.scope.clone().filter(|s|s.tenant_id==t))} fn begin_posting(&mut self)->Result<Tx,String>{self.begun=true;Ok(std::mem::take(&mut self.tx))} }
 fn store()->Store{Store{scope:Some(ResourceScope{tenant_id:"tenant-a".into(),branch_id:Some("branch-a".into())}),tx:Tx::default(),begun:false}}
 #[test] fn resolves_scope_and_posts(){let mut s=store();let r=post_as_session(&mut s,"valid-session","sale-1","sales.post","sales.post","key-1","sha256:payload",1).unwrap();assert_eq!(r.state,"posted");}
 #[test] fn rejects_missing_permission_before_transaction(){let mut s=store();let r=post_as_session(&mut s,"valid-session","sale-1","sales.post","sales.approve","key-1","sha256:payload",1);assert!(matches!(r,Err(ApplicationError::Authorization(_))));assert!(!s.begun);}
 #[test] fn rejects_expired_session_before_opening_transaction(){let s=store();let r=post_as_session(&s,"valid-session","sale-1","sales.post","sales.post","key-1","sha256:payload",100);assert_eq!(r,Err(ApplicationError::Context(ContextResolutionError::SessionExpired)));assert!(s.tx.borrow().events.is_empty());}
 #[test] fn rejects_cross_tenant_document(){let mut s=store();s.scope.as_mut().unwrap().tenant_id="tenant-b".into();let r=post_as_session(&s,"valid-session","sale-1","sales.post","sales.post","key-1","sha256:payload",1);assert!(matches!(r,Err(ApplicationError::Posting(PostingError::NotFound))));}
}
