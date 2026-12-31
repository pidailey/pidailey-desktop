//! Windows native host for the pinned CPython runtime and private SQLite worker.
//! The worker independently verifies Known Folder, DACL, run authority and the
//! actual native parent process. Rust never creates/repairs account directories.
#![cfg(target_os="windows")]
use serde_json::{json,Value};
use sha2::{Digest,Sha256};
use std::{
    collections::{BTreeMap,BTreeSet},fs,io::{Read,Write},os::windows::{fs::MetadataExt,process::CommandExt},
    path::{Component,Path,PathBuf},process::{Command,Stdio},thread,time::{Duration,Instant},
};
use tauri::{AppHandle,Manager,path::BaseDirectory};

const ERROR:&str="The verified Windows local runtime is unavailable.";
const RUNTIME_PIN:&str=include_str!("../local-runtime/RUNTIME-SHA256SUMS");
const PYTHON_PIN:&str=include_str!("../../scripts/windows-python-3.13.17.sha256");
const PYTHON_SIZES:&str=include_str!("../../scripts/windows-python-3.13.17.sizes");
const REPARSE:u32=0x400;
const MAX_INPUT:usize=64*1024;
const MAX_OUTPUT:u64=2*1024*1024;
const WAIT:Duration=Duration::from_secs(20);
const REVIEW_WAIT:Duration=Duration::from_secs(35);
#[derive(Clone,Copy)]
enum WorkerEntry{Human,AssignedAgent}
const CREATE_NO_WINDOW:u32=0x08000000;

fn relative(name:&str)->bool{
    let p=Path::new(name);
    !name.is_empty() && !p.is_absolute()
      && !name.contains('\\') && p.components().all(|c|matches!(c,Component::Normal(_)))
}
fn normal(meta:&fs::Metadata)->bool{meta.file_attributes()&REPARSE==0&&!meta.file_type().is_symlink()}
fn bounded_file(path:&Path,cap:u64)->Result<Vec<u8>,&'static str>{
    let m=fs::symlink_metadata(path).map_err(|_|ERROR)?;
    if !m.is_file()||!normal(&m)||m.len()>cap{return Err(ERROR);}
    let mut bytes=Vec::new();
    fs::File::open(path).map_err(|_|ERROR)?.take(m.len()+1).read_to_end(&mut bytes).map_err(|_|ERROR)?;
    if bytes.len() as u64!=m.len(){return Err(ERROR);}
    Ok(bytes)
}
fn verify_dir(root:&Path,manifest:&str,sizes:Option<&str>,expected_count:usize)->Result<(), &'static str>{
    if !fs::symlink_metadata(root).is_ok_and(|m|m.is_dir()&&normal(&m)){return Err(ERROR);}
    let sizes=if let Some(source)=sizes{
        let mut map=BTreeMap::new();
        for line in source.lines(){let (size,name)=line.split_once("  ").ok_or(ERROR)?;
            if !relative(name)||map.insert(name,size.parse::<u64>().map_err(|_|ERROR)?).is_some(){return Err(ERROR);}
        }
        if map.len()!=expected_count{return Err(ERROR);}
        Some(map)
    }else{None};
    let mut expected=BTreeSet::new();
    let mut dirs=BTreeSet::new();
    for line in manifest.lines(){
        let (hash,name)=line.split_once("  ").ok_or(ERROR)?;
        if !relative(name)||hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_hexdigit())||!expected.insert(name.to_owned()){
            return Err(ERROR);
        }
        let file=root.join(name);
        for parent in Path::new(name).ancestors().skip(1).filter(|p|!p.as_os_str().is_empty()){
            let value=parent.to_str().ok_or(ERROR)?.replace('\\',"/");
            dirs.insert(value);
            if !fs::symlink_metadata(root.join(parent)).is_ok_and(|m|m.is_dir()&&normal(&m)){return Err(ERROR);}
        }
        let cap=sizes.as_ref().and_then(|m|m.get(name)).copied().unwrap_or(1024*1024);
        let bytes=bounded_file(&file,cap)?;
        if sizes.is_some()&&bytes.len() as u64!=cap{return Err(ERROR);}
        if file.canonicalize().map_err(|_|ERROR)? != root.canonicalize().map_err(|_|ERROR)?.join(name)
            ||format!("{:x}",Sha256::digest(&bytes))!=hash{return Err(ERROR);}
    }
    if expected.len()!=expected_count{return Err(ERROR);}
    let normalized=manifest.replace("\r\n","\n");
    if bounded_file(&root.join("RUNTIME-SHA256SUMS"),normalized.len() as u64)?.as_slice()!=normalized.as_bytes(){return Err(ERROR);}
    expected.insert("RUNTIME-SHA256SUMS".to_owned());
    fn walk(root:&Path,dir:&Path,dirs:&BTreeSet<String>,seen:&mut BTreeSet<String>,depth:usize)->Result<(), &'static str>{
        if depth>3{return Err(ERROR);}
        for item in fs::read_dir(dir).map_err(|_|ERROR)?{
            let entry=item.map_err(|_|ERROR)?;
            let file=entry.path();let m=fs::symlink_metadata(&file).map_err(|_|ERROR)?;
            if !normal(&m){return Err(ERROR);}
            let name=file.strip_prefix(root).map_err(|_|ERROR)?.to_str().ok_or(ERROR)?.replace('\\',"/");
            if m.is_dir(){if !dirs.contains(&name){return Err(ERROR);}walk(root,&file,dirs,seen,depth+1)?;}
            else if !m.is_file()||!seen.insert(name){return Err(ERROR);}
        }
        Ok(())
    }
    let mut seen=BTreeSet::new();walk(root,root,&dirs,&mut seen,0)?;
    if seen!=expected{return Err(ERROR);}Ok(())
}

