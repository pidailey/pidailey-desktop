//! Native shell-only recovery. No URLs, web routes, tokens, credentials,
//! account metadata, or run data are ever accepted by this state format.
use crate::{main_window::MainWindow, shell_policy::Service};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU64, Ordering}},
    thread,
    time::{Duration, Instant},
};
use tauri::{Manager, PhysicalPosition, PhysicalSize};

const FILE_LIMIT: u64 = 4096;
const QUIET: Duration = Duration::from_millis(450);
const FLUSH_LIMIT: Duration = Duration::from_millis(300);
const FILENAME: &str = "window-v1.json";
const MAX_DIMENSION: u32 = 8192;
const MAX_COORD: i32 = 1_000_000;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum SavedService { Workflow, Console }
impl From<Service> for SavedService {
    fn from(service: Service) -> Self {
        match service { Service::Workflow => Self::Workflow, Service::Console => Self::Console }
    }
}
impl From<SavedService> for Service {
    fn from(service: SavedService) -> Self {
        match service { SavedService::Workflow => Self::Workflow, SavedService::Console => Self::Console }
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Normal {
    // Position is the monitor-relative desktop's physical outer top-left;
    // dimensions are logical client size, allowing mixed-DPI restoration.
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}
impl Normal {
    fn valid(self) -> bool {
        (-MAX_COORD..=MAX_COORD).contains(&self.x) &&
        (-MAX_COORD..=MAX_COORD).contains(&self.y) &&
        (320..=MAX_DIMENSION).contains(&self.width) &&
        (240..=MAX_DIMENSION).contains(&self.height)
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    version: u8,
    service: SavedService,
    normal: Option<Normal>,
    maximized: bool,
}
impl Default for Snapshot {
    fn default() -> Self {
        Self { version: 1, service: SavedService::Workflow, normal: None, maximized: false }
    }
}
fn decode(bytes: &[u8]) -> Option<Snapshot> {
    if bytes.len() as u64 > FILE_LIMIT { return None; }
    let state: Snapshot = serde_json::from_slice(bytes).ok()?;
    (state.version == 1 && state.normal.map_or(true, Normal::valid)).then_some(state)
}
fn load(path: &Path) -> Option<Snapshot> {
    // Check regular files and length before open. Never follow a state-file
    // symlink or parse a device, FIFO, directory or oversized file.
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > FILE_LIMIT { return None; }
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(FILE_LIMIT + 1).read_to_end(&mut bytes).ok()?;
    decode(&bytes)
}

fn save(path: &Path, state: Snapshot) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(&state).map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
    if bytes.len() as u64 > FILE_LIMIT {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "shell state too large"));
    }
    let Some(dir) = path.parent() else {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "shell directory unavailable"));
    };
    fs::create_dir_all(dir)?;
    let metadata = fs::symlink_metadata(dir)?;
    if !metadata.file_type().is_dir() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "shell directory unavailable"));
    }
    // Exclusive file owned by this write; atomic rename replaces the fixed
    // target only after the complete, flushed JSON is ready. No credentials.
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let temp = dir.join(format!(".window-{}-{}-{}.tmp", std::process::id(), stamp, SERIAL.fetch_add(1, Ordering::Relaxed)));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut output = options.open(&temp)?;
    let result = (|| {
        output.write_all(&bytes)?;
        output.sync_all()?;
        drop(output);
        fs::rename(&temp, path)
    })();
    if result.is_err() { let _ = fs::remove_file(&temp); }
    result
}

