//! Windows local named-pipe transport. Production calls remain gated by
//! explicit reviewed target-QA and non-default release feature. Tests use
//! disposable fixture only; no automatic startup/listener/authority.
#![cfg(windows)]
use std::{ffi::c_void,io,mem,os::windows::io::{AsRawHandle,FromRawHandle,OwnedHandle},path::PathBuf,ptr,sync::atomic::{AtomicBool,Ordering},time::{Duration,Instant}};
type Handle=*mut c_void;type Bool=i32;
const PREFIX:&str=r"\\.\pipe\Pidailey.MCP.";
const MAX_FRAME:usize=128*1024;
const FIRST_INSTANCE:u32=0x0008_0000;const OVERLAPPED_FLAG:u32=0x4000_0000;
const DUPLEX:u32=3;const REJECT_REMOTE:u32=8;const ACCESS:u32=0x0010_0083;
const QUERY:u32=0x0010_1000;const TOKEN_QUERY:u32=8;const TOKEN_IS_APP_CONTAINER:u32=29;
const WAIT_OBJECT:u32=0;const WAIT_TIMEOUT:u32=0x102;
const ERROR_PENDING:u32=997;const ERROR_CONNECTED:u32=535;const ERROR_BROKEN:u32=109;const ERROR_NO_DATA:u32=232;
static POISONED:AtomicBool=AtomicBool::new(false);
// Closed until actual native target QA, reviewed release executable pin
// workflow, and explicit release approval. No environment or UI override.
const REVIEWED_WINDOWS_TARGET_QA:bool=false;
pub(crate) fn release_enabled()->bool{
    cfg!(feature="windows-mcp-reviewed")&&REVIEWED_WINDOWS_TARGET_QA
        &&!POISONED.load(Ordering::Acquire)&&identity(unsafe{GetCurrentProcess()}).is_ok()
}
#[repr(C)]struct Security{len:u32,descriptor:*mut c_void,inherit:Bool}
#[repr(C)]#[derive(Default)]struct FileTime{low:u32,high:u32}
#[repr(C)]struct SidAttributes{sid:*mut c_void,attributes:u32}
#[repr(C)]struct TokenUser{user:SidAttributes}
#[repr(C)]struct TokenGroups{count:u32,first:SidAttributes}
#[repr(C)]struct Overlapped{internal:usize,high:usize,offset:u32,offset_high:u32,event:Handle}
#[repr(C)]struct ProcessEntry{size:u32,usage:u32,pid:u32,heap:usize,module:u32,threads:u32,parent:u32,priority:i32,flags:u32,exe:[u16;260]}
#[link(name="kernel32")]extern "system"{
    fn CreateNamedPipeW(name:*const u16,open:u32,mode:u32,instances:u32,out:u32,input:u32,timeout:u32,security:*const Security)->Handle;
    fn ConnectNamedPipe(pipe:Handle,overlapped:*mut Overlapped)->Bool;
    fn GetNamedPipeClientProcessId(pipe:Handle,pid:*mut u32)->Bool;
    fn GetNamedPipeClientSessionId(pipe:Handle,session:*mut u32)->Bool;
    fn GetNamedPipeServerProcessId(pipe:Handle,pid:*mut u32)->Bool;
    fn CreateFileW(path:*const u16,access:u32,share:u32,security:*const Security,creation:u32,flags:u32,template:Handle)->Handle;
    fn GetCurrentProcess()->Handle;fn GetCurrentProcessId()->u32;
    fn OpenProcess(access:u32,inherit:Bool,pid:u32)->Handle;
    fn GetProcessId(process:Handle)->u32;
    fn GetProcessTimes(process:Handle,created:*mut FileTime,exit:*mut FileTime,kernel:*mut FileTime,user:*mut FileTime)->Bool;
    fn QueryFullProcessImageNameW(process:Handle,flags:u32,path:*mut u16,chars:*mut u32)->Bool;
    fn CreateToolhelp32Snapshot(flags:u32,pid:u32)->Handle;fn Process32FirstW(snapshot:Handle,row:*mut ProcessEntry)->Bool;fn Process32NextW(snapshot:Handle,row:*mut ProcessEntry)->Bool;
    fn CreateEventW(security:*const Security,manual:Bool,initial:Bool,name:*const u16)->Handle;
    fn WaitForSingleObject(handle:Handle,millis:u32)->u32;
    fn GetLastError()->u32;
    fn ReadFile(file:Handle,buffer:*mut c_void,size:u32,read:*mut u32,overlapped:*mut Overlapped)->Bool;
    fn WriteFile(file:Handle,buffer:*const c_void,size:u32,written:*mut u32,overlapped:*mut Overlapped)->Bool;
    fn GetOverlappedResult(file:Handle,overlapped:*mut Overlapped,count:*mut u32,wait:Bool)->Bool;
    fn CancelIoEx(file:Handle,overlapped:*mut Overlapped)->Bool;
    fn LocalFree(p:Handle)->Handle;
}
#[link(name="advapi32")]extern "system"{
    fn OpenProcessToken(process:Handle,access:u32,token:*mut Handle)->Bool;
    fn GetTokenInformation(token:Handle,class:u32,buffer:*mut c_void,size:u32,needed:*mut u32)->Bool;
    fn IsValidSid(sid:*mut c_void)->Bool;
    fn ConvertSidToStringSidW(sid:*mut c_void,string:*mut *mut u16)->Bool;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(string:*const u16,revision:u32,descriptor:*mut Handle,bytes:*mut u32)->Bool;
}
fn denied()->io::Error{io::Error::new(io::ErrorKind::PermissionDenied,"Windows local MCP unavailable")}
fn timeout()->io::Error{io::Error::new(io::ErrorKind::TimedOut,"Windows local MCP closed")}
fn closed()->io::Error{io::Error::new(io::ErrorKind::UnexpectedEof,"Windows local MCP closed")}
fn raw(h:&OwnedHandle)->Handle{h.as_raw_handle().cast()}
fn own(h:Handle)->io::Result<OwnedHandle>{if h.is_null()||h as isize == -1{Err(denied())}else{Ok(unsafe{OwnedHandle::from_raw_handle(h.cast())})}}
fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn active(cancel:&AtomicBool,deadline:Instant)->bool{!POISONED.load(Ordering::Acquire)&&!cancel.load(Ordering::Acquire)&&Instant::now()<deadline}
struct LocalMem(Handle);impl Drop for LocalMem{fn drop(&mut self){unsafe{LocalFree(self.0);}}}
fn valid_path(s:&str)->bool{s.strip_prefix(PREFIX).is_some_and(|id|id.len()==32&&id.bytes().all(|c|c.is_ascii_digit()||(b'a'..=b'f').contains(&c)))}
fn token(process:Handle)->io::Result<OwnedHandle>{let mut h=ptr::null_mut();if unsafe{OpenProcessToken(process,TOKEN_QUERY,&mut h)}==0{return Err(denied())}own(h)}
fn info(h:&OwnedHandle,class:u32)->io::Result<Vec<usize>>{
    let mut size=0;if unsafe{GetTokenInformation(raw(h),class,ptr::null_mut(),0,&mut size)}!=0||size==0||size>65536{return Err(denied())}
    let cap=size;let mut buf=vec![0usize;(size as usize).div_ceil(mem::size_of::<usize>())];
    if unsafe{GetTokenInformation(raw(h),class,buf.as_mut_ptr().cast(),cap,&mut size)}==0||size==0||size>cap{return Err(denied())}Ok(buf)
}
fn sid_string(sid:*mut c_void)->io::Result<String>{
    let mut p=ptr::null_mut();if sid.is_null()||unsafe{IsValidSid(sid)}==0||unsafe{ConvertSidToStringSidW(sid,&mut p)}==0||p.is_null(){return Err(denied())}
    let _guard=LocalMem(p.cast());let mut n=0;while n<184&&unsafe{*p.add(n)}!=0{n+=1}if n==184{return Err(denied())}
    let s=String::from_utf16(unsafe{std::slice::from_raw_parts(p,n)}).map_err(|_|denied())?;
    if !s.starts_with("S-1-")||!s.bytes().all(|b|b==b'S'||b==b'-'||b.is_ascii_digit()){return Err(denied())}Ok(s)
}
#[derive(Clone,PartialEq,Eq)]struct Identity{user:String,logon:String,session:u32}
fn identity(process:Handle)->io::Result<Identity>{
    let h=token(process)?;
    // Primary process token only, no impersonation. AppContainer peers and
    // missing token capability are outside this local Win32 trust boundary.
    let(mut container,mut used)=(0u32,0u32);
    if unsafe{GetTokenInformation(raw(&h),TOKEN_IS_APP_CONTAINER,(&mut container as *mut u32).cast(),4,&mut used)}==0||used!=4||container!=0{return Err(denied())}
    let user=info(&h,1)?;if mem::size_of_val(user.as_slice())<mem::size_of::<TokenUser>(){return Err(denied())}
    let user=sid_string(unsafe{(*user.as_ptr().cast::<TokenUser>()).user.sid})?;
    let logon=info(&h,28)?;if mem::size_of_val(logon.as_slice())<mem::size_of::<TokenGroups>(){return Err(denied())}
    let groups=unsafe{&*logon.as_ptr().cast::<TokenGroups>()};if groups.count!=1||groups.first.attributes&0xc0000000!=0xc0000000{return Err(denied())}
    let logon=sid_string(groups.first.sid)?;if !logon.starts_with("S-1-5-5-"){return Err(denied())}
    let(mut session,mut size)=(0u32,0u32);if unsafe{GetTokenInformation(raw(&h),12,(&mut session as *mut u32).cast(),4,&mut size)}==0||size!=4||session==0{return Err(denied())}Ok(Identity{user,logon,session})
}
fn valid_image_path(path:&str)->bool{
    let b=path.as_bytes();
    if b.len()<4||b.len()>1024||!b[0].is_ascii_alphabetic()||b[1]!=b':'||b[2]!=b'\\'||path.chars().any(char::is_control){return false}
    path[3..].split('\\').all(|part|!part.is_empty()&&part!="."&&part!=".."&&!part.starts_with(' ')&&!part.ends_with(' ')&&!part.ends_with('.')&&!part.chars().any(|c|matches!(c,'<'|'>'|':'|'"'|'/'|'|'|'?'|'*')))
}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct ProcessView{pub pid:u32,pub executable:PathBuf,created:u64}
#[derive(Clone,Debug,PartialEq,Eq)]pub struct PeerView{pub process:ProcessView,pub parent:ProcessView}
struct Process{h:OwnedHandle,view:ProcessView}
fn process(pid:u32,expected:&Identity)->io::Result<Process>{
    if pid<=4{return Err(denied())}let h=own(unsafe{OpenProcess(QUERY,0,pid)})?;
    if unsafe{GetProcessId(raw(&h))}!=pid||unsafe{WaitForSingleObject(raw(&h),0)}!=WAIT_TIMEOUT||identity(raw(&h))?!=*expected{return Err(denied())}
    let(mut created,mut exit,mut kernel,mut user)=(FileTime::default(),FileTime::default(),FileTime::default(),FileTime::default());
    if unsafe{GetProcessTimes(raw(&h),&mut created,&mut exit,&mut kernel,&mut user)}==0{return Err(denied())}
    let created=(u64::from(created.high)<<32)|u64::from(created.low);
    let mut buf=vec![0u16;32768];let mut n=buf.len() as u32;
    if unsafe{QueryFullProcessImageNameW(raw(&h),0,buf.as_mut_ptr(),&mut n)}==0||n==0||n>1024{return Err(denied())}
    let path=String::from_utf16(&buf[..n as usize]).map_err(|_|denied())?;
    let executable=PathBuf::from(&path);if !valid_image_path(&path)||!executable.is_absolute()||created==0{return Err(denied())}
    // OS-observed executable only; reject deleted, reparse or non-file images.
    use std::os::windows::fs::MetadataExt;
    let meta=std::fs::symlink_metadata(&executable)?;if !meta.is_file()||meta.file_attributes()&0x400!=0{return Err(denied())}
    let canonical=executable.canonicalize()?;let canonical=canonical.to_str().and_then(|p|p.strip_prefix(r"\\?\")).ok_or_else(denied)?;
    if !canonical.eq_ignore_ascii_case(&path){return Err(denied())}
    Ok(Process{h,view:ProcessView{pid,executable,created}})
}
fn parent_pid(pid:u32)->io::Result<u32>{
    let snapshot=own(unsafe{CreateToolhelp32Snapshot(2,0)})?;
    let mut row:ProcessEntry=unsafe{mem::zeroed()};row.size=mem::size_of::<ProcessEntry>() as u32;
    if unsafe{Process32FirstW(raw(&snapshot),&mut row)}==0{return Err(denied())}
    loop{if row.pid==pid{return if row.parent>4&&row.parent!=pid{Ok(row.parent)}else{Err(denied())}}
        if unsafe{Process32NextW(raw(&snapshot),&mut row)}==0{return Err(denied())}}
}
struct Peer{process:Process,parent:Process}
impl Peer{
    fn view(&self)->PeerView{PeerView{process:self.process.view.clone(),parent:self.parent.view.clone()}}
    fn alive(&self)->bool{unsafe{WaitForSingleObject(raw(&self.process.h),0)==WAIT_TIMEOUT&&WaitForSingleObject(raw(&self.parent.h),0)==WAIT_TIMEOUT}}
}
fn peer(pipe:&OwnedHandle,expected:&Identity)->io::Result<Peer>{
    let(mut pid,mut session)=(0,0);if unsafe{GetNamedPipeClientProcessId(raw(pipe),&mut pid)}==0||unsafe{GetNamedPipeClientSessionId(raw(pipe),&mut session)}==0||session!=expected.session{return Err(denied())}
    let client=process(pid,expected)?;let parent=process(parent_pid(pid)?,expected)?;
    if parent.view.created>client.view.created||parent_pid(pid)?!=parent.view.pid{return Err(denied())}
    let result=Peer{process:client,parent};if !result.alive(){return Err(denied())}Ok(result)
}
// Each overlapped operation owns all memory the OS may still access. On a
// cancellation completion failure leak only that bounded allocation and
// permanently refuse new sessions in this process rather than free live I/O.
struct PendingIo{over:Box<Overlapped>,event:OwnedHandle,bytes:Vec<u8>}
impl PendingIo{fn new(bytes:Vec<u8>)->io::Result<Self>{let event=own(unsafe{CreateEventW(ptr::null(),1,0,ptr::null())})?;let over=Box::new(Overlapped{internal:0,high:0,offset:0,offset_high:0,event:raw(&event)});Ok(Self{over,event,bytes})}}
fn settle(file:&OwnedHandle,mut io:PendingIo,cancel:&AtomicBool,deadline:Instant,started:bool,error:u32)->io::Result<(Vec<u8>,usize)>{
    if !started&&error!=ERROR_PENDING{return Err(if matches!(error,ERROR_BROKEN|ERROR_NO_DATA){closed()}else{denied()})}
    if !started{loop{
        if !active(cancel,deadline){
            unsafe{CancelIoEx(raw(file),&mut *io.over);}
            if unsafe{WaitForSingleObject(raw(&io.event),2000)}!=WAIT_OBJECT{POISONED.store(true,Ordering::Release);mem::forget(io);}
            return Err(timeout())
        }
        match unsafe{WaitForSingleObject(raw(&io.event),50)}{WAIT_OBJECT=>break,WAIT_TIMEOUT=>{},_=>{
            unsafe{CancelIoEx(raw(file),&mut *io.over);}
            if unsafe{WaitForSingleObject(raw(&io.event),2000)}!=WAIT_OBJECT{POISONED.store(true,Ordering::Release);mem::forget(io);}
            return Err(denied())
        }}
    }}
    let mut count=0;if unsafe{GetOverlappedResult(raw(file),&mut *io.over,&mut count,0)}==0{
        let error=unsafe{GetLastError()};
        if error==996||error==ERROR_PENDING{
            unsafe{CancelIoEx(raw(file),&mut *io.over);}
            if unsafe{WaitForSingleObject(raw(&io.event),2000)}!=WAIT_OBJECT{POISONED.store(true,Ordering::Release);mem::forget(io);}
        }
        return Err(if matches!(error,ERROR_BROKEN|ERROR_NO_DATA){closed()}else{denied()})
    }
    if !active(cancel,deadline){return Err(timeout())}Ok((io.bytes,count as usize))
}
pub(crate) struct Pipe{h:OwnedHandle,peer:Option<Peer>}
impl Pipe{
    pub(crate) fn permitted(&self,cancel:&AtomicBool,deadline:Instant)->bool{active(cancel,deadline)&&self.peer.as_ref().is_none_or(Peer::alive)}
    fn read_exact(&self,out:&mut[u8],cancel:&AtomicBool,deadline:Instant)->io::Result<()>{
        let mut used=0;while used<out.len(){if !self.permitted(cancel,deadline){return Err(timeout())}
            let mut pending=PendingIo::new(vec![0;out.len()-used])?;
            let started=unsafe{ReadFile(raw(&self.h),pending.bytes.as_mut_ptr().cast(),pending.bytes.len() as u32,ptr::null_mut(),&mut *pending.over)}!=0;
            let error=if started{0}else{unsafe{GetLastError()}};
            let (bytes,count)=settle(&self.h,pending,cancel,deadline,started,error)?;
            if count==0||count>bytes.len(){return Err(closed())}out[used..used+count].copy_from_slice(&bytes[..count]);used+=count;
        }Ok(())
    }
    pub(crate) fn frame(&self,cancel:&AtomicBool,deadline:Instant)->io::Result<Vec<u8>>{
        let mut len=[0u8;4];self.read_exact(&mut len[..1],cancel,deadline)?;let frame_deadline=deadline.min(Instant::now()+Duration::from_secs(5));self.read_exact(&mut len[1..],cancel,frame_deadline)?;let size=u32::from_be_bytes(len) as usize;
        if size==0||size>MAX_FRAME{return Err(denied())}
        let mut bytes=vec![0u8;size];self.read_exact(&mut bytes,cancel,frame_deadline)?;Ok(bytes)
    }
    pub(crate) fn respond(&self,cancel:&AtomicBool,deadline:Instant,bytes:&[u8])->io::Result<()>{
        if bytes.is_empty()||bytes.len()>MAX_FRAME{return Err(denied())}
        let mut frame=(bytes.len() as u32).to_be_bytes().to_vec();frame.extend_from_slice(bytes);
        let deadline=deadline.min(Instant::now()+Duration::from_secs(5));let mut used=0;
        while used<frame.len(){if !self.permitted(cancel,deadline){return Err(timeout())}let mut pending=PendingIo::new(frame[used..].to_vec())?;let started=unsafe{WriteFile(raw(&self.h),pending.bytes.as_ptr().cast(),pending.bytes.len() as u32,ptr::null_mut(),&mut *pending.over)}!=0;let error=if started{0}else{unsafe{GetLastError()}};
            let (bytes,count)=settle(&self.h,pending,cancel,deadline,started,error)?;if count==0||count>bytes.len(){return Err(closed())}used+=count;
        }Ok(())
    }
}
pub struct PendingWindowsExternal{pipe:OwnedHandle,path:String,identity:Identity,deadline:Instant}
impl PendingWindowsExternal{
    pub(crate) fn bind_release()->io::Result<Self>{
        if !release_enabled(){return Err(denied())}
        Self::bind_inner()
    }
    #[cfg(test)]fn bind()->io::Result<Self>{Self::bind_inner()}
    fn bind_inner()->io::Result<Self>{
        if POISONED.load(Ordering::Acquire){return Err(denied())}
        let identity=identity(unsafe{GetCurrentProcess()})?;
        let mut random=[0;16];getrandom::fill(&mut random).map_err(|_|denied())?;
        let suffix:String=random.iter().map(|b|format!("{b:02x}")).collect();let path=format!("{PREFIX}{suffix}");
        // Logon SID DACL only, no inherited or broad ACE. Same logon processes
        // are not a malware boundary; first instance/max one and native peer
        // confirmation are independent gates. No SID is exposed in UI.
        let sddl=wide(&format!("D:P(A;;GA;;;{})",identity.logon));let mut descriptor=ptr::null_mut();
        if unsafe{ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(),1,&mut descriptor,ptr::null_mut())}==0||descriptor.is_null(){return Err(denied())}
        let _guard=LocalMem(descriptor);let security=Security{len:mem::size_of::<Security>() as u32,descriptor,inherit:0};
        let pipe=own(unsafe{CreateNamedPipeW(wide(&path).as_ptr(),DUPLEX|FIRST_INSTANCE|OVERLAPPED_FLAG,REJECT_REMOTE,1,65536,65536,0,&security)})?;
        Ok(Self{pipe,path,identity,deadline:Instant::now()+Duration::from_secs(90)})
    }
    #[cfg(test)]fn config_path(&self)->&str{&self.path}
    pub(crate) fn endpoint(&self)->io::Result<String>{if valid_path(&self.path){Ok(self.path.clone())}else{Err(denied())}}
    fn accept<A:FnOnce(&PeerView,Instant)->bool>(self,cancel:&AtomicBool,approve:A)->io::Result<Pipe>{
        if !active(cancel,self.deadline){return Err(timeout())}let mut pending=PendingIo::new(vec![])?;
        let started=unsafe{ConnectNamedPipe(raw(&self.pipe),&mut *pending.over)}!=0;let error=if started{0}else{unsafe{GetLastError()}};
        if error!=ERROR_CONNECTED{settle(&self.pipe,pending,cancel,self.deadline,started,error)?;}
        let observed=peer(&self.pipe,&self.identity)?;let view=observed.view();let deadline=Instant::now()+Duration::from_secs(30);
        if !active(cancel,deadline)||!approve(&view,deadline)||!active(cancel,deadline)||!observed.alive()||peer(&self.pipe,&self.identity)?.view()!=view{return Err(denied())}
        Ok(Pipe{h:self.pipe,peer:Some(observed)})
    }
    pub fn accept_approved<A,F>(self,cancel:&AtomicBool,approve:A,read:F)->io::Result<()>
      where A:FnOnce(&PeerView,Instant)->bool,F:FnMut(crate::desktop_mcp_broker::ReadOp)->Result<serde_json::Value,crate::desktop_mcp_broker::ReadError>{
        crate::desktop_mcp_broker::serve_windows(self.accept(cancel,approve)?,cancel,read)
    }
    pub fn accept_approved_agent<A,F>(self,cancel:&AtomicBool,approve:A,grant:crate::desktop_mcp_agent_broker::GrantDescriptor,call:F)->io::Result<()>
      where A:FnOnce(&PeerView,Instant)->bool,F:FnMut(crate::desktop_mcp_agent_broker::AgentRequest)->Result<serde_json::Value,crate::desktop_mcp_agent_broker::AgentError>{
        crate::desktop_mcp_agent_broker::serve_windows(self.accept(cancel,approve)?,cancel,grant,call)
    }
}
#[cfg(test)]
fn connect_fixture(path:&str)->io::Result<Pipe>{
    if !valid_path(path){return Err(denied())}
    // Exact local namespace only, no WaitNamedPipe, discovery, remote UNC or
    // impersonation. Specific file rights avoid generic-write create-instance.
    let h=own(unsafe{CreateFileW(wide(path).as_ptr(),ACCESS,0,ptr::null(),3,OVERLAPPED_FLAG|0x0010_0000|0x0001_0000,ptr::null_mut())})?;
    let expected=identity(unsafe{GetCurrentProcess()})?;let mut pid=0;
    if unsafe{GetNamedPipeServerProcessId(raw(&h),&mut pid)}==0{return Err(denied())}
    let server=process(pid,&expected)?;if server.view.pid!=parent_pid(unsafe{GetCurrentProcessId()})?{return Err(denied())} // fixture parent only; actual client must verify installed native identity
    Ok(Pipe{h,peer:None})
}
#[test]fn gate_default_closed(){if !cfg!(feature="windows-mcp-reviewed")||!REVIEWED_WINDOWS_TARGET_QA{assert!(!release_enabled());assert!(PendingWindowsExternal::bind_release().is_err());}}
#[test]fn namespace_exact(){assert!(valid_path(&format!("{PREFIX}{}","a".repeat(32))));for bad in [r"\\server\pipe\Pidailey.MCP.a",r"\\.\pipe\other",r"\\.\pipe\Pidailey.MCP.abc\child"]{assert!(!valid_path(bad))}}
#[test]#[ignore="fixture launched by Windows disposable test"]fn peer_child(){
    let path=std::env::var("PIDAILEY_TEST_WIN_MCP").unwrap();let mode=std::env::var("PIDAILEY_TEST_WIN_MODE").unwrap();let pipe=connect_fixture(&path).unwrap();let cancel=AtomicBool::new(false);let deadline=Instant::now()+Duration::from_secs(20);
    let op=if mode=="agent"{"describe_agent_grant"}else{"list_local_runs"};let payload=serde_json::to_vec(&serde_json::json!({"v":1,"seq":1,"op":op,"args":{}})).unwrap();
    if mode=="reject"{let sent=pipe.respond(&cancel,deadline,&payload);if sent.is_ok(){assert!(pipe.frame(&cancel,deadline).is_err(),"rejected client received data")}return}
    pipe.respond(&cancel,deadline,&payload).unwrap();let value:serde_json::Value=serde_json::from_slice(&pipe.frame(&cancel,deadline).unwrap()).unwrap();assert_eq!(value["ok"],true);assert!(!value.to_string().contains("PRIVATE"));
}
#[test]#[ignore="requires explicitly authorized interactive Windows native target"]fn windows_real_child_fixed_both_modes(){
    use std::process::{Command,Stdio};use serde_json::json;use crate::desktop_mcp_agent_broker::{GrantDescriptor,AgentRequest};
    for mode in ["read","agent"]{
        let pipe=PendingWindowsExternal::bind().unwrap();let mut child=Command::new(std::env::current_exe().unwrap()).args(["--ignored","--exact","desktop_mcp_windows::peer_child"]).env("PIDAILEY_TEST_WIN_MCP",pipe.config_path()).env("PIDAILEY_TEST_WIN_MODE",mode).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let pid=child.id();let cancel=AtomicBool::new(false);let approved=|p:&PeerView,_:Instant|p.process.pid==pid&&p.parent.pid==unsafe{GetCurrentProcessId()};
        let result=if mode=="read"{pipe.accept_approved(&cancel,approved,|op|{assert_eq!(op,crate::desktop_mcp_broker::ReadOp::List);Ok(json!({"scope":"local_only","mode":"local","runs":[{"scope":"local_only","mode":"local","runId":"local-a","graph":"short-v7","title":"PRIVATE"}]}))})}else{
            let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let grant=GrantDescriptor{run_id:"local-a".into(),graph:"short-v7".into(),run_instance:"a".repeat(32),stage_id:"01-reference".into(),agent_id:"chatgpt".into(),attempt:1,revision:1,expires_at:now+60};
            pipe.accept_approved_agent(&cancel,approved,grant,|req|{assert_eq!(req,AgentRequest::Describe);Ok(json!(true))})
        };
        if result.is_err(){let _=child.kill();}let status=child.wait().unwrap();result.unwrap();assert!(status.success());
    }
}

