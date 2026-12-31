//! Direct, bounded invocation of a fixed bundled local runtime. No shell,
//! network URL, caller-selected command/path, or credential is accepted.
use serde_json::Value;
use tauri::AppHandle;

const AGENT_ERROR: &str = "The assigned local agent operation is unavailable.";
pub(crate) const RECOVERY_REQUIRED:&str="The selected local database needs recovery after an interrupted transaction. Local actions are unavailable; existing files and the journal are preserved.";

// Accept only an exact failure envelope from the fixed *human* worker and
// its intentional exit 1. Never trust arbitrary error text or agent claims.
pub(crate) fn recovery_failure(envelope:&Value,code:Option<i32>,human:bool)->bool{
    human&&code==Some(1)&&exact_keys(envelope,&["schema","ok","error"])
        &&envelope.get("schema").and_then(Value::as_u64)==Some(1)
        &&envelope.get("ok").and_then(Value::as_bool)==Some(false)
        &&envelope.get("error").and_then(Value::as_str)==Some("local_recovery_required")
}

fn exact_keys(value: &Value, keys: &[&str]) -> bool {
    value.as_object().is_some_and(|m|m.len()==keys.len()&&keys.iter().all(|k|m.contains_key(*k)))
}

fn string_equals(a: &Value,b: &Value,key:&str)->bool {
    a.get(key).and_then(Value::as_str).is_some()
        && a.get(key).and_then(Value::as_str)==b.get(key).and_then(Value::as_str)
}

fn positive(value:&Value,key:&str)->Option<u64>{
    value.get(key).and_then(Value::as_u64).filter(|n|*n>0&&*n<=9_007_199_254_740_991)
}
fn ascii_id(value:&str,max:usize)->bool{
    !value.is_empty()&&value.len()<=max
      &&value.as_bytes()[0].is_ascii_alphanumeric()
      &&value.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'_'||b==b'-')
}
fn lowercase_hex(value:&str,len:usize)->bool{
    value.len()==len&&value.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))
}
fn basename(value:&str)->bool{
    !value.is_empty()&&value.len()<=128&&value.as_bytes()[0].is_ascii_alphanumeric()
      && !value.ends_with('.') && value.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'))
      && !matches!(value.split('.').next().unwrap_or("").to_ascii_uppercase().as_str(),
          "CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"
          |"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
}
fn role_files(value:&Value)->bool{
    value.as_object().is_some_and(|m|m.len()<=16&&m.iter().all(|(role,names)|
        ascii_id(role,63)&&names.as_array().is_some_and(|a|!a.is_empty()&&a.len()<=16&&a.iter().all(|v|
            v.as_str().is_some_and(basename)))))
}

// Internal native host/peer broker only. No Tauri command exposes this helper,
// and the trusted broker owns exact grant selection, expiry and revision CAS.
pub(crate) fn agent_envelope(
    workspace:&std::path::Path, principal:&Value, grant:&Value,
    expected_revision:u64,operation:&str,args:Value
)->Result<Value,&'static str>{
    let principal_fields=["account_id","account_revision","generation","expires_at","access","agent_id"];
    let grant_fields=["grant_id","account_id","account_revision","generation","agent_id","run_id",
        "graph","run_instance","stage_id","attempt","issued_at","expires_at"];
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|AGENT_ERROR)?.as_secs();
    let issued=positive(grant,"issued_at").ok_or(AGENT_ERROR)?;
    let expires=positive(grant,"expires_at").ok_or(AGENT_ERROR)?;
    let session_expiry=positive(principal,"expires_at").ok_or(AGENT_ERROR)?;
    if !workspace.is_absolute()||!exact_keys(principal,&principal_fields)||!exact_keys(grant,&grant_fields)
       ||principal.get("access").and_then(Value::as_str)!=Some("full")
       ||principal.get("agent_id")!=Some(&Value::Null)
       ||!string_equals(principal,grant,"account_id")
       ||!principal.get("account_id").and_then(Value::as_str).is_some_and(|v|v.len()==22&&v.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'))
       ||positive(principal,"account_revision").is_none()||positive(principal,"account_revision")!=positive(grant,"account_revision")
       ||positive(principal,"generation").is_none()||positive(principal,"generation")!=positive(grant,"generation")
       ||!grant.get("grant_id").and_then(Value::as_str).is_some_and(|v|lowercase_hex(v,32))
       ||!grant.get("run_instance").and_then(Value::as_str).is_some_and(|v|lowercase_hex(v,32))
       ||!grant.get("run_id").and_then(Value::as_str).and_then(|v|v.strip_prefix("local-")).is_some_and(|v|ascii_id(v,55))
       ||!grant.get("stage_id").and_then(Value::as_str).is_some_and(|v|ascii_id(v,63))
       ||!matches!(grant.get("graph").and_then(Value::as_str),Some("short-v7"|"video-v8-topic"|"video-v8-reference"|"clip-v9"))
       ||!positive(grant,"attempt").is_some_and(|n|n<=8)
       ||!(issued<=now&&now<expires&&expires<=session_expiry&&expires-issued<=900)
       ||!matches!(grant.get("agent_id").and_then(Value::as_str),Some("chatgpt"|"gemini"|"claude"|"muse"))
       ||!(1..2_147_483_647).contains(&expected_revision)
    {return Err(AGENT_ERROR);}
    let valid_args=match operation {
        "status"|"claim"=>exact_keys(&args,&[]),
        "progress"=>exact_keys(&args,&["progress"])&&args.get("progress").and_then(Value::as_u64).is_some_and(|n|n<=100),
        "submit"=>exact_keys(&args,&["role_files"])&&args.get("role_files").is_some_and(role_files),
        _=>false,
    };
    if !valid_args{return Err(AGENT_ERROR);}
    Ok(serde_json::json!({"schema":1,"workspace":workspace,"principal":principal,"grant":grant,
        "expected_revision":expected_revision,"operation":operation,"args":args}))
}

