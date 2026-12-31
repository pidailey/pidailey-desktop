//! Native-owned agent pair state: prepare chosen scope, explicit confirmation,
//! then existing verified Linux peer approval. No generic IPC handlers here;
//! root adds fixed commands gated to visible bundled local workspace and same
//! auth lock, plus cross-mode exclusion with default read-only MCP.
use crate::{desktop_auth::VerifiedPrincipal,local_agent_grant::{AgentSelection,PreparedAgentGrant,ConfirmedAgentGrant},desktop_mcp_agent_broker::{AgentRequest,AgentError}};
use serde_json::{json,Value};
use std::{sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU64,Ordering}},time::{Duration,Instant}};
const ERROR:&str="Assigned local agent pairing unavailable.";
#[derive(Clone,Default)]pub struct AgentPairState{inner:Arc<Mutex<State>>,cancel_epoch:Arc<AtomicU64>}
#[derive(Default)]struct State{prepared:Option<PreparedAgentGrant>,pair:Option<Pair>,starting:bool}
struct Pair{id:String,phase:&'static str,socket:String,deadline:Instant,scope:Value,peer:Option<Value>,decision:Option<bool>,cancel:Arc<AtomicBool>,worker_live:bool}
impl AgentPairState{
    pub(crate) fn ticket(&self)->Result<u64,&'static str>{let epoch=self.cancel_epoch.load(Ordering::Acquire);if epoch==u64::MAX{Err(ERROR)}else{Ok(epoch)}}
    pub(crate) fn current(&self,ticket:u64)->bool{self.ticket().ok()==Some(ticket)}
    pub fn cancel(&self){let _=self.cancel_epoch.fetch_update(Ordering::AcqRel,Ordering::Acquire,|epoch|Some(epoch.saturating_add(1)));if let Ok(mut state)=self.inner.lock(){state.prepared=None;state.starting=false;if let Some(pair)=state.pair.as_mut(){pair.cancel.store(true,Ordering::Release);pair.phase="ended";pair.peer=None;pair.decision=None;}}}
    pub fn busy(&self)->bool{self.inner.lock().map(|s|s.starting||s.prepared.as_ref().is_some_and(|p|p.view().is_ok())||s.pair.as_ref().is_some_and(|p|p.worker_live)).unwrap_or(true)}
    pub fn prepare(&self,ticket:u64,selection:AgentSelection,principal:&VerifiedPrincipal,status:&Value)->Result<Value,&'static str>{
        let mut state=self.inner.lock().map_err(|_|ERROR)?;
        if !self.current(ticket)||state.starting||state.pair.as_ref().is_some_and(|p|p.worker_live)||state.prepared.as_ref().is_some_and(|p|p.view().is_ok()){return Err(ERROR)}
        if let Some(old)=state.pair.take(){old.cancel.store(true,Ordering::Release)}
        let prepared=PreparedAgentGrant::prepare(selection,principal,status)?;let view=prepared.view()?;state.prepared=Some(prepared);Ok(view)
    }
    /// Root reads exact native-stored selection for fresh human status, never
    /// accepts new scope while processing a confirmation click.
    pub fn prepared_selection(&self,id:&str)->Result<AgentSelection,&'static str>{
        let state=self.inner.lock().map_err(|_|ERROR)?;let p=state.prepared.as_ref().ok_or(ERROR)?;
        if p.view()?.get("confirmationId").and_then(Value::as_str)!=Some(id){return Err(ERROR)}Ok(p.selection().clone())
    }
    pub fn reject_prepared(&self,id:&str)->Result<Value,&'static str>{let mut state=self.inner.lock().map_err(|_|ERROR)?;let p=state.prepared.as_ref().ok_or(ERROR)?;if p.view()?.get("confirmationId").and_then(Value::as_str)!=Some(id){return Err(ERROR)}state.prepared=None;drop(state);self.snapshot()}
    pub fn confirm(&self,id:&str,approve:bool,principal:&VerifiedPrincipal,status:&Value)->Result<ConfirmedAgentGrant,&'static str>{
        let mut state=self.inner.lock().map_err(|_|ERROR)?;let p=state.prepared.take().ok_or(ERROR)?;
        let grant=p.confirm(id,approve,principal,status)?;state.starting=true;Ok(grant)
    }
    pub fn snapshot(&self)->Result<Value,&'static str>{let state=self.inner.lock().map_err(|_|ERROR)?;
        if let Some(prepared)=state.prepared.as_ref(){if let Ok(view)=prepared.view(){return Ok(json!({"phase":"confirmScope","selection":view}))}}
        let Some(pair)=state.pair.as_ref()else{return Ok(json!({"phase":"ended"}))};
        if pair.phase=="ended"||pair.cancel.load(Ordering::Acquire)||Instant::now()>=pair.deadline{return Ok(json!({"phase":"ended","attemptId":pair.id}))}
        let mut view=json!({"phase":pair.phase,"attemptId":pair.id,"scope":pair.scope,"peer":pair.peer,"decisionPending":pair.decision.is_some(),"expiresIn":pair.deadline.saturating_duration_since(Instant::now()).as_secs().saturating_add(1)});
        crate::desktop_mcp_external::project_endpoint(&mut view,&pair.socket);Ok(view)
    }
    pub fn decide_peer(&self,id:&str,approve:bool)->Result<Value,&'static str>{let mut state=self.inner.lock().map_err(|_|ERROR)?;let p=state.pair.as_mut().filter(|p|p.id==id&&p.phase=="approvePeer"&&p.peer.is_some()&&p.decision.is_none()&&!p.cancel.load(Ordering::Acquire)&&Instant::now()<p.deadline).ok_or(ERROR)?;p.decision=Some(approve);if !approve{p.cancel.store(true,Ordering::Release);p.phase="ended";p.peer=None;}drop(state);self.snapshot()}
    fn end_if(&self,id:&str){if let Ok(mut state)=self.inner.lock(){if let Some(p)=state.pair.as_mut().filter(|p|p.id==id){p.cancel.store(true,Ordering::Release);p.phase="ended";p.peer=None;p.decision=None;p.worker_live=false;}}}
    #[cfg(any(target_os="linux",target_os="windows"))]
    /// Root calls after explicit confirmation under fresh auth, no concurrent
    /// default MCP pair (cross-mode guard owned by Bridge). This listener still
    /// needs second explicit accepted-peer confirmation before serving.
    /// peer_ready callback re-verifies actual human status + grant under root
    /// auth lock, and call callback independently checks same grant/session
    /// under auth lock per operation; Describe returns JSON true only if fresh,
    /// operations call fixed verified agent worker with native expected revision.
    pub fn start_confirmed<A,F>(&self,grant:ConfirmedAgentGrant,app:&tauri::AppHandle,peer_ready:A,mut call:F)->Result<Value,&'static str>
        where A:FnOnce(&ConfirmedAgentGrant)->bool+Send+'static,F:FnMut(&ConfirmedAgentGrant,AgentRequest,&AtomicBool)->Result<Value,AgentError>+Send+'static{
        use crate::desktop_mcp_external;
        let mut state=self.inner.lock().map_err(|_|ERROR)?;
        if !state.starting||state.prepared.is_some()||state.pair.as_ref().is_some_and(|p|p.worker_live){return Err(ERROR)}
        if let Some(old)=state.pair.take(){old.cancel.store(true,Ordering::Release)}
        let descriptor=grant.descriptor();if !descriptor.valid(){return Err(ERROR)}
        let listener=desktop_mcp_external::bind_native(app).map_err(|_|ERROR)?;let socket=listener.endpoint().map_err(|_|ERROR)?;
        let mut random=[0u8;16];getrandom::fill(&mut random).map_err(|_|ERROR)?;let id:String=random.iter().map(|b|format!("{b:02x}")).collect();
        let scope=json!({"scope":"assigned_local_agent","mode":"assigned_agent","runId":descriptor.run_id,"graph":descriptor.graph,"runInstance":descriptor.run_instance,"stageId":descriptor.stage_id,"agentId":descriptor.agent_id,"attempt":descriptor.attempt,"revision":descriptor.revision,"expiresAt":descriptor.expires_at});
        let cancel=Arc::new(AtomicBool::new(false));*state=State{prepared:None,starting:false,pair:Some(Pair{id:id.clone(),phase:"waiting",socket,deadline:Instant::now()+Duration::from_secs(90),scope,peer:None,decision:None,cancel:cancel.clone(),worker_live:true})};drop(state);
        let worker=self.clone();let worker_id=id.clone();let end=self.clone();let end_id=id.clone();let grant=Arc::new(grant);let grant_check=grant.clone();let grant_call=grant.clone();let call_cancel=cancel.clone();let descriptor_for_worker=descriptor.clone();
        if std::thread::Builder::new().name("pidailey-local-agent-mcp".into()).spawn(move||{
            let _=listener.accept_approved_agent(&cancel,|peer,deadline|{
                let value=json!({"pid":peer.process.pid,"executable":peer.process.executable,"parentPid":peer.parent.pid,"parentExecutable":peer.parent.executable});
                if let Ok(mut lock)=worker.inner.lock(){if let Some(p)=lock.pair.as_mut().filter(|p|p.id==worker_id&&!p.cancel.load(Ordering::Acquire)){p.phase="approvePeer";p.peer=Some(value);p.deadline=deadline;}else{return false}}else{return false}
                loop{if cancel.load(Ordering::Acquire)||Instant::now()>=deadline{return false}
                    let answer=if let Ok(lock)=worker.inner.lock(){lock.pair.as_ref().filter(|p|p.id==worker_id).and_then(|p|p.decision)}else{return false};
                    if let Some(approved)=answer{
                        // Never hold pair-state lock while asking native auth.
                        if !approved||!peer_ready(&grant_check)||cancel.load(Ordering::Acquire)||Instant::now()>=deadline{return false}
                        let Some(remaining)=descriptor_for_worker.expires_at.checked_sub(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|d|d.as_secs()).unwrap_or(u64::MAX))else{return false};if remaining==0{return false}
                        if let Ok(mut lock)=worker.inner.lock(){if let Some(p)=lock.pair.as_mut().filter(|p|p.id==worker_id&&!p.cancel.load(Ordering::Acquire)){p.phase="active";p.deadline=Instant::now()+Duration::from_secs(remaining.min(900));p.peer=None;return true}}return false
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            },descriptor,|req|{if call_cancel.load(Ordering::Acquire){return Err(AgentError::SessionEnded)}let result=call(&grant_call,req,&call_cancel)?;if call_cancel.load(Ordering::Acquire){return Err(AgentError::SessionEnded)}Ok(result)});
            end.end_if(&end_id);
        }).is_err(){self.end_if(&id);return Err(ERROR)}
        self.snapshot()
    }
}

