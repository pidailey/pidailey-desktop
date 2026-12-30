//! Opt-in, notification-only desktop device session; not a browser credential.
//! The scoped bearer is memory-only by default; explicitly remembered checkpoints use the native OS vault.
//! No network requests while disabled (except explicit best-effort revocation).
use std::{
    collections::VecDeque, io::Read, path::PathBuf,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use reqwest::{blocking::{Client, Response}, header, redirect::Policy, StatusCode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use time::{format_description::well_known::{Rfc2822, Rfc3339}, OffsetDateTime};
use zeroize::Zeroizing;
use crate::notification_vault::{self as vault, GateLease};

const ROOT: &str = "https://workflow.pidailey.workers.dev/api/desktop-notifications";
const RESPONSE_LIMIT: u64 = 16 * 1024;
const MAX_BATCH: usize = 20;
const DEDUP_LIMIT: usize = 512;
const CENTER_LIMIT: usize = 50;
const PAIR_INTERVAL: Duration = Duration::from_secs(5);
const PAIR_WINDOW: Duration = Duration::from_secs(300);
const FEED_INTERVAL: Duration = Duration::from_secs(120);
const BACKOFF: Duration = Duration::from_secs(300);
const MAX_IDLE: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Display {
    Off, Starting, PairCode(String), Active, Waiting, Expired, Unavailable, VaultUnavailable, NoSavedPair, Forgetting,
}
impl Display {
    pub fn label(&self) -> String {
        match self {
            Self::Off => "Notifications — Off".into(),
            Self::Starting => "Notifications — Connecting".into(),
            Self::PairCode(code) => format!("Pairing code: {code}"),
            Self::Active => "Notifications — On".into(),
            Self::Waiting => "Notifications — Reconnecting".into(),
            Self::Expired => "Notifications — Pair again".into(),
            Self::Unavailable => "Notifications — Unavailable".into(),
            Self::VaultUnavailable => "Notifications — Secure storage unavailable".into(),
            Self::NoSavedPair => "Notifications — No saved pairing".into(),
            Self::Forgetting => "Notifications — Forgetting".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode { #[default] Memory, Remember, Resume }
impl Mode { fn saved(self)->bool{self!=Self::Memory} }

struct Control {
    enabled: bool, epoch: u64, shutdown: bool, mode: Mode, display: Display,
    center: VecDeque<NotificationEntry>,
    lease: Option<Arc<GateLease>>, forget_pending: bool,
}
impl Default for Control {
    fn default()->Self { Self{enabled:false,epoch:0,shutdown:false,mode:Mode::Memory,display:Display::Off,center:VecDeque::new(),lease:None,forget_pending:false} }
}
#[derive(Default)]
struct Shared { control: Mutex<Control>, wake: Condvar, gate_path: Option<PathBuf> }
type OpenWorkflow = Arc<dyn Fn(u64,i64)+Send+Sync+'static>;
#[derive(Clone)]
pub struct Monitor { shared: Arc<Shared> }

/// Fixed, memory-only local panel projection. Never include bearer, event ID,
/// checkpoint, account identity, source URL, or raw provider/server text.
#[derive(Clone, Debug, serde::Serialize, PartialEq, Eq)]
pub struct NotificationEntry {
    pub title: &'static str,
    pub category: Category,
    pub created_at: String,
}
#[derive(Clone, Debug, serde::Serialize)]
pub struct PanelSnapshot {
    pub label: String,
    pub enabled: bool,
    pub remember_requested: bool,
    pub entries: Vec<NotificationEntry>,
}

impl PanelSnapshot {
    pub fn summary(&self)->String {
        let mut out=self.label.clone();
        if self.enabled {
            out.push_str(if self.remember_requested {"\nSecure remembrance requested"} else {"\nMemory-only pairing"});
        }
        if self.entries.is_empty() { out.push_str("\nNo recent notifications."); }
        else {
            out.push_str("\nRecent notifications (this session):");
            for e in self.entries.iter().take(CENTER_LIMIT) {
                // Title derives from enum, and timestamp is verified again for display.
                if timestamp(&e.created_at).is_some(){
                    out.push_str("\n"); out.push_str(e.category.title()); out.push_str(" · "); out.push_str(&e.created_at);
                }
            }
        }
        out
    }
}

impl Monitor {
    pub fn start<F>(publish: F) -> Self where F: Fn(u64, Display) + Send + 'static {
        Self::start_with_gate(None,publish)
    }
    pub fn start_with_gate<F>(gate_path:Option<PathBuf>,publish:F)->Self where F:Fn(u64,Display)+Send+'static{
        Self::start_inner(gate_path,publish,None)
    }
    pub fn start_with_actions<F,A>(gate_path:Option<PathBuf>,publish:F,open_workflow:A)->Self
      where F:Fn(u64,Display)+Send+'static,A:Fn(u64,i64)+Send+Sync+'static{
        Self::start_inner(gate_path,publish,Some(Arc::new(open_workflow)))
    }
    fn start_inner<F>(gate_path:Option<PathBuf>,publish:F,action:Option<OpenWorkflow>)->Self where F:Fn(u64,Display)+Send+'static{
        let shared = Arc::new(Shared{gate_path,..Shared::default()});
        let worker = shared.clone();
        thread::spawn(move || run(worker, publish,action));
        Self { shared }
    }
    /// Recheck on native UI main thread before honoring a delayed OS activation.
    pub fn action_is_current(&self,epoch:u64,expires_at:i64)->bool{
        now_seconds()<expires_at&&current(&self.shared,epoch)
    }
    pub fn enabled(&self) -> bool {
        self.shared.control.lock().map(|s| s.enabled).unwrap_or(false)
    }
    pub fn epoch_is(&self, epoch: u64) -> bool {
        self.shared.control.lock().map(|s| s.epoch == epoch && !s.shutdown).unwrap_or(false)
    }
    pub fn snapshot(&self)->PanelSnapshot {
        self.shared.control.lock().map(|s|PanelSnapshot{
            label:s.display.label(),enabled:s.enabled,remember_requested:s.enabled&&s.mode.saved(),
            entries:s.center.iter().rev().cloned().collect(),
        }).unwrap_or(PanelSnapshot{label:Display::Unavailable.label(),enabled:false,remember_requested:false,entries:vec![]})
    }
    /// Local native UI only: bounded generic summary; no bearer or event identifier.
    pub fn panel_summary(&self)->String { self.snapshot().summary() }
    pub fn clear_center(&self){if let Ok(mut s)=self.shared.control.lock(){s.center.clear();}}
    fn begin_mode(&self,mode:Mode)->(u64,Display){
        let mut s=self.shared.control.lock().expect("notification control");
        if s.enabled||s.shutdown||s.forget_pending||s.lease.is_some(){return (s.epoch,s.display.clone())}
        s.epoch=s.epoch.wrapping_add(1);
        if mode.saved(){
            let lease=self.shared.gate_path.as_deref().ok_or(()).and_then(|p|GateLease::acquire(p).map_err(|_|()));
            let Ok(lease)=lease else {s.display=Display::VaultUnavailable;return(s.epoch,s.display.clone())};
            if mode==Mode::Resume&&!lease.allowed(){s.display=Display::NoSavedPair;return(s.epoch,s.display.clone())}
            if mode==Mode::Remember&&lease.set(false).is_err(){s.display=Display::VaultUnavailable;return(s.epoch,s.display.clone())}
            s.lease=Some(Arc::new(lease));
        }
        s.enabled=true;s.mode=mode;s.display=Display::Starting;s.center.clear();
        self.shared.wake.notify_all();
        (s.epoch,s.display.clone())
    }
    pub fn start_remembered(&self)->(u64,Display){self.begin_mode(Mode::Remember)}
    pub fn resume_saved(&self)->(u64,Display){self.begin_mode(Mode::Resume)}
    pub fn toggle(&self) -> (u64, Display) {
        if self.enabled(){self.disable()}else{self.begin_mode(Mode::Memory)}
    }
    pub fn enable(&self)->(u64,Display){self.begin_mode(Mode::Memory)}
    pub fn disable(&self)->(u64,Display){self.disable_inner(false)}
    pub fn forget_saved(&self)->(u64,Display){self.disable_inner(true)}
    fn disable_inner(&self,explicit_forget:bool)->(u64,Display){
        let mut s=self.shared.control.lock().expect("notification control");
        if s.shutdown {return(s.epoch,s.display.clone())}
        // Invalidate any queued notification before local marker I/O.
        s.epoch=s.epoch.wrapping_add(1);s.enabled=false;s.center.clear();
        let mut unavailable=false;
        if s.lease.is_none()&&explicit_forget {
            match self.shared.gate_path.as_deref().ok_or(()).and_then(|p|GateLease::acquire(p).map_err(|_|())) {
                Ok(lease)=>s.lease=Some(Arc::new(lease)),
                Err(_)=>unavailable=true,
            }
        }
        if let Some(lease)=s.lease.as_ref(){
            if lease.set(false).is_err(){unavailable=true;}
            s.forget_pending=true;
        }
        s.display=if unavailable{Display::VaultUnavailable}else if s.forget_pending{Display::Forgetting}else{Display::Off};
        self.shared.wake.notify_all();
        (s.epoch,s.display.clone())
    }
    pub fn stop(&self) {
        if let Ok(mut control) = self.shared.control.lock() {
            control.epoch = control.epoch.wrapping_add(1);
            control.enabled = false;
            control.shutdown = true;
            control.center.clear();
            self.shared.wake.notify_all();
        }
    }
}
fn current(shared: &Shared, epoch: u64) -> bool {
    shared.control.lock().map(|s| s.enabled && s.epoch == epoch && !s.shutdown).unwrap_or(false)
}
fn pause(shared: &Shared, epoch: u64, wait: Duration) -> bool {
    let Ok(control) = shared.control.lock() else { return false };
    shared.wake.wait_timeout_while(control, wait, |s| s.enabled && s.epoch == epoch && !s.shutdown)
        .map(|(s, _)| s.enabled && s.epoch == epoch && !s.shutdown).unwrap_or(false)
}
fn emit<F: Fn(u64,Display)>(shared:&Shared,epoch:u64,state:Display,publish:&F){
    let Ok(mut s)=shared.control.lock()else{return};
    if s.epoch!=epoch||s.shutdown||!s.enabled{return}
    s.display=state.clone();drop(s);publish(epoch,state)
}
fn finish<F: Fn(u64, Display)>(shared: &Shared, epoch: u64, state: Display, publish: &F) {
    let Ok(mut s) = shared.control.lock() else { return };
    if s.epoch != epoch || s.shutdown { return }
    s.enabled = false;
    s.epoch = s.epoch.wrapping_add(1);
    s.display=state.clone();s.center.clear();s.lease=None;
    let terminal_epoch = s.epoch;
    drop(s);
    publish(terminal_epoch, state);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category { StageCompleted, WorkflowComplete, Handoff, ApprovalWaiting, Blocked }
impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Self::StageCompleted => "Stage completed",
            Self::WorkflowComplete => "Run completed",
            Self::Handoff => "Agent handoff",
            Self::ApprovalWaiting => "Approval needed",
            Self::Blocked => "Run needs attention",
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PairStart { version: u8, code: String, expires_at: String, poll_after_seconds: u64 }
#[derive(Deserialize)]
#[serde(tag = "status", deny_unknown_fields)]
enum PairStatus {
    #[serde(rename = "pending", rename_all = "camelCase")]
    Pending { version: u8, poll_after_seconds: u64 },
    #[serde(rename = "active", rename_all = "camelCase")]
    Active { version: u8, cursor: String, expires_at: String, poll_after_seconds: u64 },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Event { id: String, category: Category, created_at: String }
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Feed {
    version: u8, cursor: String, events: Vec<Event>, has_more: bool, poll_after_seconds: u64,
}

fn cursor(s: &str) -> Option<u64> {
    if s.is_empty() || s.len() > 16 || (s.len() > 1 && s.starts_with('0')) ||
       !s.bytes().all(|b| b.is_ascii_digit()) { return None }
    let number = s.parse::<u64>().ok()?;
    (number <= 9_007_199_254_740_991).then_some(number)
}
fn hex_id(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn pair_code(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&b))
}
fn timestamp(value: &str) -> Option<OffsetDateTime> {
    if value.len() > 40 || !value.ends_with('Z') { return None }
    OffsetDateTime::parse(value, &Rfc3339).ok()
}
fn remaining(value: &str) -> Option<Duration> {
    let delta = timestamp(value)? - OffsetDateTime::now_utc();
    let secs = delta.whole_seconds();
    (secs > 0).then_some(Duration::from_secs(secs as u64))
}
fn valid_feed(feed: &Feed, previous: u64) -> Option<u64> {
    let next = cursor(&feed.cursor)?;
    if feed.version != 1 || next < previous || feed.events.len() > MAX_BATCH ||
       feed.poll_after_seconds != 120 ||
       (!feed.events.is_empty() && next == previous) ||
       (feed.has_more && feed.events.len()!=MAX_BATCH) ||
       (feed.events.is_empty() && next!=previous) ||
       feed.events.iter().any(|event| !hex_id(&event.id) || timestamp(&event.created_at).is_none()) {
        return None;
    }
    Some(next)
}
#[cfg(test)]
fn new_categories(events: Vec<Event>, recent: &mut VecDeque<String>) -> Vec<Category> {
    let mut result = Vec::new();
    for event in events {
        if recent.contains(&event.id) { continue }
        if recent.len() == DEDUP_LIMIT { recent.pop_front(); }
        recent.push_back(event.id);
        result.push(event.category);
    }
    result
}
fn notice(categories: &[Category]) -> Option<(&'static str, &'static str)> {
    match categories {
        [] => None,
        [category] => Some((category.title(), "Open Pidailey to view the update.")),
        _ => Some(("New workflow updates", "Open Pidailey to review your latest activity.")),
    }
}

#[derive(Debug)]
enum Problem { Expired, Unavailable, Retry(Duration), Malformed, Vault }
fn retry_after(response: &Response) -> Duration {
    let value = response.headers().get(header::RETRY_AFTER).and_then(|v| v.to_str().ok());
    server_retry_delay(value, OffsetDateTime::now_utc())
}
fn server_retry_delay(value: Option<&str>, now: OffsetDateTime) -> Duration {
    let seconds = value.and_then(|v| v.parse::<u64>().ok().or_else(|| {
        let until = OffsetDateTime::parse(v, &Rfc2822).ok()?;
        Some((until - now).whole_seconds().max(0) as u64)
    }));
    seconds.map(|v| Duration::from_secs(v.max(BACKOFF.as_secs()))).unwrap_or(BACKOFF)
}
fn parse<T: serde::de::DeserializeOwned>(response: Response, expected: StatusCode) -> Result<T, Problem> {
    match response.status() {
        code if code == expected => {},
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE => return Err(Problem::Expired),
        StatusCode::NOT_FOUND => return Err(Problem::Unavailable),
        StatusCode::TOO_MANY_REQUESTS => return Err(Problem::Retry(retry_after(&response))),
        code if code.is_server_error() => return Err(Problem::Retry(BACKOFF)),
        _ => return Err(Problem::Malformed),
    }
    let mut bytes = Vec::new();
    response.take(RESPONSE_LIMIT + 1).read_to_end(&mut bytes).map_err(|_| Problem::Retry(BACKOFF))?;
    if bytes.len() as u64 > RESPONSE_LIMIT { return Err(Problem::Malformed) }
    serde_json::from_slice(&bytes).map_err(|_| Problem::Malformed)
}
fn client() -> Result<Client, Problem> {
    Client::builder().redirect(Policy::none()).connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(12)).build().map_err(|_| Problem::Unavailable)
}
fn begin(client: &Client, bearer: &str) -> Result<PairStart, Problem> {
    let verifier = format!("{:x}", Sha256::digest(bearer.as_bytes()));
    let body = serde_json::json!({"version":1,"verifier":verifier}).to_string();
    parse(client.post(format!("{ROOT}/pair/start")).header(header::CONTENT_TYPE, "application/json")
        .body(body).send().map_err(|_| Problem::Retry(BACKOFF))?, StatusCode::CREATED)
}
fn status(client: &Client, bearer: &str) -> Result<PairStatus, Problem> {
    parse(client.get(format!("{ROOT}/pair/status")).bearer_auth(bearer).send()
        .map_err(|_| Problem::Retry(BACKOFF))?, StatusCode::OK)
}
fn feed(client: &Client, bearer: &str, after: u64) -> Result<Feed, Problem> {
    parse(client.get(format!("{ROOT}/events?after={after}")).bearer_auth(bearer).send()
        .map_err(|_| Problem::Retry(BACKOFF))?, StatusCode::OK)
}
fn revoke(client: &Client, bearer: &str) {
    // A single best-effort explicit revoke. No retries or secret output.
    let _ = client.delete(format!("{ROOT}/pair")).bearer_auth(bearer).send();
}

fn now_seconds()->i64{OffsetDateTime::now_utc().unix_timestamp()}
fn mark_gate(shared:&Shared,epoch:u64,lease:&GateLease)->Result<bool,Problem>{
    let s=shared.control.lock().map_err(|_|Problem::Vault)?;
    if !s.enabled||s.epoch!=epoch||s.shutdown{return Ok(false)}
    lease.set(true).map_err(|_|Problem::Vault)?;
    Ok(true)
}
fn forget_credential(lease:&GateLease, client:Option<&Client>)->bool{
    // Durable denial precedes credential deletion and best-effort server revoke.
    let _=lease.set(false);
    if let Ok(Some(saved))=vault::load(now_seconds()){
        if let Some(client)=client{revoke(client,&saved.bearer);}
    }
    // A confirmed absent credential is sufficient even if marker write failed.
    vault::forget().is_ok()
}
fn finish_forget<F:Fn(u64,Display)>(shared:&Shared,ok:bool,publish:&F){
    let Ok(mut s)=shared.control.lock()else{return};
    if !s.forget_pending||s.enabled{return}
    s.forget_pending=false;s.lease=None;
    s.display=if ok{Display::Off}else{Display::VaultUnavailable};
    let e=s.epoch;let display=s.display.clone();let stopped=s.shutdown;
    drop(s);if !stopped{publish(e,display)}
}
fn pair_device<F: Fn(u64, Display)>(
    shared: &Shared, epoch: u64, publish: &F, client: &Client, bearer: &str,
) -> Result<Option<(u64,Instant,i64)>, Problem> {
    let initial = begin(client, bearer)?;
    if initial.version != 1 || !pair_code(&initial.code) || initial.poll_after_seconds != 5 {
        return Err(Problem::Malformed)
    }
    let deadline = Instant::now() + remaining(&initial.expires_at).ok_or(Problem::Expired)?.min(PAIR_WINDOW);
    if !current(shared, epoch) { return Ok(None) }
    emit(shared,epoch,Display::PairCode(initial.code),publish);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return Err(Problem::Expired) }
        if !pause(shared, epoch, PAIR_INTERVAL.min(remaining)) { return Ok(None) }
        if Instant::now() >= deadline { return Err(Problem::Expired) }
        match status(client, bearer) {
            Ok(PairStatus::Pending { version: 1, poll_after_seconds: 5 }) => {},
            Ok(PairStatus::Active { version: 1, cursor: value, expires_at, poll_after_seconds: 120 }) => {
                let checkpoint = cursor(&value).ok_or(Problem::Malformed)?;
                let lifetime = remaining_at(&expires_at)?;
                let absolute=timestamp(&expires_at).ok_or(Problem::Malformed)?.unix_timestamp();
                return Ok(Some((checkpoint,Instant::now()+lifetime,absolute)));
            },
            Ok(_) => return Err(Problem::Malformed),
            Err(Problem::Retry(delay)) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if delay >= left { return Err(Problem::Expired) }
                if !pause(shared, epoch, delay) { return Ok(None) }
            },
            Err(error) => return Err(error),
        }
    }
}
fn collect_entries(events:Vec<Event>,recent:&mut VecDeque<String>)->Vec<NotificationEntry>{
    let mut result=Vec::new();
    for event in events{
        if recent.contains(&event.id){continue}
        if recent.len()==DEDUP_LIMIT{recent.pop_front();}
        recent.push_back(event.id);
        result.push(NotificationEntry{title:event.category.title(),category:event.category,created_at:event.created_at});
    }
    result
}
/// A remembered checkpoint must be durable before local presentation or cursor advance.
fn checkpoint_before_dispatch<F:FnOnce(u64)->Result<(),Problem>>(remembered:bool,after:u64,next:u64,write:F)->Result<(),Problem>{
    if remembered&&next!=after { write(next)?; }
    Ok(())
}
fn append_center(center:&mut VecDeque<NotificationEntry>,entries:Vec<NotificationEntry>){
    for entry in entries {
        if center.len()>=CENTER_LIMIT{center.pop_front();}
        center.push_back(entry);
    }
}
fn poll_device<F:Fn(u64,Display)>(
    shared:&Arc<Shared>,epoch:u64,publish:&F,client:&Client,bearer:&str,mut after:u64,
    expiry:Instant,absolute:i64,remembered:bool,resumed:bool,action:&Option<OpenWorkflow>,
)->Result<(),Problem>{
    let mut recent=VecDeque::new();
    // A new pair's /pair/status consumed the server cooldown. A user-explicit
    // resumed checkpoint can attempt its first live authorized feed now.
    let mut interval=if resumed{Duration::ZERO}else{FEED_INTERVAL};
    #[cfg(target_os="linux")]
    let mut handles=VecDeque::new();
    if !resumed{emit(shared,epoch,Display::Active,publish)}
    loop{
        let left=expiry.saturating_duration_since(Instant::now());
        if left.is_zero()||now_seconds()>=absolute{return Err(Problem::Expired)}
        if !pause(shared,epoch,interval.min(left)){return Ok(())}
        if Instant::now()>=expiry||now_seconds()>=absolute{return Err(Problem::Expired)}
        #[cfg(target_os="linux")]
        while handles.front().is_some_and(|(at,_):&(Instant,_)|at.elapsed()>=MAX_IDLE){handles.pop_front();}
        match feed(client,bearer,after){
            Ok(batch)=>{
                let Some(next)=valid_feed(&batch,after)else{emit(shared,epoch,Display::Waiting,publish);interval=BACKOFF;continue};
                if !current(shared,epoch){return Ok(())}
                if Instant::now()>=expiry||now_seconds()>=absolute{return Err(Problem::Expired)}
                // In a remembered session, commit the checkpoint before displaying ANY
                // events. Failure means stop and revoke; never silently advance in RAM.
                checkpoint_before_dispatch(remembered,after,next,|next|vault::save(bearer,next,absolute,now_seconds()).map_err(|_|Problem::Vault))?;
                if !current(shared,epoch){return Ok(())}
                if Instant::now()>=expiry||now_seconds()>=absolute{return Err(Problem::Expired)}
                after=next;
                let entries=collect_entries(batch.events,&mut recent);
                let categories:Vec<_>=entries.iter().map(|e|e.category).collect();
                interval=if categories.is_empty()&&!batch.has_more{(interval.max(FEED_INTERVAL)+Duration::from_secs(60)).min(MAX_IDLE)}else{FEED_INTERVAL};
                // Serialize final local-cache and OS dispatch against explicit disable.
                let Ok(mut guard)=shared.control.lock()else{return Ok(())};
                if !guard.enabled||guard.epoch!=epoch||guard.shutdown{return Ok(())}
                if Instant::now()>=expiry||now_seconds()>=absolute{return Err(Problem::Expired)}
                append_center(&mut guard.center,entries);
                if let Some((heading,body))=notice(&categories){
                    #[cfg(target_os="windows")]
                    show_windows_notice(shared,epoch,expiry,absolute,heading,body,action);
                    #[cfg(not(target_os="windows"))]
                    {
                        let _=action; // fixed local center/tray navigation on unsupported backends
                        let mut notification=notify_rust::Notification::new();
                        notification.summary(heading).body(body).appname("Pidailey");
                        #[cfg(target_os="linux")]
                        {if let Ok(handle)=notification.show(){if handles.len()==8{handles.pop_front();}handles.push_back((Instant::now(),handle));}}
                        #[cfg(not(target_os="linux"))]
                        let _=notification.show();
                    }
                }
                drop(guard);
                emit(shared,epoch,Display::Active,publish);
            },
            Err(Problem::Retry(delay))=>{emit(shared,epoch,Display::Waiting,publish);interval=delay;},
            Err(Problem::Malformed)=>{emit(shared,epoch,Display::Waiting,publish);interval=BACKOFF;},
            Err(error)=>return Err(error),
        }
    }
}

