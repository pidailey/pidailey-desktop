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
pub struct Bridge { inner: Arc<Mutex<Inner>>, pub(crate) mcp: crate::local_mcp_pair::PairState, pub(crate) agent_mcp: crate::local_agent_pair::AgentPairState, pub(crate) mcp_mode: Arc<Mutex<()>> }
struct Inner { auth: Option<DesktopAuth>, pair: Option<Pair>, last_poll: Option<Instant> }
struct Pair { code:String, deadline:Instant }

impl Bridge {
    pub fn new(app_local:Option<std::path::PathBuf>) -> Self {
        let mut auth=DesktopAuth::new().ok();
        if let (Some(auth),Some(base))=(auth.as_mut(),app_local){
            let _=auth.configure_session_vault(&base.join("desktop-session-vault").join(crate::desktop_session_vault::MARKER_NAME));
        }
        Self{inner:Arc::new(Mutex::new(Inner{auth,pair:None,last_poll:None})),mcp:crate::local_mcp_pair::PairState::default(),agent_mcp:crate::local_agent_pair::AgentPairState::default(),mcp_mode:Arc::new(Mutex::new(()))}
    }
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
    json!({"authenticated":false,"authPending":false,"workspaceAccess":false,"savedSessionAvailable":false,"sessionVaultAvailable":false,"sessionRemembered":false,"localAvailable":false,
        "canCreate":false,"mcpAvailable":false,"mcpTransport":null,"agentMcpAvailable":false,"cliAvailable":false,"localReason":reason,"serverStatus":"unknown","runs":[]})
}

fn vault_view(view:&mut Value,auth:&DesktopAuth){
    if view.get("authenticated").and_then(Value::as_bool)==Some(true){
        view["sessionVaultAvailable"]=json!(auth.session_vault_supported());
        view["sessionRemembered"]=json!(auth.remembered_session_active());
    }else if view.get("authPending").and_then(Value::as_bool)!=Some(true){
        view["savedSessionAvailable"]=json!(auth.saved_resume_available());
    }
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
            bridge.cancel_mcp();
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
            vault_view(&mut view,auth);
            return Ok(view);
        }
    };
    let view=auth.snapshot().map(account_view).ok_or_else(|| ERROR.to_owned())?;
    let mut output=json!({"authenticated":true,"authPending":false,"workspaceAccess":true,"freshForSeconds":auth.fresh_for_seconds().unwrap_or(1),"account":view,
        "localAvailable":false,"canCreate":false,"mcpAvailable":false,"mcpTransport":null,"agentMcpAvailable":false,"cliAvailable":false,"serverStatus":"online","runs":[]});
    output["sessionGeneration"]=json!(principal.generation);
    vault_view(&mut output,auth);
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
            let transport=crate::desktop_mcp_external::transport();
            output["mcpAvailable"]=json!(transport.is_some());
            output["mcpTransport"]=json!(transport);
            output["agentMcpAvailable"]=json!(transport.is_some() && full && local_runtime_process::agent_runtime_available(app,&encoded));
            output["cliAvailable"]=json!(sdk_available(app));
        }
        _=>{output["localReason"]=json!("The private local runtime or workspace is unavailable.");}
    }
    let Some(remaining)=auth.fresh_for_seconds() else {bridge.cancel_mcp();return Ok(empty("Refresh to verify your session."));};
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
        bridge.cancel_mcp();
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
        bridge.cancel_mcp();
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        bridge.cancel_mcp();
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

