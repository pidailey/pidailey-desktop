//! Linux-only explicit one-shot external MCP handoff. The socket is inert
//! until trusted native UI creates it, and one accepted peer is independently
//! approved by native UI after kernel identity inspection. Same-UID malware is
//! not sandboxed; path/UID/process names alone never grant account authority.
#[cfg(target_os="linux")]
mod linux {
    use crate::desktop_mcp_broker::{self, ReadError, ReadOp};
    use crate::desktop_mcp_socket_recovery::SocketLease;
    use serde_json::Value;
    use std::{fs::{self,DirBuilder,Permissions},io,os::unix::{fs::{DirBuilderExt,FileTypeExt,MetadataExt,PermissionsExt},net::{UnixListener,UnixStream}},os::fd::AsRawFd,
        path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},thread,time::{Duration,Instant}};

    const APP_ID: &str="dev.pidailey.desktop";
    const DIR: &str="mcp-session";
    const FILE: &str="pidailey-mcp.sock";
    const ACCEPT_WINDOW: Duration=Duration::from_secs(90);
    const CONFIRM_WINDOW: Duration=Duration::from_secs(30);
    const MAX_SESSION: Duration=Duration::from_secs(15*60);
    const SOL_SOCKET:i32=1;const SO_PEERCRED:i32=17;
    #[repr(C)] struct Ucred {pid:i32,uid:u32,gid:u32}
    extern "C" { fn geteuid()->u32; fn getsockopt(fd:i32,level:i32,name:i32,value:*mut std::ffi::c_void,len:*mut u32)->i32; }
    fn denied()->io::Error{io::Error::new(io::ErrorKind::PermissionDenied,"local MCP unavailable")}
    fn uid()->u32{unsafe{geteuid()}}

    #[derive(Clone,Debug,PartialEq,Eq)]
    pub struct ProcessIdentity {pub pid:u32,pub executable:PathBuf,start_ticks:u64,device:u64,inode:u64,parent_pid:u32}
    #[derive(Clone,Debug,PartialEq,Eq)]
    pub struct PeerIdentity {pub process:ProcessIdentity,pub parent:ProcessIdentity}

    fn process_identity(pid:u32)->io::Result<ProcessIdentity>{
        if pid<=1{return Err(denied())}
        let proc=PathBuf::from("/proc").join(pid.to_string());
        if fs::metadata(&proc)?.uid()!=uid(){return Err(denied())}
        // No cmdline/env/credentials. stat fields after final ')' are stable
        // process state, parent PID and starttime, even if comm contains ')'.
        let raw=fs::read_to_string(proc.join("stat"))?;
        if raw.len()>8192 {return Err(denied())}
        let rest=raw.rsplit_once(')').ok_or_else(denied)?.1;
        let fields=rest.split_whitespace().collect::<Vec<_>>();
        let parent_pid=fields.get(1).and_then(|s|s.parse().ok()).ok_or_else(denied)?;
        let start_ticks=fields.get(19).and_then(|s|s.parse().ok()).ok_or_else(denied)?;
        let exe=proc.join("exe");let executable=fs::read_link(&exe)?;
        let name=executable.to_str().filter(|s|s.len()<=1024&&!s.chars().any(char::is_control)).ok_or_else(denied)?;
        if !executable.is_absolute()||name.ends_with(" (deleted)"){return Err(denied())}
        let metadata=fs::metadata(&exe)?;
        if !metadata.is_file()||metadata.mode()&0o022!=0||metadata.mode()&0o111==0{return Err(denied())}
        Ok(ProcessIdentity{pid,executable,start_ticks,device:metadata.dev(),inode:metadata.ino(),parent_pid})
    }
    fn peer(stream:&UnixStream)->io::Result<PeerIdentity>{
        let mut c=Ucred{pid:0,uid:0,gid:0};let mut n=std::mem::size_of::<Ucred>() as u32;
        let rc=unsafe{getsockopt(stream.as_raw_fd(),SOL_SOCKET,SO_PEERCRED,&mut c as *mut Ucred as *mut _,&mut n)};
        if rc!=0||n!=std::mem::size_of::<Ucred>() as u32||c.uid!=uid()||c.pid<=1{return Err(denied())}
        let process=process_identity(c.pid as u32)?;
        let parent=process_identity(process.parent_pid)?;
        // Confirm the process is still the same after reading the parent.
        if process_identity(process.pid)?!=process{return Err(denied())}
        Ok(PeerIdentity{process,parent})
    }

    struct SocketIdentity {path:PathBuf,device:u64,inode:u64,ctime:i64,ctime_nsec:i64}
    impl SocketIdentity {
        fn same_inode(&self,m:&fs::Metadata)->bool{m.file_type().is_socket()&&m.uid()==uid()&&m.nlink()==1&&m.dev()==self.device&&m.ino()==self.inode}
        fn matches(&self)->bool{fs::symlink_metadata(&self.path).is_ok_and(|m|self.same_inode(&m)&&m.ctime()==self.ctime&&m.ctime_nsec()==self.ctime_nsec)}
        fn unlink(&self)->io::Result<()> {
            if !self.matches(){return Err(denied())}
            fs::remove_file(&self.path)
        }
    }
    impl Drop for SocketIdentity{fn drop(&mut self){if self.matches(){let _=fs::remove_file(&self.path);}}}

    /// Owned by native UI action state only. No listener is left at startup;
    /// `PendingExternal` is created only after explicit user chooses Enable.
    pub struct PendingExternal {listener:UnixListener,socket:SocketIdentity,lease:SocketLease,deadline:Instant}
    impl PendingExternal {
        pub fn bind(app_data:&Path)->io::Result<Self>{
            if !app_data.is_absolute()||app_data.file_name().and_then(|s|s.to_str())!=Some(APP_ID)
                || app_data.canonicalize()?!=app_data{return Err(denied())}
            let m=fs::symlink_metadata(app_data)?;
            if !m.is_dir()||m.uid()!=uid()||m.mode()&0o022!=0{return Err(denied())}
            let directory=app_data.join(DIR);
            match DirBuilder::new().mode(0o700).create(&directory){Ok(())=>{},Err(e)if e.kind()==io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(e)}
            let m=fs::symlink_metadata(&directory)?;
            if !m.is_dir()||m.uid()!=uid()||m.mode()&0o777!=0o700||directory.canonicalize()?!=directory{return Err(denied())}
            let path=directory.join(FILE);
            use std::os::unix::ffi::OsStrExt;
            if path.as_os_str().as_bytes().len()>107||path.to_str().is_none_or(|p|p.chars().any(char::is_control)){return Err(denied())}
            // Only explicit enable reaches recovery; both modes share a
            // single persistent inode-checked lease. Unknown/legacy entries
            // remain untouched and deny bind.
            let mut lease=SocketLease::acquire(&directory)?;
            lease.recover()?;
            match fs::symlink_metadata(&path){Err(e)if e.kind()==io::ErrorKind::NotFound=>{},_=>return Err(denied())}
            let listener=UnixListener::bind(&path)?;
            let m=fs::symlink_metadata(&path)?;
            if !m.file_type().is_socket()||m.uid()!=uid(){return Err(denied())}
            let mut socket=SocketIdentity{path,device:m.dev(),inode:m.ino(),ctime:m.ctime(),ctime_nsec:m.ctime_nsec()};
            if !socket.matches(){return Err(denied())}
            fs::set_permissions(&socket.path,Permissions::from_mode(0o600))?;
            let m=fs::symlink_metadata(&socket.path)?;
            if !socket.same_inode(&m)||m.mode()&0o777!=0o600{return Err(denied())}
            socket.ctime=m.ctime();socket.ctime_nsec=m.ctime_nsec();
            if !socket.matches(){return Err(denied())}
            listener.set_nonblocking(true)?;
            lease.stamp_bound(&socket.path)?;
            Ok(Self{listener,socket,lease,deadline:Instant::now()+ACCEPT_WINDOW})
        }
        pub fn config_path(&self)->&Path{&self.socket.path}
        pub(crate) fn endpoint(&self)->io::Result<String>{self.socket.path.to_str().map(str::to_owned).ok_or_else(denied)}

        /// Move to dedicated blocking worker. Native UI must show accepted peer
        /// executable+PID and parent executable+PID, and receive explicit
        /// confirmation in <=30s. No metadata is sent before confirmation.
        /// Callback `read` additionally verifies same immutable launch principal
        /// under auth mutex per call. Native logout sets cancel; no retry.
        pub fn accept_approved<A,F>(self,cancel:&AtomicBool,approve_peer:A,read:F)->io::Result<()>
            where A:FnOnce(&PeerIdentity,Instant)->bool,F:FnMut(ReadOp)->Result<Value,ReadError>{
            let (accepted,_lease)=self.take_approved(cancel,approve_peer)?;
            desktop_mcp_broker::serve(accepted,cancel,MAX_SESSION,read)
        }
        /// Separate native-selected assigned agent mode. Reuses the exact same
        /// one-shot peer observation and explicit human confirmation gate.
        /// Never chooses mode, grant or operation from external connection data.
        pub fn accept_approved_agent<A,F>(self,cancel:&AtomicBool,approve_peer:A,
            grant:crate::desktop_mcp_agent_broker::GrantDescriptor,call:F)->io::Result<()>
            where A:FnOnce(&PeerIdentity,Instant)->bool,
                F:FnMut(crate::desktop_mcp_agent_broker::AgentRequest)->Result<Value,crate::desktop_mcp_agent_broker::AgentError> {
            let (accepted,_lease)=self.take_approved(cancel,approve_peer)?;
            crate::desktop_mcp_agent_broker::serve(accepted,cancel,grant,call)
        }
        fn take_approved<A>(self,cancel:&AtomicBool,approve_peer:A)->io::Result<(UnixStream,SocketLease)>
            where A:FnOnce(&PeerIdentity,Instant)->bool {
            // Keep struct whole until accept: its declared drop order is
            // listener, socket, lease. Early cancel cannot release lease
            // before the exact old socket is unlinked.
            let accepted=loop{
                if cancel.load(Ordering::Acquire)||Instant::now()>=self.deadline{return Err(denied())}
                match self.listener.accept(){Ok((stream,_))=>break stream,
                    Err(e)if e.kind()==io::ErrorKind::WouldBlock=>thread::sleep(Duration::from_millis(50)),Err(e)=>return Err(e)}
            };
            // Close listener and remove its exact inode immediately. No second
            // peer accepted, even while first native confirmation is pending.
            let Self{listener,socket,mut lease,deadline:_}=self;
            drop(listener);let removed=socket.unlink();drop(socket);removed?;lease.clear_absent()?;
            accepted.set_nonblocking(false)?;
            let observed=peer(&accepted)?;
            let confirm_deadline=Instant::now()+CONFIRM_WINDOW;
            if cancel.load(Ordering::Acquire)||!approve_peer(&observed,confirm_deadline)
                || Instant::now()>=confirm_deadline||cancel.load(Ordering::Acquire)
                || peer(&accepted)?!=observed{return Err(denied())}
            Ok((accepted,lease))
        }
    }
}
#[cfg(target_os="linux")]
pub use linux::{PendingExternal,PeerIdentity,ProcessIdentity};
#[cfg(target_os="windows")]
pub use crate::desktop_mcp_windows::PendingWindowsExternal as PendingExternal;