#[cfg(test)]mod tests{
    use super::*;
    fn p()->VerifiedPrincipal{VerifiedPrincipal{account_id:"A".repeat(22),account_revision:1,generation:1,expires_at:std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()+600,access:"full".into(),agent_id:None}}
    fn s()->AgentSelection{AgentSelection{run_id:"local-a".into(),graph:"short-v7".into(),run_instance:"b".repeat(32),expected_revision:1,stage_id:"01-reference".into(),agent_id:"chatgpt".into(),attempt:1}}
    fn status(s:&AgentSelection)->Value{json!({"scope":"local_only","mode":"local","runId":s.run_id,"graph":s.graph,"runInstance":s.run_instance,"revision":s.expected_revision,"stages":[{"id":s.stage_id,"agent":s.agent_id,"attempt":s.attempt,"state":"assigned","progress":0}]})}
    #[test]fn prepared_is_not_peer_approval(){let pair=AgentPairState::default();let principal=p();let selection=s();let value=pair.prepare(pair.ticket().unwrap(),selection.clone(),&principal,&status(&selection)).unwrap();let id=value["confirmationId"].as_str().unwrap();assert!(pair.busy());assert_eq!(pair.snapshot().unwrap()["phase"],"confirmScope");assert!(pair.decide_peer(id,true).is_err());assert_eq!(pair.prepared_selection(id).unwrap(),selection);assert!(pair.prepare(pair.ticket().unwrap(),s(),&principal,&status(&selection)).is_err());let _=pair.confirm(id,true,&principal,&status(&selection)).unwrap();assert_eq!(pair.snapshot().unwrap()["phase"],"ended");assert!(pair.busy());pair.cancel();assert!(pair.confirm(id,true,&principal,&status(&selection)).is_err());}
    #[test]fn cancel_during_slow_prepare_cannot_create_scope(){let pair=AgentPairState::default();let principal=p();let selection=s();let old=pair.ticket().unwrap();pair.cancel();assert!(pair.prepare(old,selection.clone(),&principal,&status(&selection)).is_err());assert!(!pair.busy());assert!(pair.prepare(pair.ticket().unwrap(),selection.clone(),&principal,&status(&selection)).is_ok());}
    #[test]fn cancel_and_reject_invalidate_prepared(){let pair=AgentPairState::default();let principal=p();let selection=s();let value=pair.prepare(pair.ticket().unwrap(),selection.clone(),&principal,&status(&selection)).unwrap();let id=value["confirmationId"].as_str().unwrap();assert!(pair.confirm(id,false,&principal,&status(&selection)).is_err());assert!(!pair.busy());let value=pair.prepare(pair.ticket().unwrap(),selection.clone(),&principal,&status(&selection)).unwrap();let id=value["confirmationId"].as_str().unwrap();pair.cancel();assert!(!pair.busy());assert!(pair.confirm(id,true,&principal,&status(&selection)).is_err());}
}

