//! Explicit opt-in native Workflow session only. No browser cookie, owner key,
//! notification credential, email, role, provider token or plaintext file.
//! Fixed independent OS-vault entry. The nonsecret gate defaults to deny.
use zeroize::Zeroizing;

const KEY: &str = "dev.pidailey.desktop.workflow-session.v1";
const USER: &str = "native-workflow-session";
const VERSION: u8 = 1;
const BEARER_LEN: usize = 43;
const ACCOUNT_LEN: usize = 22;
const WIRE_LEN: usize = 1 + 8 + 8 + ACCOUNT_LEN + BEARER_LEN;
const MAX_REVISION: u64 = 9_007_199_254_740_991;
const MAX_LIFETIME: u64 = 8 * 60 * 60 + 30;
pub const MARKER_NAME: &str = "desktop-session-resume.v1";
const LOCK_NAME: &str = "desktop-session-resume.lock.v1";
const ALLOW: &[u8] = b"Pidailey native session resume v1\nallow\n";
const DENY: &[u8] = b"Pidailey native session resume v1\ndeny\n";
const LOCK_MAGIC: &[u8] = b"Pidailey native session vault lock v1\n";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaultError { Unavailable, Invalid }

/// Deliberately not Clone, Debug, Serialize, or Display.
pub struct SavedSession {
    pub(crate) bearer: Zeroizing<String>,
    pub(crate) account_id: String,
    pub(crate) revision: u64,
    pub(crate) expires_at: u64,
}

fn canonical(value: &str, len: usize, tail: &[u8]) -> bool {
    value.len()==len && value.bytes().all(|b| b.is_ascii_alphanumeric()||b==b'_'||b==b'-')
        && value.as_bytes().last().is_some_and(|b|tail.contains(b))
}
fn valid_shape(bearer:&str,account_id:&str,revision:u64,expires_at:u64)->bool{
    canonical(bearer,BEARER_LEN,b"AEIMQUYcgkosw048") && canonical(account_id,ACCOUNT_LEN,b"AQgw")
        && (1..=MAX_REVISION).contains(&revision) && expires_at>0
}
fn valid_record(bearer: &str, account_id: &str, revision: u64, expires_at: u64, now: u64) -> bool {
    valid_shape(bearer,account_id,revision,expires_at)
        && expires_at.checked_sub(now).is_some_and(|left|left>0&&left<=MAX_LIFETIME)
}
fn encode(bearer:&str, account_id:&str, revision:u64, expires_at:u64, now:u64)->Result<Zeroizing<Vec<u8>>,VaultError>{
    if !valid_record(bearer,account_id,revision,expires_at,now){return Err(VaultError::Invalid)}
    let mut data=Zeroizing::new(Vec::with_capacity(WIRE_LEN));
    data.push(VERSION);
    data.extend_from_slice(&expires_at.to_be_bytes());
    data.extend_from_slice(&revision.to_be_bytes());
    data.extend_from_slice(account_id.as_bytes());
    data.extend_from_slice(bearer.as_bytes());
    Ok(data)
}
fn decode_for_verification(data:&[u8])->Result<SavedSession,VaultError>{
    if data.len()!=WIRE_LEN||data[0]!=VERSION{return Err(VaultError::Invalid)}
    let expires_at=u64::from_be_bytes(data[1..9].try_into().map_err(|_|VaultError::Invalid)?);
    let revision=u64::from_be_bytes(data[9..17].try_into().map_err(|_|VaultError::Invalid)?);
    let account_id=std::str::from_utf8(&data[17..17+ACCOUNT_LEN]).map_err(|_|VaultError::Invalid)?;
    let bearer=std::str::from_utf8(&data[17+ACCOUNT_LEN..]).map_err(|_|VaultError::Invalid)?;
    if !valid_shape(bearer,account_id,revision,expires_at){return Err(VaultError::Invalid)}
    Ok(SavedSession{bearer:Zeroizing::new(bearer.to_owned()),account_id:account_id.to_owned(),revision,expires_at})
}