pub(crate) fn supported()->bool{
    #[cfg(target_os="linux")] {true}
    #[cfg(target_os="windows")] {crate::desktop_mcp_windows::release_enabled()}
    #[cfg(not(any(target_os="linux",target_os="windows")))] {false}
}
pub(crate) fn transport()->Option<&'static str>{
    if !supported(){return None}
    if cfg!(target_os="windows"){Some("windows_pipe")}else{Some("unix_socket")}
}
#[cfg(any(target_os="linux",target_os="windows"))]
pub(crate) fn bind_native(app:&tauri::AppHandle)->std::io::Result<PendingExternal>{
    #[cfg(target_os="linux")] {
        let path=crate::local_runtime_process::prepare_mcp_app_data(app).map_err(std::io::Error::other)?;
        PendingExternal::bind(&path)
    }
    #[cfg(target_os="windows")] {
        let _=app;
        PendingExternal::bind_release()
    }
}
pub(crate) fn project_endpoint(view:&mut serde_json::Value,endpoint:&str){
    if cfg!(target_os="windows"){
        view["platform"]=serde_json::json!("windows");
        view["transport"]=serde_json::json!("windows_pipe");
        view["pipeName"]=serde_json::json!(endpoint);
    }else if cfg!(target_os="linux"){
        view["platform"]=serde_json::json!("linux");
        view["transport"]=serde_json::json!("unix_socket");
        view["socketPath"]=serde_json::json!(endpoint);
    }
}


