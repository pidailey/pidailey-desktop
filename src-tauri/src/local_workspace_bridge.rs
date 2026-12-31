//! Typed, local-only IPC for the exact bundled Workspace window. Tauri ACL
//! independently denies all five commands from the remote/other webviews.
//! Identity, paths and operation authority are derived natively, never from JS.
use crate::{desktop_auth::{DesktopAuth, LoginProgress}, local_runtime_process,
    local_workspace_window};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::{Arc, Mutex}, time::{Duration, Instant}};
use tauri::{AppHandle, Manager, State, Url, WebviewWindow};

const ERROR: &str = "The local workspace is unavailable.";
const PAIR_RATE: Duration = Duration::from_secs(5);
#[derive(Clone)]
pub struct Bridge { inner: Arc<Mutex<Inner>>, pub(crate) mcp: crate::local_mcp_pair::PairState }
struct Inner { auth: Option<DesktopAuth>, pair: Option<Pair>, last_poll: Option<Instant> }
struct Pair { code:String, deadline:Instant }

impl Bridge {
    pub fn new() -> Self { Self { inner: Arc::new(Mutex::new(Inner {
        auth: DesktopAuth::new().ok(), pair: None, last_poll: None
    })),mcp:crate::local_mcp_pair::PairState::default() } }
}

fn approval_url(raw: &str) -> Option<Url> {
    let url=Url::parse(raw).ok()?;
    if url.scheme() != "https" || url.host_str()!=Some("workflow.pidailey.workers.dev")
        || url.port().is_some() || !url.username().is_empty() || url.password().is_some()
        || url.path()!="/desktop-auth" || url.fragment().is_some() { return None; }
    let mut pairs=url.query_pairs();
    let (key,value)=pairs.next()?;
    if key!="attempt" || value.len()!=43 || !value.bytes().all(|c| c.is_ascii_alphanumeric()||c==b'_'||c==b'-')
        || pairs.next().is_some() { return None; }
    drop(value); drop(key); drop(pairs);
    Some(url)
}

fn pending(pair: &Pair) -> Option<Value> {
    let seconds=pair.deadline.checked_duration_since(Instant::now())?.as_secs().saturating_add(1);
    Some(json!({"authPending":true,"pairingCode":pair.code,"expiresIn":seconds}))
}

fn empty(reason: &str) -> Value {
    json!({"authenticated":false,"authPending":false,"workspaceAccess":false,"localAvailable":false,
        "canCreate":false,"mcpAvailable":false,"cliAvailable":false,"localReason":reason,"serverStatus":"unknown","runs":[]})
}

fn account_view(a: &crate::desktop_auth::AccountSnapshot) -> Value {
    json!({"displayName":a.email,"status":a.status,"role":match a.access.as_str(){
        "full"=>"Full access","read_only"=>"Read only", _=>"No access"
    }})
}