#[cfg(test)]
fn decode(data:&[u8],now:u64)->Result<SavedSession,VaultError>{
    let saved=decode_for_verification(data)?;
    if !valid_record(saved.bearer.as_str(),&saved.account_id,saved.revision,saved.expires_at,now){return Err(VaultError::Invalid)}
    Ok(saved)
}
trait Store {
    fn write(&self,data:&mut [u8])->Result<(),VaultError>;
    fn read(&self)->Result<Option<Zeroizing<Vec<u8>>>,VaultError>;
    fn delete(&self)->Result<(),VaultError>;
}
struct OsStore;
impl Store for OsStore {
    fn write(&self,d:&mut [u8])->Result<(),VaultError>{platform::write(d)}
    fn read(&self)->Result<Option<Zeroizing<Vec<u8>>>,VaultError>{platform::read()}
    fn delete(&self)->Result<(),VaultError>{platform::delete()}
}
fn save_with(store:&impl Store,bearer:&str,account_id:&str,revision:u64,expires_at:u64,now:u64)->Result<(),VaultError>{
    let mut data=encode(bearer,account_id,revision,expires_at,now)?;
    store.write(&mut data)?;
    // Report consent saved only after exact readback from same fixed store.
    let readback=store.read()?.ok_or(VaultError::Unavailable)?;
    if readback.as_slice()!=data.as_slice(){return Err(VaultError::Invalid)}
    Ok(())
}
#[cfg(test)]
fn load_with(store:&impl Store,now:u64)->Result<Option<SavedSession>,VaultError>{
    let Some(data)=store.read()? else{return Ok(None)};
    decode(&data,now).map(Some)
}
fn forget_with(store:&impl Store)->Result<(),VaultError>{
    store.delete()?;
    // Do not report a successful clear if the entry can still be read.
    if store.read()?.is_some(){Err(VaultError::Unavailable)}else{Ok(())}
}

/// Supported adapter builds can still have a locked/missing credential
/// service. This is a capability hint only, never a store probe.
pub fn adapter_supported()->bool{
    cfg!(any(target_os="windows",target_os="macos",target_os="linux"))
}
pub fn valid_marker_path(path:&std::path::Path)->bool{
    use std::path::Component;
    if !path.is_absolute()||path.file_name().and_then(|x|x.to_str())!=Some(MARKER_NAME)
        ||path.components().any(|c|matches!(c,Component::ParentDir|Component::CurDir)){return false}
    #[cfg(windows)]{
        use std::path::Prefix;
        if !matches!(path.components().next(),Some(Component::Prefix(p))
            if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))){return false}
    }
    true
}
fn regular(meta:&std::fs::Metadata)->bool{
    if meta.file_type().is_symlink(){return false}
    #[cfg(windows)]{
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes()&0x400!=0{return false}
    }
    true
}
#[cfg(unix)]
fn euid()->u32{unsafe{geteuid()}}
#[cfg(unix)]
extern "C"{fn geteuid()->u32;}
#[cfg(unix)]
fn private_owner(_: &std::path::Path,meta:&std::fs::Metadata,is_dir:bool)->bool{
    use std::os::unix::fs::MetadataExt;
    meta.uid()==euid() && if is_dir {meta.mode()&0o022==0}else{meta.mode()&0o077==0}
}
#[cfg(windows)]
fn private_owner(path:&std::path::Path,_:&std::fs::Metadata,_:bool)->bool{
    windows_owner::belongs_to_current_token(path)
}
#[cfg(not(any(unix,windows)))]
fn private_owner(_: &std::path::Path,_:&std::fs::Metadata,_:bool)->bool{false}