pub fn verified_python(app:&AppHandle)->Result<PathBuf,&'static str>{
    let entry=app.path().resolve("windows-python/python.exe",BaseDirectory::Resource).map_err(|_|ERROR)?;
    let root=entry.parent().ok_or(ERROR)?;
    verify_dir(root,PYTHON_PIN,Some(PYTHON_SIZES),34)?;
    Ok(entry)
}
fn workspace(app:&AppHandle,p:&Value)->Result<PathBuf,&'static str>{
    let account=p.get("account_id").and_then(Value::as_str).ok_or(ERROR)?;
    if account.len()!=22||!account.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'){return Err(ERROR);}
    Ok(app.path().local_data_dir().map_err(|_|ERROR)?.join("PidaileyLocal-v3")
        .join(format!("{:x}",Sha256::digest(account.as_bytes()))))
}
#[link(name="kernel32")]
extern "system" {fn GetWindowsDirectoryW(buffer:*mut u16,size:u32)->u32;}
fn windows_directory()->Result<PathBuf,&'static str>{
    use std::os::windows::ffi::OsStringExt;
    let mut buf=vec![0u16;32768];
    let len=unsafe{GetWindowsDirectoryW(buf.as_mut_ptr(),buf.len() as u32)} as usize;
    if len==0||len>=buf.len(){return Err(ERROR);}
    Ok(PathBuf::from(std::ffi::OsString::from_wide(&buf[..len])))
}