/// Physical monitor work area with an explicit DPI factor.
#[derive(Clone, Copy, Debug)]
struct WorkArea { x: i32, y: i32, w: u32, h: u32, scale: f64, primary: bool }
impl WorkArea {
    fn valid(self) -> bool {
        self.w > 0 && self.h > 0 && self.scale.is_finite() && (0.5..=8.0).contains(&self.scale)
    }
    fn contains(self, x: i32, y: i32) -> bool {
        let (x,y)=(i64::from(x),i64::from(y));
        x >= i64::from(self.x) && y >= i64::from(self.y)
            && x < i64::from(self.x) + i64::from(self.w)
            && y < i64::from(self.y) + i64::from(self.h)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Placement { x: i32, y: i32, width: u32, height: u32 }
fn scaled(logical: u32, scale: f64) -> u32 { (f64::from(logical)*scale).round().clamp(1.0, f64::from(u32::MAX)) as u32 }
fn fixed_i32(value: i64) -> i32 { value.clamp(i64::from(i32::MIN),i64::from(i32::MAX)) as i32 }

// Keep the outer decoration allowance inside the selected monitor work area.
// On extremely small work areas the OS may enforce a larger application
// minimum; anchor the titlebar at the work area origin rather than hide it.
fn placement(normal: Normal, areas: &[WorkArea], frame_logical: (u32, u32)) -> Option<Placement> {
    if !normal.valid() { return None; }
    let preferred = areas.iter().copied().filter(|area| area.valid())
        .find(|area| area.contains(normal.x, normal.y));
    let monitor = preferred.or_else(|| areas.iter().copied().filter(|a| a.valid()).find(|a|a.primary))
        .or_else(|| areas.iter().copied().find(|a|a.valid()))?;
    // Conservative native frame margin covers non-client decorations, menu
    // fallback, and scale changes. Do not subtract twice from the client size.
    let frame_w = scaled(frame_logical.0.max(20), monitor.scale);
    let frame_h = scaled(frame_logical.1.max(72), monitor.scale);
    let width = scaled(normal.width,monitor.scale).min(monitor.w.saturating_sub(frame_w).max(1));
    let height = scaled(normal.height,monitor.scale).min(monitor.h.saturating_sub(frame_h).max(1));
    let outer_w = width.saturating_add(frame_w).min(monitor.w);
    let outer_h = height.saturating_add(frame_h).min(monitor.h);
    let left = i64::from(monitor.x);
    let top = i64::from(monitor.y);
    let max_x = left + i64::from(monitor.w - outer_w);
    let max_y = top + i64::from(monitor.h - outer_h);
    let x = if preferred.is_some() { i64::from(normal.x).clamp(left,max_x) } else { left + i64::from((monitor.w - outer_w)/2) };
    let y = if preferred.is_some() { i64::from(normal.y).clamp(top,max_y) } else { top + i64::from((monitor.h - outer_h)/2) };
    Some(Placement { x: fixed_i32(x), y: fixed_i32(y), width, height })
}

struct Pending {
    snapshot: Snapshot,
    generation: u64,
    attempted: u64,
    due: Option<Instant>,
    stopped: bool,
    alive: bool,
}
struct Shared {
    pending: Mutex<Pending>,
    wake: Condvar,
    pending_maximize: AtomicBool,
}
#[derive(Clone)]
pub struct Store(Arc<Shared>);
impl Store {
    pub fn open(config_dir: Option<PathBuf>) -> Self {
        let path = config_dir.map(|dir|dir.join("native-shell").join(FILENAME));
        let snapshot = path.as_deref().and_then(load).unwrap_or_default();
        let shared = Arc::new(Shared {
            pending: Mutex::new(Pending { snapshot, generation:0, attempted:0, due:None, stopped:false, alive:path.is_some() }),
            wake: Condvar::new(),
            pending_maximize: AtomicBool::new(snapshot.maximized),
        });
        if let Some(path) = path {
            let writer = shared.clone();
            if thread::Builder::new().name("pidailey-window-state".into())
                .spawn(move || write_loop(writer,path)).is_err() {
                if let Ok(mut p)=shared.pending.lock(){p.alive=false;}
            }
        }
        Self(shared)
    }
    pub fn service(&self) -> Service {
        self.0.pending.lock().map(|p|Service::from(p.snapshot.service)).unwrap_or(Service::Workflow)
    }
    fn update(&self, f: impl FnOnce(&mut Snapshot)) {
        let Ok(mut p)=self.0.pending.lock() else { return };
        if p.stopped { return; }
        let before=p.snapshot;
        f(&mut p.snapshot);
        if p.snapshot!=before && p.alive {
            p.generation=p.generation.saturating_add(1);
            p.due=Some(Instant::now()+QUIET);
            self.0.wake.notify_one();
        }
    }
    pub fn note_service(&self, service: Service) {
        self.update(|s|s.service=service.into());
    }
    /// Capture only a visible, normal or maximized native host, never a hidden
    /// splash, minimized/offscreen Win32 sentinel, or fullscreen web state.
    pub fn observe(&self, window:&MainWindow) {
        if self.0.pending_maximize.load(Ordering::Acquire)
            || !window.is_visible().unwrap_or(false)
            || window.is_minimized().unwrap_or(true)
            || window.is_fullscreen().unwrap_or(true) { return; }
        let Ok(maximized)=window.is_maximized() else { return };
        let normal=if maximized {None} else {
            let (Ok(pos),Ok(size),Ok(scale))=(window.outer_position(),window.inner_size(),window.scale_factor()) else {return};
            if !scale.is_finite()||!(0.5..=8.0).contains(&scale) {return;}
            let geometry=Normal { x:pos.x,y:pos.y,width:(f64::from(size.width)/scale).round() as u32,
                height:(f64::from(size.height)/scale).round() as u32 };
            if !geometry.valid() {return;}
            Some(geometry)
        };
        self.update(|s|{ if normal.is_some(){s.normal=normal;} s.maximized=maximized; });
    }

    /// Restore only native geometry, always clamp to current display work
    /// areas. Missing monitor -> center on primary. No monitor information ->
    /// leave the OS placement default intact. Wayland may ignore positioning.
    pub fn restore(&self,window:&MainWindow) {
        let Some(normal)=self.0.pending.lock().ok().and_then(|p|p.snapshot.normal) else {return};
        let Ok(monitors)=window.available_monitors() else{return};
        let primary=window.primary_monitor().ok().flatten().map(|m|*m.position());
        let areas:Vec<_>=monitors.iter().map(|m|{
            let work=m.work_area();
            WorkArea{x:work.position.x,y:work.position.y,w:work.size.width,h:work.size.height,
                scale:m.scale_factor(),primary:primary==Some(*m.position())}
        }).collect();
        let frame=match (window.outer_size(),window.inner_size(),window.scale_factor()){
            (Ok(outer),Ok(inner),Ok(scale)) if scale.is_finite()&&scale>=0.5 => (
                (f64::from(outer.width.saturating_sub(inner.width))/scale).ceil().min(1000.0) as u32,
                (f64::from(outer.height.saturating_sub(inner.height))/scale).ceil().min(1000.0) as u32),
            _=>(20,72)
        };
        if let Some(p)=placement(normal,&areas,frame) {
            let _=window.set_position(PhysicalPosition::new(p.x,p.y));
            let _=window.set_size(PhysicalSize::new(p.width,p.height));
            window.layout();
        }
    }

    /// Only maximize after the host is shown and the user owns focus; hidden
    /// Win32 maximize can show/activate the window before splash retires.
    pub fn apply_pending_maximize(&self,window:&MainWindow)->bool {
        if window.is_visible().unwrap_or(false) && self.0.pending_maximize.swap(false,Ordering::AcqRel) {
            let _=window.maximize();
            true
        } else {false}
    }

    /// Flush soon, without blocking visibility/focus events. Final shutdown
    /// waits at most FLUSH_LIMIT for the worker's current attempt.
    pub fn flush(&self,wait:bool) {
        let Ok(mut p)=self.0.pending.lock() else{return};
        if !p.alive||p.generation==p.attempted{return;}
        p.due=Some(Instant::now());let target=p.generation;
        self.0.wake.notify_all();
        if wait {
            let _result=self.0.wake.wait_timeout_while(p,FLUSH_LIMIT,|p|p.alive&&p.attempted<target);
        }
    }
    pub fn finish(&self) {
        self.flush(true);
        if let Ok(mut p)=self.0.pending.lock(){p.stopped=true;self.0.wake.notify_all();}
    }
}
fn write_loop(shared:Arc<Shared>,path:PathBuf) {
    let Ok(mut p)=shared.pending.lock() else{return};
    loop {
        if p.stopped && p.due.is_none() {break;}
        if let Some(due)=p.due {
            let wait=due.saturating_duration_since(Instant::now());
            if wait>Duration::ZERO {
                let Ok((next,_))=shared.wake.wait_timeout(p,wait) else{return};
                p=next;continue;
            }
            let snapshot=p.snapshot;let generation=p.generation;p.due=None;
            drop(p);
            let _=save(&path,snapshot);
            let Ok(next)=shared.pending.lock() else{return};p=next;
            // A disk error is not a retry loop. Next meaningful change may
            // attempt a fresh write. Keep any newer queued state intact.
            p.attempted=generation;
            shared.wake.notify_all();
        } else {
            let Ok(next)=shared.wake.wait(p) else{return};p=next;
        }
    }
    p.alive=false;
    shared.wake.notify_all();
}
pub fn observe(window:&MainWindow) {
    if let Some(store)=window.try_state::<Store>() {store.observe(window);}
}
pub fn checkpoint(window:&MainWindow,wait:bool) {
    if let Some(store)=window.try_state::<Store>() {store.observe(window);store.flush(wait);}
}
pub fn apply_pending(window:&MainWindow)->bool {
    window.try_state::<Store>().is_some_and(|store|store.apply_pending_maximize(window))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(x:i32,y:i32,w:u32,h:u32)->Normal{Normal{x,y,width:w,height:h}}
    fn area(x:i32,y:i32,w:u32,h:u32,scale:f64,primary:bool)->WorkArea{WorkArea{x,y,w,h,scale,primary}}
    #[test] fn strict_state_rejects_auth_route_unknown_version_and_dimensions() {
        let sample=Snapshot{version:1,service:SavedService::Console,normal:Some(n(-900,20,900,600)),maximized:true};
        let json=serde_json::to_vec(&sample).unwrap();
        assert_eq!(decode(&json),Some(sample));
        for bad in [
            r#"{"version":1,"service":"https://console.pidailey.workers.dev/private","maximized":false}"#,
            r#"{"version":1,"service":"workflow","normal":null,"maximized":false,"token":"private"}"#,
            r#"{"version":2,"service":"workflow","normal":null,"maximized":true}"#,
            r#"{"version":1,"service":"workflow","normal":{"x":1,"y":2,"width":0,"height":100},"maximized":false}"#,
        ] {assert!(decode(bad.as_bytes()).is_none());}
        assert!(decode(&vec![b' ';FILE_LIMIT as usize+1]).is_none());
    }
    #[test] fn preserved_monitor_and_mixed_dpi_coordinates() {
        let areas=[area(0,0,1920,1040,1.0,true),area(-2560,0,2560,1400,1.5,false)];
        let p=placement(n(-2000,60,1000,700),&areas,(20,72)).unwrap();
        assert_eq!((p.x,p.y,p.width,p.height),(-2000,60,1500,1050));
    }
    #[test] fn removed_monitor_centers_primary_and_clips_oversized_windows() {
        let areas=[area(0,24,1280,900,1.25,true)];
        let p=placement(n(-3000,100,1800,1200),&areas,(20,72)).unwrap();
        assert_eq!(p.x,0);assert_eq!(p.y,24);
        assert_eq!(p.width,1255);assert_eq!(p.height,810);
    }
    #[test] fn far_edge_clamped_and_taskbar_work_area_respected() {
        let areas=[area(0,40,1920,1000,1.0,true)];
        let p=placement(n(1900,980,1000,700),&areas,(20,72)).unwrap();
        assert_eq!((p.x,p.y),(900,268));
        assert!(p.x+1000+20<=1920 && p.y+700+72<=1040);
    }
    #[test] fn no_monitor_or_invalid_monitor_preserves_os_default() {
        assert_eq!(placement(n(0,0,800,600),&[],(20,72)),None);
        assert_eq!(placement(n(0,0,800,600),&[area(0,0,0,0,f64::NAN,true)],(20,72)),None);
    }
    #[test] fn tiny_display_keeps_titlebar_visible_without_overflow_arithmetic() {
        let p=placement(n(10,10,1280,800),&[area(0,0,20,30,1.0,true)],(20,72)).unwrap();
        assert_eq!((p.x,p.y,p.width,p.height),(0,0,1,1));
    }
    #[test] fn atomic_local_file_roundtrip_and_replacement() {
        let dir=std::env::temp_dir().join(format!("pidailey-window-state-test-{}-{}",std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let path=dir.join(FILENAME);
        let first=Snapshot::default();
        let second=Snapshot{service:SavedService::Console,maximized:true,..first};
        save(&path,first).unwrap();assert_eq!(load(&path),Some(first));
        save(&path,second).unwrap();assert_eq!(load(&path),Some(second));
        fs::remove_dir_all(dir).unwrap();
    }
}