pub(crate) fn validate_agent_reply(
    reply:Value,grant:&Value,expected_revision:u64,operation:&str
)->Result<Value,&'static str>{
    let revision=reply.get("revision").and_then(Value::as_u64).ok_or(AGENT_ERROR)?;
    let next=expected_revision.checked_add(1).ok_or(AGENT_ERROR)?;
    let state=reply.get("state").and_then(Value::as_str).ok_or(AGENT_ERROR)?;
    let required=["scope","mode","run_id","graph","run_instance","revision","stage_id","agent_id","attempt",
        "state","progress","role","instructions","required_roles","required_report","required_draft_files",
        "required_owner_gate","owner_gate_approved","required_review_gates","cloud_completed",
        "publication_authorized","canonical_owner_authorized"];
    let optional=["intake","relative_output_dir","input_manifest","artifact_count","validation"];
    if !reply.as_object().is_some_and(|m|required.iter().all(|k|m.contains_key(*k))
        &&m.keys().all(|k|required.contains(&k.as_str())||optional.contains(&k.as_str()))){
        return Err(AGENT_ERROR);
    }
    let rid=grant.get("run_id").and_then(Value::as_str).ok_or(AGENT_ERROR)?;
    let sid=grant.get("stage_id").and_then(Value::as_str).ok_or(AGENT_ERROR)?;
    let attempt=positive(grant,"attempt").ok_or(AGENT_ERROR)?;
    let expected_dir=format!("workflow-runs/{rid}/{sid}/attempt-{attempt}");
    if let Some(path)=reply.get("relative_output_dir"){
        if !matches!(state,"claimed"|"in_progress")||path.as_str()!=Some(expected_dir.as_str()){
            return Err(AGENT_ERROR);
        }
    }
    if let Some(manifest)=reply.get("input_manifest"){
        if !matches!(operation,"status"|"claim")||!matches!(state,"claimed"|"in_progress"|"awaiting_review")
          ||!manifest.as_array().is_some_and(|rows|rows.len()<=96&&rows.iter().all(|row|{
              let Some(stage)=row.get("stage_id").and_then(Value::as_str) else{return false;};
              let Some(n)=positive(row,"attempt") else{return false;};
              let Some(name)=row.get("artifact_name").and_then(Value::as_str) else{return false;};
              let expected=format!("workflow-runs/{rid}/{stage}/attempt-{n}/{name}");
              exact_keys(row,&["stage_id","attempt","role","artifact_name","sha256","size_bytes","relative_path"])
                &&ascii_id(stage,63)&&n<=8&&basename(name)
                &&row.get("role").and_then(Value::as_str).is_some_and(|r|ascii_id(r,63))
                &&row.get("sha256").and_then(Value::as_str).is_some_and(|v|lowercase_hex(v,64))
                &&positive(row,"size_bytes").is_some_and(|n|n<=2*1024*1024*1024)
                &&row.get("relative_path").and_then(Value::as_str)==Some(expected.as_str())
          })){return Err(AGENT_ERROR);}
    }
    if operation=="submit"{
        if !positive(&reply,"artifact_count").is_some_and(|n|n<=16)
          ||reply.get("validation").and_then(Value::as_str)!=Some("manifest_only"){return Err(AGENT_ERROR);}
    }else if reply.get("artifact_count").is_some()||reply.get("validation").is_some(){return Err(AGENT_ERROR);}
    let revision_ok=match operation{
        "status"=>revision==expected_revision,
        "claim"|"progress"=>revision==expected_revision||revision==next,
        "submit"=>revision==next,
        _=>false,
    };
    let state_ok=match operation{
        "status"=>matches!(state,"assigned"|"claimed"|"in_progress"|"awaiting_review"|"approved_local"|"rejected_local"),
        "claim"=>state=="claimed",
        "progress"=>state=="in_progress",
        "submit"=>state=="awaiting_review",
        _=>false,
    };
    if !revision_ok||!state_ok
       ||reply.get("scope").and_then(Value::as_str)!=Some("local_only")
       ||reply.get("mode").and_then(Value::as_str)!=Some("local")
       ||["run_id","graph","run_instance","stage_id","agent_id"].iter().any(|key|!string_equals(&reply,grant,key))
       ||reply.get("attempt").and_then(Value::as_u64)!=grant.get("attempt").and_then(Value::as_u64)
       ||["cloud_completed","publication_authorized","canonical_owner_authorized"].iter().any(|key|reply.get(*key).and_then(Value::as_bool)!=Some(false))
       ||!reply.get("progress").and_then(Value::as_u64).is_some_and(|n|n<=100)
    {return Err(AGENT_ERROR);}
    Ok(reply)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::{
        fs::{self, DirBuilder}, io::{Read, Write},
        os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        path::{Component, Path, PathBuf}, process::{Command, Stdio},
        thread, time::{Duration, Instant},
    };
    use tauri::{Manager, path::BaseDirectory};
    use sha2::{Digest,Sha256};
    use std::collections::BTreeSet;

    const MAX_INPUT: usize = 64 * 1024;
    const MAX_OUTPUT: u64 = 2 * 1024 * 1024;
    const DEADLINE: Duration = Duration::from_secs(12);
    const REVIEW_DEADLINE: Duration = Duration::from_secs(35);
    #[derive(Clone,Copy)]
    enum WorkerEntry{Human,AssignedAgent}
    const ERROR: &str = "The private local runtime is unavailable.";

    fn account_id(value: &str) -> bool {
        value.len() == 22 && value.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    }
    pub(super) fn ensure_private_base(path: &Path, create: bool, require_private:bool) -> Result<bool, &'static str> {
        // Never follow a symlink or create anything during a read. Restrict
        // missing-component creation to the current user's non-writable-by-
        // others directories. Same-UID malicious software is outside this
        // operating-system isolation boundary.
        if !path.is_absolute() || path.components().any(|c| !matches!(c, Component::RootDir|Component::Normal(_))) {
            return Err(ERROR);
        }
        let uid = fs::metadata("/proc/self").map_err(|_| ERROR)?.uid();
        let mut current = PathBuf::from("/");
        for component in path.components().skip(1) {
            let Component::Normal(name)=component else{return Err(ERROR);};
            current.push(name);
            match fs::symlink_metadata(&current) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() && (meta.uid()==0||meta.uid()==uid) && meta.permissions().mode() & 0o022==0 => {}
                Err(e) if e.kind()==std::io::ErrorKind::NotFound && !create => return Ok(false),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound && create => {
                    let parent=fs::symlink_metadata(current.parent().ok_or(ERROR)?).map_err(|_|ERROR)?;
                    if !parent.is_dir() || parent.file_type().is_symlink() || parent.uid()!=uid
                        || parent.permissions().mode() & 0o022 !=0 {return Err(ERROR);}
                    DirBuilder::new().mode(0o700).create(&current).map_err(|_|ERROR)?;
                    let meta=fs::symlink_metadata(&current).map_err(|_|ERROR)?;
                    if !meta.is_dir() || meta.file_type().is_symlink() || meta.uid()!=uid
                        || meta.permissions().mode() & 0o077 !=0 {return Err(ERROR);}
                }
                _=>return Err(ERROR),
            }
        }
        let meta=fs::symlink_metadata(path).map_err(|_| ERROR)?;
        if meta.uid()!=uid || meta.permissions().mode() & (if require_private {0o077}else{0o022}) != 0
            || fs::canonicalize(path).map_err(|_| ERROR)? != path {return Err(ERROR);}
        Ok(true)
    }

    fn interpreter() -> Result<PathBuf, &'static str> {
        let system = Path::new("/usr/bin/python3").canonicalize().map_err(|_| ERROR)?;
        let meta = fs::metadata(&system).map_err(|_| ERROR)?;
        if system.parent() != Some(Path::new("/usr/bin")) || !meta.is_file()
            || meta.uid() != 0 || meta.permissions().mode() & 0o022 != 0
            || meta.permissions().mode() & 0o111 == 0 {
            return Err(ERROR);
        }
        Ok(system)
    }

    fn verify_bundle(root: &Path) -> Result<(), &'static str> {
        const MANIFEST: &str=include_str!("../local-runtime/RUNTIME-SHA256SUMS");
        let mut expected=BTreeSet::new();
        for line in MANIFEST.lines() {
            let (hash,name)=line.split_once("  ").ok_or(ERROR)?;
            let relative=Path::new(name);
            if hash.len()!=64 || !hash.bytes().all(|b|b.is_ascii_hexdigit())
                || relative.is_absolute() || relative.components().any(|c|!matches!(c,Component::Normal(_)))
                || !expected.insert(name.to_owned()){return Err(ERROR);}
            let file=root.join(relative);
            let metadata=fs::symlink_metadata(&file).map_err(|_|ERROR)?;
            if !metadata.is_file()||metadata.file_type().is_symlink()||metadata.len()>1024*1024
                || file.canonicalize().map_err(|_|ERROR)?!=file {return Err(ERROR);}
            let mut bytes=Vec::new();
            fs::File::open(&file).map_err(|_|ERROR)?.take(metadata.len().saturating_add(1)).read_to_end(&mut bytes).map_err(|_|ERROR)?;
            if bytes.len() as u64 != metadata.len(){return Err(ERROR);}
            if format!("{:x}",Sha256::digest(bytes))!=hash{return Err(ERROR);}
        }
        let manifest_file=root.join("RUNTIME-SHA256SUMS");
        let metadata=fs::symlink_metadata(&manifest_file).map_err(|_|ERROR)?;
        if !metadata.is_file()||metadata.file_type().is_symlink()||metadata.len()!=MANIFEST.len() as u64
            ||manifest_file.canonicalize().map_err(|_|ERROR)?!=manifest_file {return Err(ERROR);}
        let mut bytes=Vec::new();
        fs::File::open(&manifest_file).map_err(|_|ERROR)?.take(metadata.len()+1).read_to_end(&mut bytes).map_err(|_|ERROR)?;
        if bytes.as_slice()!=MANIFEST.as_bytes(){return Err(ERROR);}
        expected.insert("RUNTIME-SHA256SUMS".into());
        fn walk(root:&Path,dir:&Path,depth:usize,files:&mut BTreeSet<String>)->Result<(), &'static str>{
            if depth>3{return Err(ERROR);}
            for entry in fs::read_dir(dir).map_err(|_|ERROR)? {
                let entry=entry.map_err(|_|ERROR)?;let file=entry.path();
                let kind=entry.file_type().map_err(|_|ERROR)?;
                if kind.is_symlink(){return Err(ERROR);}
                if kind.is_dir() {
                    // These are the only expected resource directories.
                    let name=file.strip_prefix(root).map_err(|_|ERROR)?.to_str().ok_or(ERROR)?;
                    if !matches!(name,"pidailey_mcp"|"pidailey_mcp/definitions"){return Err(ERROR);}
                    walk(root,&file,depth+1,files)?;
                } else if kind.is_file() {
                    let name=file.strip_prefix(root).map_err(|_|ERROR)?.to_str().ok_or(ERROR)?;
                    if !files.insert(name.to_owned()){return Err(ERROR);}
                } else {return Err(ERROR);}
            }
            Ok(())
        }
        let mut found=BTreeSet::new();
        walk(root,root,0,&mut found)?;
        if found!=expected{return Err(ERROR);}
        Ok(())
    }

    pub(super) fn agent_available(app:&AppHandle)->bool {
        // No workspace lookup or initialization for a capability probe.
        let check=||->Result<(), &'static str>{
            let entry=app.path().resolve("local-runtime/agent_runtime_entry.py",BaseDirectory::Resource).map_err(|_|ERROR)?;
            let root=entry.parent().ok_or(ERROR)?.canonicalize().map_err(|_|ERROR)?;
            if !entry.is_file()||entry.canonicalize().map_err(|_|ERROR)?!=root.join("agent_runtime_entry.py") {return Err(ERROR);}
            verify_bundle(&root)?;
            interpreter()?;
            Ok(())
        };check().is_ok()
    }

    pub(super) fn paths(app: &AppHandle, account: &str, create:bool) -> Result<(PathBuf, PathBuf, PathBuf), &'static str> {
        if !account_id(account) { return Err(ERROR); }
        let base = app.path().app_data_dir().map_err(|_| ERROR)?.join("local-workspaces");
        let _ = ensure_private_base(&base, create,true)?;
        let workspace = base.join(account);
        let entry = app.path().resolve("local-runtime/runtime_entry.py", BaseDirectory::Resource).map_err(|_| ERROR)?;
        let resource = entry.parent().ok_or(ERROR)?.canonicalize().map_err(|_| ERROR)?;
        if !entry.is_file() || entry.canonicalize().map_err(|_| ERROR)? != resource.join("runtime_entry.py") {
            return Err(ERROR);
        }
        verify_bundle(&resource)?;
        Ok((interpreter()?, resource, workspace))
    }

    pub(super) fn call(app: &AppHandle, principal: &Value, operation: &str, args: Value) -> Result<Value, &'static str> {
        if !matches!(operation, "initialize" | "list_definitions" | "list_runs" | "status" | "create" | "delete"
                              | "review_details" | "approve_gate" | "review_stage" | "retry_rejected") {
            return Err(ERROR);
        }
        let account = principal.get("account_id").and_then(Value::as_str).ok_or(ERROR)?;
        let (python, resource, workspace) = paths(app, account, matches!(operation,"create"|"initialize"))?;
        // A fresh account can see an empty workspace without initializing it.
        // Only an explicit Create run request may initialize a new private
        // workspace. Existing malformed/legacy paths are never repaired.
        match fs::symlink_metadata(&workspace) {
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="list_runs" =>
                return Ok(serde_json::json!({"scope":"local_only","mode":"local","runs":[]})),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="create" => {
                if principal.get("access").and_then(Value::as_str) != Some("full") { return Err(ERROR); }
                let _ = call(app, principal, "initialize", serde_json::json!({}))?;
            }
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && operation=="initialize" => {}
            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
            _=>return Err(ERROR),
        }
        let input=serde_json::json!({"schema":1,"workspace":workspace,"principal":principal,
            "operation":operation,"args":args});
        let deadline=if matches!(operation,"review_details"|"approve_gate"|"review_stage" | "retry_rejected"){
            REVIEW_DEADLINE
        }else{DEADLINE};
        invoke_fixed(&python,&resource,WorkerEntry::Human,input,deadline)
    }

    pub(super) fn call_agent(app:&AppHandle,principal:&Value,grant:&Value,expected_revision:u64,
                              operation:&str,args:Value)->Result<Value,&'static str>{
        let account=principal.get("account_id").and_then(Value::as_str).ok_or(ERROR)?;
        let (python,resource,workspace)=paths(app,account,false)?;
        // Never initialize/adopt for an agent grant; verified existing account only.
        if !fs::symlink_metadata(&workspace).is_ok_and(|m|m.is_dir()&&!m.file_type().is_symlink()){
            return Err(ERROR);
        }
        let input=super::agent_envelope(&workspace,principal,grant,expected_revision,operation,args)?;
        let result=invoke_fixed(&python,&resource,WorkerEntry::AssignedAgent,input,REVIEW_DEADLINE)?;
        super::validate_agent_reply(result,grant,expected_revision,operation)
    }

    fn invoke_fixed(python:&Path,resource:&Path,entry:WorkerEntry,input:Value,deadline:Duration)
                    ->Result<Value,&'static str>{
        let input=serde_json::to_vec(&input).map_err(|_|ERROR)?;
        if input.len()>MAX_INPUT{return Err(ERROR);}
        let script=match entry{WorkerEntry::Human=>"runtime_entry.py",WorkerEntry::AssignedAgent=>"agent_runtime_entry.py"};
        let mut child=Command::new(python)
            .arg("-I").arg("-B").arg(resource.join(script))
            .current_dir(&resource).env_clear()
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|_| ERROR)?;
        let (Some(mut stdin),Some(stdout))=(child.stdin.take(),child.stdout.take()) else {
            let _=child.kill();let _=child.wait();return Err(ERROR);
        };
        let writer = thread::spawn(move || stdin.write_all(&input));
        let reader = thread::spawn(move || {
            let mut data = Vec::new();
            stdout.take(MAX_OUTPUT + 1).read_to_end(&mut data).map(|_| data)
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(exit)) => break Some(exit),
                Ok(None) if start.elapsed() < deadline => thread::sleep(Duration::from_millis(20)),
                _ => { let _ = child.kill(); let _ = child.wait(); break None; }
            }
        };
        let written = writer.join().ok().and_then(Result::ok).is_some();
        let bytes = reader.join().ok().and_then(Result::ok).ok_or(ERROR)?;
        if !written || bytes.len() as u64 > MAX_OUTPUT {return Err(ERROR);}
        let Some(exit)=status else{return Err(ERROR);};
        let envelope: Value = serde_json::from_slice(&bytes).map_err(|_| ERROR)?;
        if !exit.success(){
            if super::recovery_failure(&envelope,exit.code(),matches!(entry,WorkerEntry::Human)){
                return Err(super::RECOVERY_REQUIRED);
            }
            return Err(ERROR);
        }
        if envelope.get("schema").and_then(Value::as_u64) != Some(1)
            || envelope.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(ERROR);
        }
        envelope.get("result").cloned().ok_or(ERROR)
    }
}

