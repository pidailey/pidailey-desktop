//! Optional single-grant agent broker. Separate from default read-only MCP.
//! Native user-selected grant and accepted peer approval are prerequisites;
//! caller never chooses actor/run/stage/revision. No Tauri command or listener
//! here; existing one-shot native-approved transport supplies connected stream.
use serde::{de::{self,MapAccess,Visitor},Deserialize,Deserializer};
use serde_json::{json,Value};
use std::{collections::{BTreeMap,BTreeSet},fmt,time::{SystemTime,UNIX_EPOCH}};
const MAX_FRAME:usize=128*1024;
const MAX_FILES:usize=16;
const MAX_REVISION:u64=2_147_483_647;
const MAX_GRANT:u64=900;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct GrantDescriptor {pub run_id:String,pub graph:String,pub run_instance:String,pub stage_id:String,pub agent_id:String,pub attempt:u64,pub revision:u64,pub expires_at:u64}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum AgentOp {Status,Claim,Progress(u8),Submit(BTreeMap<String,Vec<String>>)}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum AgentRequest {Describe,Operation{op:AgentOp,expected_revision:u64}}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum AgentError {Unavailable,SessionEnded}

fn now()->Option<u64>{Some(SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs())}
fn valid_run(s:&str)->bool{let Some(r)=s.strip_prefix("local-")else{return false};let b=r.as_bytes();(1..=55).contains(&b.len())&&(b[0].is_ascii_lowercase()||b[0].is_ascii_digit())&&b.iter().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||*c==b'_'||*c==b'-')}
fn graph(s:&str)->Option<&'static[&'static str]>{match s{
    "short-v7"|"video-v8-reference"=>Some(&["01-reference","02-voiceover","03-production","04-upload"]),
    "video-v8-topic"=>Some(&["01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"]),
    "clip-v9"=>Some(&["01-autoclip","02-upload"]),_=>None}}
