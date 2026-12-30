//! Explicit local SDK detection/version and opt-in public package comparison.
use std::{io::{self,Read},path::Path,process::{ChildStdout,Command,Stdio},sync::{Arc,Mutex},time::{Duration,Instant}};
const PROBE_LIMIT:usize=512;
const PROBE_TIMEOUT:Duration=Duration::from_secs(4);
const PYPI_URL:&str="https://pypi.org/pypi/pidailey/json";
const PYPI_LIMIT:u64=1024*1024;

#[derive(Clone,Copy,Debug,Eq,Ord,PartialEq,PartialOrd)]
struct StableVersion(u32,u32,u32);
fn stable(s:&str)->Option<StableVersion>{
    if s.len()>32{return None}
    let mut parts=s.split('.');
    let mut next=||{let p=parts.next()?;if p.is_empty()||!p.bytes().all(|b|b.is_ascii_digit())||(p.len()>1&&p.starts_with('0')){return None}p.parse::<u32>().ok()};
    let version=StableVersion(next()?,next()?,next()?);
    if parts.next().is_some(){None}else{Some(version)}
}
fn safe_version(value:&str)->Option<String>{
    if value.is_empty()||value.len()>40{return None}
    if stable(value).is_some(){return Some(value.to_owned())}
    // Allow only known numeric prerelease/post/dev suffixes, not arbitrary text.
    for marker in ["rc","a","b",".post",".dev"] {
        if let Some((base,number))=value.split_once(marker) {
            if stable(base).is_some()&&!number.is_empty()&&number.len()<=9&&number.bytes().all(|b|b.is_ascii_digit()){
                return Some(value.to_owned())
            }
        }
    }
    None
}
fn parse_output(bytes:&[u8])->Option<String>{
    let text=std::str::from_utf8(bytes).ok()?.trim_end_matches(&['\r','\n'][..]);
    let version=text.strip_prefix("pidailey ")?;
    safe_version(version)
}

/// Inspect only a tightly bounded, nonblocking stdout pipe. Never print or
/// expose raw output to the desktop panel; a malformed local program fails closed.
#[cfg(unix)]
fn prepare_pipe(pipe:&ChildStdout)->io::Result<()>{
    use std::os::fd::AsRawFd;
    extern "C"{fn fcntl(fd:i32,cmd:i32,...)->i32;}
    const F_GETFL:i32=3;const F_SETFL:i32=4;
    #[cfg(target_os="linux")]const O_NONBLOCK:i32=0o4000;
    #[cfg(target_os="macos")]const O_NONBLOCK:i32=4;
    #[cfg(not(any(target_os="linux",target_os="macos")))]const O_NONBLOCK:i32=0;
    if O_NONBLOCK==0{return Err(io::Error::new(io::ErrorKind::Unsupported,"Probe unavailable"))}
    let fd=pipe.as_raw_fd();let flags=unsafe{fcntl(fd,F_GETFL)};
    if flags<0{return Err(io::Error::last_os_error())}
    if unsafe{fcntl(fd,F_SETFL,flags|O_NONBLOCK)}<0{return Err(io::Error::last_os_error())}Ok(())
}
#[cfg(windows)] fn prepare_pipe(_:&ChildStdout)->io::Result<()>{Ok(())}
#[cfg(not(any(unix,windows)))] fn prepare_pipe(_:&ChildStdout)->io::Result<()>{Err(io::Error::new(io::ErrorKind::Unsupported,"Probe unavailable"))}