fn invoke(python:&Path,resource:&Path,workspace:&Path,principal:&Value,operation:&str,args:Value)->Result<Value,&'static str>{
    let input=json!({"schema":1,"workspace":workspace,"principal":principal,"operation":operation,"args":args});
    let timeout=if matches!(operation,"review_details"|"approve_gate"|"review_stage" | "retry_rejected"){REVIEW_WAIT}else{WAIT};
    invoke_fixed(python,resource,WorkerEntry::Human,input,timeout)
}
fn invoke_fixed(python:&Path,resource:&Path,entry:WorkerEntry,input:Value,timeout:Duration)->Result<Value,&'static str>{
    let input=serde_json::to_vec(&input).map_err(|_|ERROR)?;
    if input.len()>MAX_INPUT{return Err(ERROR);}
    let win=windows_directory()?;
    let script=match entry{WorkerEntry::Human=>"runtime_entry.py",WorkerEntry::AssignedAgent=>"agent_runtime_entry.py"};
    let mut child=Command::new(python).arg("-I").arg("-B").arg(resource.join(script))
      .current_dir(python.parent().ok_or(ERROR)?).env_clear().env("SystemRoot",&win).env("WINDIR",&win)
      .creation_flags(CREATE_NO_WINDOW)
      .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|ERROR)?;
    let (Some(mut stdin),Some(stdout))=(child.stdin.take(),child.stdout.take()) else {
        let _=child.kill();let _=child.wait();return Err(ERROR);
    };
    let writer=thread::spawn(move||stdin.write_all(&input));
    let reader=thread::spawn(move||{let mut bytes=Vec::new();stdout.take(MAX_OUTPUT+1).read_to_end(&mut bytes).map(|_|bytes)});
    let start=Instant::now();
    let status=loop{match child.try_wait(){
        Ok(Some(code))=>break Some(code),
        Ok(None) if start.elapsed()<timeout=>thread::sleep(Duration::from_millis(20)),
        _=>{let _=child.kill();let _=child.wait();break None;}
    }};
    let wrote=writer.join().ok().and_then(Result::ok).is_some();
    let raw=reader.join().ok().and_then(Result::ok).ok_or(ERROR)?;
    if !wrote||raw.len() as u64>MAX_OUTPUT{return Err(ERROR);}
    let Some(exit)=status else{return Err(ERROR);};
    let envelope:Value=serde_json::from_slice(&raw).map_err(|_|ERROR)?;
    if !exit.success(){
        if crate::local_runtime_process::recovery_failure(&envelope,exit.code(),matches!(entry,WorkerEntry::Human)){
            return Err(crate::local_runtime_process::RECOVERY_REQUIRED);
        }
        return Err(ERROR);
    }
    if envelope.get("schema").and_then(Value::as_u64)!=Some(1)||envelope.get("ok").and_then(Value::as_bool)!=Some(true){return Err(ERROR);}
    envelope.get("result").cloned().ok_or(ERROR)
}
pub fn call(app:&AppHandle,principal:&Value,operation:&str,args:Value)->Result<Value,&'static str>{
    if !matches!(operation,"initialize"|"list_definitions"|"list_runs"|"status"|"create"|"delete"|"review_details"|"approve_gate"|"review_stage" | "retry_rejected"){return Err(ERROR);}
    let python=verified_python(app)?;
    let entry=app.path().resolve("local-runtime/runtime_entry.py",BaseDirectory::Resource).map_err(|_|ERROR)?;
    let resource=entry.parent().ok_or(ERROR)?;
    // Source manifest gains windows_local.py in the Windows-capable worker.
    verify_dir(resource,RUNTIME_PIN,None,RUNTIME_PIN.lines().count())?;
    let workspace=workspace(app,principal)?;
    if operation=="create"{
        if principal.get("access").and_then(Value::as_str)!=Some("full"){return Err(ERROR);}
        // The worker itself verifies missing-path status and actual ACL. No
        // Rust-side existence check can grant permission to adopt an old path.
        let probe=invoke(&python,resource,&workspace,principal,"list_runs",json!({}))?;
        match probe.get("initialized").and_then(Value::as_bool){
          Some(false)=>{let _=invoke(&python,resource,&workspace,principal,"initialize",json!({}))?;},
          Some(true)=>{},_=>return Err(ERROR)
        }
    }
    invoke(&python,resource,&workspace,principal,operation,args)
}

