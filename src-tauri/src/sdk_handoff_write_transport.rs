// Included only in Linux transport module, reusing the exact fixed PTY and
// direct sealed-script child launcher. Distinct v2 framing, no v1 downgrade.
use crate::sdk_handoff_write::{ConfirmedWriteGrant,LocalWriteProvider,IntentState,WriteRequest};
const WRITE_MAX:usize=8192;
fn write_frame(reader:&mut BufReader<UnixStream>,grant:&ConfirmedWriteGrant,deadline:Instant)->io::Result<WriteRequest>{
    let mut line=Vec::new();loop{
        if !grant.active()||Instant::now()>=deadline{return Err(denied())}
        let remaining=deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(200));
        reader.get_ref().set_read_timeout(Some(remaining.max(Duration::from_millis(1))))?;
        let buf=match reader.fill_buf(){Ok(v)=>v,Err(e) if matches!(e.kind(),io::ErrorKind::TimedOut|io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted)=>continue,Err(_)=>return Err(denied())};
        if buf.is_empty(){return Err(denied())}
        let end=buf.iter().position(|b|*b==b'\n');
        let count=end.map_or(buf.len(),|n|n+1);
        if line.len()+count>WRITE_MAX{return Err(denied())}
        line.extend_from_slice(&buf[..count]);reader.consume(count);
        if end.is_some(){return serde_json::from_slice(&line).map_err(|_|denied())}
    }
}
fn write_reply(stream:&mut UnixStream,seq:u32,data:Value)->io::Result<()>{
    let mut line=serde_json::to_vec(&json!({"v":2,"seq":seq,"ok":true,"data":data})).map_err(|_|denied())?;
    line.push(b'\n');if line.len()>MAX_RESPONSE{return Err(denied())}
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;stream.write_all(&line)
}
fn write_identity(g:&ConfirmedWriteGrant)->io::Result<Value>{
    let remaining=g.deadline().saturating_duration_since(Instant::now()).as_secs();
    if remaining==0||!g.active(){return Err(denied())}
    Ok(json!({"identity":g.initial(),"scope":"local_write","expires_in":remaining.min(900)}))
}
fn serve_write<P:LocalWriteProvider>(mut stream:UnixStream,pid:u32,grant:ConfirmedWriteGrant,provider:&mut P,ready:&mpsc::SyncSender<io::Result<()>>,launch_deadline:Instant)->io::Result<()>{
    let mut reader=BufReader::new(stream.try_clone()?);
    let hello_deadline=(Instant::now()+GRANT_TTL).min(launch_deadline).min(grant.deadline());
    let hello=write_frame(&mut reader,&grant,hello_deadline)?;
    if !matches!(hello,WriteRequest::Hello{v:2,seq:0,pid:claimed} if claimed==pid){return Err(denied())}
    grant.check(provider)?;
    if Instant::now()>=hello_deadline{return Err(denied())}
    write_reply(&mut stream,0,write_identity(&grant)?)?;
    ready.send(Ok(())).map_err(|_|denied())?;
    let mut seq=1u32;let mut intents=IntentState::default();
    loop{
        let req=write_frame(&mut reader,&grant,grant.deadline())?;
        if req.envelope()!=(2,seq){return Err(denied())}
        if matches!(&req,WriteRequest::Quit{..}){intents.cancel();write_reply(&mut stream,seq,Value::Null)?;return Ok(())}
        grant.check(provider)?;
        let result=match req{
            WriteRequest::Hello{..}|WriteRequest::Quit{..}=>return Err(denied()),
            WriteRequest::Identity{..}=>{intents.cancel();write_identity(&grant)?},
            WriteRequest::List{..}=>{intents.cancel();let rows=provider.local_runs(grant.initial()).map_err(|_|denied())?;if !valid_rows(&rows){return Err(denied())}serde_json::to_value(rows).map_err(|_|denied())?},
            WriteRequest::Status{run_id,..}=>{intents.cancel();if !valid_id(&run_id,100){return Err(denied())}let row=provider.local_status(grant.initial(),&run_id).map_err(|_|denied())?;
                if row.as_ref().is_some_and(|v|!valid_status(v,&run_id)){return Err(denied())}serde_json::to_value(row).map_err(|_|denied())?},
            WriteRequest::PrepareCreate{request,..}=>intents.prepare_create(request,&grant,provider)?,
            WriteRequest::PrepareDelete{run_id,..}=>intents.prepare_delete(&run_id,&grant,provider)?,
            WriteRequest::CommitIntent{challenge,confirmation,..}=>intents.commit(&challenge,&confirmation,&grant,provider)?,
            WriteRequest::Cancel{..}=>{intents.cancel();json!({"cancelled":true})},
        };
        grant.check(provider)?;
        write_reply(&mut stream,seq,result)?;
        seq=seq.checked_add(1).ok_or_else(denied)?;
    }
}
fn worker_write<P:LocalWriteProvider>(grant:ConfirmedWriteGrant,mut provider:P,python:PathBuf,xterm:PathBuf,deadline:Instant,ready:&mpsc::SyncSender<io::Result<()>>)->io::Result<()>{
    grant.check(&mut provider)?;
    if Instant::now()>=deadline{return Err(denied())}
    let (master,slave,name)=pty()?;
    let mut window=launch_window_title(&xterm,&master,&name,"Pidailey Local SDK — temporary write")?;
    drop(master);
    let (parent,child)=match UnixStream::pair(){Ok(v)=>v,Err(_)=>{reap(window);return Err(unavailable())}};
    let launch=match window.try_wait(){Ok(None) if grant.active()=>launch_sdk(&Launch::BundledWrite(python),slave,&child),_=>Err(unavailable())};
    drop(child);let child=match launch{Ok(v)=>v,Err(e)=>{reap(window);return Err(e)}};
    let result=serve_write(parent,child.id(),grant,&mut provider,ready,deadline);
    reap(child);reap(window);result
}
pub(super) fn open<P:LocalWriteProvider>(grant:ConfirmedWriteGrant,provider:P)->io::Result<()>{
    if !bundled_available()||!grant.active(){return Err(unavailable())}
    let python=verified_exe(Path::new("/usr/bin/python3"),true)?;
    let xterm=verified_exe(Path::new("/usr/bin/xterm"),true)?;
    let (tx,rx)=mpsc::sync_channel(1);let deadline=Instant::now()+Duration::from_secs(60);
    std::thread::Builder::new().name("pidailey-local-sdk-write".into()).spawn(move||{
        let result=worker_write(grant,provider,python,xterm,deadline,&tx);
        if result.is_err(){let _=tx.try_send(Err(denied()));}
    }).map_err(|_|unavailable())?;
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_|Err(unavailable()))
}
#[cfg(test)]mod write_tests{
    use super::*;
    #[test]fn distinct_v2_requests_reject_overrides(){
        let h=serde_json::from_str::<WriteRequest>(r#"{"v":2,"seq":0,"op":"hello","pid":1}"#).unwrap();assert_eq!(h.envelope(),(2,0));
        for bad in [r#"{"v":2,"seq":1,"op":"delete","run_id":"local-x"}"#,r#"{"v":2,"seq":1,"op":"prepare_delete","run_id":"local-x","account":"foreign"}"#,r#"{"v":2,"seq":1,"op":"commit_intent","challenge":"x","confirmation":"DELETE local-x","run_id":"local-y"}"#,r#"{"v":2,"seq":1,"seq":2,"op":"cancel"}"#]{assert!(serde_json::from_str::<WriteRequest>(bad).is_err());}
    }
}
