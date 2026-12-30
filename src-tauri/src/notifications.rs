//! Opt-in, notification-only desktop device session; not a browser credential.
//! The paired bearer is memory-only and never sent to a WebView or a log.
//! No network requests while disabled (except explicit best-effort revocation).
use std::{
    collections::VecDeque, io::Read,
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

const ROOT: &str = "https://workflow.pidailey.workers.dev/api/desktop-notifications";
const RESPONSE_LIMIT: u64 = 16 * 1024;
const MAX_BATCH: usize = 20;
const DEDUP_LIMIT: usize = 512;
const PAIR_INTERVAL: Duration = Duration::from_secs(5);
const PAIR_WINDOW: Duration = Duration::from_secs(300);
const FEED_INTERVAL: Duration = Duration::from_secs(120);
const BACKOFF: Duration = Duration::from_secs(300);
const MAX_IDLE: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Display {
    Off, Starting, PairCode(String), Active, Waiting, Expired, Unavailable,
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
        }
    }
}

#[derive(Debug, Default)]
struct Control { enabled: bool, epoch: u64, shutdown: bool }
#[derive(Default)]
struct Shared { control: Mutex<Control>, wake: Condvar }
#[derive(Clone)]
pub struct Monitor { shared: Arc<Shared> }

impl Monitor {
    pub fn start<F>(publish: F) -> Self where F: Fn(u64, Display) + Send + 'static {
        let shared = Arc::new(Shared::default());
        let worker = shared.clone();
        thread::spawn(move || run(worker, publish));
        Self { shared }
    }
    pub fn enabled(&self) -> bool {
        self.shared.control.lock().map(|s| s.enabled).unwrap_or(false)
    }
    pub fn epoch_is(&self, epoch: u64) -> bool {
        self.shared.control.lock().map(|s| s.epoch == epoch && !s.shutdown).unwrap_or(false)
    }
    pub fn toggle(&self) -> (u64, Display) {
        let mut control = self.shared.control.lock().expect("notification control");
        control.epoch = control.epoch.wrapping_add(1);
        control.enabled = !control.enabled;
        let result = (control.epoch, if control.enabled { Display::Starting } else { Display::Off });
        self.shared.wake.notify_all();
        result
    }
    pub fn stop(&self) {
        if let Ok(mut control) = self.shared.control.lock() {
            control.epoch = control.epoch.wrapping_add(1);
            control.enabled = false;
            control.shutdown = true;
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
fn finish<F: Fn(u64, Display)>(shared: &Shared, epoch: u64, state: Display, publish: &F) {
    let Ok(mut s) = shared.control.lock() else { return };
    if s.epoch != epoch || s.shutdown { return }
    s.enabled = false;
    s.epoch = s.epoch.wrapping_add(1);
    let terminal_epoch = s.epoch;
    drop(s);
    publish(terminal_epoch, state);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Category { StageCompleted, WorkflowComplete, Handoff, ApprovalWaiting, Blocked }
impl Category {
    fn title(self) -> &'static str {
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
       (feed.has_more && feed.events.is_empty()) ||
       feed.events.iter().any(|event| !hex_id(&event.id) || timestamp(&event.created_at).is_none()) {
        return None;
    }
    Some(next)
}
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
enum Problem { Expired, Unavailable, Retry(Duration), Malformed }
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

fn pair_and_poll<F: Fn(u64, Display)>(
    shared: &Shared, epoch: u64, publish: &F, client: &Client, bearer: &str,
) -> Result<(), Problem> {
    let initial = begin(client, bearer)?;
    if initial.version != 1 || !pair_code(&initial.code) || initial.poll_after_seconds != 5 {
        return Err(Problem::Malformed)
    }
    let deadline = Instant::now() + remaining(&initial.expires_at).ok_or(Problem::Expired)?.min(PAIR_WINDOW);
    if !current(shared, epoch) { return Ok(()) }
    publish(epoch, Display::PairCode(initial.code));
    let (mut after, expiry) = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return Err(Problem::Expired) }
        if !pause(shared, epoch, PAIR_INTERVAL.min(remaining)) { return Ok(()) }
        if Instant::now() >= deadline { return Err(Problem::Expired) }
        match status(client, bearer) {
            Ok(PairStatus::Pending { version: 1, poll_after_seconds: 5 }) => {},
            Ok(PairStatus::Active { version: 1, cursor: value, expires_at, poll_after_seconds: 120 }) => {
                let checkpoint = cursor(&value).ok_or(Problem::Malformed)?;
                let lifetime = remaining_at(&expires_at)?;
                break (checkpoint, Instant::now() + lifetime);
            },
            Ok(_) => return Err(Problem::Malformed),
            Err(Problem::Retry(delay)) => {
                let left = deadline.saturating_duration_since(Instant::now());
                if delay >= left { return Err(Problem::Expired) }
                if !pause(shared, epoch, delay) { return Ok(()) }
            },
            Err(error) => return Err(error),
        }
    };
    if !current(shared, epoch) { return Ok(()) }
    publish(epoch, Display::Active);
    let mut recent = VecDeque::new();
    let mut interval = FEED_INTERVAL;
    // Retain a bounded handful of Linux D-Bus handles; never build a toast backlog.
    #[cfg(target_os = "linux")]
    let mut handles = VecDeque::new();
    loop {
        let left = expiry.saturating_duration_since(Instant::now());
        if left.is_zero() { return Err(Problem::Expired) }
        if !pause(shared, epoch, interval.min(left)) { return Ok(()) }
        if Instant::now() >= expiry { return Err(Problem::Expired) }
        #[cfg(target_os = "linux")]
        while handles.front().is_some_and(|(at, _): &(Instant, _)| at.elapsed() >= MAX_IDLE) {
            handles.pop_front();
        }
        match feed(client, bearer, after) {
            Ok(batch) => {
                let Some(next) = valid_feed(&batch, after) else {
                    publish(epoch, Display::Waiting);
                    interval = BACKOFF;
                    continue;
                };
                if !current(shared, epoch) { return Ok(()) }
                if Instant::now() >= expiry { return Err(Problem::Expired) }
                after = next;
                let categories = new_categories(batch.events, &mut recent);
                publish(epoch, Display::Active);
                interval = if categories.is_empty() && !batch.has_more {
                    (interval.max(FEED_INTERVAL) + Duration::from_secs(60)).min(MAX_IDLE)
                } else { FEED_INTERVAL };
                if let Some((heading, body)) = notice(&categories) {
                    // Serialize the final dispatch against disabling/re-pairing.
                    // Already accepted OS notifications cannot be retracted.
                    let Ok(guard) = shared.control.lock() else { return Ok(()) };
                    if !guard.enabled || guard.epoch != epoch || guard.shutdown { return Ok(()) }
                    if Instant::now() >= expiry { return Err(Problem::Expired) }
                    let mut notification = notify_rust::Notification::new();
                    notification.summary(heading).body(body).appname("Pidailey");
                    #[cfg(target_os = "windows")]
                    notification.app_id(option_env!("PIDAILEY_STORE_AUMID").unwrap_or("dev.pidailey.desktop"));
                    #[cfg(target_os = "linux")]
                    {
                        if let Ok(handle) = notification.show() {
                            if handles.len() == 8 { handles.pop_front(); }
                            handles.push_back((Instant::now(), handle));
                        }
                    }
                    #[cfg(not(target_os = "linux"))]
                    let _ = notification.show();
                    drop(guard);
                }
            },
            Err(Problem::Retry(delay)) => { publish(epoch, Display::Waiting); interval = delay; },
            Err(Problem::Malformed) => { publish(epoch, Display::Waiting); interval = BACKOFF; },
            Err(error) => return Err(error),
        }
    }
}
fn remaining_at(value: &str) -> Result<Duration, Problem> {
    // The server bounds this further to the current authenticated session.
    let lifetime = remaining(value).ok_or(Problem::Expired)?;
    Ok(lifetime.min(Duration::from_secs(86400)))
}
fn run<F: Fn(u64, Display)>(shared: Arc<Shared>, publish: F) {
    #[cfg(target_os = "macos")]
    let _ = notify_rust::set_application("dev.pidailey.desktop");
    loop {
        let epoch = {
            let Ok(control) = shared.control.lock() else { return };
            let Ok(control) = shared.wake.wait_while(control, |s| !s.enabled && !s.shutdown) else { return };
            if control.shutdown { return }
            control.epoch
        };
        let mut raw = Zeroizing::new([0u8;32]);
        if getrandom::fill(&mut *raw).is_err() {
            finish(&shared, epoch, Display::Unavailable, &publish); continue;
        }
        let bearer = Zeroizing::new(URL_SAFE_NO_PAD.encode(&*raw));
        drop(raw);
        let client = match client() {
            Ok(c) => c,
            Err(_) => { finish(&shared, epoch, Display::Unavailable, &publish); continue; }
        };
        if !current(&shared, epoch) { continue }
        let result = pair_and_poll(&shared, epoch, &publish, &client, &bearer);
        // Revoke only if pairing was explicitly cancelled/replaced; expiry is enforced server-side.
        if !current(&shared, epoch) { revoke(&client, &bearer); continue; }
        let label = match result {
            Err(Problem::Expired) => Display::Expired,
            Err(_) => Display::Unavailable,
            Ok(()) => Display::Off,
        };
        finish(&shared, epoch, label, &publish);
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