#[cfg(windows)]
fn read_available(pipe:&mut ChildStdout,buf:&mut[u8])->io::Result<usize>{
    use std::{ffi::c_void,os::windows::io::AsRawHandle,ptr};
    #[link(name="kernel32")]extern "system"{
        fn PeekNamedPipe(pipe:*mut c_void,buffer:*mut c_void,size:u32,read:*mut u32,available:*mut u32,left:*mut u32)->i32;
    }
    let mut available=0u32;
    if unsafe{PeekNamedPipe(pipe.as_raw_handle().cast(),ptr::null_mut(),0,ptr::null_mut(),&mut available,ptr::null_mut())}==0{
        let err=io::Error::last_os_error();
        if err.raw_os_error()==Some(109){return Ok(0)}return Err(err)
    }
    if available==0{return Ok(0)}
    let n=buf.len().min(available as usize);
    pipe.read(&mut buf[..n])
}
#[cfg(unix)]
fn read_available(pipe:&mut ChildStdout,buf:&mut[u8])->io::Result<usize>{
    match pipe.read(buf){Err(e)if matches!(e.kind(),io::ErrorKind::WouldBlock|io::ErrorKind::Interrupted)=>Ok(0),r=>r}
}
#[cfg(not(any(unix,windows)))]
fn read_available(_:&mut ChildStdout,_:&mut[u8])->io::Result<usize>{Err(io::Error::new(io::ErrorKind::Unsupported,"Probe unavailable"))}

fn probe(exe:&Path)->io::Result<String>{
    let start=Instant::now();
    let mut cmd=Command::new(exe);
    // Absolute validated local entry point, fixed local version operation only.
    // Exclude inherited SDK telemetry/session/Python injection variables.
    cmd.arg("version").env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(path)=std::env::var_os("PATH") {
        if let Ok(safe)=std::env::join_paths(std::env::split_paths(&path).filter(|p|p.is_absolute())) { cmd.env("PATH",safe); }
    }
    for key in ["SYSTEMROOT","WINDIR","HOME","USERPROFILE","HOMEDRIVE","HOMEPATH","APPDATA","LOCALAPPDATA","TEMP","TMP","TMPDIR","LANG","LC_ALL"] {
        if let Some(value)=std::env::var_os(key){cmd.env(key,value);}
    }
    if let Some(home)=std::env::var_os(if cfg!(windows){"USERPROFILE"}else{"HOME"}).map(std::path::PathBuf::from).filter(|p|p.is_absolute()&&p.is_dir()){cmd.current_dir(home);}
    #[cfg(windows)]{use std::os::windows::process::CommandExt;cmd.creation_flags(0x0800_0000);}
    let mut child=cmd.spawn()?;
    let result=(||->io::Result<String>{
        let mut pipe=child.stdout.take().ok_or_else(||io::Error::new(io::ErrorKind::Other,"Probe stdout unavailable"))?;
        prepare_pipe(&pipe)?;
        let mut output=Vec::with_capacity(PROBE_LIMIT);let mut buf=[0u8;128];
        loop {
            if start.elapsed()>=PROBE_TIMEOUT{return Err(io::Error::new(io::ErrorKind::TimedOut,"SDK version probe timed out"))}
            let n=read_available(&mut pipe,&mut buf)?;
            if output.len()+n>PROBE_LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidData,"Invalid SDK version output"))}
            output.extend_from_slice(&buf[..n]);
            if let Some(status)=child.try_wait()? {
                if !status.success(){return Err(io::Error::new(io::ErrorKind::Other,"SDK version check failed"))}
                // The child may have exited between the first nonblocking read
                // and try_wait. Drain only currently available bytes once more.
                let tail=read_available(&mut pipe,&mut buf)?;
                if output.len()+tail>PROBE_LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidData,"Invalid SDK version output"))}
                output.extend_from_slice(&buf[..tail]);
                if n==0&&tail==0{return parse_output(&output).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"Unrecognized SDK version"))}
            }
            if n==0{std::thread::sleep(Duration::from_millis(20))}
        }
    })();
    if result.is_err(){let _=child.kill();let _=child.wait();}
    result
}
fn latest()->io::Result<String>{
    let client=reqwest::blocking::Client::builder().timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3)).redirect(reqwest::redirect::Policy::none()).build()
        .map_err(|_|io::Error::new(io::ErrorKind::Other,"Package check unavailable"))?;
    let response=client.get(PYPI_URL).header("Accept","application/json").send()
        .map_err(|_|io::Error::new(io::ErrorKind::Other,"Package check failed"))?;
    if !response.status().is_success()||response.content_length().is_some_and(|n|n>PYPI_LIMIT){
        return Err(io::Error::new(io::ErrorKind::InvalidData,"Package metadata unavailable"))
    }
    let mut data=Vec::new();response.take(PYPI_LIMIT+1).read_to_end(&mut data)?;
    if data.len() as u64>PYPI_LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidData,"Package metadata too large"))}
    let doc:serde_json::Value=serde_json::from_slice(&data).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"Invalid package metadata"))?;
    if doc.pointer("/info/name").and_then(|v|v.as_str())!=Some("pidailey"){return Err(io::Error::new(io::ErrorKind::InvalidData,"Unexpected package"))}
    doc.pointer("/info/version").and_then(|v|v.as_str()).and_then(safe_version)
        .ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"Invalid package version"))
}

