//! Linux-only optional crash recovery for NEW provenance-recorded MCP sockets.
//! Not an activation change: existing v2 sockets without a receipt stay denied.
//! Exact private directory, fixed basename, advisory exclusive lease, exact
//! socket inode, proved previous owner exit and nonblocking refused connection.
//! No recursive cleanup, unrelated deletion, or stale-path guessing.
#[cfg(target_os="linux")]
mod linux {
    use std::{fs::{self,File,OpenOptions},io::{self,Read,Seek,SeekFrom,Write},os::{fd::{AsRawFd,FromRawFd,OwnedFd},unix::{ffi::OsStrExt,fs::{FileTypeExt,MetadataExt,OpenOptionsExt}}},path::{Path,PathBuf}};
    const APP:&str="dev.pidailey.desktop";
    const DIR:&str="mcp-session";
    const SOCKET:&str="pidailey-mcp.sock";
    const LOCK:&str=".pidailey-mcp.lease-v2";
    const RECORD_LIMIT:u64=512;
    const O_NOFOLLOW:i32=0o400000;const O_NONBLOCK:i32=0o4000;
    const LOCK_EX:i32=2;const LOCK_NB:i32=4;
    const AF_UNIX:i32=1;const SOCK_STREAM:i32=1;
    const SOCK_NONBLOCK:i32=0o4000;const SOCK_CLOEXEC:i32=0o2000000;
    #[repr(C)] struct SockAddrUn {family:u16,path:[u8;108]}
    extern "C" { fn geteuid()->u32;fn flock(fd:i32,operation:i32)->i32;fn socket(domain:i32,kind:i32,protocol:i32)->i32;fn connect(fd:i32,addr:*const std::ffi::c_void,len:u32)->i32; }
    fn denied()->io::Error{io::Error::new(io::ErrorKind::PermissionDenied,"local MCP socket requires verified recovery")}
    fn uid()->u32{unsafe{geteuid()}}
    fn boot_id()->io::Result<String> {
        let id=fs::read_to_string("/proc/sys/kernel/random/boot_id")?;
        let id=id.strip_suffix('\n').ok_or_else(denied)?;
        if valid_boot(id){Ok(id.to_owned())}else{Err(denied())}
    }
    fn valid_boot(s:&str)->bool{
        s.len()==36&&s.bytes().enumerate().all(|(i,b)|if [8,13,18,23].contains(&i){b==b'-'}else{b.is_ascii_digit()||(b'a'..=b'f').contains(&b)})
    }
    fn process_start(pid:u32)->io::Result<u64> {
        if pid<=1{return Err(denied())}
        let raw=fs::read_to_string(PathBuf::from("/proc").join(pid.to_string()).join("stat"))?;
        if raw.len()>8192{return Err(denied())}
        let rest=raw.rsplit_once(')').ok_or_else(denied)?.1;
        rest.split_whitespace().nth(19).and_then(|s|s.parse::<u64>().ok()).filter(|n|*n>0).ok_or_else(denied)
    }
    #[derive(Clone,Debug,PartialEq,Eq)]
    struct Receipt{device:u64,inode:u64,ctime:i64,ctime_nsec:i64,uid:u32,pid:u32,start:u64,boot:String}
    impl Receipt {
        fn encode(&self)->String{format!("PIDAILEY_MCP_LEASE_V2\n{} {} {} {} {} {} {} {}\n",self.device,self.inode,self.ctime,self.ctime_nsec,self.uid,self.pid,self.start,self.boot)}
        fn parse(raw:&str)->io::Result<Self>{
            let raw=raw.strip_prefix("PIDAILEY_MCP_LEASE_V2\n").and_then(|s|s.strip_suffix('\n')).ok_or_else(denied)?;
            let fields=raw.split(' ').collect::<Vec<_>>();if fields.len()!=8{return Err(denied())}
            let receipt=Self{device:fields[0].parse().map_err(|_|denied())?,inode:fields[1].parse().map_err(|_|denied())?,ctime:fields[2].parse().map_err(|_|denied())?,ctime_nsec:fields[3].parse().map_err(|_|denied())?,uid:fields[4].parse().map_err(|_|denied())?,pid:fields[5].parse().map_err(|_|denied())?,start:fields[6].parse().map_err(|_|denied())?,boot:fields[7].to_owned()};
            if receipt.inode==0||receipt.ctime<=0||!(0..1_000_000_000).contains(&receipt.ctime_nsec)||receipt.pid<=1||receipt.start==0||!valid_boot(&receipt.boot){return Err(denied())}
            if receipt.encode()!=format!("PIDAILEY_MCP_LEASE_V2\n{raw}\n"){return Err(denied())}
            Ok(receipt)
        }
        fn exact_socket(&self,m:&fs::Metadata)->bool {
            m.file_type().is_socket()&&m.uid()==uid()&&self.uid==uid()&&m.mode()&0o777==0o600&&m.nlink()==1&&m.dev()==self.device&&m.ino()==self.inode&&m.ctime()==self.ctime&&m.ctime_nsec()==self.ctime_nsec
        }
        fn previous_owner_gone(&self)->io::Result<bool>{
            if self.uid!=uid(){return Err(denied())}
            if boot_id()?!=self.boot{return Ok(true)}
            match process_start(self.pid){Ok(start)=>Ok(start!=self.start),Err(e)if e.kind()==io::ErrorKind::NotFound=>Ok(true),Err(e)=>Err(e)}
        }
    }
    fn validate_directory(directory:&Path)->io::Result<()> {
        if !directory.is_absolute()||directory.file_name().and_then(|s|s.to_str())!=Some(DIR)
            ||directory.parent().and_then(Path::file_name).and_then(|s|s.to_str())!=Some(APP)
            ||directory.canonicalize()?!=directory{return Err(denied())}
        let m=fs::symlink_metadata(directory)?;
        if !m.is_dir()||m.uid()!=uid()||m.mode()&0o777!=0o700{return Err(denied())}
        let parent=fs::symlink_metadata(directory.parent().ok_or_else(denied)?)?;
        if !parent.is_dir()||parent.uid()!=uid()||parent.mode()&0o022!=0{return Err(denied())}
        Ok(())
    }
    fn same_lock(path:&Path,file:&File)->bool{
        match (fs::symlink_metadata(path),file.metadata()){
            (Ok(p),Ok(f))=>p.is_file()&&f.is_file()&&p.uid()==uid()&&f.uid()==uid()&&p.mode()&0o777==0o600&&f.mode()&0o777==0o600&&p.nlink()==1&&f.nlink()==1&&p.dev()==f.dev()&&p.ino()==f.ino(),
            _=>false,
        }
    }
    // Additional non-consuming current network namespace proof. Refuse any
    // listed exact pathname (including non-listening/connected references).
    fn no_kernel_path(path:&Path)->io::Result<bool>{
        let path=path.to_str().ok_or_else(denied)?;
        if path.bytes().any(|b|b.is_ascii_whitespace()){return Err(denied())}
        let mut text=String::new();File::open("/proc/net/unix")?.take(1024*1024+1).read_to_string(&mut text)?;
        if text.len()>1024*1024||!text.lines().next().is_some_and(|l|l.contains("Inode")&&l.contains("Path")){return Err(denied())}
        for line in text.lines().skip(1){
            let mut fields=line.split_ascii_whitespace();
            let entry=fields.nth(7);
            if entry==Some(path){return Ok(false)}
        }
        Ok(true)
    }
    // No blocking connect, no retries, no send, no TCP; only exact Linux
    // pathname socket already proved to be former owned receipt and kernel
    // path absent. Only ECONNREFUSED counts as no live listener; EINPROGRESS,
    // EAGAIN, ENOENT, EPERM and all other outcomes refuse recovery.
    fn refused(path:&Path)->io::Result<bool>{
        let bytes=path.as_os_str().as_bytes();if bytes.is_empty()||bytes.len()>107||bytes.contains(&0){return Err(denied())}
        let raw=unsafe{socket(AF_UNIX,SOCK_STREAM|SOCK_NONBLOCK|SOCK_CLOEXEC,0)};
        if raw<0{return Err(io::Error::last_os_error())}
        let fd=unsafe{OwnedFd::from_raw_fd(raw)};
        let mut address=SockAddrUn{family:AF_UNIX as u16,path:[0;108]};address.path[..bytes.len()].copy_from_slice(bytes);
        let size=(std::mem::size_of::<u16>()+bytes.len()+1) as u32;
        let result=unsafe{connect(fd.as_raw_fd(),&address as *const _ as *const _,size)};
        if result==0{return Ok(false)}
        let error=io::Error::last_os_error();
        if error.kind()==io::ErrorKind::ConnectionRefused{Ok(true)}else{Err(error)}
    }