// Typed human-only gate/review controls. Request values identify a revision;
// they never convey account or agent authority. The runtime rechecks the
// creator, graph, immutable instance, exact attempt and manifest in its
// transaction. No automatic review or mutation replay.
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct ReviewRequest {
    run_id:String, graph:String, run_instance:String, expected_revision:u64,
    stage_id:String, expected_attempt:u32,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct GateRequest {
    run_id:String, graph:String, run_instance:String, expected_revision:u64,
    stage_id:String, expected_attempt:u32, gate:String, review_sha:String, confirmed:bool,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub struct StageReviewRequest {
    run_id:String, graph:String, run_instance:String, expected_revision:u64,
    stage_id:String, expected_attempt:u32, decision:String, review_sha:String,
    confirmed_gates:Vec<String>, confirmed:bool,
}
fn hex_exact(value:&str,len:usize)->bool{
    value.len()==len&&value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))
}
fn stage_in_graph(graph:&str,stage:&str)->bool{
    match graph{
        "short-v7"|"video-v8-reference"=>matches!(stage,"01-reference"|"02-voiceover"|"03-production"|"04-upload"),
        "video-v8-topic"=>matches!(stage,"01-research"|"02-storyboard"|"03-voiceover"|"04-assembly"|"05-render"|"06-upload"),
        "clip-v9"=>matches!(stage,"01-autoclip"|"02-upload"),
        _=>false,
    }
}
fn review_args(r:ReviewRequest)->Result<Value,String>{
    if !valid_id(&r.run_id)||!stage_in_graph(&r.graph,&r.stage_id)||!hex_exact(&r.run_instance,32)
        ||!(1..=2_147_483_647).contains(&r.expected_revision)||r.expected_attempt==0 {
        return Err("Invalid review selection.".to_owned());
    }
    Ok(json!({"run_id":r.run_id,"graph":r.graph,"run_instance":r.run_instance,
        "expected_revision":r.expected_revision,"stage_id":r.stage_id,"expected_attempt":r.expected_attempt}))
}
fn gate_name(g:&str)->bool{matches!(g,"topic"|"storyline"|"render"|"final")}
#[tauri::command]
pub async fn local_review_details(window:WebviewWindow,state:State<'_,Bridge>,request:ReviewRequest)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let args=review_args(request)?;
    let bridge=state.inner().clone();let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||mutate(&bridge,&app,"review_details",args)).await.map_err(|_|ERROR.to_owned())?
}
#[tauri::command]
pub async fn local_approve_gate(window:WebviewWindow,state:State<'_,Bridge>,request:GateRequest)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    if !request.confirmed||!gate_name(&request.gate)||!hex_exact(&request.review_sha,64){
        return Err("Explicit review of the exact gate is required.".to_owned());
    }
    let mut args=review_args(ReviewRequest{run_id:request.run_id,graph:request.graph,run_instance:request.run_instance,
        expected_revision:request.expected_revision,stage_id:request.stage_id,expected_attempt:request.expected_attempt})?;
    args["gate"]=json!(request.gate);args["review_sha"]=json!(request.review_sha);args["confirmed"]=json!(true);
    let bridge=state.inner().clone();let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||mutate(&bridge,&app,"approve_gate",args)).await.map_err(|_|ERROR.to_owned())?
}
#[tauri::command]
pub async fn local_review_stage(window:WebviewWindow,state:State<'_,Bridge>,request:StageReviewRequest)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let distinct:std::collections::BTreeSet<_>=request.confirmed_gates.iter().collect();
    if !request.confirmed||!matches!(request.decision.as_str(),"approve"|"reject")||!hex_exact(&request.review_sha,64)
        ||request.confirmed_gates.len()>4||distinct.len()!=request.confirmed_gates.len()
        ||request.confirmed_gates.iter().any(|g|!gate_name(g))
        ||(request.decision=="reject"&&!request.confirmed_gates.is_empty()){
        return Err("Explicit review of the exact stage is required.".to_owned());
    }
    let mut args=review_args(ReviewRequest{run_id:request.run_id,graph:request.graph,run_instance:request.run_instance,
        expected_revision:request.expected_revision,stage_id:request.stage_id,expected_attempt:request.expected_attempt})?;
    args["decision"]=json!(request.decision);args["review_sha"]=json!(request.review_sha);
    args["confirmed_gates"]=json!(request.confirmed_gates);args["confirmed"]=json!(true);
    let bridge=state.inner().clone();let app=window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move||mutate(&bridge,&app,"review_stage",args)).await.map_err(|_|ERROR.to_owned())?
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
        assert!(stage_in_graph("short-v7","01-reference"));assert!(!stage_in_graph("short-v7","04-assembly"));
        assert!(gate_name("storyline"));assert!(!gate_name("admin"));
        assert!(hex_exact(&"a".repeat(32),32));assert!(!hex_exact(&"A".repeat(32),32));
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
        let runs=match auth.get_server_runs(){Ok(runs)=>runs,Err(error)=>{bridge.cancel_mcp();return Err(error.to_string());}};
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

