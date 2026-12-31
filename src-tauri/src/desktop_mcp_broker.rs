//! Native-owned Pidailey local MCP broker. Only native-approved connected
//! client streams; no WebView command, network listener, shell or credentials.
use serde::{de::{self, MapAccess, Visitor}, Deserialize, Deserializer};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fmt};

const MAX_FRAME: usize = 128 * 1024;
const VERSION: u8 = 1;
const MAX_RUNS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadOp {
    List,
    Run { run_id: String },
    Stage { run_id: String, stage_id: String },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError { Unavailable, SessionEnded }

fn valid_run_id(id: &str) -> bool {
    let Some(s) = id.strip_prefix("local-") else { return false; };
    let bytes = s.as_bytes();
    (1..=55).contains(&bytes.len())
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_' || *b == b'-')
}
fn graph_stages(graph: &str) -> Option<&'static [&'static str]> {
    match graph {
        "short-v7" | "video-v8-reference" => Some(&["01-reference","02-voiceover","03-production","04-upload"]),
        "video-v8-topic" => Some(&["01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"]),
        "clip-v9" => Some(&["01-autoclip","02-upload"]),
        _ => None,
    }
}
fn valid_stage_id(id: &str) -> bool {
    ["short-v7", "video-v8-topic", "clip-v9"].iter().any(|g| graph_stages(g).is_some_and(|v| v.contains(&id)))
}

#[derive(Debug)]
struct StrictArgs(BTreeMap<String, String>);
impl<'de> Deserialize<'de> for StrictArgs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct ArgsVisitor;
        impl<'de> Visitor<'de> for ArgsVisitor {
            type Value = StrictArgs;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { f.write_str("exact local read arguments") }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut result = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !matches!(key.as_str(), "run_id" | "stage_id") || result.contains_key(&key) {
                        return Err(de::Error::custom("invalid local arguments"));
                    }
                    let value = map.next_value::<String>()?;
                    result.insert(key, value);
                }
                Ok(StrictArgs(result))
            }
        }
        d.deserialize_map(ArgsVisitor)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request { v: u8, seq: u64, op: String, args: StrictArgs }

fn parse_request(raw: &[u8], expected_seq: u64) -> Result<ReadOp, ()> {
    if raw.is_empty() || raw.len() > MAX_FRAME || expected_seq == 0 { return Err(()); }
    let req: Request = serde_json::from_slice(raw).map_err(|_| ())?;
    if req.v != VERSION || req.seq != expected_seq { return Err(()); }
    let mut args = req.args.0;
    match req.op.as_str() {
        "list_local_runs" if args.is_empty() => Ok(ReadOp::List),
        "get_local_run" if args.len() == 1 => {
            let run_id = args.remove("run_id").filter(|x| valid_run_id(x)).ok_or(())?;
            Ok(ReadOp::Run { run_id })
        }
        "get_local_stage" if args.len() == 2 => {
            let run_id = args.remove("run_id").filter(|x| valid_run_id(x)).ok_or(())?;
            let stage_id = args.remove("stage_id").filter(|x| valid_stage_id(x)).ok_or(())?;
            Ok(ReadOp::Stage { run_id, stage_id })
        }
        _ => Err(()),
    }
}

impl ReadOp {
    /// Fixed names only, for the authenticated native runtime bridge. No client
    /// string is ever interpreted as a route, command or path.
    pub fn runtime_call(&self) -> (&'static str, Value) {
        match self {
            Self::List => ("list_runs", json!({})),
            Self::Run { run_id } | Self::Stage { run_id, .. } => ("status", json!({"run_id":run_id})),
        }
    }
}

fn base(value: &Value) -> Result<(&str, &str), ()> {
    if value.get("scope").and_then(Value::as_str) != Some("local_only")
        || value.get("mode").and_then(Value::as_str) != Some("local") { return Err(()); }
    let run = value.get("runId").and_then(Value::as_str).filter(|s| valid_run_id(s)).ok_or(())?;
    let graph = value.get("graph").and_then(Value::as_str).filter(|s| graph_stages(s).is_some()).ok_or(())?;
    Ok((run, graph))
}
fn projected_stage(value: &Value, graph: &str) -> Result<Value, ()> {
    let id = value.get("id").and_then(Value::as_str).ok_or(())?;
    if !graph_stages(graph).ok_or(())?.contains(&id) { return Err(()); }
    let state = value.get("state").and_then(Value::as_str).filter(|s| matches!(*s,
        "assigned" | "claimed" | "in_progress" | "awaiting_review" | "approved_local" | "rejected_local")).ok_or(())?;
    let attempt = value.get("attempt").and_then(Value::as_u64).filter(|n| (1..=8).contains(n)).ok_or(())?;
    let progress = value.get("progress").and_then(Value::as_u64).filter(|n| *n <= 100).ok_or(())?;
    Ok(json!({"stage_id":id,"state":state,"attempt":attempt,"progress":progress}))
}

