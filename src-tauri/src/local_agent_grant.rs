//! Native human-selected single assigned stage grant. No bridge commands here.
//! Root must call prepare/confirm under actual verified auth lock and use
//! one-shot peer approval, cancellation and authoritative runtime revalidation.
use crate::{desktop_auth::VerifiedPrincipal,desktop_mcp_agent_broker::{GrantDescriptor,AgentOp}};
use serde::Deserialize;
use serde_json::{json,Value};
use std::time::{Duration,Instant,SystemTime,UNIX_EPOCH};
const ERROR:&str="Assigned local task unavailable.";
const CONFIRM_FOR:Duration=Duration::from_secs(60);
const MAX_GRANT:u64=900;

#[derive(Clone,Debug,PartialEq,Eq,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct AgentSelection{pub run_id:String,pub graph:String,pub run_instance:String,pub expected_revision:u64,pub stage_id:String,pub agent_id:String,pub attempt:u64}
#[derive(Clone,PartialEq,Eq)]
struct Identity{account_id:String,account_revision:u64,generation:u64,expires_at:u64}
fn unix_now()->Result<u64,&'static str>{Ok(SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|ERROR)?.as_secs())}
fn random_id()->Result<String,&'static str>{let mut b=[0u8;16];getrandom::fill(&mut b).map_err(|_|ERROR)?;Ok(b.iter().map(|n|format!("{n:02x}")).collect())}
impl Identity{
    fn from_verified(p:&VerifiedPrincipal)->Result<Self,&'static str>{
        if p.access!="full"||p.agent_id.is_some()||p.account_id.len()!=22||!p.account_id.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-')||p.account_revision==0||p.generation==0||p.expires_at<=unix_now()?{return Err(ERROR)}
        Ok(Self{account_id:p.account_id.clone(),account_revision:p.account_revision,generation:p.generation,expires_at:p.expires_at})
    }
    fn matches(&self,p:&VerifiedPrincipal)->bool{Self::from_verified(p).ok().as_ref()==Some(self)}
}
impl AgentSelection{
    pub(crate) fn valid_shape(&self)->bool{unix_now().is_ok_and(|t|self.descriptor(t.saturating_add(MAX_GRANT)).valid())}
    fn descriptor(&self,expires_at:u64)->GrantDescriptor{GrantDescriptor{run_id:self.run_id.clone(),graph:self.graph.clone(),run_instance:self.run_instance.clone(),stage_id:self.stage_id.clone(),agent_id:self.agent_id.clone(),attempt:self.attempt,revision:self.expected_revision,expires_at}}
    fn verify_status(&self,status:&Value,expiry:u64)->Result<(),&'static str>{
        // Descriptor's exact local ID/graph/stage/assignment syntax and bounds.
        if !self.descriptor(expiry).valid(){return Err(ERROR)}
        if status.get("scope").and_then(Value::as_str)!=Some("local_only")||status.get("mode").and_then(Value::as_str)!=Some("local")
            ||status.get("runId").and_then(Value::as_str)!=Some(self.run_id.as_str())
            ||status.get("graph").and_then(Value::as_str)!=Some(self.graph.as_str())
            ||status.get("runInstance").and_then(Value::as_str)!=Some(self.run_instance.as_str())
            ||status.get("revision").and_then(Value::as_u64)!=Some(self.expected_revision){return Err(ERROR)}
        let stages=status.get("stages").and_then(Value::as_array).filter(|s|!s.is_empty()&&s.len()<=6).ok_or(ERROR)?;
        let mut matching=stages.iter().filter(|s|s.get("id").and_then(Value::as_str)==Some(self.stage_id.as_str()));
        let stage=matching.next().ok_or(ERROR)?;if matching.next().is_some(){return Err(ERROR)}
        if stage.get("agent").and_then(Value::as_str)!=Some(self.agent_id.as_str())||stage.get("attempt").and_then(Value::as_u64)!=Some(self.attempt)
            ||!stage.get("state").and_then(Value::as_str).is_some_and(|s|matches!(s,"assigned"|"claimed"|"in_progress"))
            ||!stage.get("progress").and_then(Value::as_u64).is_some_and(|n|n<=100){return Err(ERROR)}
        Ok(())
    }
}

