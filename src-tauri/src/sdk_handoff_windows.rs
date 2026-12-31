//! Windows direct console child handoff. No external listener, arbitrary
//! command, interpreter search, credential transfer, or Server authority.
//! The caller must supply the native-resolved manifest-verified bundled
//! python.exe from the exact pinned Windows Python resource distribution.
use super::*;
use serde_json::{json, Value};
use std::{
    ffi::{c_void, OsStr}, io, mem, path::{Path, PathBuf}, ptr,
    os::windows::{ffi::OsStrExt, io::{AsRawHandle, FromRawHandle, OwnedHandle}},
    sync::{Arc, Condvar, Mutex, mpsc}, time::{Duration, Instant},
};

type Handle = *mut c_void;
type Bool = i32;
const HANDLE_FLAG_INHERIT: u32 = 1;
const DUPLICATE_SAME_ACCESS: u32 = 2;
const MAX_BOOTSTRAP: usize = 256;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x00020002;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x00080000;
const CREATE_NEW_CONSOLE: u32 = 0x00000010;
const CREATE_SUSPENDED: u32 = 0x00000004;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x00000400;
const TOKEN_QUERY: u32 = 8;
const TOKEN_USER: u32 = 1;
const TOKEN_SESSION_ID: u32 = 12;
const WAIT_TIMEOUT: u32 = 0x102;
const WAIT_OBJECT_0: u32 = 0;
const THREAD_TERMINATE: u32 = 1;
const MAX_REQUEST: usize = 2048;
const MAX_RESPONSE: usize = 64 * 1024;
const GRANT_TTL: Duration = Duration::from_secs(45);
const SESSION_TTL: Duration = Duration::from_secs(900);
const RECEIVER: &str = include_str!("sdk_handoff_receiver.py");
const WRITE_RECEIVER:&str=include_str!("sdk_handoff_write_windows_receiver.py");
#[derive(Clone,Copy)]
enum ReceiverFlavor{Read,Write}
impl ReceiverFlavor{
    fn source(self)->&'static str{match self{Self::Read=>RECEIVER,Self::Write=>WRITE_RECEIVER}}
    fn marker(self)->&'static str{match self{Self::Read=>"--desktop-handoff-windows-bootstrap",Self::Write=>"--desktop-handoff-windows-write-bootstrap-v2"}}
}

#[repr(C)]
struct SecurityAttributes { length: u32, descriptor: *mut c_void, inherit: Bool }
#[repr(C)]
struct StartupInfoW {
    cb: u32, reserved: *mut u16, desktop: *mut u16, title: *mut u16,
    x: u32, y: u32, x_size: u32, y_size: u32, x_chars: u32, y_chars: u32,
    fill_attribute: u32, flags: u32, show_window: u16, reserved2_size: u16,
    reserved2: *mut u8, stdin: Handle, stdout: Handle, stderr: Handle,
}
#[repr(C)]
struct StartupInfoExW { startup: StartupInfoW, attributes: *mut c_void }
#[repr(C)]
struct ProcessInformation { process: Handle, thread: Handle, process_id: u32, thread_id: u32 }
#[repr(C)]
#[derive(Default)]
struct FileTime { low: u32, high: u32 }
#[repr(C)]
struct SidAttributes { sid: *mut c_void, attributes: u32 }
#[repr(C)]
struct TokenUser { user: SidAttributes }