fn hex(s:&str,len:usize)->bool{s.len()==len&&s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
fn role(s:&str)->bool{let b=s.as_bytes();(1..=64).contains(&b.len())&&b[0].is_ascii_lowercase()&&b.iter().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||*c==b'_')}
fn name(s:&str)->bool{let b=s.as_bytes();if !(1..=128).contains(&b.len())||!b[0].is_ascii_alphanumeric()||!b.iter().all(|c|c.is_ascii_alphanumeric()||matches!(*c,b'.'|b'_'|b'-'))||s.ends_with('.') {return false}let stem=s.split('.').next().unwrap_or("").to_ascii_uppercase();!matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")}
fn text(s:&str,len:usize)->bool{!s.is_empty()&&s.chars().count()<=len&&!s.chars().any(|c|(c.is_control()&&c!='\n'&&c!='\t'))}
fn gate(s:&str)->bool{matches!(s,"topic"|"storyline"|"render"|"final")}
fn draft(role:&str,file:&str)->bool{matches!((role,file),("draft_script","script.md")|("draft_voice_direction","voice-direction.md")|("draft_beat_sheet","beat-sheet.json")|("draft_gemini_prompt","gemini-prompt.md")|("draft_chapters","chapters.json")|("review_metadata","upload-metadata.json"))}
impl GrantDescriptor {
    pub fn valid(&self)->bool{let Some(now)=now()else{return false};valid_run(&self.run_id)&&hex(&self.run_instance,32)&&graph(&self.graph).is_some_and(|g|g.contains(&self.stage_id.as_str()))&&matches!(self.agent_id.as_str(),"chatgpt"|"gemini"|"claude"|"muse")&&(1..=8).contains(&self.attempt)&&(1..MAX_REVISION).contains(&self.revision)&&self.expires_at>now&&self.expires_at<=now.saturating_add(MAX_GRANT)}
    fn describe(&self)->Value{json!({"scope":"local_only","mode":"assigned_agent","run_id":self.run_id,"graph":self.graph,"run_instance":self.run_instance,"stage_id":self.stage_id,"agent_id":self.agent_id,"attempt":self.attempt,"revision":self.revision,"expires_at":self.expires_at})}
}
impl AgentOp {
    /// Exact operation/args for the native agent_runtime_entry worker only.
    pub fn runtime_call(&self)->(&'static str,Value){match self{Self::Status=>("status",json!({})),Self::Claim=>("claim",json!({})),Self::Progress(v)=>("progress",json!({"progress":v})),Self::Submit(m)=>("submit",json!({"role_files":m}))}}
}

#[derive(Debug)]struct Manifest(BTreeMap<String,Vec<String>>);
impl<'de> Deserialize<'de> for Manifest{
    fn deserialize<D:Deserializer<'de>>(d:D)->Result<Self,D::Error>{struct V;impl<'de>Visitor<'de> for V{type Value=Manifest;fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("bounded assigned manifest")}fn visit_map<M:MapAccess<'de>>(self,mut m:M)->Result<Manifest,M::Error>{let mut roles=BTreeMap::new();let mut names=BTreeSet::new();while let Some(k)=m.next_key::<String>()?{if !role(&k)||roles.contains_key(&k)||roles.len()>=MAX_FILES{return Err(de::Error::custom("invalid manifest"))}let v=m.next_value::<Vec<String>>()?;if v.is_empty()||v.len()>MAX_FILES{return Err(de::Error::custom("invalid manifest"))}for n in &v{if !name(n)||!names.insert(n.to_ascii_lowercase())||names.len()>MAX_FILES{return Err(de::Error::custom("invalid manifest"))}}roles.insert(k,v);}Ok(Manifest(roles))}}d.deserialize_map(V)}
}
#[derive(Debug)]struct Args{progress:Option<u8>,manifest:Option<Manifest>}
impl<'de> Deserialize<'de> for Args{
    fn deserialize<D:Deserializer<'de>>(d:D)->Result<Self,D::Error>{struct V;impl<'de>Visitor<'de> for V{type Value=Args;fn expecting(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{f.write_str("exact assigned operation arguments")}fn visit_map<M:MapAccess<'de>>(self,mut m:M)->Result<Args,M::Error>{let mut a=Args{progress:None,manifest:None};while let Some(k)=m.next_key::<String>()?{match k.as_str(){"progress" if a.progress.is_none()=>{let n=m.next_value::<u8>()?;if n>100{return Err(de::Error::custom("invalid progress"))}a.progress=Some(n);},"role_files" if a.manifest.is_none()=>a.manifest=Some(m.next_value::<Manifest>()?),_=>return Err(de::Error::custom("invalid assigned argument"))}}Ok(a)}}d.deserialize_map(V)}
}
#[derive(Deserialize)]#[serde(deny_unknown_fields)]struct Request{v:u8,seq:u64,op:String,args:Args}
fn parse(raw:&[u8],seq:u64)->Result<Option<AgentOp>,()>{if raw.is_empty()||raw.len()>MAX_FRAME||seq==0{return Err(())}let q:Request=serde_json::from_slice(raw).map_err(|_|())?;if q.v!=1||q.seq!=seq{return Err(())}match(q.op.as_str(),q.args.progress,q.args.manifest){("describe_agent_grant",None,None)if seq==1=>Ok(None),("get_assigned_task",None,None)if seq>1=>Ok(Some(AgentOp::Status)),("claim_assigned_task",None,None)if seq>1=>Ok(Some(AgentOp::Claim)),("update_assigned_progress",Some(n),None)if seq>1=>Ok(Some(AgentOp::Progress(n))),("submit_assigned_manifest",None,Some(Manifest(m)))if seq>1=>Ok(Some(AgentOp::Submit(m))),_=>Err(())}}