#[test]#[ignore="requires explicitly authorized interactive Windows native target"]fn windows_rejected_or_cancelled_peer_never_dispatches(){
    use std::process::{Command,Stdio};
    let pending=PendingWindowsExternal::bind().unwrap();let cancel=AtomicBool::new(true);
    assert!(pending.accept_approved(&cancel,|_,_|panic!("cancelled listener approved"),|_|panic!("cancelled listener dispatched")).is_err());
    let pending=PendingWindowsExternal::bind().unwrap();let path=pending.config_path().to_owned();
    assert!(own(unsafe{CreateNamedPipeW(wide(&path).as_ptr(),DUPLEX|FIRST_INSTANCE|OVERLAPPED_FLAG,REJECT_REMOTE,1,65536,65536,0,ptr::null())}).is_err());
    let mut child=Command::new(std::env::current_exe().unwrap()).args(["--ignored","--exact","desktop_mcp_windows::peer_child"]).env("PIDAILEY_TEST_WIN_MCP",&path).env("PIDAILEY_TEST_WIN_MODE","reject").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let cancel=AtomicBool::new(false);
    let result=pending.accept_approved(&cancel,|_,_|false,|_|panic!("rejected peer dispatched"));
    assert!(result.is_err());assert!(child.wait().unwrap().success());
}

