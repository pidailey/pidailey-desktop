//! Notification-only device checkpoint; OS credential store only.
//! Never persist web session credentials, event history, or raw secrets to files.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use zeroize::Zeroizing;

const KEY: &str = "dev.pidailey.desktop.notification-device.v1";
const USER: &str = "notification-only";
const VERSION: u8 = 1;
const BEARER_LEN: usize = 43;
const WIRE_LEN: usize = 1 + 8 + 8 + BEARER_LEN;
const MAX_CURSOR: u64 = 9_007_199_254_740_991;
const MAX_LIFETIME: i64 = 86_400;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaultError { Unavailable, Invalid }

/// Intentionally no Clone, Debug, Serialize or display implementation.
pub struct SavedPair {
    pub bearer: Zeroizing<String>,
    pub cursor: u64,
    pub expires_at: i64,
}

fn valid_bearer(bearer: &str) -> bool {
    if bearer.len() != BEARER_LEN || !bearer.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return false;
    }
    // Decoder rejects noncanonical trailing bits; never retain decoded bearer.
    URL_SAFE_NO_PAD.decode(bearer).map(Zeroizing::new).is_ok_and(|raw| raw.len() == 32)
}
fn valid_lifetime(expires_at: i64, now: i64) -> bool {
    expires_at.checked_sub(now).is_some_and(|left| left > 0 && left <= MAX_LIFETIME)
}
fn encode(bearer: &str, cursor: u64, expires_at: i64, now: i64) -> Result<Zeroizing<Vec<u8>>, VaultError> {
    if !valid_bearer(bearer) || cursor > MAX_CURSOR || !valid_lifetime(expires_at, now) {
        return Err(VaultError::Invalid);
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(WIRE_LEN));
    bytes.push(VERSION);
    bytes.extend_from_slice(&expires_at.to_be_bytes());
    bytes.extend_from_slice(&cursor.to_be_bytes());
    bytes.extend_from_slice(bearer.as_bytes());
    Ok(bytes)
}
fn decode(bytes: &[u8], now: i64) -> Result<SavedPair, VaultError> {
    if bytes.len()!=WIRE_LEN || bytes[0]!=VERSION { return Err(VaultError::Invalid) }
    let expires_at = i64::from_be_bytes(bytes[1..9].try_into().map_err(|_| VaultError::Invalid)?);
    let cursor = u64::from_be_bytes(bytes[9..17].try_into().map_err(|_| VaultError::Invalid)?);
    let bearer = std::str::from_utf8(&bytes[17..]).map_err(|_| VaultError::Invalid)?;
    if !valid_bearer(bearer) || cursor > MAX_CURSOR || !valid_lifetime(expires_at, now) {
        return Err(VaultError::Invalid);
    }
    Ok(SavedPair { bearer: Zeroizing::new(bearer.to_owned()), cursor, expires_at })
}

pub fn save(bearer: &str, cursor: u64, expires_at: i64, now: i64) -> Result<(), VaultError> {
    let mut data = encode(bearer, cursor, expires_at, now)?;
    platform::write(&mut data)
}
pub fn load(now: i64) -> Result<Option<SavedPair>, VaultError> {
    let Some(data) = platform::read()? else { return Ok(None) };
    decode(&data, now).map(Some)
}
/// Delete only the one app-owned notification entry. No credential enumeration.
pub fn forget() -> Result<(), VaultError> { platform::delete() }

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


// Non-secret durable opt-in gate. A valid marker alone never starts a request:
// the user must explicitly Resume, and the OS vault plus live server grant
// must also succeed. Lock lifetime prevents two remembered workers from
// racing the same saved cursor. Memory-only pairing does not use this file.
const MARKER_NAME: &str = "desktop-notification-resume.v1";
const LOCK_NAME: &str = "desktop-notification-resume.lock.v1";
const ALLOW: &[u8] = b"Pidailey notification resume v1\nallow\n";
const DENY: &[u8] = b"Pidailey notification resume v1\ndeny\n";
const LOCK_MAGIC: &[u8] = b"Pidailey notification vault lock v1\n";