#[link(name = "kernel32")]
extern "system" {
    fn CreatePipe(read: *mut Handle, write: *mut Handle, attributes: *mut SecurityAttributes, size: u32) -> Bool;
    fn SetHandleInformation(handle: Handle, mask: u32, flags: u32) -> Bool;
    fn DuplicateHandle(source_process: Handle, source: Handle, target_process: Handle, target: *mut Handle, desired_access: u32, inherit: Bool, options: u32) -> Bool;
    fn GetHandleInformation(handle: Handle, flags: *mut u32) -> Bool;
    fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> Bool;
    fn UpdateProcThreadAttribute(list: *mut c_void, flags: u32, attribute: usize, value: *mut c_void, size: usize, previous: *mut c_void, returned_size: *mut usize) -> Bool;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(app: *const u16, command: *mut u16, process_attributes: *mut c_void, thread_attributes: *mut c_void,
        inherit: Bool, flags: u32, env: *mut c_void, cwd: *const u16, startup: *mut StartupInfoW, process_info: *mut ProcessInformation) -> Bool;
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn GetProcessId(process: Handle) -> u32;
    fn GetProcessTimes(process: Handle, create: *mut FileTime, exit: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> Bool;
    fn ResumeThread(thread: Handle) -> u32;
    fn TerminateProcess(process: Handle, exit_code: u32) -> Bool;
    fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
    fn OpenThread(access: u32, inherit: Bool, thread_id: u32) -> Handle;
    fn GetCurrentThreadId() -> u32;
    fn CancelSynchronousIo(thread: Handle) -> Bool;
    fn PeekNamedPipe(pipe: Handle, buffer: *mut c_void, size: u32, read: *mut u32, available: *mut u32, left: *mut u32) -> Bool;
    fn ReadFile(file: Handle, buffer: *mut c_void, size: u32, read: *mut u32, overlapped: *mut c_void) -> Bool;
    fn WriteFile(file: Handle, buffer: *const c_void, size: u32, written: *mut u32, overlapped: *mut c_void) -> Bool;
}
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, desired_access: u32, token: *mut Handle) -> Bool;
    fn GetTokenInformation(token: Handle, class: u32, info: *mut c_void, length: u32, returned_length: *mut u32) -> Bool;
    fn IsValidSid(sid: *mut c_void) -> Bool;
    fn EqualSid(first: *mut c_void, second: *mut c_void) -> Bool;
}

fn failed() -> io::Error { denied() }
fn raw(handle: &OwnedHandle) -> Handle { handle.as_raw_handle().cast() }
fn own(handle: Handle) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle as isize == -1 { return Err(failed()) }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.cast()) })
}
fn make_pipe() -> io::Result<(OwnedHandle,OwnedHandle)> {
    // Create non-inheritable endpoints. Only the metadata-only bootstrap
    // read end is temporarily inheritable for restricted CreateProcess.
    let mut attributes=SecurityAttributes{length:mem::size_of::<SecurityAttributes>() as u32,descriptor:ptr::null_mut(),inherit:0};
    let(mut read, mut write)=(ptr::null_mut(),ptr::null_mut());
    if unsafe{CreatePipe(&mut read,&mut write,&mut attributes,65536)}==0 {return Err(failed())}
    let read=own(read);let write=own(write);Ok((read?,write?))
}
fn inheritable(handle:&OwnedHandle, value:bool)->io::Result<()> {
    let mut flags=0;
    if unsafe{SetHandleInformation(raw(handle),HANDLE_FLAG_INHERIT,if value{HANDLE_FLAG_INHERIT}else{0})}==0
       || unsafe{GetHandleInformation(raw(handle),&mut flags)}==0
       || (flags & HANDLE_FLAG_INHERIT != 0) != value { return Err(failed()) }
    Ok(())
}

struct AttributeList { storage: Vec<usize> }
impl AttributeList {
    fn new(handles:&mut[Handle;1])->io::Result<Self> {
        let mut bytes=0usize;
        if unsafe{InitializeProcThreadAttributeList(ptr::null_mut(),1,0,&mut bytes)} != 0 || bytes==0 || bytes>65536 {return Err(failed())}
        let words=bytes.div_ceil(mem::size_of::<usize>());
        let mut storage=vec![0usize;words];
        let p=storage.as_mut_ptr().cast();
        if unsafe{InitializeProcThreadAttributeList(p,1,0,&mut bytes)}==0{return Err(failed())}
        let mut list=Self{storage};
        if unsafe{UpdateProcThreadAttribute(list.ptr(),0,PROC_THREAD_ATTRIBUTE_HANDLE_LIST,handles.as_mut_ptr().cast(),mem::size_of_val(handles),ptr::null_mut(),ptr::null_mut())}==0{return Err(failed())}
        Ok(list)
    }
    fn ptr(&mut self)->*mut c_void { self.storage.as_mut_ptr().cast() }
}
impl Drop for AttributeList{fn drop(&mut self){unsafe{DeleteProcThreadAttributeList(self.ptr());}}}