/// Whitelist projection from the actual typed local_runtime_process result.
/// Ignore private native fields, never serialize raw result to MCP.
fn project(op: &ReadOp, value: &Value) -> Result<Value, ()> {
    use std::collections::BTreeSet;
    if value.get("scope").and_then(Value::as_str) != Some("local_only")
        || value.get("mode").and_then(Value::as_str) != Some("local") { return Err(()); }
    match op {
        ReadOp::List => {
            let runs = value.get("runs").and_then(Value::as_array).filter(|v| v.len() <= MAX_RUNS).ok_or(())?;
            let mut output = Vec::with_capacity(runs.len());
            let mut seen = BTreeSet::new();
            for row in runs {
                let (rid, graph) = base(row)?;
                if !seen.insert(rid) { return Err(()); }
                output.push(json!({"run_id":rid,"graph":graph,"mode":"local"}));
            }
            Ok(json!({"scope":"local_only","runs":output}))
        }
        ReadOp::Run { run_id } | ReadOp::Stage { run_id, .. } => {
            let (rid, graph) = base(value)?;
            if rid != run_id.as_str() { return Err(()); }
            let rows = value.get("stages").and_then(Value::as_array).filter(|v| v.len() <= graph_stages(graph).unwrap().len()).ok_or(())?;
            let mut seen = BTreeSet::new();
            let mut stages = Vec::with_capacity(rows.len());
            for row in rows {
                let stage = projected_stage(row, graph)?;
                let sid = row.get("id").and_then(Value::as_str).ok_or(())?;
                if !seen.insert(sid) { return Err(()); }
                stages.push(stage);
            }
            if let ReadOp::Stage { stage_id, .. } = op {
                let selected = stages.into_iter().find(|s| s.get("stage_id").and_then(Value::as_str) == Some(stage_id.as_str())).ok_or(())?;
                Ok(json!({"scope":"local_only","run_id":rid,"graph":graph,"mode":"local","stage":selected}))
            } else {
                Ok(json!({"scope":"local_only","run_id":rid,"graph":graph,"mode":"local","stages":stages}))
            }
        }
    }
}

#[cfg(unix)]
mod connected {
    use super::*;
    use std::{io::{self, Read, Write}, os::{fd::AsRawFd, unix::{net::UnixStream, process::CommandExt}},
        path::Path, process::{Command, Stdio}, sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};
    const POLL: Duration = Duration::from_millis(500);
    const FRAME_DEADLINE: Duration = Duration::from_secs(5);
    const MAX_SESSION: Duration = Duration::from_secs(15 * 60);
    const CHILD_FD: i32 = 3;
    extern "C" { fn dup2(oldfd: i32, newfd: i32) -> i32; fn fcntl(fd: i32, cmd: i32, ...) -> i32; }
    // POSIX F_SETFD, FD_CLOEXEC bit cleared. If pair fd already equals 3,
    // dup2 is a no-op, so explicitly clear CLOEXEC before exec.
    const F_SETFD: i32 = 2;