    /// Acquire persistent inode-specific lock for entire listener lifetime.
    /// Existing v2 listeners did not create a receipt and cannot be reclaimed.
    pub struct SocketLease{directory:PathBuf,socket:PathBuf,lock:PathBuf,file:File}
    impl SocketLease {
        pub fn acquire(directory:&Path)->io::Result<Self>{
            validate_directory(directory)?;
            let lock=directory.join(LOCK);
            // Existing entries are checked via opened descriptor + same inode.
            // O_NOFOLLOW prohibits symlink even when path changes before open.
            let fresh=match fs::symlink_metadata(&lock){
                Ok(m) if m.is_file()&&m.uid()==uid()&&m.mode()&0o777==0o600&&m.nlink()==1=>false,
                Err(e)if e.kind()==io::ErrorKind::NotFound=>true,_=>return Err(denied()),
            };
            let mut options=OpenOptions::new();options.read(true).write(true).custom_flags(O_NOFOLLOW|O_NONBLOCK);
            if fresh {options.create_new(true).mode(0o600);}
            let file=options.open(&lock)?;
            if !same_lock(&lock,&file){return Err(denied())}
            if unsafe{flock(file.as_raw_fd(),LOCK_EX|LOCK_NB)}!=0{return Err(denied())}
            if !same_lock(&lock,&file){return Err(denied())}
            Ok(Self{directory:directory.to_owned(),socket:directory.join(SOCKET),lock,file})
        }
        fn verify(&self)->io::Result<()> {
            validate_directory(&self.directory)?;
            if !same_lock(&self.lock,&self.file){return Err(denied())}
            Ok(())
        }
        fn read_receipt(&mut self)->io::Result<Option<Receipt>> {
            self.verify()?;self.file.seek(SeekFrom::Start(0))?;
            let mut text=String::new();(&mut self.file).take(RECORD_LIMIT+1).read_to_string(&mut text)?;
            if text.len() as u64>RECORD_LIMIT{return Err(denied())}
            if text.is_empty(){Ok(None)}else{Receipt::parse(&text).map(Some)}
        }
        fn write_receipt(&mut self,receipt:Option<&Receipt>)->io::Result<()> {
            self.verify()?;self.file.seek(SeekFrom::Start(0))?;self.file.set_len(0)?;
            if let Some(receipt)=receipt{self.file.write_all(receipt.encode().as_bytes())?;}
            self.file.sync_all()
        }
        /// Explicit Enable's recovery preflight only. Never remove a regular
        /// file, symlink, unknown v2 socket, mismatched inode, live listener or
        /// socket with unverified owner exit. No automatic loop or retry.
        pub fn recover(&mut self)->io::Result<()> {
            let receipt=self.read_receipt()?;
            let observed=match fs::symlink_metadata(&self.socket){
                Err(e)if e.kind()==io::ErrorKind::NotFound=>{if receipt.is_some(){self.write_receipt(None)?;}return Ok(())},
                Ok(m)=>m,Err(e)=>return Err(e),
            };
            let receipt=receipt.ok_or_else(denied)?;
            if !receipt.exact_socket(&observed)||!receipt.previous_owner_gone()?||!no_kernel_path(&self.socket)?||!refused(&self.socket)?{return Err(denied())}
            // Recheck every immutable boundary after probe while lock held.
            self.verify()?;
            if self.read_receipt()?.as_ref()!=Some(&receipt)||!receipt.exact_socket(&fs::symlink_metadata(&self.socket)?)||!receipt.previous_owner_gone()?||!no_kernel_path(&self.socket)?{return Err(denied())}
            fs::remove_file(&self.socket)?;self.write_receipt(None)
        }
        /// Native binder calls only after successful bind/chmod/verified inode,
        /// before exposing socket path to user. The receipt stores no secret.
        /// A crash between bind and stamp leaves unverifiable socket blocked.
        pub fn stamp_bound(&mut self,socket:&Path)->io::Result<()> {
            if socket!=self.socket||self.read_receipt()?.is_some(){return Err(denied())}
            let m=fs::symlink_metadata(socket)?;
            let pid=std::process::id();let receipt=Receipt{device:m.dev(),inode:m.ino(),ctime:m.ctime(),ctime_nsec:m.ctime_nsec(),uid:uid(),pid,start:process_start(pid)?,boot:boot_id()?};
            if !receipt.exact_socket(&m){return Err(denied())}
            self.write_receipt(Some(&receipt))?;
            if self.read_receipt()?.as_ref()!=Some(&receipt)||!receipt.exact_socket(&fs::symlink_metadata(socket)?){return Err(denied())}
            Ok(())
        }
        /// Normal owner already verified and unlinked its listener inode;
        /// never remove a path here. Receipt clear only after confirmed absence.
        pub fn clear_absent(&mut self)->io::Result<()> {
            match fs::symlink_metadata(&self.socket){Err(e)if e.kind()==io::ErrorKind::NotFound=>{self.read_receipt()?;self.write_receipt(None)},_=>Err(denied())}
        }
    }