pub fn supported() -> bool { cfg!(any(target_os = "linux",target_os="windows")) }
pub fn call(app: &AppHandle, principal: &Value, operation: &str, args: Value) -> Result<Value, &'static str> {
    #[cfg(target_os = "linux")]
    { linux::call(app, principal, operation, args) }
    #[cfg(target_os="windows")]
    {crate::local_runtime_windows::call(app,principal,operation,args)}
    #[cfg(not(any(target_os="linux",target_os="windows")))]
    { let _ = (app, principal, operation, args); Err("Local runtime integration requires verified OS support.") }
}

// Independent runtime capability only. Never a grant or external transport
// authorization: the native bridge must ALSO require the independently
// verified desktop_mcp_external::supported() gate.
fn agent_principal_eligible(principal:&Value,now:u64)->bool{
    exact_keys(principal,&["account_id","account_revision","generation","expires_at","access","agent_id"])
    &&principal.get("access").and_then(Value::as_str)==Some("full")
    &&principal.get("agent_id")==Some(&Value::Null)
    &&principal.get("account_id").and_then(Value::as_str).is_some_and(|v|v.len()==22&&v.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'))
    &&positive(principal,"account_revision").is_some()&&positive(principal,"generation").is_some()
    &&positive(principal,"expires_at").is_some_and(|e|e>now)
}
pub(crate) fn agent_runtime_available(app:&AppHandle,principal:&Value)->bool{
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok().map(|n|n.as_secs());
    if !now.is_some_and(|n|agent_principal_eligible(principal,n)){return false;}
    #[cfg(target_os="linux")]
    { linux::agent_available(app) }
    #[cfg(target_os="windows")]
    {crate::local_runtime_windows::agent_available(app,principal)}
    #[cfg(not(any(target_os="linux",target_os="windows")))]
    {let _=app;false}
}

// Native broker entry only; there is intentionally no renderer command for it.
pub(crate) fn call_agent(app:&AppHandle,principal:&Value,grant:&Value,expected_revision:u64,
                         operation:&str,args:Value)->Result<Value,&'static str>{
    #[cfg(target_os="linux")]
    {linux::call_agent(app,principal,grant,expected_revision,operation,args)}
    #[cfg(target_os="windows")]
    {crate::local_runtime_windows::call_agent(app,principal,grant,expected_revision,operation,args)}
    #[cfg(not(any(target_os="linux",target_os="windows")))]
    {let _=(app,principal,grant,expected_revision,operation,args);Err(AGENT_ERROR)}
}

