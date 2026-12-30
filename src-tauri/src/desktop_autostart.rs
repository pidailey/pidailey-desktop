//! Per-user, explicit opt-in startup registration. No machine-wide changes.
use std::{env, io, path::{Path, PathBuf}};
const ARG: &str = "--autostart";
pub fn is_autostart_launch() -> bool {
    let mut args = env::args_os().skip(1);
    args.next().is_some_and(|v| v == ARG) && args.next().is_none()
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Registration { NotRegistered, Registered, Conflict, Unsupported, Unavailable }
impl Registration {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotRegistered => "Not registered (off)",
            Self::Registered => "Registered for a future login; OS startup settings still apply",
            Self::Conflict => "Different or old startup registration exists; not changed",
            Self::Unsupported => "Startup registration is unsupported for this package or location",
            Self::Unavailable => "Startup registration could not be read or changed",
        }
    }
}
fn app_executable() -> io::Result<PathBuf> {
    let path = env::current_exe()?.canonicalize()?;
    if !path.is_absolute() || !path.is_file() { return Err(io::Error::new(io::ErrorKind::Unsupported, "Installed executable unavailable")); }
    // AppImage mounts and translocation paths are temporary. Never trust a replacement executable from environment.
    let text = path.to_string_lossy();
    if text.starts_with("/tmp/.mount_") || text.contains("/AppTranslocation/") {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "Install the app in a stable location"));
    }
    Ok(path)
}
fn error_state(error:&io::Error)->Registration {
    if error.kind()==io::ErrorKind::Unsupported {Registration::Unsupported}else{Registration::Unavailable}
}
pub fn status()->Registration {
    let exe=match app_executable(){Ok(p)=>p,Err(e)=>return error_state(&e)};
    platform::status(&exe).unwrap_or_else(|e|error_state(&e))
}
/// Only explicit native settings action invokes this. No launch now.
pub fn set_registered(enabled:bool)->Registration {
    let exe=match app_executable(){Ok(p)=>p,Err(e)=>return error_state(&e)};
    platform::set(&exe,enabled).unwrap_or_else(|e|error_state(&e))
}
#[cfg(windows)]
mod platform {
    use super::*;
    use std::{ffi::c_void,os::windows::ffi::OsStrExt,ptr};
    const VALUE:&str="Pidailey Desktop";
    const KEY:&str="Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const HKCU:*mut c_void=0x80000001u32 as i32 as isize as *mut c_void;
    const QUERY:u32=1;const SET:u32=2;const REG_SZ:u32=1;
    const MISSING:i32=2;const MORE_DATA:i32=234;const NO_PACKAGE:i32=15700;
    #[link(name="kernel32")] extern "system" {fn GetCurrentPackageFullName(length:*mut u32,name:*mut u16)->i32;}
    #[link(name="advapi32")] extern "system" {
        fn RegOpenKeyExW(key:*mut c_void,sub:*const u16,reserved:u32,access:u32,result:*mut *mut c_void)->i32;
        fn RegCloseKey(key:*mut c_void)->i32;
        fn RegQueryValueExW(key:*mut c_void,name:*const u16,reserved:*mut u32,kind:*mut u32,data:*mut u8,bytes:*mut u32)->i32;
        fn RegSetValueExW(key:*mut c_void,name:*const u16,reserved:u32,kind:u32,data:*const u8,bytes:u32)->i32;
        fn RegDeleteValueW(key:*mut c_void,name:*const u16)->i32;
    }
    fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
    fn supported()->bool{
        let mut length=0;
        // Packaged installs require an OS StartupTask; unknown identity fails closed.
        unsafe{GetCurrentPackageFullName(&mut length,ptr::null_mut())==NO_PACKAGE}
    }
    struct Key(*mut c_void);
    impl Drop for Key{fn drop(&mut self){unsafe{RegCloseKey(self.0);}}}
    fn open(access:u32)->io::Result<Option<Key>>{
        let mut key=ptr::null_mut();let sub=wide(KEY);
        let code=unsafe{RegOpenKeyExW(HKCU,sub.as_ptr(),0,access,&mut key)};
        match code{0=>Ok(Some(Key(key))),MISSING=>Ok(None),n=>Err(io::Error::from_raw_os_error(n))}
    }
    fn expected(exe:&Path)->io::Result<Vec<u16>>{
        // Convert canonical verbatim drive path to ordinary Win32 path for Run.
        let p=exe.as_os_str().encode_wide().collect::<Vec<_>>();
        let prefix:Vec<u16>=r"\\?\".encode_utf16().collect();
        let unc:Vec<u16>=r"UNC\".encode_utf16().collect();
        let p=if p.starts_with(&prefix){let remainder=&p[prefix.len()..];
            if remainder.starts_with(&unc){let mut s=vec![92,92];s.extend_from_slice(&remainder[unc.len()..]);s}else{remainder.to_vec()}
        }else{p};
        if !exe.is_absolute()||p.contains(&0)||p.contains(&34)||p.len()>230||p.get(1)!=Some(&58)||p.get(2)!=Some(&92){
            return Err(io::Error::new(io::ErrorKind::Unsupported,"Unsupported startup path"))
        }
        let mut out=vec![34];out.extend_from_slice(&p);out.push(34);out.extend(" --autostart".encode_utf16());out.push(0);Ok(out)
    }
    fn read(k:&Key,expected:&[u16])->io::Result<Registration>{
        let name=wide(VALUE);let mut kind=0;let mut data=[0u16;1024];let mut bytes=(data.len()*2) as u32;
        let code=unsafe{RegQueryValueExW(k.0,name.as_ptr(),ptr::null_mut(),&mut kind,data.as_mut_ptr().cast(),&mut bytes)};
        match code{MISSING=>Ok(Registration::NotRegistered),MORE_DATA=>Ok(Registration::Conflict),
            0=>Ok(if kind==REG_SZ&&bytes%2==0&&bytes as usize<=data.len()*2&& &data[..bytes as usize/2]==expected{Registration::Registered}else{Registration::Conflict}),
            n=>Err(io::Error::from_raw_os_error(n))}
    }
    pub fn status(exe:&Path)->io::Result<Registration>{
        if !supported(){return Ok(Registration::Unsupported)}
        let expected=expected(exe)?;
        match open(QUERY)?{Some(k)=>read(&k,&expected),None=>Ok(Registration::NotRegistered)}
    }
    pub fn set(exe:&Path,enabled:bool)->io::Result<Registration>{
        if !supported(){return Ok(Registration::Unsupported)}
        let expected=expected(exe)?;
        // Existing conventional HKCU Run key only; never write StartupApproved or other keys.
        let Some(k)=open(QUERY|SET)? else{return Ok(Registration::Unavailable)};
        let old=read(&k,&expected)?;let name=wide(VALUE);
        if read(&k,&expected)?!=old{return Ok(Registration::Conflict)}
        let result=match(enabled,old){
            (true,Registration::NotRegistered)=>unsafe{RegSetValueExW(k.0,name.as_ptr(),0,REG_SZ,expected.as_ptr().cast(),(expected.len()*2) as u32)},
            (false,Registration::Registered)=>unsafe{RegDeleteValueW(k.0,name.as_ptr())},
            _=>return Ok(old),
        };
        if result!=0{return Err(io::Error::from_raw_os_error(result))}
        read(&k,&expected) // verify; no blind retry or policy override.
    }
}
#[cfg(any(target_os="macos",target_os="linux"))]
mod file_registration {
    use super::*;
    use std::{fs,io::{Read,Write},os::unix::fs::{OpenOptionsExt,MetadataExt}};
    #[cfg(target_os="linux")]const NOFOLLOW:i32=0o400000;
    #[cfg(target_os="macos")]const NOFOLLOW:i32=0x100;
    pub(super) fn inspect(path:&Path,expected:&[u8])->io::Result<Registration>{
        let meta=match fs::symlink_metadata(path){Ok(m)=>m,Err(e)if e.kind()==io::ErrorKind::NotFound=>return Ok(Registration::NotRegistered),Err(e)=>return Err(e)};
        if !meta.file_type().is_file()||meta.len()>8192{return Ok(Registration::Conflict)}
        let file=match fs::OpenOptions::new().read(true).custom_flags(NOFOLLOW).open(path){Ok(f)=>f,Err(_)=>return Ok(Registration::Conflict)};
        let actual=file.metadata()?;extern "C"{fn geteuid()->u32;}
        if !actual.is_file()||actual.uid()!=unsafe{geteuid()}||actual.dev()!=meta.dev()||actual.ino()!=meta.ino(){return Ok(Registration::Conflict)}
        let mut bytes=Vec::new();file.take(8193).read_to_end(&mut bytes)?;
        Ok(if bytes==expected{Registration::Registered}else{Registration::Conflict})
    }
    pub(super) fn set(path:&Path,expected:&[u8],enabled:bool)->io::Result<Registration>{
        let before=inspect(path,expected)?;
        match(enabled,before){
            (true,Registration::NotRegistered)=>{
                let dir=path.parent().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"Startup directory unavailable"))?;
                fs::create_dir_all(dir)?;
                let mut nonce=[0u8;12];getrandom::fill(&mut nonce).map_err(|_|io::Error::new(io::ErrorKind::Other,"Temporary file unavailable"))?;
                let suffix:String=nonce.iter().map(|n|format!("{n:02x}")).collect();
                let tmp=dir.join(format!(".pidailey-startup-{suffix}.tmp"));
                let file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
                let result=(||->io::Result<()>{let mut file=file;file.write_all(expected)?;file.sync_all()?;
                    // Atomic creation, never replace an intervening record.
                    fs::hard_link(&tmp,path)})();
                let _=fs::remove_file(&tmp);
                if let Err(e)=result{if e.kind()!=io::ErrorKind::AlreadyExists{return Err(e)}}
            }
            (false,Registration::Registered)=>{
                if inspect(path,expected)?!=Registration::Registered{return Ok(Registration::Conflict)}
                fs::remove_file(path)?;
            }
            _=>return Ok(before),
        }inspect(path,expected)
    }
}
#[cfg(any(target_os="macos",target_os="linux"))]
fn user_home()->io::Result<PathBuf>{
    use std::os::unix::fs::MetadataExt;
    extern "C"{fn geteuid()->u32;}
    let uid=unsafe{geteuid()};if uid==0{return Err(io::Error::new(io::ErrorKind::Unsupported,"Elevated startup registration is unsupported"))}
    let home=env::var_os("HOME").map(PathBuf::from).filter(|p|p.is_absolute()&&p.is_dir()).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"User home unavailable"))?;
    let meta=std::fs::symlink_metadata(&home)?;if !meta.is_dir()||meta.uid()!=uid||home.canonicalize()?!=home{return Err(io::Error::new(io::ErrorKind::Unsupported,"User home ownership unavailable"))}Ok(home)
}
#[cfg(any(target_os="macos",target_os="linux"))]
fn trusted_parent(dir:&Path)->io::Result<()>{
    use std::{path::Component,os::unix::fs::MetadataExt};
    extern "C"{fn geteuid()->u32;}
    let home=user_home()?;let uid=unsafe{geteuid()};
    let rel=dir.strip_prefix(&home).map_err(|_|io::Error::new(io::ErrorKind::Unsupported,"Startup folder outside owned home"))?;
    let mut current=home;for part in rel.components(){let Component::Normal(name)=part else{return Err(io::Error::new(io::ErrorKind::Unsupported,"Invalid startup folder"))};current.push(name);
        match std::fs::symlink_metadata(&current){Ok(m)if m.is_dir()&&m.uid()==uid=>{},Err(e)if e.kind()==io::ErrorKind::NotFound=>{},_=>return Err(io::Error::new(io::ErrorKind::Unsupported,"Startup folder is linked or unowned"))}
    }Ok(())
}
#[cfg(target_os="macos")]
mod platform {
    use super::*;
    fn record(exe:&Path)->io::Result<(PathBuf,Vec<u8>)>{
        match std::fs::symlink_metadata("/Library/LaunchAgents/dev.pidailey.desktop.login.plist"){Err(e)if e.kind()==io::ErrorKind::NotFound=>{},_=>return Err(io::Error::new(io::ErrorKind::Unsupported,"System startup record exists or cannot be inspected"))}
        let path=user_home()?.join("Library/LaunchAgents/dev.pidailey.desktop.login.plist");
        trusted_parent(path.parent().unwrap())?;
        let exe=exe.to_str().filter(|s|!s.chars().any(char::is_control)).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"Unsupported startup path"))?;
        let text=exe.replace('&',"&amp;").replace('<',"&lt;").replace('>',"&gt;").replace('"',"&quot;").replace('\'',"&apos;");
        let data=format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>dev.pidailey.desktop.login</string><key>ProgramArguments</key><array><string>{text}</string><string>--autostart</string></array><key>RunAtLoad</key><true/></dict></plist>\n");
        Ok((path,data.into_bytes()))
    }
    pub fn status(exe:&Path)->io::Result<Registration>{let(p,d)=record(exe)?;file_registration::inspect(&p,&d)}
    pub fn set(exe:&Path,enabled:bool)->io::Result<Registration>{let(p,d)=record(exe)?;let parent=p.parent().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"Startup folder unavailable"))?;trusted_parent(parent)?;if enabled{std::fs::create_dir_all(parent)?;trusted_parent(parent)?;}file_registration::set(&p,&d,enabled)}
}
#[cfg(target_os="linux")]
mod platform {
    use super::*;
    fn record(exe:&Path)->io::Result<(PathBuf,Vec<u8>)>{
        let config=env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p|p.is_absolute()).unwrap_or(user_home()?.join(".config"));
        let system=env::var_os("XDG_CONFIG_DIRS").filter(|v|!v.is_empty()).unwrap_or_else(||"/etc/xdg".into());
        let dirs:Vec<_>=env::split_paths(&system).take(33).collect();
        if dirs.len()>32{return Err(io::Error::new(io::ErrorKind::Unsupported,"Too many system startup folders"))}
        for dir in dirs.into_iter().filter(|p|p.is_absolute()){
            match std::fs::symlink_metadata(dir.join("autostart/dev.pidailey.desktop.desktop")){Err(e)if e.kind()==io::ErrorKind::NotFound=>{},_=>return Err(io::Error::new(io::ErrorKind::Unsupported,"System startup record exists or cannot be inspected"))}
        }
        let path=config.join("autostart/dev.pidailey.desktop.desktop");
        trusted_parent(path.parent().unwrap())?;
        // Exec is not shell syntax. Fail closed on expansion/escaping characters.
        let text=exe.to_str().filter(|s|!s.chars().any(|c|c.is_control()||matches!(c,'%'|'\\'|'"'|'$')||c as u32==96))
            .ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"Unsupported startup path"))?;
        let data=format!("[Desktop Entry]\nType=Application\nName=Pidailey Desktop\nExec=\"{text}\" --autostart\nTerminal=false\nX-Pidailey-Desktop=true\n");
        Ok((path,data.into_bytes()))
    }
    pub fn status(exe:&Path)->io::Result<Registration>{let(p,d)=record(exe)?;file_registration::inspect(&p,&d)}
    pub fn set(exe:&Path,enabled:bool)->io::Result<Registration>{let(p,d)=record(exe)?;let parent=p.parent().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"Startup folder unavailable"))?;trusted_parent(parent)?;if enabled{std::fs::create_dir_all(parent)?;trusted_parent(parent)?;}file_registration::set(&p,&d,enabled)}
}
#[cfg(not(any(target_os="windows",target_os="macos",target_os="linux")))]
mod platform {
    use super::*;
    pub fn status(_:&Path)->io::Result<Registration>{Ok(Registration::Unsupported)}
    pub fn set(_:&Path,_:bool)->io::Result<Registration>{Ok(Registration::Unsupported)}
}
#[cfg(all(test,unix))]
mod tests{
    use super::*;
    #[test] fn only_owned_existing_records_can_be_removed(){
        let mut nonce=[0u8;12];getrandom::fill(&mut nonce).unwrap();
        let name:String=nonce.iter().map(|n|format!("{n:02x}")).collect();
        let dir=env::temp_dir().join(format!("pidailey-startup-test-{name}"));
        std::fs::create_dir(&dir).unwrap();let p=dir.join("record");let owned=b"test-owned";
        assert_eq!(file_registration::inspect(&p,owned).unwrap(),Registration::NotRegistered);
        assert_eq!(file_registration::set(&p,owned,true).unwrap(),Registration::Registered);
        assert_eq!(file_registration::set(&p,owned,false).unwrap(),Registration::NotRegistered);
        std::fs::write(&p,b"foreign").unwrap();
        for enabled in [true,false]{assert_eq!(file_registration::set(&p,owned,enabled).unwrap(),Registration::Conflict)}
        assert_eq!(std::fs::read(&p).unwrap(),b"foreign");
        std::fs::remove_file(&p).unwrap();std::os::unix::fs::symlink(dir.join("missing"),&p).unwrap();
        assert_eq!(file_registration::set(&p,owned,true).unwrap(),Registration::Conflict);
        assert!(std::fs::symlink_metadata(&p).unwrap().file_type().is_symlink());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