// Only an independently validated existing account workspace can pair a
// Windows agent. No root creation, backend mutation, grant, or auto pairing.
// Caller must also enforce the separate external transport verification gate.
fn existing_account_probe(reply:&Value)->bool{
    reply.as_object().is_some_and(|fields|fields.len()==4)
      &&reply.get("scope").and_then(Value::as_str)==Some("local_only")
      &&reply.get("mode").and_then(Value::as_str)==Some("local")
      &&reply.get("initialized").and_then(Value::as_bool)==Some(true)
      &&reply.get("runs").is_some_and(Value::is_array)
}
pub(crate) fn agent_available(app:&AppHandle,principal:&Value)->bool{
    let probe=||->Result<bool,&'static str>{
        // Native derives the Windows account workspace from the independently
        // verified Principal. The human worker separately validates Known
        // Folder, protected ACL, fixed NTFS, schema and account binding.
        let python=verified_python(app)?;
        let entry=app.path().resolve("local-runtime/agent_runtime_entry.py",BaseDirectory::Resource).map_err(|_|ERROR)?;
        let resource=entry.parent().ok_or(ERROR)?;
        verify_dir(resource,RUNTIME_PIN,None,RUNTIME_PIN.lines().count())?;
        let expected=resource.canonicalize().map_err(|_|ERROR)?.join("agent_runtime_entry.py");
        if entry.canonicalize().map_err(|_|ERROR)?!=expected||!fs::symlink_metadata(&entry).is_ok_and(|m|m.is_file()&&normal(&m)){
            return Err(ERROR);
        }
        let path=workspace(app,principal)?;
        let reply=invoke(&python,resource,&path,principal,"list_runs",json!({}))?;
        Ok(existing_account_probe(&reply))
    };
    probe().unwrap_or(false)
}

#[cfg(test)]
mod agent_availability_tests {
    use super::*;
    #[test]
    fn existing_account_probe_requires_exact_success(){
        let ready=json!({"scope":"local_only","mode":"local","initialized":true,"runs":[]});
        assert!(existing_account_probe(&ready));
        for (key,value) in [("scope",json!("cloud")),("mode",json!("server")),("initialized",json!(false)),("runs",json!({}))]{
            let mut bad=ready.clone();bad[key]=value;assert!(!existing_account_probe(&bad));
        }
        let mut extra=ready;extra["grant"]=json!(true);assert!(!existing_account_probe(&extra));
    }
}

// Native peer broker only. No renderer actor/path/authority inputs or generic
// script selection. Existing workspace validation is independently required by
// the worker; an agent call never probes or initializes a missing workspace.
pub(crate) fn call_agent(app:&AppHandle,principal:&Value,grant:&Value,expected_revision:u64,
                         operation:&str,args:Value)->Result<Value,&'static str>{
    let python=verified_python(app)?;
    let entry=app.path().resolve("local-runtime/agent_runtime_entry.py",BaseDirectory::Resource).map_err(|_|ERROR)?;
    let resource=entry.parent().ok_or(ERROR)?;
    verify_dir(resource,RUNTIME_PIN,None,RUNTIME_PIN.lines().count())?;
    let workspace=workspace(app,principal)?;
    let input=crate::local_runtime_process::agent_envelope(&workspace,principal,grant,expected_revision,operation,args)?;
    let result=invoke_fixed(&python,resource,WorkerEntry::AssignedAgent,input,REVIEW_WAIT)?;
    crate::local_runtime_process::validate_agent_reply(result,grant,expected_revision,operation)
}

/// Isolated test-only fixture interpreter. Same exact source-pinned bundle
/// hash+size+member verifier as production native runtime, not PATH discovery.
#[cfg(test)]
pub(crate) fn verified_test_python(candidate:&Path)->Result<(PathBuf,PathBuf),&'static str>{
    let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("windows-python");
    let expected=root.join("python.exe");
    if !candidate.is_absolute()||candidate.canonicalize().map_err(|_|ERROR)?!=expected.canonicalize().map_err(|_|ERROR)?{return Err(ERROR)}
    if !fs::symlink_metadata(candidate).is_ok_and(|m|m.is_file()&&normal(&m)){return Err(ERROR)}
    verify_dir(&root,PYTHON_PIN,Some(PYTHON_SIZES),34)?;
    Ok((expected,windows_directory()?))
}