// Validate every existing directory component from the volume/root first.
// No symlinks/junctions/reparse points, no recursive create through an alias.
// On Unix, ancestors must be user/root-owned and not writable by unrelated
// users except sticky directories, such as a system-owned temporary root.
fn ancestors_safe(path:&std::path::Path)->Result<(),VaultError>{
    use std::fs;
    if !path.is_absolute(){return Err(VaultError::Invalid)}
    let ancestors:Vec<_>=path.ancestors().filter(|p|p.is_absolute()).collect();
    for ancestor in ancestors.into_iter().rev(){
        let meta=fs::symlink_metadata(ancestor).map_err(|_|VaultError::Unavailable)?;
        if !meta.is_dir()||!regular(&meta){return Err(VaultError::Invalid)}
        #[cfg(unix)]{
            use std::os::unix::fs::MetadataExt;
            let mode=meta.mode();
            if !(meta.uid()==0||meta.uid()==euid())||(mode&0o022!=0&&mode&0o1000==0){return Err(VaultError::Invalid)}
        }
    }
    Ok(())
}
fn checked_parent(marker:&std::path::Path,create_leaf:bool)->Result<(),VaultError>{
    use std::fs;
    if !valid_marker_path(marker){return Err(VaultError::Invalid)}
    let parent=marker.parent().ok_or(VaultError::Invalid)?;
    let ancestor=parent.parent().ok_or(VaultError::Invalid)?;
    ancestors_safe(ancestor)?;
    match fs::symlink_metadata(parent){
        Ok(_)=>{},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound&&create_leaf=>{
            // One private leaf only; the verified ancestor already exists.
            let mut builder=fs::DirBuilder::new();
            #[cfg(unix)]{use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
            match builder.create(parent){
                Ok(())=>{},
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},
                Err(_)=>return Err(VaultError::Unavailable),
            }
        },
        Err(_)=>return Err(VaultError::Unavailable)
    }
    ancestors_safe(parent)?;
    let meta=fs::symlink_metadata(parent).map_err(|_|VaultError::Unavailable)?;
    if !meta.is_dir()||!regular(&meta)||!private_owner(parent,&meta,true){return Err(VaultError::Invalid)}
    Ok(())
}
/// Explicit Remember only: the trusted app-local root can be absent on a
/// fresh installation. Create just that one missing directory under an
/// already validated OS data parent, then the existing gate creates its leaf.
/// Never walk or recursively create missing ancestors. No vault read here.
pub fn prepare_remember_root(marker:&std::path::Path)->Result<(),VaultError>{
    use std::fs;
    if !valid_marker_path(marker){return Err(VaultError::Invalid)}
    let leaf=marker.parent().ok_or(VaultError::Invalid)?;
    if leaf.file_name().and_then(|x|x.to_str())!=Some("desktop-session-vault"){
        // Existing tests/older trusted direct marker path retain one-leaf behavior.
        return Ok(())
    }
    let root=leaf.parent().ok_or(VaultError::Invalid)?;
    let parent=root.parent().ok_or(VaultError::Invalid)?;
    ancestors_safe(parent)?;
    match fs::symlink_metadata(root){
        Ok(_)=>{},
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{
            let mut builder=fs::DirBuilder::new();
            #[cfg(unix)]{use std::os::unix::fs::DirBuilderExt;builder.mode(0o700);}
            match builder.create(root){
                Ok(())=>{},
                Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},
                Err(_)=>return Err(VaultError::Unavailable),
            }
        },
        Err(_)=>return Err(VaultError::Unavailable),
    }
    ancestors_safe(root)?;
    let meta=fs::symlink_metadata(root).map_err(|_|VaultError::Unavailable)?;
    if !meta.is_dir()||!regular(&meta)||!private_owner(root,&meta,true){return Err(VaultError::Invalid)}
    Ok(())
}
fn no_follow(options:&mut std::fs::OpenOptions){
    #[cfg(target_os="linux")]{use std::os::unix::fs::OpenOptionsExt;options.custom_flags(0x20000);}
    #[cfg(target_os="macos")]{use std::os::unix::fs::OpenOptionsExt;options.custom_flags(0x100);}
    #[cfg(windows)]{use std::os::windows::fs::OpenOptionsExt;options.custom_flags(0x00200000);}
}
/// Side-effect-free hint for a previously enabled resume preference.
/// No directory/lock creation, credential read or authentication.
pub fn saved_resume_marker(marker:&std::path::Path)->bool{
    adapter_supported()&&checked_parent(marker,false).is_ok()
        &&owned_marker(marker,&[ALLOW,DENY]).ok().flatten().is_some_and(|v|v==ALLOW)
}

