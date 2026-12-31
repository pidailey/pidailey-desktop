//! Tiny nonsecret preferences. No writes until explicit native settings action.
use serde::{Deserialize,Serialize};
use std::{fs,io::{self,Read,Write},path::{Path,PathBuf},sync::{Arc,Mutex}};
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Record { version:u8, resource_saving:bool, high_contrast:bool }
impl Default for Record {fn default()->Self{Self{version:1,resource_saving:false,high_contrast:false}}}
fn read(path:&Path)->io::Result<Option<Record>> {
    let meta=match fs::symlink_metadata(path){
        Ok(m)=>m,Err(e)if e.kind()==io::ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(e)};
    if !meta.file_type().is_file()||meta.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"Unrecognized preferences"))}
    let mut raw=Vec::new();fs::File::open(path)?.take(1025).read_to_end(&mut raw)?;
    let rec:Record=serde_json::from_slice(&raw).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"Unrecognized preferences"))?;
    if rec.version!=1{return Err(io::Error::new(io::ErrorKind::InvalidData,"Unsupported preferences version"))}
    Ok(Some(rec))
}
fn write(path:&Path,old:Option<Record>,next:Record)->io::Result<()>{
    if read(path)?!=old{return Err(io::Error::new(io::ErrorKind::AlreadyExists,"Preferences changed concurrently"))}
    let dir=path.parent().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"Preferences unavailable"))?;
    fs::create_dir_all(dir)?;
    let mut nonce=[0u8;12];getrandom::fill(&mut nonce).map_err(|_|io::Error::new(io::ErrorKind::Other,"Temporary file unavailable"))?;
    let suffix:String=nonce.iter().map(|n|format!("{n:02x}")).collect();
    let tmp=dir.join(format!(".desktop-preferences-{suffix}.tmp"));
    let mut opts=fs::OpenOptions::new();opts.write(true).create_new(true);
    #[cfg(unix)] {use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
    let file=opts.open(&tmp)?;
    let result=(||->io::Result<()>{
        let bytes=serde_json::to_vec(&next).map_err(|_|io::Error::new(io::ErrorKind::InvalidData,"Preferences serialization failed"))?;
        let mut file=file;file.write_all(&bytes)?;file.sync_all()?;drop(file);
        if read(path)?!=old{return Err(io::Error::new(io::ErrorKind::AlreadyExists,"Preferences changed concurrently"))}
        if old.is_none(){fs::hard_link(&tmp,path)?}else{fs::rename(&tmp,path)?}
        if read(path)?!=Some(next){return Err(io::Error::new(io::ErrorKind::Other,"Preferences readback failed"))}
        Ok(())
    })();
    let _=fs::remove_file(&tmp);
    result
}
/// Rendering is managed by the platform WebView. We report its policy, not
/// a GPU detection result, and do not override engine arguments or OS policy.
fn hardware_acceleration_summary() -> &'static str {
    if cfg!(target_os = "windows") {
        "Hardware acceleration: Automatic (default; uses GPU where supported) · Actual GPU activity not measured"
    } else {
        "Hardware acceleration: System-managed (platform default) · Actual GPU activity not measured"
    }
}
struct State { value:Record, stored:Option<Record>, writable:bool, notice:&'static str }
#[derive(Clone)]
pub struct Preferences { path:Option<PathBuf>, state:Arc<Mutex<State>> }
impl Preferences {
    pub fn load(config_dir:Option<PathBuf>)->Self{
        let path=config_dir.filter(|p|p.is_absolute()).map(|p|p.join("desktop-preferences.v1.json"));
        let stored=path.as_deref().map(read);
        let (record,writable,notice)=match stored {
            Some(Ok(record))=>(record,true,""),
            _=>(None,false,"Preferences unavailable; defaults preserved."),
        };
        Self{path,state:Arc::new(Mutex::new(State{value:record.unwrap_or_default(),stored:record,writable,notice}))}
    }
    pub fn resource_saving(&self)->bool{self.state.lock().map(|s|s.value.resource_saving).unwrap_or(false)}
    pub fn high_contrast(&self)->bool{self.state.lock().map(|s|s.value.high_contrast).unwrap_or(false)}
    pub fn summary(&self)->String{
        let Ok(s)=self.state.lock()else{return "Preferences unavailable".into()};
        let activity=if s.value.resource_saving{"Resource saving (foreground checks less often)"}else{"Standard (foreground checks only)"};
        let appearance=if s.value.high_contrast{"High contrast local panels"}else{"OLED black local panels"};
        format!("Activity: {activity}\nAppearance: {appearance}\n{}\n{}",hardware_acceleration_summary(),s.notice).trim_end().to_owned()
    }
    pub fn local_preview_summary(&self)->String{
        let Ok(s)=self.state.lock()else{return "Preferences unavailable".into()};
        let appearance=if s.value.high_contrast{"High contrast settings panel"}else{"OLED black settings panel"};
        format!("Appearance: {appearance}\n{}\nBackground website monitoring: not started in this profile.\n{}",hardware_acceleration_summary(),s.notice).trim_end().to_owned()
    }
    pub fn set_resource_saving(&self,enabled:bool)->bool{self.set(|v|v.resource_saving=enabled)}
    pub fn set_high_contrast(&self,enabled:bool)->bool{self.set(|v|v.high_contrast=enabled)}
    fn set(&self,apply:impl FnOnce(&mut Record))->bool{
        let Ok(mut s)=self.state.lock()else{return false};
        if !s.writable{return false}
        let mut next=s.value;apply(&mut next);
        if next==s.value{return true}
        let Some(path)=self.path.as_deref()else{return false};
        if write(path,s.stored,next).is_err(){s.notice="Preference was not saved; previous setting kept.";return false}
        s.value=next;s.stored=Some(next);s.notice="";true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn hardware_acceleration_reports_policy_without_writing_or_detecting(){
        let mut nonce=[0u8;12];getrandom::fill(&mut nonce).unwrap();
        let name:String=nonce.iter().map(|v|format!("{v:02x}")).collect();
        let dir=std::env::temp_dir().join(format!("pidailey-hardware-test-{name}"));
        fs::create_dir(&dir).unwrap();
        let prefs=Preferences::load(Some(dir.clone()));
        let summary=prefs.summary();
        assert!(summary.contains("Actual GPU activity not measured"));
        let local=prefs.local_preview_summary();
        assert!(local.contains("Background website monitoring: not started"));
        assert!(local.contains("Actual GPU activity not measured"));
        if cfg!(target_os = "windows") {
            assert!(summary.contains("Hardware acceleration: Automatic (default; uses GPU where supported)"));
        } else {
            assert!(summary.contains("Hardware acceleration: System-managed (platform default)"));
        }
        assert!(!dir.join("desktop-preferences.v1.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test] fn preferences_default_and_reversible_local_updates(){
        let mut nonce=[0u8;12];getrandom::fill(&mut nonce).unwrap();
        let name:String=nonce.iter().map(|v|format!("{v:02x}")).collect();
        let dir=std::env::temp_dir().join(format!("pidailey-prefs-test-{name}"));
        fs::create_dir(&dir).unwrap();let prefs=Preferences::load(Some(dir.clone()));
        assert!(!prefs.resource_saving());assert!(!prefs.high_contrast());assert!(!dir.join("desktop-preferences.v1.json").exists());
        assert!(prefs.set_resource_saving(true));assert!(prefs.set_high_contrast(true));
        let loaded=Preferences::load(Some(dir.clone()));assert!(loaded.resource_saving());assert!(loaded.high_contrast());
        assert!(loaded.set_resource_saving(false));assert!(!loaded.resource_saving());
        fs::write(dir.join("desktop-preferences.v1.json"),b"foreign").unwrap();
        let bad=Preferences::load(Some(dir.clone()));assert!(!bad.set_high_contrast(true));
        assert_eq!(fs::read(dir.join("desktop-preferences.v1.json")).unwrap(),b"foreign");
        fs::remove_dir_all(dir).unwrap();
    }
}