#[cfg(any(target_os="linux",target_os="windows"))]
impl Bridge {
    pub(crate) fn fresh_mcp_identity(&self)->Result<crate::sdk_handoff::VerifiedSdkIdentity,()> {
        let mut state=self.inner.lock().map_err(|_|())?;
        let p=state.auth.as_mut().ok_or(())?.verify_principal().map_err(|_|())?;
        Ok(sdk_identity(&p))
    }
    pub(crate) fn read_mcp(&self,app:&AppHandle,expected:&crate::sdk_handoff::VerifiedSdkIdentity,op:crate::desktop_mcp_broker::ReadOp,cancel:&std::sync::atomic::AtomicBool)
        ->Result<Value,crate::desktop_mcp_broker::ReadError>{
        use crate::desktop_mcp_broker::ReadError;
        use std::sync::atomic::Ordering;
        let mut inner=self.inner.lock().map_err(|_|ReadError::SessionEnded)?;
        if cancel.load(Ordering::Acquire){return Err(ReadError::SessionEnded)}
        let auth=inner.auth.as_mut().ok_or(ReadError::SessionEnded)?;
        let p=auth.verify_principal().map_err(|_|ReadError::SessionEnded)?;
        if cancel.load(Ordering::Acquire)||&sdk_identity(&p)!=expected{return Err(ReadError::SessionEnded)}
        let value=serde_json::to_value(p).map_err(|_|ReadError::Unavailable)?;
        let (operation,args)=op.runtime_call();
        let result=local_runtime_process::call(app,&value,operation,args).map_err(|_|ReadError::Unavailable);
        // Recheck same verified role/account/revision/generation after the
        // bounded worker, just as assigned-agent operations do. Never return
        // previously read metadata to a revoked or cancelled connection.
        if cancel.load(Ordering::Acquire){return Err(ReadError::SessionEnded)}
        let current=auth.verify_principal().map_err(|_|ReadError::SessionEnded)?;
        if cancel.load(Ordering::Acquire)||&sdk_identity(&current)!=expected{return Err(ReadError::SessionEnded)}
        result
    }
}

#[tauri::command]
pub async fn native_session_resume(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        bridge.cancel_mcp();
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        bridge.cancel_mcp();
        let auth=inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?;
        let saved=auth.restore_session().map_err(|e|e.to_string())?;
        Ok(json!({"resumed":saved.is_some()}))
    }).await.map_err(|_|ERROR.to_owned())?
}
#[tauri::command]
pub async fn native_session_remember(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?.remember_current_session().map_err(|e|e.to_string())?;
        Ok(json!({"remembered":true}))
    }).await.map_err(|_|ERROR.to_owned())?
}
#[tauri::command]
pub async fn native_session_forget(window:WebviewWindow,state:State<'_,Bridge>)->Result<Value,String>{
    local_workspace_window::require_visible(&window).map_err(str::to_owned)?;
    let bridge=state.inner().clone();
    tauri::async_runtime::spawn_blocking(move||{
        let mut inner=bridge.inner.lock().map_err(|_|ERROR.to_owned())?;
        bridge.cancel_mcp();
        inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?.forget_saved_session().map_err(|e|e.to_string())?;
        Ok(json!({"forgotten":true}))
    }).await.map_err(|_|ERROR.to_owned())?
}

impl Bridge {
    pub(crate) fn cancel_mcp(&self){self.mcp.cancel();self.agent_mcp.cancel();}

    #[cfg(any(target_os="linux",target_os="windows"))]
    pub(crate) fn prepare_agent_scope(&self,app:&AppHandle,selection:crate::local_agent_grant::AgentSelection,ticket:u64)->Result<Value,String>{
        if !crate::desktop_mcp_external::supported()||!selection.valid_shape(){return Err(ERROR.into())}
        let mut inner=self.inner.lock().map_err(|_|ERROR.to_owned())?;
        let auth=inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?;
        let p=auth.verify_principal().map_err(|_|ERROR.to_owned())?;
        if p.access!="full"||p.agent_id.is_some(){return Err(ERROR.into())}
        let encoded=serde_json::to_value(&p).map_err(|_|ERROR.to_owned())?;
        if !local_runtime_process::agent_runtime_available(app,&encoded){return Err(ERROR.into())}
        let status=local_runtime_process::call(app,&encoded,"status",json!({"run_id":selection.run_id})).map_err(str::to_owned)?;
        let current=auth.verify_principal().map_err(|_|ERROR.to_owned())?;
        if serde_json::to_value(&current).ok().as_ref()!=Some(&encoded){return Err(ERROR.into())}
        self.agent_mcp.prepare(ticket,selection,&current,&status).map_err(str::to_owned)
    }