/// Only one reviewed native action; external activation arguments are never
/// interpreted as a route, command line, URL, or application credential.
#[cfg(any(target_os="windows",test))]
fn workflow_toast_action(value:Option<&str>)->bool{
    matches!(value,None|Some("pidailey-open-workflow"))
}
#[cfg(target_os="windows")]
fn show_windows_notice(
    shared:&Arc<Shared>,epoch:u64,expiry:Instant,absolute:i64,
    heading:&str,body:&str,action:&Option<OpenWorkflow>,
){
    use winrt_notification::{Toast,Duration as ToastDuration};
    use std::sync::atomic::{AtomicBool,Ordering};
    let app_id=option_env!("PIDAILEY_STORE_AUMID").unwrap_or("dev.pidailey.desktop");
    let mut toast=Toast::new(app_id).title(heading).text1(body).duration(ToastDuration::Short);
    if let Some(open)=action{
        let shared=Arc::downgrade(shared);
        let open=Arc::clone(open);
        let once=AtomicBool::new(false);
        toast=toast.add_button("Review workflow","pidailey-open-workflow").on_activated(move|argument|{
            if !workflow_toast_action(argument.as_deref())||Instant::now()>=expiry||now_seconds()>=absolute{return Ok(())}
            let Some(shared)=shared.upgrade()else{return Ok(())};
            // Do not block an OS callback behind an in-flight dispatch/main UI.
            let Ok(s)=shared.control.try_lock()else{return Ok(())};
            if !s.enabled||s.epoch!=epoch||s.shutdown{return Ok(())}
            if once.swap(true,Ordering::AcqRel){return Ok(())}
            drop(s);
            // The root UI callback must recheck epoch/expiry on the main thread.
            open(epoch,absolute);
            Ok(())
        });
    }
    let _=toast.show();
}