fn token(process:Handle)->io::Result<OwnedHandle>{
    let mut value=ptr::null_mut();
    if unsafe{OpenProcessToken(process,TOKEN_QUERY,&mut value)}==0{return Err(failed())}
    own(value)
}
fn user_sid(token:&OwnedHandle)->io::Result<Vec<usize>>{
    let mut needed=0;
    if unsafe{GetTokenInformation(raw(token),TOKEN_USER,ptr::null_mut(),0,&mut needed)}!=0 || (needed as usize)<mem::size_of::<TokenUser>() || needed>65536 {return Err(failed())}
    let mut buffer=vec![0usize;(needed as usize).div_ceil(mem::size_of::<usize>())];
    let capacity=needed;
    if unsafe{GetTokenInformation(raw(token),TOKEN_USER,buffer.as_mut_ptr().cast(),capacity,&mut needed)}==0 || (needed as usize)<mem::size_of::<TokenUser>() || needed>capacity{return Err(failed())}
    // SID pointer is valid only while the backing GetTokenInformation buffer lives.
    let sid=unsafe{(*buffer.as_ptr().cast::<TokenUser>()).user.sid};
    if sid.is_null()||unsafe{IsValidSid(sid)}==0{return Err(failed())}
    Ok(buffer)
}
fn session_id(token:&OwnedHandle)->io::Result<u32>{
    let(mut value,mut used)=(0u32,0u32);
    if unsafe{GetTokenInformation(raw(token),TOKEN_SESSION_ID,(&mut value as *mut u32).cast(),4,&mut used)}==0||used!=4{return Err(failed())}
    Ok(value)
}
fn same_user_session(child:Handle)->io::Result<()> {
    let current=token(unsafe{GetCurrentProcess()})?;
    let child_token=token(child)?;
    let current_buf=user_sid(&current)?;let child_buf=user_sid(&child_token)?;
    let current_sid=unsafe{(*current_buf.as_ptr().cast::<TokenUser>()).user.sid};
    let child_sid=unsafe{(*child_buf.as_ptr().cast::<TokenUser>()).user.sid};
    if unsafe{EqualSid(current_sid,child_sid)}==0 || session_id(&current)?!=session_id(&child_token)?{return Err(failed())}
    Ok(())
}
fn parent_created()->io::Result<u64>{
    let(mut create,mut exit,mut kernel,mut user)=(FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
    if unsafe{GetProcessTimes(GetCurrentProcess(),&mut create,&mut exit,&mut kernel,&mut user)}==0{return Err(failed())}
    Ok((u64::from(create.high)<<32)|u64::from(create.low))
}

fn quote_arg(out:&mut Vec<u16>, value:&OsStr)->io::Result<()> {
    // Microsoft CRT command-line parsing: quote every fixed argument, double
    // backslashes preceding quotes or the closing quote. Never use cmd.exe.
    let wide:Vec<u16>=value.encode_wide().collect();
    if wide.contains(&0){return Err(failed())}
    out.push(34);let mut slash=0usize;
    for c in wide {
        if c==92 {slash+=1;continue}
        let count=if c==34{2*slash+1}else{slash};
        out.extend(std::iter::repeat_n(92,count));slash=0;out.push(c);
    }
    out.extend(std::iter::repeat_n(92,2*slash));out.push(34);Ok(())
}
fn command_line(python:&Path, bootstrap:&OwnedHandle,flavor:ReceiverFlavor)->io::Result<Vec<u16>> {
    // Only public compiled receiver text and local bootstrap descriptor
    // metadata; the actual authenticated data endpoints are never passed
    // via argv or inherited globally.
    let boot_value=(raw(bootstrap) as usize).to_string();
    let parent_pid=unsafe{GetCurrentProcessId()}.to_string();let parent_time=parent_created()?.to_string();
    let args=[python.as_os_str(),OsStr::new("-I"),OsStr::new("-B"),OsStr::new("-c"),OsStr::new(flavor.source()),OsStr::new(flavor.marker()),OsStr::new(&boot_value),OsStr::new(&parent_pid),OsStr::new(&parent_time)];
    let mut out=Vec::new();
    for (i,arg) in args.iter().enumerate(){if i>0{out.push(32)}quote_arg(&mut out,arg)?;}
    out.push(0);
    if out.len()>32767{return Err(failed())}Ok(out)
}
fn env_block()->io::Result<Vec<u16>>{
    // Do not inherit environment secrets, Python/Sentry/proxy injection or
    // credentials. Embedded Python and its DLLs resolve from verified dir.
    let mut out=Vec::new();
    for key in ["APPDATA","LANG","LOCALAPPDATA","SYSTEMROOT","TEMP","TMP","USERPROFILE","WINDIR"] {
        if let Some(value)=std::env::var_os(key) {
            let wide:Vec<u16>=value.encode_wide().collect();
            if wide.contains(&0){return Err(failed())}
            out.extend(key.encode_utf16());out.push(61);out.extend(wide);out.push(0);
        }
    }
    out.push(0);if out.len()==1{out.push(0)}
    if out.len()>32767{return Err(failed())}Ok(out)
}
fn wide_path(path:&Path)->io::Result<Vec<u16>>{
    if !path.is_absolute(){return Err(unavailable())}
    let mut out:Vec<u16>=path.as_os_str().encode_wide().collect();
    if out.contains(&0)||out.contains(&34){return Err(unavailable())}out.push(0);Ok(out)
}

struct Child{process:Arc<OwnedHandle>,thread:OwnedHandle,pid:u32}
impl Drop for Child{fn drop(&mut self){if unsafe{WaitForSingleObject(raw(&self.process),250)}!=WAIT_OBJECT_0{unsafe{TerminateProcess(raw(&self.process),1);WaitForSingleObject(raw(&self.process),5000);}}}}
/// Duplicate only a non-inheritable local pipe endpoint into the exact
/// suspended child. The returned number is meaningful ONLY in that process;
/// never wrap it in OwnedHandle or close it from the parent process table.
fn duplicate_into_child(source:&OwnedHandle,child:&Child)->io::Result<usize>{
    let mut flags=0u32;
    if unsafe{GetHandleInformation(raw(source),&mut flags)}==0||flags&HANDLE_FLAG_INHERIT!=0{return Err(failed())}
    let mut remote=ptr::null_mut();
    if unsafe{DuplicateHandle(GetCurrentProcess(),raw(source),raw(&child.process),&mut remote,0,0,DUPLICATE_SAME_ACCESS)}==0||remote.is_null()||remote as isize==-1{return Err(failed())}
    Ok(remote as usize)
}
fn bootstrap_packet(pid:u32,read:usize,write:usize,boot:usize)->io::Result<Vec<u8>>{
    if pid==0||read<4||write<4||read==write||read==boot||write==boot||read==usize::MAX||write==usize::MAX{return Err(failed())}
    let mut packet=serde_json::to_vec(&json!({"v":1,"pid":pid,"read":read,"write":write})).map_err(|_|failed())?;
    packet.push(b'\n');if packet.len()>MAX_BOOTSTRAP{return Err(failed())}Ok(packet)
}
struct PreparedChild{child:Child,bootstrap_write:OwnedHandle,packet:Vec<u8>}
impl PreparedChild {
    fn start(self,watch:&Watchdog,deadline:Instant)->io::Result<Child>{
        let Self{child,bootstrap_write,packet}=self;
        if Instant::now()>=deadline{return Err(failed())}
        // Child remains suspended until SID/session and exact duplicated
        // handle setup are complete and the watchdog is active.
        if unsafe{ResumeThread(raw(&child.thread))}!=1{return Err(failed())}
        watch.deadline(deadline.min(Instant::now()+Duration::from_secs(10)))?;
        let mut actual=0u32;
        // This single bounded message is only child-relative descriptor
        // numbers. No account, run data, bearer, or reusable credential.
        if unsafe{WriteFile(raw(&bootstrap_write),packet.as_ptr().cast(),packet.len() as u32,&mut actual,ptr::null_mut())}==0||actual as usize!=packet.len(){return Err(failed())}
        drop(bootstrap_write); // EOF required by the receiver, exactly one frame.
        watch.deadline(deadline)?;
        Ok(child)
    }
}
fn create_child(python:&Path,read:OwnedHandle,write:OwnedHandle)->io::Result<PreparedChild>{
    create_child_for(python,read,write,ReceiverFlavor::Read)
}
fn create_child_for(python:&Path,read:OwnedHandle,write:OwnedHandle,flavor:ReceiverFlavor)->io::Result<PreparedChild>{
    let application=wide_path(python)?;
    let cwd=wide_path(python.parent().ok_or_else(unavailable)?)?;
    let (boot_read,boot_write)=make_pipe()?;
    let boot_value=raw(&boot_read) as usize;
    let mut command=command_line(python,&boot_read,flavor)?;
    let mut env=env_block()?;
    let mut handles=[raw(&boot_read)];
    // Only this metadata-only read endpoint is inheritable at any moment.
    // Actual read/write data endpoints remain non-inheritable from creation
    // through DuplicateHandle, even if another app thread launches a process.
    inheritable(&boot_read,true)?;
    let mut attrs=AttributeList::new(&mut handles)?;
    // No STARTF_USESTDHANDLES redirection: CREATE_NEW_CONSOLE gives the
    // child its own console. Only the bootstrap endpoint is inherited.
    let mut startup:StartupInfoExW=unsafe{mem::zeroed()};
    startup.startup.cb=mem::size_of::<StartupInfoExW>() as u32;
    startup.attributes=attrs.ptr();
    let mut info:ProcessInformation=unsafe{mem::zeroed()};
    let success=unsafe{CreateProcessW(application.as_ptr(),command.as_mut_ptr(),ptr::null_mut(),ptr::null_mut(),1,
        CREATE_NEW_CONSOLE|CREATE_SUSPENDED|CREATE_UNICODE_ENVIRONMENT|EXTENDED_STARTUPINFO_PRESENT,
        env.as_mut_ptr().cast(),cwd.as_ptr(),&mut startup.startup,&mut info)};
    let _=inheritable(&boot_read,false);
    drop(boot_read);
    if success==0{return Err(unavailable())}
    let process=match own(info.process){Ok(p)=>p,Err(e)=>{let _=own(info.thread);return Err(e)}};
    let thread=match own(info.thread){Ok(t)=>t,Err(e)=>{unsafe{TerminateProcess(raw(&process),1);}return Err(e)}};
    let child=Child{process:Arc::new(process),thread,pid:info.process_id};
    if child.pid==0||unsafe{GetProcessId(raw(&child.process))}!=child.pid{return Err(failed())}
    same_user_session(raw(&child.process))?;
    // Destination handle table is the verified exact suspended child's table.
    // If any operation fails, Child drop destroys only this child and closes
    // any partially duplicated remote endpoints; never resume it.
    let remote_read=duplicate_into_child(&read,&child)?;
    let remote_write=duplicate_into_child(&write,&child)?;
    drop(read);drop(write);
    let packet=bootstrap_packet(child.pid,remote_read,remote_write,boot_value)?;
    Ok(PreparedChild{child,bootstrap_write:boot_write,packet})
}

/// Dedicated worker watchdog closes the child and cancels synchronous pipe
/// I/O when its bounded grant/session/write deadline expires. This never
/// terminates a thread or any unrelated process.
struct Watchdog { state:Arc<(Mutex<(Instant,bool)>,Condvar)>, join:Option<std::thread::JoinHandle<()>> }
impl Watchdog {
    fn new(child:&Child,deadline:Instant)->io::Result<Self>{
        let worker=own(unsafe{OpenThread(THREAD_TERMINATE,0,GetCurrentThreadId())})?;
        let process=child.process.clone();
        let state=Arc::new((Mutex::new((deadline,false)),Condvar::new()));
        let watch_state=state.clone();
        let join=std::thread::Builder::new().name("pidailey-sdk-win-watch".into()).spawn(move||{
            let (lock,wake)=&*watch_state;let Ok(mut s)=lock.lock()else{return};
            loop {
                if s.1{return}
                let remaining=s.0.saturating_duration_since(Instant::now());
                if remaining.is_zero(){drop(s);unsafe{TerminateProcess(raw(&process),1);CancelSynchronousIo(raw(&worker));}return}
                let Ok((next,_))=wake.wait_timeout(s,remaining)else{return};s=next;
            }
        }).map_err(|_|unavailable())?;
        Ok(Self{state,join:Some(join)})
    }
    fn deadline(&self,deadline:Instant)->io::Result<()> {
        let(lock,wake)=&*self.state;let mut state=lock.lock().map_err(|_|failed())?;state.0=deadline;wake.notify_one();Ok(())
    }
}
impl Drop for Watchdog{fn drop(&mut self){let(lock,wake)=&*self.state;if let Ok(mut state)=lock.lock(){state.1=true;wake.notify_one();}if let Some(join)=self.join.take(){let _=join.join();}}}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {v:u8,seq:u32,op:String,pid:Option<u32>,run_id:Option<String>}
impl Request {
    fn check(&self,seq:u32,pid:u32)->bool{
        if self.v!=1||self.seq!=seq{return false}
        if seq==0{return self.op=="hello"&&self.pid==Some(pid)&&self.run_id.is_none()}
        if self.pid.is_some(){return false}
        match self.op.as_str(){"identity"|"list"|"quit"=>self.run_id.is_none(),"status"=>self.run_id.as_deref().is_some_and(|id|valid_id(id,100)),_=>false}
    }
}
struct Channel{read:OwnedHandle,write:OwnedHandle,buffer:Vec<u8>}
impl Channel {
    fn frame(&mut self,child:&Child,deadline:Instant)->io::Result<Request>{
        self.frame_as(child,deadline,MAX_REQUEST,||true)
    }
    fn frame_as<T:serde::de::DeserializeOwned>(&mut self,child:&Child,deadline:Instant,limit:usize,active:impl Fn()->bool)->io::Result<T>{
        if limit==0||limit>8192{return Err(failed())}
        loop {
            if !active()||Instant::now()>=deadline||unsafe{WaitForSingleObject(raw(&child.process),0)}!=WAIT_TIMEOUT{return Err(failed())}
            if let Some(end)=self.buffer.iter().position(|b|*b==b'\n'){
                if end+1>limit{return Err(failed())}
                let line:Vec<_>=self.buffer.drain(..=end).collect();return serde_json::from_slice(&line).map_err(|_|failed())
            }
            if self.buffer.len()>=limit||Instant::now()>=deadline||unsafe{WaitForSingleObject(raw(&child.process),0)}!=WAIT_TIMEOUT{return Err(failed())}
            let mut available=0u32;
            if unsafe{PeekNamedPipe(raw(&self.read),ptr::null_mut(),0,ptr::null_mut(),&mut available,ptr::null_mut())}==0{return Err(failed())}
            if available==0{std::thread::sleep(Duration::from_millis(20));continue}
            let mut chunk=[0u8;8192];let amount=available.min((limit-self.buffer.len()) as u32);let mut actual=0;
            if unsafe{ReadFile(raw(&self.read),chunk.as_mut_ptr().cast(),amount,&mut actual,ptr::null_mut())}==0||actual==0||actual>amount{return Err(failed())}
            self.buffer.extend_from_slice(&chunk[..actual as usize]);
        }
    }
    fn reply(&self,seq:u32,data:Value,watch:&Watchdog,deadline:Instant)->io::Result<()> {
        self.reply_version(1,seq,data,watch,deadline)
    }
    fn reply_version(&self,v:u8,seq:u32,data:Value,watch:&Watchdog,deadline:Instant)->io::Result<()> {
        let mut bytes=serde_json::to_vec(&json!({"v":v,"seq":seq,"ok":true,"data":data})).map_err(|_|failed())?;bytes.push(b'\n');
        if bytes.len()>MAX_RESPONSE||Instant::now()>=deadline{return Err(failed())}
        watch.deadline(deadline.min(Instant::now()+Duration::from_secs(10)))?;
        let mut total=0;
        while total<bytes.len(){
            let mut actual=0u32;let remaining=bytes.len()-total;
            if unsafe{WriteFile(raw(&self.write),bytes[total..].as_ptr().cast(),remaining as u32,&mut actual,ptr::null_mut())}==0||actual==0||actual as usize>remaining{return Err(failed())}
            total+=actual as usize;
        }
        watch.deadline(deadline)
    }
}
fn fresh<P:LocalSdkProvider>(provider:&mut P,expected:&VerifiedSdkIdentity)->io::Result<()> {
    let found=provider.fresh_identity().map_err(|_|failed())?;
    if !valid_identity(&found)||&found!=expected{return Err(failed())}Ok(())
}
fn identity_value(identity:&VerifiedSdkIdentity,deadline:Instant)->io::Result<Value>{
    let remaining=deadline.checked_duration_since(Instant::now()).ok_or_else(failed)?.as_secs().min(900);
    if remaining==0{return Err(failed())}Ok(json!({"identity":identity,"scope":"local_read","expires_in":remaining}))
}
fn serve<P:LocalSdkProvider>(mut channel:Channel,child:&Child,grant:Instant,initial:VerifiedSdkIdentity,provider:&mut P,watch:&Watchdog,ready:&mpsc::SyncSender<io::Result<()>>)->io::Result<()> {
    let hello=channel.frame(child,grant)?;if !hello.check(0,child.pid){return Err(failed())}
    fresh(provider,&initial)?;if Instant::now()>=grant{return Err(failed())}
    let deadline=Instant::now()+SESSION_TTL;
    channel.reply(0,identity_value(&initial,deadline)?,watch,deadline)?;
    ready.send(Ok(())).map_err(|_|failed())?;
    let mut seq=1u32;
    loop {
        let req=channel.frame(child,deadline)?;if !req.check(seq,child.pid){return Err(failed())}
        if req.op=="quit"{channel.reply(seq,Value::Null,watch,deadline)?;return Ok(())}
        fresh(provider,&initial)?;
        let data=match req.op.as_str(){
            "identity"=>identity_value(&initial,deadline)?,
            "list"=>{let rows=provider.local_runs(&initial).map_err(|_|failed())?;if !valid_rows(&rows){return Err(failed())}serde_json::to_value(rows).map_err(|_|failed())?},
            "status"=>{let id=req.run_id.as_deref().ok_or_else(failed)?;let row=provider.local_status(&initial,id).map_err(|_|failed())?;if row.as_ref().is_some_and(|r|!valid_status(r,id)){return Err(failed())}serde_json::to_value(row).map_err(|_|failed())?},
            _=>return Err(failed()),
        };
        fresh(provider,&initial)?;if Instant::now()>=deadline{return Err(failed())}
        channel.reply(seq,data,watch,deadline)?;seq=seq.checked_add(1).ok_or_else(failed)?;
    }
}
fn worker<P:LocalSdkProvider>(python:PathBuf,mut provider:P,launch_deadline:Instant,ready:&mpsc::SyncSender<io::Result<()>>)->io::Result<()> {
    let identity=provider.fresh_identity().map_err(|_|failed())?;
    if !valid_identity(&identity)||Instant::now()>=launch_deadline{return Err(failed())}
    let (child_read,parent_write)=make_pipe()?;let(parent_read,child_write)=make_pipe()?;
    let prepared=create_child(&python,child_read,child_write)?;
    let grant=(Instant::now()+GRANT_TTL).min(launch_deadline);
    if Instant::now()>=grant{return Err(failed())}
    let watch=Watchdog::new(&prepared.child,grant)?;
    let child=prepared.start(&watch,grant)?;
    serve(Channel{read:parent_read,write:parent_write,buffer:Vec::new()},&child,grant,identity,&mut provider,&watch,ready)
}

/// Root must check the exact bundled Python manifest and executable before
/// this call, never pass a PATH search or caller-provided executable.
/// This lightweight check is intentionally not a distribution verifier.
pub(super) fn available(python:&Path)->bool{
    python.is_absolute()&&python.file_name().and_then(OsStr::to_str).is_some_and(|name|name.eq_ignore_ascii_case("python.exe"))
        && python.is_file()&&!RECEIVER.is_empty()&&RECEIVER.encode_utf16().count()<24576
}
pub(super) fn open<P:LocalSdkProvider>(verified_python:&Path,provider:P)->io::Result<()> {
    if !available(verified_python){return Err(unavailable())}
    let python=verified_python.to_owned();let(tx,rx)=mpsc::sync_channel(1);
    let deadline=Instant::now()+Duration::from_secs(60);
    std::thread::Builder::new().name("pidailey-sdk-win-local".into()).spawn(move||{
        let result=worker(python,provider,deadline,&tx);
        if result.is_err(){let _=tx.try_send(Err(failed()));}
    }).map_err(|_|unavailable())?;
    rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_|Err(unavailable()))
}