fn state_inner(bridge: &Bridge, app: &AppHandle) -> Result<Value,String> {
    let mut inner=bridge.inner.lock().map_err(|_| ERROR.to_owned())?;
    let Inner {auth,pair,last_poll}= &mut *inner;
    let Some(auth)=auth.as_mut() else { return Ok(empty("Native authentication is unavailable.")); };
    if auth.has_pending() {
        let due=last_poll.is_none_or(|t| t.elapsed()>=PAIR_RATE);
        if due {
            *last_poll=Some(Instant::now());
            match auth.finish() {
                Ok(LoginProgress::Verified(_)) => { *pair=None; *last_poll=None; }
                Ok(LoginProgress::Pending) => {}
                Err(err) => {
                    if !auth.has_pending() { *pair=None; *last_poll=None; }
                    let mut view=empty(&err.to_string());
                    if let Some(p)=pair.as_ref().and_then(pending) {
                        view.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
                    }
                    return Ok(view);
                }
            }
        }
        if auth.has_pending() {
            let mut view=empty("Confirm the matching code in your browser.");
            if let Some(p)=pair.as_ref().and_then(pending) {
                view.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
            }
            return Ok(view);
        }
    } else { *pair=None; *last_poll=None; }
    let principal=match auth.verify_principal() {
        Ok(p)=>p,
        Err(err)=>{
            bridge.mcp.cancel();
            let mut view=empty(&err.to_string());
            // A real verified pending account may sign out or request approval,
            // but must never be presented as having workspace access.
            if let (Some(a),Some(generation))=(auth.snapshot(),auth.verified_generation()) {
                view["authenticated"]=json!(true);
                view["workspaceAccess"]=json!(false);
                view["sessionGeneration"]=json!(generation);
                view["freshForSeconds"]=json!(auth.fresh_for_seconds().unwrap_or(1));
                view["account"]=account_view(a);
                view["serverStatus"]=json!("online");
            }
            return Ok(view);
        }
    };
    let view=auth.snapshot().map(account_view).ok_or_else(|| ERROR.to_owned())?;
    let mut output=json!({"authenticated":true,"authPending":false,"workspaceAccess":true,"freshForSeconds":auth.fresh_for_seconds().unwrap_or(1),"account":view,
        "localAvailable":false,"canCreate":false,"mcpAvailable":false,"cliAvailable":false,"serverStatus":"online","runs":[]});
    output["sessionGeneration"]=json!(principal.generation);
    if !local_runtime_process::supported() {
        output["localReason"]=json!("Local execution is unavailable on this OS until its workspace isolation is verified.");
        return Ok(output);
    }
    let full=principal.access=="full";
    let encoded=serde_json::to_value(principal).map_err(|_|ERROR.to_owned())?;
    match local_runtime_process::call(app,&encoded,"list_runs",json!({})) {
        Ok(result) if result.get("runs").is_some_and(Value::is_array)=>{
            output["runs"]=result["runs"].clone();
            output["localAvailable"]=json!(true);
            output["canCreate"]=json!(full);
            output["mcpAvailable"]=json!(cfg!(target_os="linux"));
            output["cliAvailable"]=json!(sdk_available(app));
        }
        _=>{output["localReason"]=json!("The private local runtime or workspace is unavailable.");}
    }
    let Some(remaining)=auth.fresh_for_seconds() else {return Ok(empty("Refresh to verify your session."));};
    output["freshForSeconds"]=json!(remaining);
    Ok(output)
}

#[tauri::command]
pub async fn local_workspace_state(window: WebviewWindow, state:State<'_,Bridge>) -> Result<Value,String> {
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone(); let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||state_inner(&bridge,&app)).await.map_err(|_|ERROR.to_owned())?
}

#[tauri::command]
pub async fn native_login(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        let Inner {auth,pair,last_poll}= &mut *inner;
        let auth=auth.as_mut().ok_or_else(||ERROR.to_owned())?;
        if auth.has_pending(){return pair.as_ref().and_then(pending).ok_or_else(||ERROR.to_owned());}
        let login=auth.start().map_err(|e|e.to_string())?;
        let Some(url)=approval_url(&login.approval_url) else {auth.cancel();return Err(ERROR.to_owned());};
        if open::that_detached(url.as_str()).is_err(){auth.cancel();return Err("Could not open the sign-in browser.".to_owned());}
        let p=Pair{code:login.pairing_code,deadline:Instant::now()+Duration::from_secs(login.expires_in)};
        let result=pending(&p).ok_or_else(||ERROR.to_owned())?;
        *pair=Some(p); *last_poll=None;
        Ok(result)
    }).await.map_err(|_|ERROR.to_owned())?
}