fn remaining_at(value:&str)->Result<Duration,Problem>{
    let lifetime=remaining(value).ok_or(Problem::Expired)?;
    if lifetime>Duration::from_secs(86400){return Err(Problem::Malformed)}
    Ok(lifetime)
}
fn run<F:Fn(u64,Display)>(shared:Arc<Shared>,publish:F,action:Option<OpenWorkflow>){
    #[cfg(target_os="macos")]
    let _=notify_rust::set_application("dev.pidailey.desktop");
    loop{
        let (epoch,mode,lease,forget)={
            let Ok(s)=shared.control.lock()else{return};
            let Ok(s)=shared.wake.wait_while(s,|s|!s.enabled&&!s.forget_pending&&!s.shutdown)else{return};
            if s.shutdown&&!s.forget_pending{return}
            (s.epoch,s.mode,s.lease.clone(),s.forget_pending)
        };
        if forget {
            let client=client().ok();
            let ok=lease.as_ref().is_some_and(|l|forget_credential(l,client.as_ref()));
            finish_forget(&shared,ok,&publish);continue
        }
        let client=match client(){Ok(c)=>c,Err(_)=>{finish(&shared,epoch,Display::Unavailable,&publish);continue}};
        if !current(&shared,epoch){continue}
        if mode==Mode::Remember {
            let Some(l)=lease.as_ref()else{finish(&shared,epoch,Display::VaultUnavailable,&publish);continue};
            // An explicitly new remembered pair replaces a prior saved device;
            // never overwrite another device while its vault is locked.
            if !forget_credential(l,Some(&client)){finish(&shared,epoch,Display::VaultUnavailable,&publish);continue}
        }
        let saved=if mode==Mode::Resume{
            let Some(l)=lease.as_ref()else{finish(&shared,epoch,Display::VaultUnavailable,&publish);continue};
            if !l.allowed(){finish(&shared,epoch,Display::NoSavedPair,&publish);continue}
            match vault::load(now_seconds()){
                Ok(Some(pair))=>Some(pair),
                Ok(None)|Err(vault::VaultError::Invalid)=>{let _=l.set(false);let _=vault::forget();finish(&shared,epoch,Display::NoSavedPair,&publish);continue},
                Err(vault::VaultError::Unavailable)=>{finish(&shared,epoch,Display::VaultUnavailable,&publish);continue},
            }
        }else{None};
        if !current(&shared,epoch){continue}
        let (bearer,resume)=if let Some(saved)=saved{
            (saved.bearer,Some((saved.cursor,saved.expires_at)))
        }else{
            let mut raw=Zeroizing::new([0u8;32]);
            if getrandom::fill(&mut *raw).is_err(){finish(&shared,epoch,Display::Unavailable,&publish);continue}
            let b=Zeroizing::new(URL_SAFE_NO_PAD.encode(&*raw));drop(raw);(b,None)
        };
        let is_resumed=resume.is_some();
        let mut checkpointed=is_resumed;
        let result=(||->Result<(),Problem>{
            let (after,expiry,absolute)=if let Some((cursor,absolute))=resume{
                let left=absolute.checked_sub(now_seconds()).filter(|&v|v>0&&v<=86400).ok_or(Problem::Expired)?;
                (cursor,Instant::now()+Duration::from_secs(left as u64),absolute)
            }else{
                let Some(p)=pair_device(&shared,epoch,&publish,&client,&bearer)?else{return Ok(())};
                p
            };
            if !current(&shared,epoch){return Ok(())}
            if mode==Mode::Remember {
                let l=lease.as_ref().ok_or(Problem::Vault)?;
                vault::save(&bearer,after,absolute,now_seconds()).map_err(|_|Problem::Vault)?;
                if !mark_gate(&shared,epoch,l)?{return Ok(())}
                checkpointed=true;
            }
            poll_device(&shared,epoch,&publish,&client,&bearer,after,expiry,absolute,mode.saved(),is_resumed,&action)
        })();
        let (shutdown,explicit_forget)=shared.control.lock().map(|s|(s.shutdown,s.forget_pending)).unwrap_or((true,false));
        // An ordinary Quit preserves only an already checkpointed, opted-in
        // device. Explicit disable/forget or failed storage never does.
        if shutdown&&result.is_ok()&&checkpointed&&mode.saved()&&!explicit_forget&&lease.as_ref().is_some_and(|l|l.allowed()){
            continue
        }
        let still_current=current(&shared,epoch);
        if mode.saved() {
            if let Some(l)=lease.as_ref(){
                let _=l.set(false);
                revoke(&client,&bearer);
                let erased=vault::forget().is_ok();
                if explicit_forget {finish_forget(&shared,erased,&publish);continue}
                if still_current{
                    let label=if !erased{Display::VaultUnavailable}else{match result{Err(Problem::Expired)=>Display::Expired,Err(Problem::Vault)=>Display::VaultUnavailable,Err(_)=>Display::Unavailable,Ok(())=>Display::Off}};
                    finish(&shared,epoch,label,&publish);
                }
            } else if still_current {finish(&shared,epoch,Display::VaultUnavailable,&publish)}
        }else{
            if !still_current{revoke(&client,&bearer);continue}
            if result.is_err(){revoke(&client,&bearer);}
            let label=match result{Err(Problem::Expired)=>Display::Expired,Err(Problem::Vault)=>Display::VaultUnavailable,Err(_)=>Display::Unavailable,Ok(())=>Display::Off};
            finish(&shared,epoch,label,&publish)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AT: &str = "2026-12-30T20:10:00.000Z";
    fn event(c: char, category: Category) -> Event { Event {id: c.to_string().repeat(64), category, created_at: AT.into()} }
    #[test] fn pairing_and_status_wire_contract() {
        let start: PairStart = serde_json::from_str(r#"{"version":1,"code":"01ABCD234EFGHJKM","expiresAt":"2026-12-30T20:10:00Z","pollAfterSeconds":5}"#).unwrap();
        assert!(pair_code(&start.code));
        for bad in ["", "01ABCD234EFGHJKL", "01ABCD234EFGHJKm", "01ABCD234EFGHJKM0"] { assert!(!pair_code(bad)); }
        assert!(matches!(serde_json::from_str::<PairStatus>(r#"{"version":1,"status":"active","cursor":"1","expiresAt":"2026-12-30T20:10:00Z","pollAfterSeconds":120}"#).unwrap(), PairStatus::Active{version:1,..}));
        assert!(serde_json::from_str::<PairStatus>(r#"{"version":1,"status":"pending","pollAfterSeconds":5,"cookie":"bad"}"#).is_err());
    }
    #[test] fn feed_validation_is_atomic_and_bounded() {
        let mut f = Feed{version:1,cursor:"2".into(),events:vec![event('a',Category::Handoff)],has_more:false,poll_after_seconds:120};
        assert_eq!(valid_feed(&f,1),Some(2)); assert_eq!(valid_feed(&f,2),None);
        f.events.push(event('A',Category::Blocked)); assert_eq!(valid_feed(&f,1),None);
        f.events=(0..21).map(|_|event('a',Category::Handoff)).collect(); assert_eq!(valid_feed(&f,1),None);
        assert!(cursor("01").is_none()); assert!(cursor("9007199254740992").is_none());
        assert!(serde_json::from_str::<Feed>(r#"{"version":1,"cursor":"2","events":[],"hasMore":false,"pollAfterSeconds":120,"sensitive":"no"}"#).is_err());
        assert!(serde_json::from_str::<Category>(r#""secret_provider_token""#).is_err());
    }
    #[test] fn duplicate_ids_and_fixed_generic_notifications() {
        let mut recent=VecDeque::new();
        let cats=new_categories(vec![event('a',Category::ApprovalWaiting),event('a',Category::Blocked)],&mut recent);
        assert_eq!(cats,vec![Category::ApprovalWaiting]);
        assert_eq!(notice(&cats).unwrap().0,"Approval needed");
        assert!(notice(&new_categories(vec![event('a',Category::Handoff)],&mut recent)).is_none());
        assert_eq!(notice(&[Category::WorkflowComplete,Category::Handoff]).unwrap().0,"New workflow updates");
    }
    #[test] fn backoff_honors_retry_after() {
        let now = timestamp(AT).unwrap();
        assert_eq!(server_retry_delay(Some("10"),now), BACKOFF);
        assert_eq!(server_retry_delay(Some("900"),now), Duration::from_secs(900));
        assert_eq!(server_retry_delay(None,now), BACKOFF);
        assert_eq!(server_retry_delay(Some("Wed, 30 Dec 2026 20:30:00 GMT"),now), Duration::from_secs(1200));
    }
    #[test] fn fixed_native_action_and_epoch_fences(){
        assert!(workflow_toast_action(None));
        assert!(workflow_toast_action(Some("pidailey-open-workflow")));
        for value in ["https://evil.test","pidailey-open-console","pidailey-open-workflow?run=1","","default"]{assert!(!workflow_toast_action(Some(value)));}
        let m=Monitor{shared:Arc::new(Shared::default())};
        let (e,_)=m.enable();assert!(m.action_is_current(e,now_seconds()+60));
        assert!(!m.action_is_current(e,now_seconds()));
        m.disable();assert!(!m.action_is_current(e,now_seconds()+60));
    }
    #[test] fn checkpoint_write_precedes_dispatch_and_fails_closed() {
        let mut called=0;
        assert!(matches!(checkpoint_before_dispatch(true,3,4,|next|{called+=1;assert_eq!(next,4);Err(Problem::Vault)}),Err(Problem::Vault)));
        assert_eq!(called,1);
        checkpoint_before_dispatch(true,4,4,|_|{called+=1;Ok(())}).unwrap();
        checkpoint_before_dispatch(false,4,5,|_|{called+=1;Ok(())}).unwrap();
        assert_eq!(called,1);
        checkpoint_before_dispatch(true,4,5,|_|{called+=1;Ok(())}).unwrap();
        assert_eq!(called,2);
    }
    #[test] fn center_is_bounded_generic_and_cleared_on_disable() {
        let m=Monitor{shared:Arc::new(Shared::default())}; m.enable();
        let mut recent=VecDeque::new();
        let entry=collect_entries(vec![event('a',Category::Handoff),event('a',Category::Handoff)],&mut recent);
        assert_eq!(entry.len(),1);
        {
            let mut state=m.shared.control.lock().unwrap();
            for _ in 0..55{append_center(&mut state.center,entry.clone());}
        }
        let snap=m.snapshot(); assert_eq!(snap.entries.len(),CENTER_LIMIT);
        let encoded=serde_json::to_string(&snap).unwrap(); assert!(!encoded.contains(&"a".repeat(64)));
        assert!(snap.summary().contains("Agent handoff")); assert!(!snap.summary().contains(&"a".repeat(64)));
        m.clear_center(); assert!(m.snapshot().entries.is_empty());
        {append_center(&mut m.shared.control.lock().unwrap().center,entry);}
        m.disable(); assert!(m.snapshot().entries.is_empty());
    }
    #[test] fn stale_epoch_never_current() {
        let shared=Shared::default();
        let m=Monitor{shared:Arc::new(shared)};
        let (a,_)=m.toggle(); assert!(current(&m.shared,a));
        let (b,_)=m.toggle(); assert!(!current(&m.shared,a)); assert!(m.epoch_is(b));
        let (c,_)=m.toggle(); assert!(current(&m.shared,c)); assert!(!current(&m.shared,a));
        let seen=Mutex::new(None);
        finish(&m.shared,c,Display::Expired,&|epoch,display|{ *seen.lock().unwrap()=Some((epoch,display)); });
        assert!(!m.epoch_is(c));
        let (terminal,display)=seen.into_inner().unwrap().unwrap();
        assert!(m.epoch_is(terminal)); assert_eq!(display,Display::Expired);
        m.stop(); assert!(!current(&m.shared,c));
    }
}