#[derive(serde::Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct AgentConfirm{confirmation_id:String,approve:bool}
#[derive(serde::Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct AgentPeerDecision{attempt_id:String,approve:bool}
use crate::{local_workspace_bridge::Bridge,local_workspace_window};
use tauri::{Manager,State as TauriState,WebviewWindow};

#[tauri::command]
pub async fn native_agent_mcp_prepare(window:WebviewWindow,state:TauriState<'_,Bridge>,request:AgentSelection)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    #[cfg(not(any(target_os="linux",target_os="windows")))] {let _=(state,request);Err(ERROR.into())}
    #[cfg(any(target_os="linux",target_os="windows"))] {
        let bridge=state.inner().clone();let app=window.app_handle().clone();let ticket=bridge.agent_mcp.ticket().map_err(str::to_owned)?;
        tauri::async_runtime::spawn_blocking(move||{
            let _mode=bridge.mcp_mode.lock().map_err(|_|ERROR.to_owned())?;
            if !crate::desktop_mcp_external::supported()||!bridge.agent_mcp.current(ticket)||bridge.mcp.busy(){return Err(ERROR.into())}
            let view=bridge.prepare_agent_scope(&app,request,ticket)?;
            if !bridge.agent_mcp.current(ticket)||local_workspace_window::require_visible(&window.clone()).is_err(){bridge.agent_mcp.cancel();return Err(ERROR.into())}
            Ok(view)
        }).await.map_err(|_|ERROR.to_owned())?
    }
}