#[cfg(target_os="linux")]
pub fn prepare_mcp_app_data(app:&AppHandle)->Result<std::path::PathBuf,&'static str>{
    use tauri::Manager;
    let path=app.path().app_data_dir().map_err(|_|"Local MCP data directory unavailable.")?;
    if !linux::ensure_private_base(&path,true,false)? {return Err("Local MCP data directory unavailable.");}
    Ok(path)
}

#[cfg(test)]
mod agent_envelope_tests{
    use super::*;
    use serde_json::json;
    fn pair()->(Value,Value){
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let p=json!({"account_id":"aaaaaaaaaaaaaaaaaaaaaa","account_revision":1,"generation":1,
                     "expires_at":now+1200,"access":"full","agent_id":null});
        let g=json!({"grant_id":"1".repeat(32),"account_id":"aaaaaaaaaaaaaaaaaaaaaa","account_revision":1,
                     "generation":1,"agent_id":"muse","run_id":"local-one","graph":"clip-v9",
                     "run_instance":"2".repeat(32),"stage_id":"01-autoclip","attempt":1,
                     "issued_at":now,"expires_at":now+600});
        (p,g)
    }
    #[test]
    fn agent_candidate_requires_exact_full_human_unexpired_identity(){
        let (p,_)=pair();
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        assert!(agent_principal_eligible(&p,now));
        for (key,value) in [("access",json!("read_only")),("account_id",json!("bad")),("account_revision",json!(0)),
            ("generation",json!(0)),("expires_at",json!(now)),("agent_id",json!("muse"))]{
            let mut v=p.clone();v[key]=value;assert!(!agent_principal_eligible(&v,now));
        }
        let mut v=p;v["path"]=json!("untrusted");assert!(!agent_principal_eligible(&v,now));
    }
    #[test]
    fn only_exact_failed_human_worker_can_indicate_recovery(){
        let envelope=json!({"schema":1,"ok":false,"error":"local_recovery_required"});
        assert!(recovery_failure(&envelope,Some(1),true));
        assert!(!recovery_failure(&envelope,Some(0),true));
        assert!(!recovery_failure(&envelope,None,true));
        assert!(!recovery_failure(&envelope,Some(1),false));
        for (key,value) in [("ok",json!(true)),("schema",json!(2)),("error",json!("arbitrary path"))]{
            let mut bad=envelope.clone();bad[key]=value;
            assert!(!recovery_failure(&bad,Some(1),true));
        }
        let mut extra=envelope;extra["path"]=json!("/private");assert!(!recovery_failure(&extra,Some(1),true));
    }
    #[test]
    fn native_agent_envelope_fixed_authority_and_args(){
        let(p,g)=pair();
        let path=std::env::temp_dir().join("account");
        assert!(agent_envelope(&path,&p,&g,1,"claim",json!({})).is_ok());
        assert!(agent_envelope(&path,&p,&g,1,"progress",json!({"progress":40})).is_ok());
        assert!(agent_envelope(&path,&p,&g,1,"submit",json!({"role_files":{"final_video":["result.mp4"]}})).is_ok());
        for(op,args) in [("claim",json!({"agent_id":"muse"})),("status",json!({"run_id":"local-one"})),
            ("submit",json!({"role_files":{"final_video":["../other"]}})),("progress",json!({"progress":101})),
            ("delete",json!({}))]{
            assert!(agent_envelope(&path,&p,&g,1,op,args).is_err());
        }
        let mut foreign=g.clone();foreign["account_id"]=json!("bbbbbbbbbbbbbbbbbbbbbb");
        assert!(agent_envelope(&path,&p,&foreign,1,"claim",json!({})).is_err());
        let mut expired=g.clone();expired["expires_at"]=json!(1);
        assert!(agent_envelope(&path,&p,&expired,1,"claim",json!({})).is_err());
    }
    fn reply(g:&Value)->Value{
        json!({"scope":"local_only","mode":"local","run_id":g["run_id"],"graph":g["graph"],
           "run_instance":g["run_instance"],"stage_id":g["stage_id"],"agent_id":g["agent_id"],"attempt":1,
           "revision":2,"state":"claimed","progress":0,"role":"Autoclip","instructions":"Fixture only",
           "required_roles":["final_video"],"required_report":"01-autoclip.md","required_draft_files":{},
           "required_owner_gate":"topic","owner_gate_approved":true,"required_review_gates":[],
           "cloud_completed":false,"publication_authorized":false,"canonical_owner_authorized":false,
           "relative_output_dir":"workflow-runs/local-one/01-autoclip/attempt-1","input_manifest":[]})
    }
    #[test]
    fn native_agent_reply_scope_and_revision_checks(){
        let(_,g)=pair();let r=reply(&g);
        assert!(validate_agent_reply(r.clone(),&g,1,"claim").is_ok());
        assert!(validate_agent_reply(r.clone(),&g,1,"status").is_err());
        for(key,value) in [("run_id",json!("local-other")),("revision",json!(9)),("agent_id",json!("claude")),
          ("publication_authorized",json!(true)),("relative_output_dir",json!("/other")),("grant_id",json!("secret"))]{
            let mut bad=r.clone();bad[key]=value;
            assert!(validate_agent_reply(bad,&g,1,"claim").is_err());
        }
    }
}