fn str_at<'a>(v:&'a Value,k:&str)->Result<&'a str,()>{v.get(k).and_then(Value::as_str).ok_or(())}
fn uint(v:&Value,k:&str,lo:u64,hi:u64)->Result<u64,()>{v.get(k).and_then(Value::as_u64).filter(|n|(lo..=hi).contains(n)).ok_or(())}
fn list(v:&Value,k:&str,limit:usize,valid:fn(&str)->bool)->Result<(),()>{let a=v.get(k).and_then(Value::as_array).filter(|a|a.len()<=limit).ok_or(())?;let mut seen=BTreeSet::new();for x in a{let s=x.as_str().filter(|s|valid(s)).ok_or(())?;if !seen.insert(s){return Err(())}}Ok(())}
fn project(g:&GrantDescriptor,op:&AgentOp,revision:u64,v:&Value)->Result<(Value,u64),()>{
    const REQUIRED:&[&str]=&["scope","mode","run_id","graph","run_instance","revision","stage_id","agent_id","attempt","state","progress","role","instructions","required_roles","required_report","required_draft_files","required_owner_gate","owner_gate_approved","required_review_gates","cloud_completed","publication_authorized","canonical_owner_authorized"];
    const OPTIONAL:&[&str]=&["relative_output_dir","intake","input_manifest","artifact_count","validation"];
    let obj=v.as_object().ok_or(())?;if !REQUIRED.iter().all(|k|obj.contains_key(*k))||obj.keys().any(|k|!REQUIRED.contains(&k.as_str())&&!OPTIONAL.contains(&k.as_str())){return Err(())}
    if str_at(v,"scope")?!="local_only"||str_at(v,"mode")?!="local"||str_at(v,"run_id")?!=g.run_id.as_str()||str_at(v,"graph")?!=g.graph.as_str()||str_at(v,"run_instance")?!=g.run_instance.as_str()||str_at(v,"stage_id")?!=g.stage_id.as_str()||str_at(v,"agent_id")?!=g.agent_id.as_str()||uint(v,"attempt",1,8)?!=g.attempt{return Err(())}
    for key in ["cloud_completed","publication_authorized","canonical_owner_authorized"]{if v.get(key).and_then(Value::as_bool)!=Some(false){return Err(())}}
    let state=str_at(v,"state")?;if !matches!(state,"assigned"|"claimed"|"in_progress"|"awaiting_review"|"approved_local"|"rejected_local"){return Err(())}
    let progress=uint(v,"progress",0,100)?;let rev=uint(v,"revision",1,MAX_REVISION)?;
    match op{AgentOp::Status if rev==revision=>{},AgentOp::Claim if state=="claimed"&&(rev==revision||rev==revision+1)=>{},AgentOp::Progress(n)if state=="in_progress"&&progress==u64::from(*n)&&(rev==revision||rev==revision+1)=>{},AgentOp::Submit(_)if state=="awaiting_review"&&rev==revision+1=>{},_=>return Err(())}
    if v.get("owner_gate_approved").and_then(Value::as_bool).is_none()||!text(str_at(v,"role")?,200)||!text(str_at(v,"instructions")?,8192)||str_at(v,"required_report")?!=format!("{}.md",g.stage_id){return Err(())}
    list(v,"required_roles",MAX_FILES,role)?;list(v,"required_review_gates",4,gate)?;
    if !v["required_owner_gate"].is_null()&&!gate(str_at(v,"required_owner_gate")?){return Err(())}
    let drafts=v.get("required_draft_files").and_then(Value::as_object).filter(|m|m.len()<=MAX_FILES).ok_or(())?;if drafts.iter().any(|(k,x)|!x.as_str().is_some_and(|n|draft(k,n))){return Err(())}
    if let Some(out)=v.get("relative_output_dir"){if !matches!(state,"claimed"|"in_progress")||out.as_str()!=Some(format!("workflow-runs/{}/{}/attempt-{}",g.run_id,g.stage_id,g.attempt).as_str()){return Err(())}}
    let stages=graph(&g.graph).ok_or(())?;let index=stages.iter().position(|s|*s==g.stage_id.as_str()).ok_or(())?;
    if let Some(intake)=v.get("intake"){let m=intake.as_object().ok_or(())?;if index!=0||m.len()!=2{return Err(())}match m.get("run_type").and_then(Value::as_str){Some("original")if m.get("topic").and_then(Value::as_str).is_some_and(|s|text(s,400))=>{},Some("reference")if m.get("reference_url").and_then(Value::as_str).and_then(|s|s.strip_prefix("https://www.youtube.com/watch?v=")).is_some_and(|s|s.len()==11&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'_'||b==b'-'))=>{},_=>return Err(())}}
    if let Some(inputs)=v.get("input_manifest"){
        if !matches!(op,AgentOp::Status|AgentOp::Claim)||!matches!(state,"claimed"|"in_progress"|"awaiting_review"){return Err(())}
        let rows=inputs.as_array().filter(|a|a.len()<=index*MAX_FILES).ok_or(())?;let mut seen=BTreeSet::new();let mut total=0u64;
        for row in rows{let m=row.as_object().ok_or(())?;if m.len()!=7{return Err(())}let sid=str_at(row,"stage_id")?;let attempt=uint(row,"attempt",1,8)?;let file=str_at(row,"artifact_name")?;if !stages[..index].contains(&sid)||!role(str_at(row,"role")?)||!name(file)||!hex(str_at(row,"sha256")?,64)||!seen.insert((sid,attempt,file.to_ascii_lowercase())){return Err(())}total=total.checked_add(uint(row,"size_bytes",1,2*1024*1024*1024)?).ok_or(())?;if str_at(row,"relative_path")?!=format!("workflow-runs/{}/{sid}/attempt-{attempt}/{file}",g.run_id){return Err(())}}
        if total>index as u64*4*1024*1024*1024{return Err(())}
    }
    if matches!(op,AgentOp::Submit(_)){uint(v,"artifact_count",1,MAX_FILES as u64)?;if str_at(v,"validation")?!="manifest_only"{return Err(())}}
    else if obj.contains_key("artifact_count")||obj.contains_key("validation"){return Err(())}
    // Exact permitted keys/values validated; never include native grant ID,
    // principal, path or any unrecognized worker field in agent response.
    Ok((v.clone(),rev))
}