#[tauri::command]
pub async fn native_agent_mcp_confirm(window:WebviewWindow,state:TauriState<'_,Bridge>,request:AgentConfirm)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    #[cfg(not(any(target_os="linux",target_os="windows")))] {let _=(state,request);Err(ERROR.into())}
    #[cfg(any(target_os="linux",target_os="windows"))] {
        let bridge=state.inner().clone();let app=window.app_handle().clone();
        tauri::async_runtime::spawn_blocking(move||{
            let _mode=bridge.mcp_mode.lock().map_err(|_|ERROR.to_owned())?;
            if !request.approve{return bridge.agent_mcp.reject_prepared(&request.confirmation_id).map_err(str::to_owned)}
            if !crate::desktop_mcp_external::supported()||bridge.mcp.busy(){return Err(ERROR.into())}
            let result=(||{
                let grant=bridge.confirm_agent_scope(&app,&request.confirmation_id)?;
                if local_workspace_window::require_visible(&window.clone()).is_err(){return Err(ERROR.into())}
                let peer=bridge.clone();let peer_app=app.clone();let call=bridge.clone();let call_app=app.clone();
                bridge.agent_mcp.start_confirmed(grant,&app,move|g|peer.verify_agent_peer(&peer_app,g),move|g,r,cancel|call.agent_mcp_request(&call_app,g,r,cancel)).map_err(str::to_owned)
            })();
            if result.is_err(){bridge.agent_mcp.cancel()}
            result
        }).await.map_err(|_|ERROR.to_owned())?
    }
}
#[tauri::command]
pub async fn native_agent_mcp_status(window:WebviewWindow,state:TauriState<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    state.agent_mcp.snapshot().map_err(str::to_owned)
}
#[tauri::command]
pub async fn native_agent_mcp_decide(window:WebviewWindow,state:TauriState<'_,Bridge>,request:AgentPeerDecision)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    state.agent_mcp.decide_peer(&request.attempt_id,request.approve).map_err(str::to_owned)
}
#[tauri::command]
pub async fn native_agent_mcp_cancel(window:WebviewWindow,state:TauriState<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    state.agent_mcp.cancel();state.agent_mcp.snapshot().map_err(str::to_owned)
}