/// One-time native preparation. UI stores opaque confirmation ID and displays
/// exact selected local task; do not serialize private identity. No authority
/// until confirmed against fresh same owner and current exact human status.
pub struct PreparedAgentGrant{selection:AgentSelection,identity:Identity,id:String,deadline:Instant}
impl PreparedAgentGrant{
    pub fn prepare(selection:AgentSelection,principal:&VerifiedPrincipal,status:&Value)->Result<Self,&'static str>{
        let identity=Identity::from_verified(principal)?;
        let expiry=identity.expires_at.min(unix_now()?.saturating_add(MAX_GRANT));
        selection.verify_status(status,expiry)?;
        Ok(Self{selection,identity,id:random_id()?,deadline:Instant::now()+CONFIRM_FOR})
    }
    pub fn view(&self)->Result<Value,&'static str>{let remaining=self.deadline.checked_duration_since(Instant::now()).ok_or(ERROR)?;Ok(json!({"confirmationId":self.id,"expiresIn":remaining.as_secs().saturating_add(1),"runId":self.selection.run_id,"graph":self.selection.graph,"runInstance":self.selection.run_instance,"revision":self.selection.expected_revision,"stageId":self.selection.stage_id,"agentId":self.selection.agent_id,"attempt":self.selection.attempt,"scope":"assigned_local_agent","canReadTask":true,"canClaim":true,"canUpdateProgress":true,"canSubmitManifest":true,"canApprove":false,"canPublish":false}))}
    pub fn selection(&self)->&AgentSelection{&self.selection}
    /// Consume once, even denial or mismatch. User must explicitly confirm
    /// exact preparation before native starts one approved peer listener.
    pub fn confirm(self,confirmation_id:&str,approve:bool,principal:&VerifiedPrincipal,status:&Value)->Result<ConfirmedAgentGrant,&'static str>{
        if !approve||confirmation_id!=self.id||Instant::now()>=self.deadline||!self.identity.matches(principal){return Err(ERROR)}
        let issued_at=unix_now()?;let expires_at=self.identity.expires_at.min(issued_at.saturating_add(MAX_GRANT));
        self.selection.verify_status(status,expires_at)?;
        Ok(ConfirmedAgentGrant{selection:self.selection,identity:self.identity,grant_id:random_id()?,issued_at,expires_at})
    }
}

/// Immutable native-only approved grant. Never include grant ID/account in UI
/// or MCP. Root owns this object per connection, cancels on logout/reject/close.
/// Confirmed human approval is NOT accepted peer approval: root still obtains
/// explicit identity-bound peer approval using existing one-shot pairing.
pub struct ConfirmedAgentGrant{selection:AgentSelection,identity:Identity,grant_id:String,issued_at:u64,expires_at:u64}
impl ConfirmedAgentGrant{
    pub fn descriptor(&self)->GrantDescriptor{self.selection.descriptor(self.expires_at)}
    pub fn selection(&self)->&AgentSelection{&self.selection}
    pub fn matches_principal(&self,p:&VerifiedPrincipal)->bool{self.identity.matches(p)&&unix_now().is_ok_and(|t|t>=self.issued_at&&t<self.expires_at)}
    /// Call once after separate exact peer approval and fresh native human
    /// status. Until this succeeds, do not offer Agent Grant descriptor/tools.
    pub fn verify_peer_ready(&self,p:&VerifiedPrincipal,status:&Value)->Result<(),&'static str>{if !self.matches_principal(p){return Err(ERROR)}self.selection.verify_status(status,self.expires_at)}
    /// Construct worker request **only** under root auth lock, after native peer
    /// approval. This is private inherited child pipe payload; workspace path
    /// added by native verified resource resolver, never by UI/MCP. No bearer.
    pub(crate) fn worker_fields(&self,p:&VerifiedPrincipal,op:&AgentOp,expected_revision:u64)->Result<Value,&'static str>{
        if !self.matches_principal(p)||expected_revision<self.selection.expected_revision||expected_revision>=2_147_483_647{return Err(ERROR)}
        let (operation,args)=op.runtime_call();
        let grant=json!({"grant_id":self.grant_id,"account_id":self.identity.account_id,"account_revision":self.identity.account_revision,"generation":self.identity.generation,"agent_id":self.selection.agent_id,"run_id":self.selection.run_id,"graph":self.selection.graph,"run_instance":self.selection.run_instance,"stage_id":self.selection.stage_id,"attempt":self.selection.attempt,"issued_at":self.issued_at,"expires_at":self.expires_at});
        Ok(json!({"schema":1,"principal":serde_json::to_value(p).map_err(|_|ERROR)?,"grant":grant,"expected_revision":expected_revision,"operation":operation,"args":args}))
    }
}