pub struct GateLease {
    marker: std::path::PathBuf,
    _lock: std::fs::File,
}
fn owned_marker(path: &std::path::Path, expected: &[&[u8]]) -> Result<Option<Vec<u8>>, VaultError> {
    use std::{fs, io::Read};
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && !m.file_type().is_symlink() => {},
        Ok(_) => return Err(VaultError::Invalid),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(VaultError::Unavailable),
    }
    let f=fs::File::open(path).map_err(|_|VaultError::Unavailable)?;
    if !f.metadata().map_err(|_|VaultError::Unavailable)?.is_file() { return Err(VaultError::Invalid) }
    let mut bytes=Vec::new();
    f.take(128).read_to_end(&mut bytes).map_err(|_|VaultError::Unavailable)?;
    if expected.iter().any(|x| *x == bytes.as_slice()) { Ok(Some(bytes)) }
    else { Err(VaultError::Invalid) }
}
impl GateLease {
    pub fn acquire(marker: &std::path::Path) -> Result<Self, VaultError> {
        use std::{fs::{self, OpenOptions}, io::{Read, Write, Seek, SeekFrom}};
        if marker.file_name().and_then(|x|x.to_str())!=Some(MARKER_NAME) { return Err(VaultError::Invalid) }
        let parent=marker.parent().ok_or(VaultError::Invalid)?;
        fs::create_dir_all(parent).map_err(|_|VaultError::Unavailable)?;
        let meta=fs::symlink_metadata(parent).map_err(|_|VaultError::Unavailable)?;
        if !meta.is_dir()||meta.file_type().is_symlink(){return Err(VaultError::Invalid)}
        let lock_path=parent.join(LOCK_NAME);
        let mut opts=OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; opts.mode(0o600); }
        let mut lock=match opts.open(&lock_path) {
            Ok(mut f)=>{f.write_all(LOCK_MAGIC).map_err(|_|VaultError::Unavailable)?;f.sync_all().map_err(|_|VaultError::Unavailable)?;f},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{
                owned_marker(&lock_path,&[LOCK_MAGIC])?.ok_or(VaultError::Unavailable)?;
                OpenOptions::new().read(true).write(true).open(&lock_path).map_err(|_|VaultError::Unavailable)?
            },
            Err(_)=>return Err(VaultError::Unavailable),
        };
        lock.try_lock().map_err(|_|VaultError::Unavailable)?;
        lock.seek(SeekFrom::Start(0)).map_err(|_|VaultError::Unavailable)?;
        let mut found=Vec::new();
        (&mut lock).take(128).read_to_end(&mut found).map_err(|_|VaultError::Unavailable)?;
        if found!=LOCK_MAGIC {return Err(VaultError::Invalid)}
        let _=owned_marker(marker,&[ALLOW,DENY])?;
        Ok(Self{marker:marker.to_owned(),_lock:lock})
    }
    pub fn allowed(&self)->bool {
        owned_marker(&self.marker,&[ALLOW,DENY]).ok().flatten().is_some_and(|v|v==ALLOW)
    }
    pub fn set(&self,allow:bool)->Result<(),VaultError>{
        use std::{fs::{self,OpenOptions},io::Write};
        let parent=self.marker.parent().ok_or(VaultError::Invalid)?;
        let value=if allow{ALLOW}else{DENY};
        if owned_marker(&self.marker,&[ALLOW,DENY])?.is_some_and(|v|v==value){return Ok(())}
        let mut random=[0u8;12];getrandom::fill(&mut random).map_err(|_|VaultError::Unavailable)?;
        let suffix=URL_SAFE_NO_PAD.encode(random);
        let temp=parent.join(format!(".pidailey-notification-resume-{suffix}.tmp"));
        let mut opts=OpenOptions::new();opts.write(true).create_new(true);
        #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
        let mut f=opts.open(&temp).map_err(|_|VaultError::Unavailable)?;
        let result=(||{
            f.write_all(value).map_err(|_|VaultError::Unavailable)?;
            f.sync_all().map_err(|_|VaultError::Unavailable)?;
            drop(f);
            // Reject foreign/symlink targets again immediately before replacement.
            let _=owned_marker(&self.marker,&[ALLOW,DENY])?;
            fs::rename(&temp,&self.marker).map_err(|_|VaultError::Unavailable)?;
            #[cfg(unix)] fs::File::open(parent).and_then(|d|d.sync_all()).map_err(|_|VaultError::Unavailable)?;
            if owned_marker(&self.marker,&[ALLOW,DENY])?.is_some_and(|v|v==value){Ok(())}else{Err(VaultError::Unavailable)}
        })();
        if result.is_err(){let _=fs::remove_file(&temp);}
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bearer() -> String { URL_SAFE_NO_PAD.encode([0xA5u8; 32]) }
    #[test]
    fn exact_fixed_wire_roundtrip_without_any_login_or_event_fields() {
        let b = bearer();
        let data = encode(&b, 42, 1001, 1000).unwrap();
        assert_eq!(data.len(), WIRE_LEN);
        let got = decode(&data, 1000).unwrap();
        assert_eq!(got.bearer.as_str(), b.as_str());
        assert_eq!(got.cursor, 42);
        assert_eq!(got.expires_at, 1001);
    }
    #[test]
    fn invalid_or_expired_checkpoints_fail_closed() {
        let b = bearer();
        assert!(encode(&b, MAX_CURSOR + 1, 1001, 1000).is_err());
        assert!(encode(&b, 0, 1000, 1000).is_err());
        assert!(encode(&b, 0, 1000 + MAX_LIFETIME + 1, 1000).is_err());
        assert!(encode("short", 0, 1001, 1000).is_err());
        let mut data = encode(&b, 1, 1001, 1000).unwrap();
        assert!(decode(&data, 1001).is_err());
        assert!(decode(&data[..WIRE_LEN-1], 1000).is_err());
        data[0] = 2;
        assert!(decode(&data, 1000).is_err());
    }
    fn marker_fixture()->(std::path::PathBuf,std::path::PathBuf){
        let mut random=[0u8;12];getrandom::fill(&mut random).unwrap();
        let root=std::env::temp_dir().join(format!("pidailey-vault-synthetic-{}",URL_SAFE_NO_PAD.encode(random)));
        let marker=root.join(MARKER_NAME);(root,marker)
    }
    #[test]
    fn gate_defaults_deny_and_serializes_saved_workers(){
        let (root,marker)=marker_fixture();
        let lease=GateLease::acquire(&marker).unwrap();
        assert!(!lease.allowed());
        assert!(GateLease::acquire(&marker).is_err());
        lease.set(true).unwrap();assert!(lease.allowed());
        lease.set(false).unwrap();assert!(!lease.allowed());
        drop(lease);
        let lease=GateLease::acquire(&marker).unwrap();assert!(!lease.allowed());drop(lease);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn foreign_marker_is_not_overwritten(){
        let (root,marker)=marker_fixture();std::fs::create_dir_all(&root).unwrap();
        std::fs::write(&marker,b"foreign").unwrap();
        assert!(GateLease::acquire(&marker).is_err());
        assert_eq!(std::fs::read(&marker).unwrap(),b"foreign");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn invalid_base64_and_extra_bytes_are_rejected() {
        let mut data = encode(&bearer(), 1, 1002, 1000).unwrap();
        data[WIRE_LEN-1] = b'=';
        assert!(decode(&data, 1000).is_err());
        data.push(0);
        assert!(decode(&data, 1000).is_err());
    }
}