#[derive(Default)]struct State{detected:Option<bool>,installed:Option<String>,latest:Option<String>,busy:bool,notice:&'static str}
#[derive(Clone,Default)]pub struct SdkManager{state:Arc<Mutex<State>>}
impl SdkManager{
    // Native manager opening / explicit detect only; no Python process/network.
    pub fn detect(&self){
        if let Ok(mut s)=self.state.lock(){if !s.busy{s.detected=Some(crate::terminal::installed_sdk_path().is_some());s.installed=None;s.notice="";}}
    }
    pub fn summary(&self)->String{
        let Ok(s)=self.state.lock()else{return "SDK manager unavailable".into()};
        let detect=match s.detected{None=>"Not checked",Some(true)=>"Local executable found",Some(false)=>"Not on app PATH; install separately or update PATH and restart"};
        let installed=s.installed.as_deref().unwrap_or("Not checked");
        let latest=s.latest.as_deref().unwrap_or("Not checked");
        let comparison=match(s.installed.as_deref().and_then(stable),s.latest.as_deref().and_then(stable)){
            (Some(a),Some(b))if a==b=>"Versions match",
            (Some(a),Some(b))if a<b=>"A newer stable release is listed; update manually if desired",
            (Some(_),Some(_))=>"Installed stable version is newer than the public listing",
            _=>"Stable numeric comparison unavailable",
        };
        format!("{detect}\nInstalled: {installed}\nPyPI: {latest}\n{comparison}\n{}",if s.busy{"Checking…"}else{s.notice}).trim_end().to_owned()
    }
    pub fn check_version(&self,done:impl FnOnce()+Send+'static)->bool{self.check(false,done)}
    pub fn check_latest(&self,done:impl FnOnce()+Send+'static)->bool{self.check(true,done)}
    fn check(&self,public:bool,done:impl FnOnce()+Send+'static)->bool{
        {let Ok(mut s)=self.state.lock()else{return false};if s.busy{return false}s.busy=true;s.notice="";}
        let state=self.state.clone();
        let thread=std::thread::Builder::new().name("pidailey-sdk-check".into()).spawn(move||{
            if public {
                let result=latest();
                if let Ok(mut s)=state.lock(){match result{Ok(v)=>s.latest=Some(v),Err(_)=>{s.latest=None;s.notice="Public package check unavailable";}}s.busy=false;}
            }else{
                let path=crate::terminal::installed_sdk_path();let result=path.as_deref().and_then(|p|probe(p).ok());
                if let Ok(mut s)=state.lock(){s.detected=Some(path.is_some());s.installed=result;if s.installed.is_none(){s.notice="SDK version could not be verified";}s.busy=false;}
            }
            done();
        });
        if thread.is_err(){if let Ok(mut s)=self.state.lock(){s.busy=false;s.notice="Could not start SDK check";}return false}true
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn exact_version_protocol_rejects_extra_or_sensitive_output(){
        assert_eq!(parse_output(b"pidailey 2.1.0\r\n").as_deref(),Some("2.1.0"));
        for value in [b"token=secret\n".as_slice(),b"pidailey 2.1.0\nother",b"pidailey (source checkout)",b"pidailey 2.1.0/evil",b"pidailey <script>",b"pidailey 123abcsecret"]{assert!(parse_output(value).is_none())}
    }
    #[test]fn only_stable_numeric_comparisons(){
        assert!(stable("2.1.0")>stable("1.9.9"));assert!(stable("2.01.0").is_none());
        assert!(stable("2.1.0rc1").is_none());assert_eq!(stable("2.1.0"),Some(StableVersion(2,1,0)));
    }
}