    #[cfg(any(target_os="linux",target_os="windows"))]
    pub(crate) fn confirm_agent_scope(&self,app:&AppHandle,id:&str)->Result<crate::local_agent_grant::ConfirmedAgentGrant,String>{
        if !crate::desktop_mcp_external::supported(){return Err(ERROR.into())}
        let selection=self.agent_mcp.prepared_selection(id).map_err(str::to_owned)?;
        let mut inner=self.inner.lock().map_err(|_|ERROR.to_owned())?;
        let auth=inner.auth.as_mut().ok_or_else(||ERROR.to_owned())?;
        let p=auth.verify_principal().map_err(|_|ERROR.to_owned())?;
        let encoded=serde_json::to_value(&p).map_err(|_|ERROR.to_owned())?;
        if p.access!="full"||p.agent_id.is_some()||!local_runtime_process::agent_runtime_available(app,&encoded){return Err(ERROR.into())}
        let status=local_runtime_process::call(app,&encoded,"status",json!({"run_id":selection.run_id})).map_err(str::to_owned)?;
        let current=auth.verify_principal().map_err(|_|ERROR.to_owned())?;
        if serde_json::to_value(&current).ok().as_ref()!=Some(&encoded){return Err(ERROR.into())}
        self.agent_mcp.confirm(id,true,&current,&status).map_err(str::to_owned)
    }

    #[cfg(any(target_os="linux",target_os="windows"))]
    pub(crate) fn verify_agent_peer(&self,app:&AppHandle,grant:&crate::local_agent_grant::ConfirmedAgentGrant)->bool{
        let Ok(mut inner)=self.inner.lock()else{return false};
        let Some(auth)=inner.auth.as_mut()else{return false};
        let Ok(p)=auth.verify_principal()else{return false};
        if !grant.matches_principal(&p){return false}
        let Ok(encoded)=serde_json::to_value(&p)else{return false};
        let Ok(status)=local_runtime_process::call(app,&encoded,"status",json!({"run_id":grant.selection().run_id}))else{return false};
        let Ok(current)=auth.verify_principal()else{return false};
        grant.verify_peer_ready(&current,&status).is_ok()
    }

    #[cfg(any(target_os="linux",target_os="windows"))]
    pub(crate) fn agent_mcp_request(&self,app:&AppHandle,grant:&crate::local_agent_grant::ConfirmedAgentGrant,request:crate::desktop_mcp_agent_broker::AgentRequest,cancel:&std::sync::atomic::AtomicBool)->Result<Value,crate::desktop_mcp_agent_broker::AgentError>{
        use crate::desktop_mcp_agent_broker::{AgentRequest,AgentError};
        use std::sync::atomic::Ordering;
        let mut inner=self.inner.lock().map_err(|_|AgentError::SessionEnded)?;
        // A queued call can have been cancelled while waiting for auth or
        // during live verification. Never launch a new worker in that case.
        if cancel.load(Ordering::Acquire){return Err(AgentError::SessionEnded)}
        let auth=inner.auth.as_mut().ok_or(AgentError::SessionEnded)?;
        let p=auth.verify_principal().map_err(|_|AgentError::SessionEnded)?;
        if cancel.load(Ordering::Acquire)||!grant.matches_principal(&p){return Err(AgentError::SessionEnded)}
        let result=match request{
            AgentRequest::Describe=>{
                let encoded=serde_json::to_value(&p).map_err(|_|AgentError::Unavailable)?;
                let status=local_runtime_process::call(app,&encoded,"status",json!({"run_id":grant.selection().run_id})).map_err(|_|AgentError::Unavailable)?;
                grant.verify_peer_ready(&p,&status).map(|_|json!(true)).map_err(|_|AgentError::SessionEnded)
            }
            AgentRequest::Operation{op,expected_revision}=>crate::local_agent_worker::call(app,&p,grant,&op,expected_revision).map_err(|_|AgentError::Unavailable),
        };
        if cancel.load(Ordering::Acquire){return Err(AgentError::SessionEnded)}
        let current=auth.verify_principal().map_err(|_|AgentError::SessionEnded)?;
        if cancel.load(Ordering::Acquire)||!grant.matches_principal(&current){return Err(AgentError::SessionEnded)}
        result
    }
}
