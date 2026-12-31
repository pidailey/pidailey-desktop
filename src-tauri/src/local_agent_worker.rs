//! Fixed agent worker adapter; native shared helper owns verified interpreter,
//! resource closure, private workspace, exact operation, bounded process.
#[cfg(any(target_os="linux",target_os="windows"))]
pub fn call(app:&tauri::AppHandle,principal:&crate::desktop_auth::VerifiedPrincipal,grant:&crate::local_agent_grant::ConfirmedAgentGrant,op:&crate::desktop_mcp_agent_broker::AgentOp,revision:u64)->Result<serde_json::Value,&'static str>{
    let fields=grant.worker_fields(principal,op,revision)?;
    let p=fields.get("principal").ok_or("Assigned local task unavailable.")?;
    let g=fields.get("grant").ok_or("Assigned local task unavailable.")?;
    let operation=fields.get("operation").and_then(serde_json::Value::as_str).ok_or("Assigned local task unavailable.")?;
    let args=fields.get("args").cloned().ok_or("Assigned local task unavailable.")?;
    crate::local_runtime_process::call_agent(app,p,g,revision,operation,args)
}