#[tauri::command]
pub async fn native_logout(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        bridge.mcp.cancel();
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        inner.pair=None; inner.last_poll=None;
        if let Some(auth)=inner.auth.as_mut(){auth.logout().map_err(|e|e.to_string())?;}
        Ok(empty("Sign in to access your workspace."))
    }).await.map_err(|_|ERROR.to_owned())?
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct CreateRequest {run_id:String,graph:String,title:String,run_type:String,
    agents:BTreeMap<String,String>,topic:Option<String>,reference_url:Option<String>}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct DeleteRequest {run_id:String,graph:String,run_instance:String,expected_revision:u64}
fn valid_id(id:&str)->bool{
    id.strip_prefix("local-").is_some_and(|suffix|{
        (1..=55).contains(&suffix.len()) && suffix.as_bytes()[0].is_ascii_alphanumeric()
            && suffix.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-'||b==b'_')
            && !suffix.as_bytes()[0].is_ascii_uppercase()
    })
}
fn graph(id:&str)->bool {matches!(id,"short-v7"|"video-v8-topic"|"video-v8-reference"|"clip-v9")}
fn mutate(bridge:&Bridge,app:&AppHandle,operation:&str,args:Value)->Result<Value,String>{
    let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
    let auth=inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?;
    let p=auth.verify_principal().map_err(|e|e.to_string())?;
    if p.access!="full"{return Err("Full access is required.".to_owned());}
    let principal=serde_json::to_value(p).map_err(|_|ERROR.to_owned())?;
    local_runtime_process::call(app,&principal,operation,args).map_err(str::to_owned)
}

#[tauri::command]
pub async fn local_create_run(window:WebviewWindow,state:State<'_,Bridge>,request:CreateRequest)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    if !valid_id(&request.run_id)||!graph(&request.graph)||request.title.is_empty()||request.title.chars().count()>120
        ||!matches!(request.run_type.as_str(),"original"|"reference")||request.agents.len()>10
        ||request.agents.iter().any(|(k,v)|k.len()>64||v.len()>32)
        ||request.topic.as_ref().is_some_and(|s|s.chars().count()>400)
        ||request.reference_url.as_ref().is_some_and(|s|s.len()>2048){
        return Err("Invalid run details.".to_owned());
    }
    let bridge=state.inner().clone(); let app=window.app_handle().clone();
    let args=json!({"run_id":request.run_id,"graph":request.graph,"title":request.title,
        "run_type":request.run_type,"agents":request.agents,"topic":request.topic,"reference_url":request.reference_url});
    tauri::async_runtime::spawn_blocking(move||mutate(&bridge,&app,"create",args)).await.map_err(|_|ERROR.to_owned())?
}
#[tauri::command]
pub async fn local_delete_run(window:WebviewWindow,state:State<'_,Bridge>,request:DeleteRequest)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    if !valid_id(&request.run_id)||!graph(&request.graph)||request.run_instance.len()!=32
        ||!request.run_instance.bytes().all(|b| b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||!(1..=2_147_483_647).contains(&request.expected_revision) {
        return Err("Invalid run selection.".to_owned());
    }
    let bridge=state.inner().clone();let app=window.app_handle().clone();
    let args=json!({"run_id":request.run_id,"graph":request.graph,"run_instance":request.run_instance,
        "expected_revision":request.expected_revision});
    tauri::async_runtime::spawn_blocking(move||mutate(&bridge,&app,"delete",args)).await.map_err(|_|ERROR.to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn login_link_is_exact() {
        let attempt="A".repeat(43);
        assert!(approval_url(&format!("https://workflow.pidailey.workers.dev/desktop-auth?attempt={attempt}")).is_some());
        for host in ["http://workflow.pidailey.workers.dev","https://workflow.pidailey.workers.dev.evil.test",
            "https://workflow.pidailey.workers.dev:444","https://evil.test@workflow.pidailey.workers.dev"]{
            assert!(approval_url(&format!("{host}/desktop-auth?attempt={attempt}")).is_none());
        }
        assert!(approval_url(&format!("https://workflow.pidailey.workers.dev/desktop-auth?attempt={attempt}&next=x")).is_none());
    }
    #[test] fn local_ids_and_graphs_are_closed() {
        assert!(valid_id("local-test"));assert!(!valid_id("test"));assert!(!valid_id("local-../test"));
        assert!(graph("short-v7"));assert!(!graph("server"));
    }
}

#[tauri::command]
pub async fn native_server_runs(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        let auth=inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?;
        // This is the one fixed native server metadata endpoint, not a proxy.
        let runs=match auth.get_server_runs(){Ok(runs)=>runs,Err(error)=>{bridge.mcp.cancel();return Err(error.to_string());}};
        serde_json::to_value(runs).map_err(|_|ERROR.to_owned())
    }).await.map_err(|_|ERROR.to_owned())?
}