/// Future separately consented v2 Windows transport. Not exposed to any
/// current native UI or browser command; Windows write availability remains false.
#[allow(dead_code)]
pub(super) fn open_write<P:crate::sdk_handoff_write::LocalWriteProvider>(python:&Path,grant:crate::sdk_handoff_write::ConfirmedWriteGrant,provider:P)->io::Result<()>{
    write_path::open(python,grant,provider)
}
mod write_path {
    use super::*;
    include!("sdk_handoff_write_windows_transport.rs");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn documented_windows_abi_layout(){
        if mem::size_of::<usize>()==8 {assert_eq!(mem::size_of::<StartupInfoW>(),104);assert_eq!(mem::size_of::<StartupInfoExW>(),112);assert_eq!(mem::size_of::<ProcessInformation>(),24);assert_eq!(mem::size_of::<SecurityAttributes>(),24);}
        else{assert_eq!(mem::size_of::<StartupInfoW>(),68);assert_eq!(mem::size_of::<StartupInfoExW>(),72);assert_eq!(mem::size_of::<ProcessInformation>(),16);assert_eq!(mem::size_of::<SecurityAttributes>(),12);}
    }
    #[test]fn quoting_and_whitelist_and_current_sid(){
        let mut quoted=Vec::new();quote_arg(&mut quoted,OsStr::new(r#"C:\a b\"#)).unwrap();assert_eq!(String::from_utf16(&quoted).unwrap(),r#""C:\a b\\""#);
        let mut q=Vec::new();quote_arg(&mut q,OsStr::new(r#"x"y"#)).unwrap();assert_eq!(String::from_utf16(&q).unwrap(),r#""x\"y""#);
        assert!(same_user_session(unsafe{GetCurrentProcess()}).is_ok());
        let(r,w)=make_pipe().unwrap();assert!(inheritable(&r,true).is_ok());assert!(inheritable(&r,false).is_ok());assert!(inheritable(&w,false).is_ok());
    }
    /// Manually opt in after verifying the bundled Windows Python resource
    /// manifest. This launches a disposable new console on Windows, receives
    /// the actual inherited child hello, and terminates only that child.
    /// It deliberately never sends any account data or opens a production
    /// native auth session. Not a physical Win10/11 UI test.
    #[test]
    #[ignore = "requires verified Windows bundled Python and explicit native console smoke"]
    fn actual_bundled_python_child_handshake() {
        let python=std::env::var_os("PIDAILEY_TEST_WINDOWS_PYTHON").map(PathBuf::from).expect("set verified absolute bundled Python path after manifest verification");
        assert!(available(&python));
        let (child_read,parent_write)=make_pipe().unwrap();let(parent_read,child_write)=make_pipe().unwrap();
        let prepared=create_child(&python,child_read,child_write).unwrap();
        let deadline=Instant::now()+Duration::from_secs(20);
        let watch=Watchdog::new(&prepared.child,deadline).unwrap();
        let child=prepared.start(&watch,deadline).unwrap();
        let mut channel=Channel{read:parent_read,write:parent_write,buffer:Vec::new()};
        let hello=channel.frame(&child,deadline).unwrap();assert!(hello.check(0,child.pid));
        // Do not grant an account session. Close this synthetic channel,
        // stop its watchdog, then reap this exact child.
        drop(channel);drop(watch);drop(child);
    }
    #[test]fn bootstrap_is_only_bounded_target_handle_metadata(){
        let packet=bootstrap_packet(77,80,81,79).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&packet).unwrap(),json!({"v":1,"pid":77,"read":80,"write":81}));
        for (pid,read,write,boot) in [(0,80,81,79),(77,80,80,79),(77,79,81,79),(77,80,79,79),(77,1,81,79),(77,usize::MAX,81,79)]{assert!(bootstrap_packet(pid,read,write,boot).is_err());}
    }
    #[test]fn fixed_protocol_rejects_foreign_and_replayed_ops(){
        let parse=|s:&str|serde_json::from_str::<Request>(s);
        assert!(parse(r#"{"v":1,"seq":0,"op":"hello","pid":7}"#).unwrap().check(0,7));
        assert!(!parse(r#"{"v":1,"seq":0,"op":"hello","pid":7}"#).unwrap().check(1,7));
        assert!(!parse(r#"{"v":1,"seq":1,"op":"delete"}"#).unwrap().check(1,7));
        assert!(parse(r#"{"v":1,"seq":1,"op":"list","account":"foreign"}"#).is_err());
    }
}