#[cfg(test)]mod tests{
    use super::*;
    fn principal()->VerifiedPrincipal{VerifiedPrincipal{account_id:"A".repeat(22),account_revision:1,generation:1,expires_at:unix_now().unwrap()+600,access:"full".into(),agent_id:None}}
    fn selection()->AgentSelection{AgentSelection{run_id:"local-a".into(),graph:"short-v7".into(),run_instance:"b".repeat(32),expected_revision:1,stage_id:"01-reference".into(),agent_id:"chatgpt".into(),attempt:1}}
    fn status(s:&AgentSelection)->Value{json!({"scope":"local_only","mode":"local","runId":s.run_id,"graph":s.graph,"runInstance":s.run_instance,"revision":s.expected_revision,"stages":[{"id":s.stage_id,"agent":s.agent_id,"attempt":s.attempt,"state":"assigned","progress":0}]})}
    fn prepare(p:&VerifiedPrincipal,s:&AgentSelection)->PreparedAgentGrant{PreparedAgentGrant::prepare(s.clone(),p,&status(s)).unwrap()}
    #[test]fn exact_native_user_confirmation_and_worker_fields(){let p=principal();let s=selection();let prepared=prepare(&p,&s);let view=prepared.view().unwrap();let id=view["confirmationId"].as_str().unwrap().to_owned();assert!(!view.to_string().contains(&p.account_id));let confirmed=prepared.confirm(&id,true,&p,&status(&s)).unwrap();assert!(confirmed.verify_peer_ready(&p,&status(&s)).is_ok());let descriptor=confirmed.descriptor();assert_eq!(descriptor.run_id,s.run_id);let wire=confirmed.worker_fields(&p,&AgentOp::Progress(42),1).unwrap();assert_eq!(wire["operation"],"progress");assert_eq!(wire["args"],json!({"progress":42}));assert_eq!(wire["grant"]["agent_id"],"chatgpt");assert_eq!(wire["principal"]["agent_id"],Value::Null);assert!(!wire.as_object().unwrap().contains_key("workspace"));}
    #[test]fn deny_wrong_revision_actor_or_identity(){let p=principal();let s=selection();let mut wrong=status(&s);wrong["revision"]=json!(2);assert!(PreparedAgentGrant::prepare(s.clone(),&p,&wrong).is_err());let mut wrong=status(&s);wrong["stages"][0]["agent"]=json!("claude");assert!(PreparedAgentGrant::prepare(s.clone(),&p,&wrong).is_err());let mut readonly=principal();readonly.access="read_only".into();assert!(PreparedAgentGrant::prepare(s.clone(),&readonly,&status(&s)).is_err());let prepared=prepare(&p,&s);assert!(prepared.confirm("bad",true,&p,&status(&s)).is_err());let prepared=prepare(&p,&s);let id=prepared.id.clone();assert!(prepared.confirm(&id,false,&p,&status(&s)).is_err());let prepared=prepare(&p,&s);let id=prepared.id.clone();let mut changed=principal();changed.generation=2;assert!(prepared.confirm(&id,true,&changed,&status(&s)).is_err());}
}