    #[cfg(test)] mod tests {
        use super::*;use std::os::unix::fs::{DirBuilderExt,PermissionsExt};
        fn directory()->PathBuf{let d=std::env::temp_dir().join(format!("pmcp-lease-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos())).join(APP).join(DIR);fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).unwrap();d}
        #[test]fn exact_record_and_operator_lock() {
            let r=Receipt{device:3,inode:4,ctime:100,ctime_nsec:42,uid:uid(),pid:std::process::id(),start:process_start(std::process::id()).unwrap(),boot:boot_id().unwrap()};
            assert_eq!(Receipt::parse(&r.encode()).unwrap(),r);assert!(!r.previous_owner_gone().unwrap());
            for invalid in [r.encode()+"junk",r.encode().replace("3 4","03 4"),r.encode().replace("PIDAILEY_MCP_LEASE_V2","unknown")]{assert!(Receipt::parse(&invalid).is_err());}
            let d=directory();let mut first=SocketLease::acquire(&d).unwrap();assert!(SocketLease::acquire(&d).is_err());first.recover().unwrap();drop(first);
            let mut next=SocketLease::acquire(&d).unwrap();next.recover().unwrap();drop(next);fs::remove_dir_all(d.parent().unwrap().parent().unwrap()).unwrap();
        }
        #[test]fn unrelated_entries_preserved(){let d=directory();let s=d.join(SOCKET);fs::write(&s,b"not a socket").unwrap();let mut l=SocketLease::acquire(&d).unwrap();assert!(l.recover().is_err());assert_eq!(fs::read(&s).unwrap(),b"not a socket");drop(l);fs::remove_dir_all(d.parent().unwrap().parent().unwrap()).unwrap();}
        #[test]fn live_listener_and_unrecorded_socket_refused(){use std::os::unix::net::UnixListener;let d=directory();let s=d.join(SOCKET);let listener=UnixListener::bind(&s).unwrap();fs::set_permissions(&s,fs::Permissions::from_mode(0o600)).unwrap();let mut l=SocketLease::acquire(&d).unwrap();assert!(l.recover().is_err());l.stamp_bound(&s).unwrap();assert!(l.recover().is_err());assert!(s.exists());drop(listener);assert!(l.recover().is_err(),"owner still alive");fs::remove_file(&s).unwrap();l.clear_absent().unwrap();drop(l);fs::remove_dir_all(d.parent().unwrap().parent().unwrap()).unwrap();}
        #[test]#[ignore="crash fixture launched by actual_crashed_socket test"]fn crash_child(){use std::os::unix::net::UnixListener;let d=PathBuf::from(std::env::var_os("PIDAILEY_TEST_LEASE_DIR").unwrap());let s=d.join(SOCKET);let mut l=SocketLease::acquire(&d).unwrap();let _listener=UnixListener::bind(&s).unwrap();fs::set_permissions(&s,fs::Permissions::from_mode(0o600)).unwrap();l.stamp_bound(&s).unwrap();std::process::exit(0);}
        #[test]fn actual_crashed_socket(){use std::process::Command;let d=directory();let s=d.join(SOCKET);let status=Command::new(std::env::current_exe().unwrap()).args(["--ignored","--exact","desktop_mcp_socket_recovery::linux::tests::crash_child"]).env("PIDAILEY_TEST_LEASE_DIR",&d).status().unwrap();assert!(status.success());assert!(s.exists());let mut l=SocketLease::acquire(&d).unwrap();let exact=l.read_receipt().unwrap().unwrap();let mut changed=exact.clone();changed.ctime_nsec=(changed.ctime_nsec+1)%1_000_000_000;l.write_receipt(Some(&changed)).unwrap();assert!(l.recover().is_err(),"wrong timestamp refuses recovery even if exact inode");assert!(s.exists());l.write_receipt(Some(&exact)).unwrap();l.recover().unwrap();assert!(!s.exists());drop(l);fs::remove_dir_all(d.parent().unwrap().parent().unwrap()).unwrap();}
    }
}
#[cfg(target_os="linux")]
pub use linux::SocketLease;
