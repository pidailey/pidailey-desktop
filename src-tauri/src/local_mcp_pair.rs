//! Explicit, short-lived local MCP connection. The UI never supplies a socket
//! path, native principal or executable; it can only approve the exact peer
//! observed by the kernel, before any metadata is returned.
use crate::{local_workspace_bridge::Bridge,local_workspace_window};
use serde::Deserialize;
use serde_json::{json,Value};
use std::{sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU64,Ordering}},time::{Instant,Duration}};
use tauri::{Manager,State,WebviewWindow};

const ERROR:&str="Local MCP pairing is unavailable.";
#[derive(Clone,Default)]
pub struct PairState{inner:Arc<Mutex<Option<Pair>>>,cancel_epoch:Arc<AtomicU64>}
struct Pair{
    id:String, phase:&'static str, socket:String, deadline:Instant,
    peer:Option<Value>, decision:Option<bool>, cancel:Arc<AtomicBool>, worker_live:bool,
}
impl PairState{
    pub(crate) fn busy(&self)->bool{self.inner.lock().map(|s|s.as_ref().is_some_and(|p|p.worker_live)).unwrap_or(true)}
    fn ticket(&self)->Result<u64,String>{let epoch=self.cancel_epoch.load(Ordering::Acquire);if epoch==u64::MAX{Err(ERROR.to_owned())}else{Ok(epoch)}}
    fn current(&self,ticket:u64)->bool{self.ticket().ok()==Some(ticket)}
    pub fn cancel(&self){
        let _=self.cancel_epoch.fetch_update(Ordering::AcqRel,Ordering::Acquire,|epoch|Some(epoch.saturating_add(1)));
        if let Ok(mut state)=self.inner.lock(){
            if let Some(pair)=state.as_mut(){pair.cancel.store(true,Ordering::Release);pair.phase="ended";pair.peer=None;pair.decision=None;}
        }
    }
    fn snapshot(&self)->Result<Value,String>{
        let state=self.inner.lock().map_err(|_|ERROR.to_owned())?;
        let Some(p)=state.as_ref() else{return Ok(json!({"phase":"ended"}));};
        if p.cancel.load(Ordering::Acquire)||p.phase=="ended"||Instant::now()>=p.deadline{
            return Ok(json!({"phase":"ended","attemptId":p.id}));
        }
        let mut view=json!({"phase":p.phase,"attemptId":p.id,
            "peer":p.peer,"decisionPending":p.decision.is_some(),"expiresIn":p.deadline.saturating_duration_since(Instant::now()).as_secs().saturating_add(1)});
        crate::desktop_mcp_external::project_endpoint(&mut view,&p.socket);Ok(view)
    }
    fn end_if(&self,id:&str){if let Ok(mut state)=self.inner.lock(){
        if let Some(p)=state.as_mut().filter(|p|p.id==id){p.cancel.store(true,Ordering::Release);p.phase="ended";p.peer=None;p.decision=None;p.worker_live=false;}
    }}
}
#[tauri::command]
pub async fn native_mcp_start(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    #[cfg(not(any(target_os="linux",target_os="windows")))]
    {let _=state;Err(ERROR.to_owned())}
    #[cfg(any(target_os="linux",target_os="windows"))]
    {
        let bridge=state.inner().clone();let app=window.app_handle().clone();let ticket=bridge.mcp.ticket()?;
        tauri::async_runtime::spawn_blocking(move||{
            use crate::desktop_mcp_external;
            use crate::desktop_mcp_broker::ReadError;
            let _exclusive=bridge.mcp_mode.lock().map_err(|_|ERROR.to_owned())?;
            if !desktop_mcp_external::supported()||!bridge.mcp.current(ticket)||bridge.agent_mcp.busy(){return Err(ERROR.to_owned());}
            let expected=bridge.fresh_mcp_identity().map_err(|_|ERROR.to_owned())?;
            let pair_state=bridge.mcp.clone();
            let mut state=pair_state.inner.lock().map_err(|_|ERROR.to_owned())?;
            if !pair_state.current(ticket){return Err(ERROR.to_owned())}
            if state.as_ref().is_some_and(|p|p.worker_live){
                drop(state); return pair_state.snapshot();
            }
            if let Some(old)=state.as_ref(){old.cancel.store(true,Ordering::Release);}
            let listener=desktop_mcp_external::bind_native(&app).map_err(|_|ERROR.to_owned())?;
            let socket=listener.endpoint().map_err(|_|ERROR.to_owned())?;
            let mut random=[0u8;16];getrandom::fill(&mut random).map_err(|_|ERROR.to_owned())?;
            let id:String=random.iter().map(|b|format!("{b:02x}")).collect();
            if !pair_state.current(ticket){return Err(ERROR.to_owned())}
            let cancel=Arc::new(AtomicBool::new(false));
            *state=Some(Pair{id:id.clone(),phase:"waiting",socket,deadline:Instant::now()+Duration::from_secs(90),
                peer:None,decision:None,cancel:cancel.clone(),worker_live:true});
            drop(state);
            // Recheck outside the pair-state lock: sign-out may have raced
            // with listener setup. Never reacquire auth while holding pair.
            if local_workspace_window::require_visible(&window.clone()).is_err()
                || bridge.fresh_mcp_identity().ok().as_ref()!=Some(&expected)
                || !pair_state.current(ticket)|| cancel.load(Ordering::Acquire){
                pair_state.end_if(&id);return Err(ERROR.to_owned());
            }
            let worker_state=pair_state.clone();let worker_id=id.clone();
            let end_state=pair_state.clone();let end_id=id.clone();
            let check_bridge=bridge.clone();let check_expected=expected.clone();
            let read_bridge=bridge.clone();let read_expected=expected.clone();
            let read_cancel=cancel.clone();
            if std::thread::Builder::new().name("pidailey-local-mcp-pair".into()).spawn(move||{
                let _=listener.accept_approved(&cancel,|peer,deadline|{
                    let value=json!({"pid":peer.process.pid,"executable":peer.process.executable,
                        "parentPid":peer.parent.pid,"parentExecutable":peer.parent.executable});
                    if let Ok(mut lock)=worker_state.inner.lock(){
                        if let Some(p)=lock.as_mut().filter(|p|p.id==worker_id&&!p.cancel.load(Ordering::Acquire)){
                            p.phase="approve";p.peer=Some(value);p.deadline=deadline;
                        }else{return false;}
                    }else{return false;}
                    loop{
                        if cancel.load(Ordering::Acquire)||Instant::now()>=deadline{return false;}
                        let answer=if let Ok(lock)=worker_state.inner.lock(){
                            lock.as_ref().filter(|p|p.id==worker_id).and_then(|p|p.decision)
                        }else{return false;};
                        if let Some(approved)=answer{
                            if !approved||check_bridge.fresh_mcp_identity().ok().as_ref()!=Some(&check_expected){return false;}
                            if cancel.load(Ordering::Acquire)||Instant::now()>=deadline{return false;}
                            if let Ok(mut lock)=worker_state.inner.lock(){
                                if let Some(p)=lock.as_mut().filter(|p|p.id==worker_id&&!p.cancel.load(Ordering::Acquire)){
                                    p.phase="active";p.deadline=Instant::now()+Duration::from_secs(900);p.peer=None;
                                    return true;
                                }
                            }
                            return false;
                        }
                        std::thread::sleep(Duration::from_millis(50));
                    }
                },|op|{
                    if read_cancel.load(Ordering::Acquire){return Err(ReadError::SessionEnded);}
                    let result=read_bridge.read_mcp(&app,&read_expected,op,&read_cancel)?;
                    if read_cancel.load(Ordering::Acquire){return Err(ReadError::SessionEnded);}
                    Ok(result)
                });
                end_state.end_if(&end_id);
            }).is_err(){pair_state.end_if(&id);return Err(ERROR.to_owned());}
            pair_state.snapshot()
        }).await.map_err(|_|ERROR.to_owned())?
    }
}
#[tauri::command]
pub async fn native_mcp_status(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    state.mcp.snapshot()
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct Decision{attempt_id:String,approve:bool}
#[tauri::command]
pub async fn native_mcp_decide(window:WebviewWindow,state:State<'_,Bridge>,request:Decision)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let mut lock=state.mcp.inner.lock().map_err(|_|ERROR.to_owned())?;
    let p=lock.as_mut().filter(|p|p.id==request.attempt_id&&p.phase=="approve"&&p.decision.is_none()
        &&p.peer.is_some()&&!p.cancel.load(Ordering::Acquire)&&Instant::now()<p.deadline).ok_or_else(||ERROR.to_owned())?;
    p.decision=Some(request.approve);
    if !request.approve{p.cancel.store(true,Ordering::Release);p.phase="ended";p.peer=None;}
    drop(lock);state.mcp.snapshot()
}
#[tauri::command]
pub async fn native_mcp_cancel(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    state.mcp.cancel();state.mcp.snapshot()
}

#[cfg(test)]mod epoch_tests{
    use super::*;
    #[test]fn cancellation_invalidates_pending_authorization_ticket(){let state=PairState::default();let first=state.ticket().unwrap();assert!(state.current(first));state.cancel();assert!(!state.current(first));let second=state.ticket().unwrap();assert!(state.current(second));state.cancel();assert!(!state.current(second));}
}