// Optional actual Windows Python companion test, separate from the native-only
// child fixture. Never compiled into a production binary.
#[test]
#[ignore="requires explicit trusted local Windows Python test interpreter"]
fn windows_actual_python_companion_both_modes(){
    use std::{process::{Command,Stdio},io::Read};use sha2::{Digest,Sha256};use serde_json::json;
    use crate::desktop_mcp_agent_broker::{GrantDescriptor,AgentRequest,AgentOp};
    let candidate=PathBuf::from(std::env::var_os("PIDAILEY_WIN_MCP_TEST_PYTHON").expect("explicit verified bundled Windows Python test interpreter"));
    let (python,windows)=crate::local_runtime_windows::verified_test_python(&candidate).expect("exact staged CPython 3.13.17 pin closure must verify");
    // Include cancel/no dispatch and no second instance in the one explicitly
    // gated hosted test. No auth or production calls.
    let cancelled=PendingWindowsExternal::bind().unwrap();
    assert!(cancelled.accept_approved(&AtomicBool::new(true),|_,_|panic!("cancelled peer approved"),|_|panic!("cancelled peer dispatched")).is_err());
    let single=PendingWindowsExternal::bind().unwrap();let path=single.config_path().to_owned();
    assert!(own(unsafe{CreateNamedPipeW(wide(&path).as_ptr(),DUPLEX|FIRST_INSTANCE|OVERLAPPED_FLAG,REJECT_REMOTE,1,65536,65536,0,ptr::null())}).is_err());
    drop(single);
    let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("local-mcp");
    let script=root.join("tests").join("windows_pipe_fixture_client.py");assert!(script.is_file());
    let binary=std::env::current_exe().unwrap();let mut file=std::fs::File::open(&binary).unwrap();
    assert!(file.metadata().unwrap().len()<=512*1024*1024);
    let mut hasher=Sha256::new();let mut buf=[0u8;65536];loop{let n=file.read(&mut buf).unwrap();if n==0{break}hasher.update(&buf[..n])}
    let sha=format!("{:x}",hasher.finalize());let parent=unsafe{GetCurrentProcessId()};
    for mode in ["read","agent","reject"]{
        let pipe=PendingWindowsExternal::bind().unwrap();let mut child=Command::new(&python)
            .arg("-I").arg("-B").arg(&script).arg(pipe.config_path()).arg(parent.to_string()).arg(&sha).arg(mode)
            .current_dir(python.parent().unwrap()).env_clear().env("SystemRoot",&windows).env("WINDIR",&windows)
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let pid=child.id();let cancel=AtomicBool::new(false);
        let seen=std::cell::Cell::new(false);
        let approve=|p:&PeerView,_:Instant|{assert_eq!(p.process.pid,pid);assert_eq!(p.parent.pid,parent);seen.set(true);mode!="reject"};
        let result=if mode=="agent"{
            let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            let grant=GrantDescriptor{run_id:"local-a".into(),graph:"short-v7".into(),run_instance:"a".repeat(32),stage_id:"01-reference".into(),agent_id:"chatgpt".into(),attempt:1,revision:1,expires_at:now+120};
            pipe.accept_approved_agent(&cancel,approve,grant,|req|match req{
                AgentRequest::Describe=>Ok(json!(true)),
                AgentRequest::Operation{op:AgentOp::Status,expected_revision:1}=>Ok(json!({"scope":"local_only","mode":"local","run_id":"local-a","graph":"short-v7","run_instance":"a".repeat(32),"revision":1,"stage_id":"01-reference","agent_id":"chatgpt","attempt":1,"state":"assigned","progress":0,"role":"Reference","instructions":"fixture","required_roles":[],"required_report":"01-reference.md","required_draft_files":{},"required_owner_gate":null,"owner_gate_approved":false,"required_review_gates":[],"cloud_completed":false,"publication_authorized":false,"canonical_owner_authorized":false})),
                _=>panic!("unexpected agent operation")
            })
        }else{
            pipe.accept_approved(&cancel,approve,|op|{assert_ne!(mode,"reject");assert_eq!(op,crate::desktop_mcp_broker::ReadOp::List);Ok(json!({"scope":"local_only","mode":"local","runs":[{"scope":"local_only","mode":"local","runId":"local-a","graph":"short-v7","title":"PRIVATE"}]}))})
        };
        if mode!="reject"&&result.is_err(){let _=child.kill();}
        let reap_deadline=Instant::now()+Duration::from_secs(20);
        let exit=loop{match child.try_wait(){Ok(Some(code))=>break code,Ok(None) if Instant::now()<reap_deadline=>std::thread::sleep(Duration::from_millis(20)),_=>{let _=child.kill();let _=child.wait();panic!("Windows fixture child did not exit in {mode}")}}};
        assert!(exit.success(),"Windows Python companion failed in {mode}");assert!(seen.get(),"peer did not reach native explicit decision in {mode}");
        if mode=="reject"{assert!(result.is_err())}else{result.unwrap()}
    }
}