#[cfg(windows)]
mod windows_owner{
    // Exact path-owner check using fixed Win32 metadata calls. Accept the
    // current token user SID (or that token's default owner, e.g. elevated
    // administrator). This does not enumerate credentials or alter ACLs.
    use std::{ffi::c_void,os::windows::ffi::OsStrExt,path::Path,ptr::null_mut};
    type Handle=*mut c_void;
    #[link(name="kernel32")]
    extern "system"{
        fn GetCurrentProcess()->Handle;
        fn CloseHandle(handle:Handle)->i32;
        fn LocalFree(mem:Handle)->Handle;
    }
    #[link(name="advapi32")]
    extern "system"{
        fn OpenProcessToken(process:Handle,desired_access:u32,token:*mut Handle)->i32;
        fn GetTokenInformation(token:Handle,class:u32,information:*mut c_void,length:u32,needed:*mut u32)->i32;
        fn GetNamedSecurityInfoW(name:*mut u16,object_type:u32,security_info:u32,owner:*mut Handle,
            group:*mut Handle,dacl:*mut Handle,sacl:*mut Handle,descriptor:*mut Handle)->u32;
        fn EqualSid(a:Handle,b:Handle)->i32;
    }
    struct Token(Handle);
    impl Drop for Token{fn drop(&mut self){if !self.0.is_null(){unsafe{CloseHandle(self.0)};}}}
    struct Descriptor(Handle);
    impl Drop for Descriptor{fn drop(&mut self){if !self.0.is_null(){unsafe{LocalFree(self.0)};}}}
    fn token_sid_matches(token:Handle,class:u32,expected:Handle)->bool{
        let mut needed=0u32;
        unsafe{GetTokenInformation(token,class,null_mut(),0,&mut needed)};
        if (needed as usize)<std::mem::size_of::<Handle>()||needed>65536{return false}
        let word=std::mem::size_of::<usize>();
        let mut words=vec![0usize;(needed as usize).div_ceil(word)];
        let mut returned=0u32;
        if unsafe{GetTokenInformation(token,class,words.as_mut_ptr().cast(),needed,&mut returned)}==0
            ||returned>needed||(returned as usize)<std::mem::size_of::<Handle>(){return false}
        // Both TOKEN_USER (SID_AND_ATTRIBUTES) and TOKEN_OWNER begin with
        // one aligned PSID. Keep the backing buffer alive through EqualSid.
        let sid=unsafe{words.as_ptr().cast::<Handle>().read()};
        !sid.is_null()&&unsafe{EqualSid(expected,sid)}!=0
    }
    pub fn belongs_to_current_token(path:&Path)->bool{
        let mut wide:Vec<u16>=path.as_os_str().encode_wide().collect();
        if wide.contains(&0){return false}wide.push(0);
        let mut owner=null_mut();let mut desc=Descriptor(null_mut());
        // SE_FILE_OBJECT=1, OWNER_SECURITY_INFORMATION=1.
        if unsafe{GetNamedSecurityInfoW(wide.as_mut_ptr(),1,1,&mut owner,null_mut(),null_mut(),null_mut(),&mut desc.0)}!=0
            ||owner.is_null()||desc.0.is_null(){return false}
        let mut token=Token(null_mut());
        // TOKEN_QUERY=0x0008; TokenUser=1, TokenOwner=4.
        if unsafe{OpenProcessToken(GetCurrentProcess(),0x0008,&mut token.0)}==0||token.0.is_null(){return false}
        token_sid_matches(token.0,1,owner)||token_sid_matches(token.0,4,owner)
    }
}

