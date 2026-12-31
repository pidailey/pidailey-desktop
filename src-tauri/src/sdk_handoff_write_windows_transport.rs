// Inactive Windows v2 adaptation of verified read-only direct child transport.
// Exact bootstrap remains metadata only, actual endpoints non-inheritable and
// duplicated into verified suspended child. Never expose to UI until separate
// native consent and OS verification have passed.
use crate::sdk_handoff_write::{ConfirmedWriteGrant,LocalWriteProvider,IntentState,WriteRequest};
const WRITE_MAX:usize=8192;
fn write_identity(g:&ConfirmedWriteGrant)->io::Result<Value>{
    let remaining=g.deadline().saturating_duration_since(Instant::now()).as_secs();
    if remaining==0||!g.active(){return Err(failed())}
    Ok(json!({"identity":g.initial(),"scope":"local_write","expires_in":remaining.min(900)}))
}
fn serve_write<P:LocalWriteProvider>(mut channel:Channel,child:&Child,grant:ConfirmedWriteGrant,provider:&mut P,watch:&Watchdog,ready:&mpsc::SyncSender<io::Result<()>>,launch_deadline:Instant)->io::Result<()>{
    let hello_deadline=(Instant::now()+GRANT_TTL).min(launch_deadline).min(grant.deadline());
    let hello:WriteRequest=channel.frame_as(child,hello_deadline,WRITE_MAX,||grant.active())?;
    if !matches!(hello,WriteRequest::Hello{v:2,seq:0,pid} if pid==child.pid){return Err(failed())}
    grant.check(provider)?;
    if Instant::now()>=hello_deadline{return Err(failed())}
    channel.reply_version(2,0,write_identity(&grant)?,watch,grant.deadline())?;
    ready.send(Ok(())).map_err(|_|failed())?;
    let mut seq=1u32;let mut intents=IntentState::default();
    loop{
        let req:WriteRequest=channel.frame_as(child,grant.deadline(),WRITE_MAX,||grant.active())?;
        if req.envelope()!=(2,seq){return Err(failed())}
        if matches!(&req,WriteRequest::Quit{..}){intents.cancel();channel.reply_version(2,seq,Value::Null,watch,grant.deadline())?;return Ok(())}
        grant.check(provider)?;
        let value=match req{
            WriteRequest::Hello{..}|WriteRequest::Quit{..}=>return Err(failed()),
            WriteRequest::Identity{..}=>{intents.cancel();write_identity(&grant)?},
            WriteRequest::List{..}=>{intents.cancel();let rows=provider.local_runs(grant.initial()).map_err(|_|failed())?;
                if !valid_rows(&rows){return Err(failed())}serde_json::to_value(rows).map_err(|_|failed())?},
            WriteRequest::Status{run_id,..}=>{intents.cancel();if !valid_id(&run_id,100){return Err(failed())}
                let row=provider.local_status(grant.initial(),&run_id).map_err(|_|failed())?;
                if row.as_ref().is_some_and(|v|!valid_status(v,&run_id)){return Err(failed())}serde_json::to_value(row).map_err(|_|failed())?},
            WriteRequest::PrepareCreate{request,..}=>intents.prepare_create(request,&grant,provider)?,
            WriteRequest::PrepareDelete{run_id,..}=>intents.prepare_delete(&run_id,&grant,provider)?,
            WriteRequest::CommitIntent{challenge,confirmation,..}=>intents.commit(&challenge,&confirmation,&grant,provider)?,
            WriteRequest::Cancel{..}=>{intents.cancel();json!({"cancelled":true})},
        };
        grant.check(provider)?;
        channel.reply_version(2,seq,value,watch,grant.deadline())?;
        seq=seq.checked_add(1).ok_or_else(failed)?;
    }
}
fn worker_write<P:LocalWriteProvider>(python:PathBuf,grant:ConfirmedWriteGrant,mut provider:P,deadline:Instant,ready:&mpsc::SyncSender<io::Result<()>>)->io::Result<()>{
    grant.check(&mut provider)?;
    if Instant::now()>=deadline{return Err(failed())}
    let (child_read,parent_write)=make_pipe()?;let(parent_read,child_write)=make_pipe()?;
    let prepared=create_child_for(&python,child_read,child_write,ReceiverFlavor::Write)?;
    let handshake=(Instant::now()+GRANT_TTL).min(deadline).min(grant.deadline());
    if Instant::now()>=handshake||!grant.active(){return Err(failed())}
    let watch=Watchdog::new(&prepared.child,handshake)?;
    let child=prepared.start(&watch,handshake)?;
    serve_write(Channel{read:parent_read,write:parent_write,buffer:Vec::new()},&child,grant,&mut provider,&watch,ready,deadline)
}
pub(super) fn open<P:LocalWriteProvider>(python:&Path,grant:ConfirmedWriteGrant,provider:P)->io::Result<()>{
    // Same exact manifest-verified absolute installed interpreter caller
    // precondition as v1. Distinct marker and bytes; not caller-provided.
    if !available(python)||!grant.active()||WRITE_RECEIVER.is_empty()||WRITE_RECEIVER.encode_utf16().count()>=24576{return Err(unavailable())}
    let python=python.to_owned();let(tx,rx)=mpsc::sync_channel(1);let deadline=Instant::now()+Duration::from_secs(60);
    std::thread::Builder::new().name("pidailey-sdk-win-local-write".into()).spawn(move||{
        let result=worker_write(python,grant,provider,deadline,&tx);
        if result.is_err(){let _=tx.try_send(Err(failed()));}
    }).map_err(|_|unavailable())?;
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_|Err(unavailable()))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn windows_write_marker_and_commandline_bound(){
        assert_ne!(ReceiverFlavor::Read.marker(),ReceiverFlavor::Write.marker());
        let (r,_w)=make_pipe().unwrap();
        let args=command_line(Path::new(r"C:\Program Files\Pidailey\windows-python\python.exe"),&r,ReceiverFlavor::Write).unwrap();
        assert!(args.len()<32767);
        assert!(String::from_utf16_lossy(&args).contains("--desktop-handoff-windows-write-bootstrap-v2"));
    }
    /// Actual Windows-only disposable bundled Python new-console v2 handshake.
    /// No authority, account/session grant, credentials or worker mutation sent.
    #[test]
    #[ignore = "requires verified Windows bundled Python and explicit native v2 console smoke"]
    fn actual_bundled_windows_write_child_hello(){
        let python=std::env::var_os("PIDAILEY_TEST_WINDOWS_PYTHON").map(PathBuf::from).expect("verified embedded Python");
        assert!(available(&python));
        let (child_read,parent_write)=make_pipe().unwrap();let(parent_read,child_write)=make_pipe().unwrap();
        let prepared=create_child_for(&python,child_read,child_write,ReceiverFlavor::Write).unwrap();
        let deadline=Instant::now()+Duration::from_secs(20);
        let watch=Watchdog::new(&prepared.child,deadline).unwrap();
        let child=prepared.start(&watch,deadline).unwrap();
        let mut channel=Channel{read:parent_read,write:parent_write,buffer:Vec::new()};
        let hello:WriteRequest=channel.frame_as(&child,deadline,WRITE_MAX,||true).unwrap();
        assert!(matches!(hello,WriteRequest::Hello{v:2,seq:0,pid} if pid==child.pid));
        drop(channel);drop(watch);drop(child);
    }
}