    fn still_active(cancel: &AtomicBool, deadline: Instant) -> bool {
        !cancel.load(Ordering::Acquire) && Instant::now() < deadline
    }
    fn read_part(s: &mut UnixStream, dst: &mut [u8], cancel: &AtomicBool,
                 deadline: Instant, frame_start: &mut Option<Instant>) -> io::Result<()> {
        let mut used = 0;
        while used < dst.len() {
            if !still_active(cancel, deadline) || frame_start.is_some_and(|t| t.elapsed() > FRAME_DEADLINE) {
                return Err(io::Error::new(io::ErrorKind::TimedOut,"local broker closed"));
            }
            match s.read(&mut dst[used..]) {
                Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof,"local broker closed")),
                Ok(n) => { if frame_start.is_none() { *frame_start = Some(Instant::now()); } used += n; }
                Err(e) if matches!(e.kind(),io::ErrorKind::TimedOut|io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted) => continue,
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
    fn read_frame(s: &mut UnixStream, cancel: &AtomicBool, deadline: Instant) -> io::Result<Vec<u8>> {
        let mut frame_start = None;
        let mut len = [0u8;4];
        read_part(s,&mut len,cancel,deadline,&mut frame_start)?;
        let size = u32::from_be_bytes(len) as usize;
        if size == 0 || size > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid local request")); }
        let mut payload = vec![0;size];
        read_part(s,&mut payload,cancel,deadline,&mut frame_start)?;
        Ok(payload)
    }
    fn write_response(s: &mut UnixStream, seq: u64, data: Option<Value>) -> io::Result<()> {
        let value = match data { Some(d)=>json!({"v":VERSION,"seq":seq,"ok":true,"data":d}), None=>json!({"v":VERSION,"seq":seq,"ok":false}) };
        let bytes = serde_json::to_vec(&value).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid local response"))?;
        if bytes.len() > MAX_FRAME { return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid local response")); }
        s.write_all(&(bytes.len() as u32).to_be_bytes())?;
        s.write_all(&bytes)
    }

    /// Native callback must perform launch-account/revision/generation/expiry/
    /// role equality and fresh authorization under its auth lock before each
    /// operation; check again before returning output. No callback from WebView.
    pub fn serve<F>(mut socket: UnixStream, cancel: &AtomicBool, duration: Duration,
                    mut read: F) -> io::Result<()> where F: FnMut(ReadOp) -> Result<Value,ReadError> {
        socket.set_read_timeout(Some(POLL))?;
        socket.set_write_timeout(Some(FRAME_DEADLINE))?;
        let deadline = Instant::now() + duration.min(MAX_SESSION);
        let mut seq = 0u64;
        while still_active(cancel,deadline) {
            let payload = match read_frame(&mut socket,cancel,deadline) {
                Ok(v)=>v,
                Err(e) if matches!(e.kind(),io::ErrorKind::UnexpectedEof|io::ErrorKind::ConnectionReset|io::ErrorKind::TimedOut)=>break,
                Err(e)=>return Err(e),
            };
            seq = seq.checked_add(1).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invalid local request"))?;
            let op = parse_request(&payload,seq).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"invalid local request"))?;
            if !still_active(cancel,deadline) { break; }
            let read_result = read(op.clone());
            // Root sets cancel on logout; check before sending any private data.
            if !still_active(cancel,deadline) { break; }
            match read_result {
                Ok(v)=>write_response(&mut socket,seq,project(&op,&v).ok())?,
                Err(ReadError::Unavailable)=>write_response(&mut socket,seq,None)?,
                Err(ReadError::SessionEnded)=>{write_response(&mut socket,seq,None)?;break;}
            }
        }
        Ok(())
    }