/// Marker is only a nonsecret opt-in/deny flag, not proof of authentication.
/// No caller-chosen path: the caller supplies only the native app-local
/// `MARKER_NAME` generated by trusted Rust, never by WebView.
pub struct GateLease {
    marker:std::path::PathBuf,
    _lock:std::fs::File,
}
fn owned_marker(path:&std::path::Path,expected:&[&[u8]])->Result<Option<Vec<u8>>,VaultError>{
    use std::{fs,io::Read};
    let before=match fs::symlink_metadata(path){
        Ok(m) if m.is_file()&&regular(&m)&&private_owner(path,&m,false)=>m,
        Ok(_)=>return Err(VaultError::Invalid),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err(VaultError::Unavailable),
    };
    if before.len()>128{return Err(VaultError::Invalid)}
    let mut options=fs::OpenOptions::new();options.read(true);no_follow(&mut options);
    let f=options.open(path).map_err(|_|VaultError::Unavailable)?;
    let after=f.metadata().map_err(|_|VaultError::Unavailable)?;
    if !after.is_file()||!regular(&after)||!private_owner(path,&after,false)||after.len()!=before.len(){return Err(VaultError::Invalid)}
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt;
        if before.dev()!=after.dev()||before.ino()!=after.ino(){return Err(VaultError::Invalid)}
    }
    let mut bytes=Vec::new();f.take(128).read_to_end(&mut bytes).map_err(|_|VaultError::Unavailable)?;
    if expected.iter().any(|v|*v==bytes.as_slice()){Ok(Some(bytes))}else{Err(VaultError::Invalid)}
}
impl GateLease{
    pub fn acquire(marker:&std::path::Path)->Result<Self,VaultError>{
        use std::{fs::OpenOptions,io::{Read,Write,Seek,SeekFrom}};
        if !adapter_supported(){return Err(VaultError::Unavailable)}
        checked_parent(marker,true)?;
        let parent=marker.parent().ok_or(VaultError::Invalid)?;
        let lock_path=parent.join(LOCK_NAME);
        let mut opts=OpenOptions::new();opts.read(true).write(true).create_new(true);no_follow(&mut opts);
        #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        let mut lock=match opts.open(&lock_path){
            Ok(mut f)=>{f.write_all(LOCK_MAGIC).map_err(|_|VaultError::Unavailable)?;f.sync_all().map_err(|_|VaultError::Unavailable)?;f},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{
                owned_marker(&lock_path,&[LOCK_MAGIC])?.ok_or(VaultError::Unavailable)?;
                {let mut existing=OpenOptions::new();existing.read(true).write(true);no_follow(&mut existing);existing.open(&lock_path).map_err(|_|VaultError::Unavailable)?}
            }
            Err(_)=>return Err(VaultError::Unavailable),
        };
        let lock_meta=lock.metadata().map_err(|_|VaultError::Unavailable)?;
        if !lock_meta.is_file()||!regular(&lock_meta)||!private_owner(&lock_path,&lock_meta,false){return Err(VaultError::Invalid)}
        checked_parent(marker,false)?;
        lock.try_lock().map_err(|_|VaultError::Unavailable)?;
        lock.seek(SeekFrom::Start(0)).map_err(|_|VaultError::Unavailable)?;
        let mut found=Vec::new();(&mut lock).take(128).read_to_end(&mut found).map_err(|_|VaultError::Unavailable)?;
        if found!=LOCK_MAGIC{return Err(VaultError::Invalid)}
        let _=owned_marker(marker,&[ALLOW,DENY])?;
        Ok(Self{marker:marker.to_owned(),_lock:lock})
    }
    pub fn allowed(&self)->Result<bool,VaultError>{
        Ok(owned_marker(&self.marker,&[ALLOW,DENY])?.is_some_and(|v|v==ALLOW))
    }
    fn set(&self,allow:bool)->Result<(),VaultError>{
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
        use std::{fs::{self,OpenOptions},io::Write};
        checked_parent(&self.marker,false)?;
        let parent=self.marker.parent().ok_or(VaultError::Invalid)?;
        let value=if allow{ALLOW}else{DENY};
        if owned_marker(&self.marker,&[ALLOW,DENY])?.is_some_and(|v|v==value){return Ok(())}
        let mut random=[0u8;12];getrandom::fill(&mut random).map_err(|_|VaultError::Unavailable)?;
        let temp=parent.join(format!(".pidailey-native-session-resume-{}.tmp",URL_SAFE_NO_PAD.encode(random)));
        let mut opts=OpenOptions::new();opts.write(true).create_new(true);no_follow(&mut opts);
        #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        let mut f=opts.open(&temp).map_err(|_|VaultError::Unavailable)?;
        let result=(||{
            f.write_all(value).map_err(|_|VaultError::Unavailable)?;
            f.sync_all().map_err(|_|VaultError::Unavailable)?;drop(f);
            checked_parent(&self.marker,false)?;
            let _=owned_marker(&self.marker,&[ALLOW,DENY])?;
            fs::rename(&temp,&self.marker).map_err(|_|VaultError::Unavailable)?;
            #[cfg(unix)]fs::File::open(parent).and_then(|d|d.sync_all()).map_err(|_|VaultError::Unavailable)?;
            if owned_marker(&self.marker,&[ALLOW,DENY])?.is_some_and(|v|v==value){Ok(())}else{Err(VaultError::Unavailable)}
        })();
        if result.is_err(){let _=fs::remove_file(&temp);}
        result
    }
    fn remember_with(&self,store:&impl Store,bearer:&str,account_id:&str,revision:u64,expires_at:u64,now:u64)->Result<(),VaultError>{
        // Deny first: a partially written or unreadable store never activates.
        self.set(false)?;
        if let Err(error)=save_with(store,bearer,account_id,revision,expires_at,now){
            let _=forget_with(store);return Err(error)
        }
        if let Err(error)=self.set(true){let _=self.set(false);let _=forget_with(store);return Err(error)}
        Ok(())
    }
    #[cfg(test)]
    fn restore_with(&self,store:&impl Store,now:u64)->Result<Option<SavedSession>,VaultError>{
        if !self.allowed()?{return Ok(None)}
        match load_with(store,now){
            Ok(Some(saved))=>Ok(Some(saved)),
            Ok(None)=>{self.set(false)?;Ok(None)},
            Err(VaultError::Invalid)=>{self.forget_using(store)?;Err(VaultError::Invalid)},
            Err(error)=>Err(error), // locked/unavailable: no fallback, retry by explicit user action
        }
    }
    fn forget_using(&self,store:&impl Store)->Result<(),VaultError>{
        // Both operations attempted even if one fails, while holding the gate.
        // If deny succeeds, a locked OS entry cannot authorize a future restore.
        let deny=self.set(false);
        let clear=forget_with(store);
        deny.and(clear)
    }
    pub fn remember(&self,bearer:&str,account_id:&str,revision:u64,expires_at:u64,now:u64)->Result<(),VaultError>{
        self.remember_with(&OsStore,bearer,account_id,revision,expires_at,now)
    }
    /// Reading encrypted credential metadata is not authentication. Do not
    /// require a synchronized device clock. The caller must verify the exact
    /// identity, revision and expiry against the live TLS backend before use.
    pub fn restore_for_verification(&self)->Result<Option<SavedSession>,VaultError>{
        if !self.allowed()?{return Ok(None)}
        match OsStore.read(){
            Ok(Some(data))=>match decode_for_verification(&data){
                Ok(saved)=>Ok(Some(saved)),
                Err(error)=>{self.forget_using(&OsStore)?;Err(error)},
            },
            Ok(None)=>{self.set(false)?;Ok(None)},
            Err(error)=>Err(error),
        }
    }
    pub fn forget(&self)->Result<(),VaultError>{self.forget_using(&OsStore)}
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{KEY, USER, WIRE_LEN, VaultError};
    use std::{ptr::null_mut, slice};
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{CredDeleteW, CredFree, CredReadW, CredWriteW,
            CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC},
    };
    use zeroize::{Zeroize, Zeroizing};
    fn wide(value: &str) -> Vec<u16> { value.encode_utf16().chain(std::iter::once(0)).collect() }
    pub fn write(data: &mut [u8]) -> Result<(), VaultError> {
        if data.len() != WIRE_LEN { return Err(VaultError::Invalid) }
        let mut target = wide(KEY);
        let mut username = wide(USER);
        let credential = CREDENTIALW {
            Flags: 0, Type: CRED_TYPE_GENERIC, TargetName: target.as_mut_ptr(), Comment: null_mut(),
            LastWritten: Default::default(), CredentialBlobSize: data.len() as u32, CredentialBlob: data.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE, AttributeCount: 0, Attributes: null_mut(),
            TargetAlias: null_mut(), UserName: username.as_mut_ptr(),
        };
        if unsafe { CredWriteW(&credential, 0) } == 0 { Err(VaultError::Unavailable) } else { Ok(()) }
    }
    pub fn read() -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        let target = wide(KEY);
        let mut raw = null_mut();
        if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) } == 0 {
            return if unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(None) } else { Err(VaultError::Unavailable) };
        }
        if raw.is_null() { return Err(VaultError::Unavailable) }
        let result = unsafe {
            let len = (*raw).CredentialBlobSize as usize;
            let ptr = (*raw).CredentialBlob;
            // CredRead returns one allocated CREDENTIAL block; free it on every path.
            if len != WIRE_LEN || ptr.is_null() {
                Err(VaultError::Invalid)
            } else {
                let source = slice::from_raw_parts_mut(ptr, len);
                let secret = Zeroizing::new(source.to_vec());
                source.zeroize();
                Ok(Some(secret))
            }
        };
        unsafe { CredFree(raw.cast()) };
        result
    }
    pub fn delete() -> Result<(), VaultError> {
        let target = wide(KEY);
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0
            || unsafe { GetLastError() } == ERROR_NOT_FOUND { Ok(()) }
        else { Err(VaultError::Unavailable) }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
mod platform {
    use super::{KEY, USER, WIRE_LEN, VaultError};
    use zeroize::Zeroizing;
    // Direct concrete credential factory, not the keyring default (which can
    // silently choose a mock store when compile features are incomplete).
    fn entry() -> Result<keyring::Entry, VaultError> {
        #[cfg(target_os = "macos")]
        let builder = keyring::macos::default_credential_builder();
        #[cfg(target_os = "linux")]
        let builder = keyring::secret_service::default_credential_builder();
        let credential = builder.build(None, KEY, USER).map_err(|_| VaultError::Unavailable)?;
        Ok(keyring::Entry::new_with_credential(credential))
    }
    pub fn write(data: &mut [u8]) -> Result<(), VaultError> {
        if data.len() != WIRE_LEN { return Err(VaultError::Invalid) }
        entry()?.set_secret(data).map_err(|_| VaultError::Unavailable)
    }
    pub fn read() -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        match entry()?.get_secret() {
            Ok(data) => {
                let data = Zeroizing::new(data);
                if data.len() != WIRE_LEN { Err(VaultError::Invalid) } else { Ok(Some(data)) }
            },
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(VaultError::Unavailable),
        }
    }
    pub fn delete() -> Result<(), VaultError> {
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(VaultError::Unavailable),
        }
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
mod platform {
    use super::VaultError;
    use zeroize::Zeroizing;
    pub fn write(_: &mut [u8]) -> Result<(), VaultError> { Err(VaultError::Unavailable) }
    pub fn read() -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> { Err(VaultError::Unavailable) }
    pub fn delete() -> Result<(), VaultError> { Err(VaultError::Unavailable) }
}


#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD,Engine};
    use std::cell::{Cell,RefCell};
    #[derive(Default)]
    struct MemoryStore { data:RefCell<Option<Vec<u8>>>, reads:Cell<usize>, writes:Cell<usize>, deletes:Cell<usize>,
        locked_read:Cell<bool>, locked_write:Cell<bool>, locked_delete:Cell<bool>, mismatch:Cell<bool> }
    impl Store for MemoryStore{
        fn write(&self,data:&mut [u8])->Result<(),VaultError>{
            self.writes.set(self.writes.get()+1);if self.locked_write.get(){return Err(VaultError::Unavailable)}
            let mut copy=data.to_vec();if self.mismatch.get(){copy[0]=2}
            *self.data.borrow_mut()=Some(copy);Ok(())
        }
        fn read(&self)->Result<Option<Zeroizing<Vec<u8>>>,VaultError>{
            self.reads.set(self.reads.get()+1);if self.locked_read.get(){return Err(VaultError::Unavailable)}
            Ok(self.data.borrow().as_ref().map(|x|Zeroizing::new(x.clone())))
        }
        fn delete(&self)->Result<(),VaultError>{
            self.deletes.set(self.deletes.get()+1);if self.locked_delete.get(){return Err(VaultError::Unavailable)}
            *self.data.borrow_mut()=None;Ok(())
        }
    }
    fn bearer()->String{URL_SAFE_NO_PAD.encode([0xA5u8;32])}
    fn account()->String{URL_SAFE_NO_PAD.encode([0x17u8;16])}
    fn temp_gate()->(std::path::PathBuf,std::path::PathBuf){
        let mut random=[0u8;12];getrandom::fill(&mut random).unwrap();
        let root=std::env::temp_dir().canonicalize().unwrap().join(format!("pidailey-native-vault-fixture-{}",URL_SAFE_NO_PAD.encode(random)));
        let marker=root.join(MARKER_NAME);(root,marker)
    }
    #[test]fn fixed_wire_only_native_session_identity_revision_expiry(){
        let b=bearer();let a=account();let wire=encode(&b,&a,42,1600,1000).unwrap();
        assert_eq!(wire.len(),WIRE_LEN);let got=decode(&wire,1000).unwrap();
        assert_eq!(got.bearer.as_str(),b.as_str());assert_eq!(got.account_id,a);
        assert_eq!(got.revision,42);assert_eq!(got.expires_at,1600);
        assert!(decode(&wire,1600).is_err());assert!(decode_for_verification(&wire).is_ok());assert!(decode(&wire[..WIRE_LEN-1],1000).is_err());
        let mut invalid=wire;invalid[0]=0;assert!(decode(&invalid,1000).is_err());
    }
    #[test]fn invalid_token_account_revision_expiry_and_noncanonical_bits_rejected(){
        let b=bearer();let a=account();
        assert!(encode("owner-token",&a,1,1100,1000).is_err());
        assert!(encode(&b,"email@example.test",1,1100,1000).is_err());
        assert!(encode(&b,&a,0,1100,1000).is_err());
        assert!(encode(&b,&a,MAX_REVISION+1,1100,1000).is_err());
        assert!(encode(&b,&a,1,1000+MAX_LIFETIME+1,1000).is_err());
        let mut bad=b;bad.pop();bad.push('B');assert!(encode(&bad,&a,1,1100,1000).is_err());
    }
    #[test]fn default_deny_never_reads_vault_explicit_opt_in_exact_readback_and_expiry_clear(){
        let (root,path)=temp_gate();let store=MemoryStore::default();
        let gate=GateLease::acquire(&path).unwrap();
        assert!(!gate.allowed().unwrap());assert!(gate.restore_with(&store,1000).unwrap().is_none());
        assert_eq!(store.reads.get(),0);assert!(GateLease::acquire(&path).is_err());
        gate.remember_with(&store,&bearer(),&account(),8,1200,1000).unwrap();
        assert!(gate.allowed().unwrap());let saved=gate.restore_with(&store,1100).unwrap().unwrap();
        assert_eq!(saved.revision,8);assert_eq!(saved.expires_at,1200);
        assert!(gate.restore_with(&store,1200).is_err());assert!(!gate.allowed().unwrap());assert!(store.data.borrow().is_none());
        drop(gate);std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn locked_store_or_mismatched_readback_never_enables_consent(){
        let(root,path)=temp_gate();let store=MemoryStore::default();let gate=GateLease::acquire(&path).unwrap();
        store.locked_write.set(true);assert!(gate.remember_with(&store,&bearer(),&account(),1,1100,1000).is_err());assert!(!gate.allowed().unwrap());
        store.locked_write.set(false);store.mismatch.set(true);
        assert!(gate.remember_with(&store,&bearer(),&account(),1,1100,1000).is_err());assert!(!gate.allowed().unwrap());assert!(store.data.borrow().is_none());
        store.mismatch.set(false);gate.remember_with(&store,&bearer(),&account(),1,1100,1000).unwrap();
        store.locked_read.set(true);assert!(gate.restore_with(&store,1000).is_err());
        // Retain consent on transient lock, but never return authority.
        assert!(gate.allowed().unwrap());store.locked_read.set(false);
        drop(gate);std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn forget_disables_future_restore_even_if_os_delete_fails(){
        let(root,path)=temp_gate();let store=MemoryStore::default();let gate=GateLease::acquire(&path).unwrap();
        gate.remember_with(&store,&bearer(),&account(),1,1100,1000).unwrap();store.locked_delete.set(true);
        assert!(gate.forget_using(&store).is_err());assert!(!gate.allowed().unwrap());assert!(store.data.borrow().is_some());
        let reads=store.reads.get();assert!(gate.restore_with(&store,1000).unwrap().is_none());assert_eq!(store.reads.get(),reads);
        store.locked_delete.set(false);gate.forget_using(&store).unwrap();assert!(store.data.borrow().is_none());
        drop(gate);let later=GateLease::acquire(&path).unwrap();assert!(!later.allowed().unwrap());drop(later);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn resume_hint_never_creates_parent_lock_or_reads_store(){
        let(root,path)=temp_gate();
        assert!(!saved_resume_marker(&path));assert!(!root.exists());
        let gate=GateLease::acquire(&path).unwrap();gate.set(true).unwrap();
        assert!(saved_resume_marker(&path));drop(gate);
        let lock=root.join(LOCK_NAME);std::fs::remove_file(&lock).unwrap();
        assert!(saved_resume_marker(&path));assert!(!lock.exists());
        std::fs::remove_file(&path).unwrap();
        assert!(!saved_resume_marker(&path));assert!(!lock.exists());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn missing_ancestor_is_never_created_recursively(){
        let(root,_)=temp_gate();
        let marker=root.join("missing").join(MARKER_NAME);
        assert!(GateLease::acquire(&marker).is_err());assert!(!root.exists());
    }
    #[test]fn explicit_remember_can_create_fresh_app_root_but_not_ancestors(){
        let(root,_)=temp_gate();
        let marker=root.join("desktop-session-vault").join(MARKER_NAME);
        assert!(!saved_resume_marker(&marker));assert!(!root.exists());
        assert!(GateLease::acquire(&marker).is_err());assert!(!root.exists());
        let too_deep=root.join("missing-app").join("desktop-session-vault").join(MARKER_NAME);
        assert!(prepare_remember_root(&too_deep).is_err());assert!(!root.exists());
        prepare_remember_root(&marker).unwrap();assert!(root.is_dir());
        assert!(!marker.parent().unwrap().exists());
        let gate=GateLease::acquire(&marker).unwrap();gate.set(true).unwrap();drop(gate);
        assert!(saved_resume_marker(&marker));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]fn symlink_ancestor_or_leaf_and_unsafe_owner_mode_are_refused(){
        use std::os::unix::fs::{symlink,PermissionsExt};
        let(root,_)=temp_gate();std::fs::create_dir(&root).unwrap();
        let real=root.join("real");std::fs::create_dir(&real).unwrap();
        let alias=root.join("alias");symlink(&real,&alias).unwrap();
        let through_alias=alias.join("missing").join(MARKER_NAME);
        assert!(!saved_resume_marker(&through_alias));assert!(GateLease::acquire(&through_alias).is_err());
        assert!(!real.join("missing").exists());assert!(GateLease::acquire(&alias.join(MARKER_NAME)).is_err());
        std::fs::set_permissions(&real,std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(GateLease::acquire(&real.join(MARKER_NAME)).is_err());assert!(!real.join(LOCK_NAME).exists());
        std::fs::set_permissions(&real,std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]fn foreign_nonsecret_marker_is_never_overwritten(){
        let(root,path)=temp_gate();std::fs::create_dir_all(&root).unwrap();std::fs::write(&path,b"foreign").unwrap();
        assert!(GateLease::acquire(&path).is_err());assert_eq!(std::fs::read(&path).unwrap(),b"foreign");
        std::fs::remove_dir_all(root).unwrap();
    }
}