#[cfg(all(test,target_os="linux"))]
mod tests {
    use super::*;
    use std::{fs,os::unix::fs::DirBuilderExt,path::PathBuf,sync::atomic::AtomicBool};
    fn temp_base()->PathBuf {
        let root=std::env::temp_dir().join(format!("pidailey-mcp-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let app=root.join("dev.pidailey.desktop");
        fs::DirBuilder::new().recursive(true).mode(0o700).create(&app).unwrap();app
    }
    #[test]
    #[ignore = "test helper subprocess; launched by one_shot_subprocess below"]
    fn wire_client_subprocess() {
        use std::{io::{Read,Write},os::unix::net::UnixStream,time::Duration};
        let path=std::env::var_os("PIDAILEY_TEST_NAMED_SOCKET").expect("test socket");
        let mut socket=UnixStream::connect(path).unwrap();socket.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let req=br#"{"v":1,"seq":1,"op":"list_local_runs","args":{}}"#;
        socket.write_all(&(req.len() as u32).to_be_bytes()).unwrap();socket.write_all(req).unwrap();
        let mut size=[0u8;4];socket.read_exact(&mut size).unwrap();let count=u32::from_be_bytes(size) as usize;
        assert!(count<128*1024);let mut data=vec![0;count];socket.read_exact(&mut data).unwrap();
        let result:serde_json::Value=serde_json::from_slice(&data).unwrap();
        assert_eq!(result["ok"],true);assert_eq!(result["data"]["runs"][0]["run_id"],"local-a");
        assert!(!result.to_string().contains("PRIVATE"));
    }
    #[test]
    fn one_shot_subprocess() {
        use std::process::{Command,Stdio};
        use serde_json::json;
        let app=temp_base();let listener=PendingExternal::bind(&app).unwrap();let path=listener.config_path().to_owned();
        let mut child=Command::new(std::env::current_exe().unwrap())
            .args(["--ignored","--exact","desktop_mcp_external::tests::wire_client_subprocess"])
            .env("PIDAILEY_TEST_NAMED_SOCKET",&path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let child_id=child.id();let cancel=AtomicBool::new(false);
        let result=listener.accept_approved(&cancel,|peer,_deadline| {
            assert!(!path.exists(),"listener path must be gone before confirmation");
            assert!(PendingExternal::bind(&app).is_err(),"lease must survive acceptance and peer approval");
            peer.process.pid==child_id&&peer.parent.pid==std::process::id()
        },|op| {
            assert!(matches!(op,crate::desktop_mcp_broker::ReadOp::List));
            assert!(PendingExternal::bind(&app).is_err(),"lease must survive active read-only or assigned mode");
            Ok(json!({"scope":"local_only","mode":"local","runs":[{"scope":"local_only","mode":"local","runId":"local-a","graph":"short-v7","title":"PRIVATE TITLE"}]}))
        });
        if result.is_err(){let _=child.kill();}let status=child.wait().unwrap();
        fs::remove_dir_all(app.parent().unwrap()).unwrap();result.unwrap();assert!(status.success());
    }
    #[test]
    fn listener_scope_cancel_and_stale_path() {
        use std::os::unix::fs::PermissionsExt;
        let app=temp_base();let p=PendingExternal::bind(&app).unwrap();
        let socket=p.config_path().to_owned();assert_eq!(fs::metadata(&socket).unwrap().permissions().mode()&0o777,0o600);
        assert!(PendingExternal::bind(&app).is_err());
        let cancel=AtomicBool::new(true);
        assert!(p.accept_approved(&cancel,|_,_|panic!("must not approve cancelled"),|_|panic!("must not read cancelled")).is_err());
        assert!(!socket.exists());
        fs::write(&socket,b"stale foreign file").unwrap();assert!(PendingExternal::bind(&app).is_err());assert_eq!(fs::read(&socket).unwrap(),b"stale foreign file");
        fs::remove_dir_all(app.parent().unwrap()).unwrap();
    }
}