fn sdk_error()->std::io::Error{
    std::io::Error::new(std::io::ErrorKind::PermissionDenied,"Local SDK session unavailable.")
}
fn sdk_identity(p:&crate::desktop_auth::VerifiedPrincipal)->crate::sdk_handoff::VerifiedSdkIdentity{
    crate::sdk_handoff::VerifiedSdkIdentity{account_id:p.account_id.clone(),access:p.access.clone(),
        revision:p.account_revision,generation:p.generation,status:"approved".into()}
}
fn sdk_run(row:&Value)->Option<crate::sdk_handoff::LocalRunSummary>{
    if row.get("scope")?.as_str()? != "local_only" || row.get("mode")?.as_str()? != "local" {return None;}
    Some(crate::sdk_handoff::LocalRunSummary{run_id:row.get("runId")?.as_str()?.to_owned(),
        graph:row.get("graph")?.as_str()?.to_owned(),title:row.get("title")?.as_str()?.to_owned(),
        state:row.get("status")?.as_str()?.to_owned(),revision:row.get("revision")?.as_u64()?,
        execution_mode:"local".into()})
}
struct SdkProvider{bridge:Bridge,app:AppHandle}
impl SdkProvider {
    fn read(&self,expected:&crate::sdk_handoff::VerifiedSdkIdentity,op:&str,args:Value)->std::io::Result<Value>{
        let mut inner=self.bridge.inner.lock().map_err(|_|sdk_error())?;
        let p=inner.auth.as_mut().ok_or_else(sdk_error)?.verify_principal().map_err(|_|sdk_error())?;
        if &sdk_identity(&p)!=expected {return Err(sdk_error());}
        let argument=serde_json::to_value(p).map_err(|_|sdk_error())?;
        local_runtime_process::call(&self.app,&argument,op,args).map_err(|_|sdk_error())
    }
}
impl crate::sdk_handoff::LocalSdkProvider for SdkProvider {
    fn fresh_identity(&mut self)->std::io::Result<crate::sdk_handoff::VerifiedSdkIdentity>{
        let mut inner=self.bridge.inner.lock().map_err(|_|sdk_error())?;
        let p=inner.auth.as_mut().ok_or_else(sdk_error)?.verify_principal().map_err(|_|sdk_error())?;
        Ok(sdk_identity(&p))
    }
    fn local_runs(&mut self,current:&crate::sdk_handoff::VerifiedSdkIdentity)->std::io::Result<Vec<crate::sdk_handoff::LocalRunSummary>>{
        let result=self.read(current,"list_runs",json!({}))?;
        result.get("runs").and_then(Value::as_array).ok_or_else(sdk_error)?.iter()
            .map(|row|sdk_run(row).ok_or_else(sdk_error)).collect()
    }
    fn local_status(&mut self,current:&crate::sdk_handoff::VerifiedSdkIdentity,run_id:&str)->std::io::Result<Option<crate::sdk_handoff::LocalRunStatus>>{
        if !valid_id(run_id){return Err(sdk_error());}
        let result=self.read(current,"status",json!({"run_id":run_id}))?;
        let run=sdk_run(&result).ok_or_else(sdk_error)?;
        if run.run_id!=run_id{return Err(sdk_error());}
        let stages:Option<Vec<crate::sdk_handoff::LocalStageSummary>>=result.get("stages")
            .and_then(Value::as_array).ok_or_else(sdk_error)?.iter().map(|row|Some(
                crate::sdk_handoff::LocalStageSummary{id:row.get("id")?.as_str()?.to_owned(),
                    agent:row.get("agent")?.as_str()?.to_owned(),state:row.get("state")?.as_str()?.to_owned(),
                    attempt:u32::try_from(row.get("attempt")?.as_u64()?).ok()?}
            )).collect();
        Ok(Some(crate::sdk_handoff::LocalRunStatus{run,stages:stages.ok_or_else(sdk_error)?}))
    }
}