    /// Dedicated native host integration, not a public invocation endpoint.
    /// Caller provides a native-fixed, verified installed Python environment
    /// containing the exact approved local MCP package and its dependencies.
    /// `client_stdin` and `client_stdout` MUST be owned ends of the explicitly
    /// approved MCP client's private stdio streams, not a named/socket listener
    /// or inherited desktop web input. No caller-provided command or arguments.
    /// Blocking: call from a dedicated native worker after explicit approval.
    pub fn launch_approved_connected<F>(python: &Path, client_stdin: Stdio, client_stdout: Stdio,
        cancel:&AtomicBool, duration:Duration, read:F) -> io::Result<()>
        where F:FnMut(ReadOp)->Result<Value,ReadError> {
        if !cfg!(target_os = "linux") || !python.is_absolute() || !python.is_file() || cancel.load(Ordering::Acquire) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied,"local MCP unavailable"));
        }
        let (parent,child_socket) = UnixStream::pair()?;
        let fd = child_socket.as_raw_fd();
        let mut command = Command::new(python);
        command.args(["-I","-B","-m","pidailey_local_mcp"]).env_clear()
            .stdin(client_stdin).stdout(client_stdout).stderr(Stdio::null());
        // Only async-signal-safe operations in pre_exec. The original socket
        // descriptor has CLOEXEC; descriptor 3 uniquely conveys this channel.
        // No credential, endpoint pathname or untrusted parameters in process.
        unsafe { command.pre_exec(move || {
            if dup2(fd,CHILD_FD) < 0 || fcntl(CHILD_FD,F_SETFD,0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }); }
        let mut child = command.spawn()?;
        drop(child_socket);
        let result = serve(parent,cancel,duration,read);
        // The native owner always reaps the process, including revocation,
        // invalid frame, EOF, or expired consent. Never leave orphan bridge.
        match child.try_wait() {
            Ok(Some(status)) if !status.success() && result.is_ok() =>
                return Err(io::Error::new(io::ErrorKind::Other,"local MCP process failed")),
            Ok(Some(_)) => {},
            _ => { let _ = child.kill(); let _ = child.wait(); },
        }
        result
    }
}
#[cfg(unix)]
pub use connected::{launch_approved_connected, serve};
pub fn supported() -> bool { crate::desktop_mcp_external::supported() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_request_rejects_unknown_duplicate_and_bad_types() {
        assert_eq!(parse_request(br#"{"v":1,"seq":1,"op":"list_local_runs","args":{}}"#,1),Ok(ReadOp::List));
        assert_eq!(parse_request(br#"{"v":1,"seq":1,"op":"get_local_run","args":{"run_id":"local-a_1"}}"#,1),Ok(ReadOp::Run{run_id:"local-a_1".into()}));
        for input in [
            r#"{"v":1,"v":1,"seq":1,"op":"list_local_runs","args":{}}"#,
            r#"{"v":1,"seq":1,"op":"get_local_run","args":{"run_id":"local-a","run_id":"local-b"}}"#,
            r#"{"v":1,"seq":1,"op":"list_local_runs","args":{"actor":"owner"}}"#,
            r#"{"v":1,"seq":1,"op":"list_local_runs","args":{"stage_id":null}}"#,
            r#"{"v":1,"seq":2,"op":"list_local_runs","args":{}}"#,
            r#"{"v":1,"seq":1,"op":"get_local_run","args":{"run_id":"server-a"}}"#,
            r#"{"v":1,"seq":1,"op":"get_local_run","args":{"run_id":"local-../a"}}"#,
            r#"{"v":1,"seq":1,"op":"get_local_run","args":{"run_id":"local-A"}}"#,
            r#"{"v":1,"seq":1,"op":"execute","args":{}}"#,
        ] { assert!(parse_request(input.as_bytes(),1).is_err()); }
    }
    fn sample() -> Value { json!({"scope":"local_only","mode":"local","runId":"local-a","graph":"short-v7","title":"PRIVATE TITLE","account":"PRIVATE ACCOUNT","stages":[{"id":"01-reference","state":"assigned","attempt":1,"progress":0,"path":"PRIVATE PATH"}]}) }
    #[test]
    fn projection_whitelists_and_guards_identity() {
        let val=sample();
        let run=ReadOp::Run{run_id:"local-a".into()};
        let stage=ReadOp::Stage{run_id:"local-a".into(),stage_id:"01-reference".into()};
        let list=json!({"scope":"local_only","mode":"local","runs":[val.clone()]});
        assert_eq!(project(&ReadOp::List,&list).unwrap(),json!({"scope":"local_only","runs":[{"run_id":"local-a","graph":"short-v7","mode":"local"}]}));
        let output=project(&run,&val).unwrap();
        assert!(!output.to_string().contains("PRIVATE"));
        assert_eq!(project(&stage,&val).unwrap()["stage"],json!({"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0}));
        assert!(project(&ReadOp::Run{run_id:"local-b".into()},&val).is_err());
        assert!(project(&ReadOp::Stage{run_id:"local-a".into(),stage_id:"01-autoclip".into()},&val).is_err());
        let mut wrong=val.clone();wrong["mode"]=json!("server");assert!(project(&run,&wrong).is_err());
        let mut wrong=val;wrong["stages"][0]["progress"]=json!(101);assert!(project(&run,&wrong).is_err());
    }
    #[cfg(target_os="linux")]
    #[test]
    #[ignore = "requires exact installed candidate wheel + official SDK in test-only Python venv"]
    fn actual_installed_mcp_process() {
        use std::{io::{BufRead,BufReader,Write},os::{fd::OwnedFd,unix::net::UnixStream},path::PathBuf,
            process::Stdio,sync::{atomic::AtomicBool,Arc},thread,time::Duration};
        // This is only a test-runner-selected executable, never product input.
        let python=PathBuf::from(std::env::var_os("PIDAILEY_TEST_MCP_PYTHON").expect("test Python path"));
        assert!(python.is_absolute());
        let (mut input,child_in)=UnixStream::pair().unwrap();
        let (output,child_out)=UnixStream::pair().unwrap();
        output.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut output=BufReader::new(output);
        let cancel=Arc::new(AtomicBool::new(false));let flag=cancel.clone();
        let worker=thread::spawn(move||launch_approved_connected(&python,
            Stdio::from(OwnedFd::from(child_in)),Stdio::from(OwnedFd::from(child_out)),&flag,Duration::from_secs(20),
            |op| {if matches!(op,ReadOp::List){Ok(json!({"scope":"local_only","mode":"local","runs":[sample()]}))}else{Ok(sample())}}));
        let mut call=|message:Value| {input.write_all(message.to_string().as_bytes()).unwrap();input.write_all(b"\n").unwrap();};
        call(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"native-offline-smoke","version":"1"}}}));
        let mut line=String::new();output.read_line(&mut line).unwrap();
        let initialized:Value=serde_json::from_str(&line).unwrap();assert_eq!(initialized["id"],1);
        assert_eq!(initialized["result"]["protocolVersion"],"2025-11-25");line.clear();
        call(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        call(json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}));
        output.read_line(&mut line).unwrap();let tools:Value=serde_json::from_str(&line).unwrap();
        assert_eq!(tools["id"],2);assert_eq!(tools["result"]["tools"].as_array().unwrap().len(),3);line.clear();
        call(json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_local_runs","arguments":{}}}));
        output.read_line(&mut line).unwrap();let result:Value=serde_json::from_str(&line).unwrap();
        assert_eq!(result["id"],3);assert!(!result["result"]["isError"].as_bool().unwrap_or(false));
        assert!(result.to_string().contains("local-a"));assert!(!result.to_string().contains("PRIVATE"));
        drop(call);drop(input);drop(output);
        worker.join().unwrap().unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn actual_socketpair_and_session_end() {
        use std::{io::{Read,Write},os::unix::net::UnixStream,sync::{atomic::AtomicBool,Arc},thread,time::Duration};
        let (a,mut b)=UnixStream::pair().unwrap();
        let cancel=Arc::new(AtomicBool::new(false));let flag=cancel.clone();
        let worker=thread::spawn(move|| { let mut calls=0;serve(a,&flag,Duration::from_secs(10),|op|{calls+=1;assert!(matches!(op,ReadOp::Run{..}));if calls==1 {Ok(sample())} else {Err(ReadError::SessionEnded)}}).unwrap(); });
        b.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        for seq in [1,2] {
            let req=serde_json::to_vec(&json!({"v":1,"seq":seq,"op":"get_local_run","args":{"run_id":"local-a"}})).unwrap();
            b.write_all(&(req.len() as u32).to_be_bytes()).unwrap();b.write_all(&req).unwrap();
            let mut len=[0;4];b.read_exact(&mut len).unwrap();let mut bytes=vec![0;u32::from_be_bytes(len) as usize];b.read_exact(&mut bytes).unwrap();
            let val:Value=serde_json::from_slice(&bytes).unwrap();assert_eq!(val["seq"],json!(seq));assert_eq!(val["ok"],json!(seq==1));
            assert!(!val.to_string().contains("PRIVATE"));
        }
        let mut buf=[0;1];assert_eq!(b.read(&mut buf).unwrap(),0);
        worker.join().unwrap();
    }
}

// Gated Windows transport. Reuses exactly the existing private parser/
// projection; no activation or public/native renderer endpoint.
#[cfg(target_os="windows")]
pub(crate) fn serve_windows<F>(pipe:crate::desktop_mcp_windows::Pipe,cancel:&std::sync::atomic::AtomicBool,mut read:F)->std::io::Result<()>
where F:FnMut(ReadOp)->Result<Value,ReadError>{
    use std::{io,time::{Instant,Duration}};
    let deadline=Instant::now()+Duration::from_secs(900);let mut seq=0u64;
    while pipe.permitted(cancel,deadline){
        let data=match pipe.frame(cancel,deadline){Ok(v)=>v,Err(e) if matches!(e.kind(),io::ErrorKind::UnexpectedEof|io::ErrorKind::ConnectionReset|io::ErrorKind::TimedOut)=>break,Err(e)=>return Err(e)};
        seq=seq.checked_add(1).ok_or_else(||io::Error::other("local MCP unavailable"))?;
        let op=parse_request(&data,seq).map_err(|_|io::Error::other("local MCP unavailable"))?;
        if !pipe.permitted(cancel,deadline){break}
        let result=read(op.clone());if !pipe.permitted(cancel,deadline){break}
        let (value,end)=match result{Ok(v)=>(project(&op,&v).ok(),false),Err(ReadError::Unavailable)=>(None,false),Err(ReadError::SessionEnded)=>(None,true)};
        let reply=match value{Some(v)=>json!({"v":VERSION,"seq":seq,"ok":true,"data":v}),None=>json!({"v":VERSION,"seq":seq,"ok":false})};
        pipe.respond(cancel,deadline,&serde_json::to_vec(&reply).map_err(|_|io::Error::other("local MCP unavailable"))?)?;
        if end{break}
    }Ok(())
}