#[cfg(target_os="linux")]
mod linux{
    use super::*;use std::{io::{self,Read,Write},os::unix::net::UnixStream,sync::atomic::{AtomicBool,Ordering},time::{Duration,Instant}};
    fn active(cancel:&AtomicBool,deadline:Instant)->bool{!cancel.load(Ordering::Acquire)&&Instant::now()<deadline}
    fn read_part(s:&mut UnixStream,bytes:&mut[u8],cancel:&AtomicBool,deadline:Instant,started:&mut Option<Instant>)->io::Result<()>{let mut n=0;while n<bytes.len(){if !active(cancel,deadline)||started.is_some_and(|t|t.elapsed()>Duration::from_secs(5)){return Err(io::Error::new(io::ErrorKind::TimedOut,"agent grant closed"))}match s.read(&mut bytes[n..]){Ok(0)=>return Err(io::Error::new(io::ErrorKind::UnexpectedEof,"agent grant closed")),Ok(k)=>{if started.is_none(){*started=Some(Instant::now())}n+=k},Err(e)if matches!(e.kind(),io::ErrorKind::WouldBlock|io::ErrorKind::TimedOut|io::ErrorKind::Interrupted)=>continue,Err(e)=>return Err(e)}}Ok(())}
    fn frame(s:&mut UnixStream,cancel:&AtomicBool,deadline:Instant)->io::Result<Vec<u8>>{let mut len=[0;4];let mut started=None;read_part(s,&mut len,cancel,deadline,&mut started)?;let len=u32::from_be_bytes(len) as usize;if len==0||len>MAX_FRAME{return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid assigned request"))}let mut data=vec![0;len];read_part(s,&mut data,cancel,deadline,&mut started)?;Ok(data)}
    fn respond(s:&mut UnixStream,seq:u64,data:Option<Value>)->io::Result<()>{let v=match data{Some(data)=>json!({"v":1,"seq":seq,"ok":true,"data":data}),None=>json!({"v":1,"seq":seq,"ok":false})};let b=serde_json::to_vec(&v).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid assigned response"))?;if b.len()>MAX_FRAME{return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid assigned response"))}s.write_all(&(b.len() as u32).to_be_bytes())?;s.write_all(&b)}
    /// Native caller owns exact grant+peer approval and a fresh same-account
    /// auth lock per callback. Describe callback verifies grant now, returns
    /// exactly JSON true; operations call agent_runtime_entry with host-owned
    /// principal/grant/expected revision, never MCP-selected identity.
    /// On any denial/malformed/uncertain mutation, close; no blind retry.
    pub fn serve<F>(mut socket:UnixStream,cancel:&AtomicBool,grant:GrantDescriptor,mut call:F)->io::Result<()>where F:FnMut(AgentRequest)->Result<Value,AgentError>{
        if !grant.valid()||cancel.load(Ordering::Acquire){return Err(io::Error::new(io::ErrorKind::PermissionDenied,"agent grant unavailable"))}
        let remaining=grant.expires_at.checked_sub(now().ok_or_else(||io::Error::other("agent grant unavailable"))?).ok_or_else(||io::Error::other("agent grant expired"))?;
        let deadline=Instant::now()+Duration::from_secs(remaining.min(MAX_GRANT));socket.set_read_timeout(Some(Duration::from_millis(500)))?;socket.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut seq=0u64;let mut revision=grant.revision;
        while active(cancel,deadline){let raw=match frame(&mut socket,cancel,deadline){Ok(v)=>v,Err(e)if matches!(e.kind(),io::ErrorKind::UnexpectedEof|io::ErrorKind::ConnectionReset|io::ErrorKind::TimedOut)=>break,Err(e)=>return Err(e)};seq=seq.checked_add(1).ok_or_else(||io::Error::other("invalid assigned request"))?;
            let op=parse(&raw,seq).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid assigned request"))?;
            let (direction,op)=match op{None=>(AgentRequest::Describe,None),Some(op)=>(AgentRequest::Operation{op:op.clone(),expected_revision:revision},Some(op))};
            if !active(cancel,deadline){break}let result=call(direction);if !active(cancel,deadline){break}
            match (op,result){(None,Ok(Value::Bool(true)))=>respond(&mut socket,seq,Some(grant.describe()))?,(Some(op),Ok(value))=>match project(&grant,&op,revision,&value){Ok((data,next))=>{revision=next;respond(&mut socket,seq,Some(data))?},Err(())=>{respond(&mut socket,seq,None)?;break}},_=>{respond(&mut socket,seq,None)?;break}}
        }Ok(())
    }
}
#[cfg(target_os="linux")]pub use linux::serve;

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn strict_agent_wire(){assert_eq!(parse(br#"{"v":1,"seq":1,"op":"describe_agent_grant","args":{}}"#,1),Ok(None));assert_eq!(parse(br#"{"v":1,"seq":2,"op":"submit_assigned_manifest","args":{"role_files":{}}}"#,2),Ok(Some(AgentOp::Submit(BTreeMap::new()))));for bad in [r#"{"v":1,"seq":2,"op":"claim_assigned_task","args":{"agent_id":"claude"}}"#,r#"{"v":1,"seq":2,"op":"update_assigned_progress","args":{"progress":true}}"#,r#"{"v":1,"seq":2,"op":"submit_assigned_manifest","args":{"role_files":{"output":["../x"]}}}"#,r#"{"v":1,"seq":2,"op":"submit_assigned_manifest","args":{"role_files":{"output":["x"],"output":["y"]}}}"#,r#"{"v":1,"seq":2,"op":"get_assigned_task","args":{"run_id":"local-x"}}"#]{assert!(parse(bad.as_bytes(),2).is_err())}}
    fn grant()->GrantDescriptor{GrantDescriptor{run_id:"local-a".into(),graph:"short-v7".into(),run_instance:"a".repeat(32),stage_id:"01-reference".into(),agent_id:"chatgpt".into(),attempt:1,revision:1,expires_at:now().unwrap()+60}}
    fn value(g:&GrantDescriptor)->Value{json!({"scope":"local_only","mode":"local","run_id":g.run_id,"graph":g.graph,"run_instance":g.run_instance,"revision":g.revision,"stage_id":g.stage_id,"agent_id":g.agent_id,"attempt":g.attempt,"state":"assigned","progress":0,"role":"Reference","instructions":"test","required_roles":[],"required_report":"01-reference.md","required_draft_files":{},"required_owner_gate":null,"owner_gate_approved":false,"required_review_gates":[],"cloud_completed":false,"publication_authorized":false,"canonical_owner_authorized":false})}
    #[test]fn exact_result_scope_and_revision(){let g=grant();assert!(g.valid());let v=value(&g);assert!(project(&g,&AgentOp::Status,1,&v).is_ok());let mut wrong=v.clone();wrong["run_instance"]=json!("b".repeat(32));assert!(project(&g,&AgentOp::Status,1,&wrong).is_err());let mut wrong=v.clone();wrong["revision"]=json!(2);assert!(project(&g,&AgentOp::Status,1,&wrong).is_err());let mut wrong=v.clone();wrong["private"]=json!("secret");assert!(project(&g,&AgentOp::Status,1,&wrong).is_err());let mut wrong=v;wrong["publication_authorized"]=json!(true);assert!(project(&g,&AgentOp::Status,1,&wrong).is_err());}
    #[cfg(target_os="linux")]
    #[test]fn actual_socketpair_only_one_grant_and_no_retry(){use std::{io::{Read,Write},os::unix::net::UnixStream,sync::atomic::AtomicBool,thread,time::Duration};let g=grant();let copy=g.clone();let (a,mut b)=UnixStream::pair().unwrap();b.set_read_timeout(Some(Duration::from_secs(5))).unwrap();let worker=thread::spawn(move||{let mut calls=0;serve(a,&AtomicBool::new(false),g,|req|{match req{AgentRequest::Describe=>Ok(Value::Bool(true)),AgentRequest::Operation{expected_revision,op:AgentOp::Status}=>{assert_eq!(expected_revision,1);calls+=1;if calls==1{Ok(value(&copy))}else{Err(AgentError::SessionEnded)}},_=>panic!("unexpected operation")}}).unwrap()});for (seq,op) in [(1,"describe_agent_grant"),(2,"get_assigned_task"),(3,"get_assigned_task")]{let req=serde_json::to_vec(&json!({"v":1,"seq":seq,"op":op,"args":{}})).unwrap();b.write_all(&(req.len() as u32).to_be_bytes()).unwrap();b.write_all(&req).unwrap();let mut len=[0;4];b.read_exact(&mut len).unwrap();let mut bytes=vec![0;u32::from_be_bytes(len) as usize];b.read_exact(&mut bytes).unwrap();let result:Value=serde_json::from_slice(&bytes).unwrap();assert_eq!(result["ok"],seq!=3);assert!(!result.to_string().contains("grant_id"));}let mut byte=[0];assert_eq!(b.read(&mut byte).unwrap(),0);worker.join().unwrap();}

}

// Gated Windows named-pipe adapter. Immutable grant and the existing
// exact parser/worker projection remain authoritative; no new tool surface.
#[cfg(target_os="windows")]
pub(crate) fn serve_windows<F>(pipe:crate::desktop_mcp_windows::Pipe,cancel:&std::sync::atomic::AtomicBool,grant:GrantDescriptor,mut call:F)->std::io::Result<()>
where F:FnMut(AgentRequest)->Result<Value,AgentError>{
    use std::{io,time::{Instant,Duration}};
    let fail=||io::Error::other("assigned local MCP unavailable");
    if !grant.valid(){return Err(fail())}
    let remaining=grant.expires_at.checked_sub(now().ok_or_else(fail)?).ok_or_else(fail)?;
    let deadline=Instant::now()+Duration::from_secs(remaining.min(MAX_GRANT));let mut seq=0u64;let mut revision=grant.revision;
    while pipe.permitted(cancel,deadline){
        let bytes=match pipe.frame(cancel,deadline){Ok(v)=>v,Err(e)if matches!(e.kind(),io::ErrorKind::UnexpectedEof|io::ErrorKind::ConnectionReset|io::ErrorKind::TimedOut)=>break,Err(e)=>return Err(e)};
        seq=seq.checked_add(1).ok_or_else(fail)?;let op=parse(&bytes,seq).map_err(|_|fail())?;
        let req=match &op{None=>AgentRequest::Describe,Some(op)=>AgentRequest::Operation{op:op.clone(),expected_revision:revision}};
        if !pipe.permitted(cancel,deadline){break}let result=call(req);if !pipe.permitted(cancel,deadline){break}
        let data=match (op,result){(None,Ok(Value::Bool(true)))=>Some(grant.describe()),(Some(op),Ok(v))=>match project(&grant,&op,revision,&v){Ok((d,next))=>{revision=next;Some(d)},Err(())=>None},_=>None};
        let end=data.is_none();let reply=match data{Some(v)=>json!({"v":1,"seq":seq,"ok":true,"data":v}),None=>json!({"v":1,"seq":seq,"ok":false})};
        pipe.respond(cancel,deadline,&serde_json::to_vec(&reply).map_err(|_|fail())?)?;if end{break}
    }Ok(())
}