fn sdk_available(app:&AppHandle)->bool{
    #[cfg(target_os="windows")]
    {return crate::local_runtime_windows::verified_python(app).is_ok_and(|p|crate::sdk_handoff::windows_local_sdk_launch_available(&p));}
    #[cfg(not(target_os="windows"))]
    {let _=app;crate::sdk_handoff::bundled_local_sdk_launch_available()||crate::terminal::installed_sdk_path().is_some_and(|path|crate::sdk_handoff::local_sdk_launch_available(&path))}
}

#[tauri::command]
pub async fn native_cli(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||{
        if !local_runtime_process::supported(){
            return Err("Secure local SDK terminal is unavailable on this device.".to_owned());
        }
        // The broker independently checks authority before launching and
        // repeatedly throughout its bounded read-only session. Prefer the
        // byte-pinned bundled receiver, not arbitrary customer PATH code.
        #[cfg(target_os="windows")]
        let result={let python=crate::local_runtime_windows::verified_python(&app).map_err(str::to_owned)?;
            crate::sdk_handoff::open_windows_local_sdk_terminal(&python,SdkProvider{bridge,app})};
        #[cfg(not(target_os="windows"))]
        let result={let provider=SdkProvider{bridge,app};
        if crate::sdk_handoff::bundled_local_sdk_launch_available(){
            crate::sdk_handoff::open_bundled_local_sdk_terminal(provider)
        } else {
            let sdk=crate::terminal::installed_sdk_path().ok_or_else(||"Desktop-compatible Pidailey SDK is unavailable.".to_owned())?;
            crate::sdk_handoff::open_local_sdk_terminal(&sdk,provider)
        }};
        result.map_err(|_|"Secure local SDK terminal could not be started.".to_owned())?;
        Ok(json!({"opened":true,"scope":"local_read"}))
    }).await.map_err(|_|ERROR.to_owned())?
}

#[cfg(target_os="linux")]
impl Bridge {
    pub(crate) fn fresh_mcp_identity(&self)->Result<crate::sdk_handoff::VerifiedSdkIdentity,()> {
        let mut state=self.inner.lock().map_err(|_|())?;
        let p=state.auth.as_mut().ok_or(())?.verify_principal().map_err(|_|())?;
        Ok(sdk_identity(&p))
    }
    pub(crate) fn read_mcp(&self,app:&AppHandle,expected:&crate::sdk_handoff::VerifiedSdkIdentity,op:crate::desktop_mcp_broker::ReadOp)
        ->Result<Value,crate::desktop_mcp_broker::ReadError>{
        use crate::desktop_mcp_broker::ReadError;
        let mut inner=self.inner.lock().map_err(|_|ReadError::SessionEnded)?;
        let p=inner.auth.as_mut().ok_or(ReadError::SessionEnded)?.verify_principal().map_err(|_|ReadError::SessionEnded)?;
        if &sdk_identity(&p)!=expected{return Err(ReadError::SessionEnded);}
        let value=serde_json::to_value(p).map_err(|_|ReadError::Unavailable)?;
        let (operation,args)=op.runtime_call();
        local_runtime_process::call(app,&value,operation,args).map_err(|_|ReadError::Unavailable)
    }
}
