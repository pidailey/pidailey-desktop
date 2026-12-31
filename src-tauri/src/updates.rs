//! Read-only, foreground-only deployment checks. Browser sessions never participate.
//!
//! A release header on the live, public /healthz endpoint is authoritative. Older
//! deployments can fall back to the unauthenticated root document's content hash.
//! A changed revision is offered to the user; the monitor never reloads a page.

use std::{
    io::Read,
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

use reqwest::{blocking::Client, header, redirect::Policy, StatusCode};
use sha2::{Digest, Sha256};
use tauri::Url;
use crate::main_window::MainWindow;

const CHECK_INTERVAL: Duration = Duration::from_secs(30);
// Legacy servers without a revision header may need one public HTML sample.
// Keep this separate from health; a successful HEAD never waits for the GET.
// Explicit server Retry remains health-only and never bypasses this limit.
const LEGACY_ROOT_INTERVAL: Duration = Duration::from_secs(60);
// Wake notifications from native focus, tray, visibility and navigation events
// handle normal transitions. This slow fallback covers missed platform events;
// it never starts a request while the window is inactive.
const EVENT_RECHECK: Duration = Duration::from_secs(10);
// Explicit native show/focus/resize events wake immediately. Hidden fallback
// only recovers a missed OS event and does no network work while inactive.
const IDLE_EVENT_RECHECK: Duration = Duration::from_secs(60);
const RESUME_MIN_INTERVAL: Duration = Duration::from_secs(5);
const MAX_BACKOFF_SECS: u64 = 300;

// Positive bounded jitter reduces synchronized retries; never below the
// healthy 30s cadence or above the five-minute failure cap.
fn retry_interval(failures: u32, jitter_seed: u64) -> Duration {
    if failures == 0 { return CHECK_INTERVAL; }
    let base = 15u64.saturating_mul(1u64 << failures.min(5)).min(MAX_BACKOFF_SECS);
    let jitter = jitter_seed % (base / 10 + 1);
    Duration::from_secs(base.saturating_add(jitter).min(MAX_BACKOFF_SECS))
}
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const ROOT_LIMIT: u64 = 256 * 1024;
const REVISION_HEADER: &str = "x-pidailey-ui-revision";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Service {
    Workflow,
    Console,
}

impl Service {
    fn origin(self) -> &'static str {
        match self {
            Self::Workflow => "https://workflow.pidailey.workers.dev",
            Self::Console => "https://console.pidailey.workers.dev",
        }
    }

    fn from_url(url: &Url) -> Option<Self> {
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port_or_known_default() != Some(443)
        {
            return None;
        }
        match url.host_str()? {
            "workflow.pidailey.workers.dev" => Some(Self::Workflow),
            "console.pidailey.workers.dev" => Some(Self::Console),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Workflow => 0,
            Self::Console => 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Revision {
    Stamp(String),
    Root([u8; 32]),
}

fn parse_stamp(value: &str) -> Option<Revision> {
    // A content SHA-256 digest is public metadata, not a user/session identifier.
    if value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        Some(Revision::Stamp(value.to_owned()))
    } else {
        None
    }
}

/// Fresh observation of the public edge endpoint only, not authenticated
/// Workflow readiness or the status of any private provider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reachability {
    #[default]
    Unknown,
    Connected,
    Unreachable,
    Paused,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub reachability: Reachability,
    pub update_available: bool,
}

#[derive(Default)]
struct ServiceState {
    health: Reachability,
    current: Option<Revision>,
    observed: Option<Revision>,
    saw_stamp: bool,
    // Preserve a real pending fallback update when a release adds the header.
    fallback_pending: bool,
    last_poll: Option<Instant>,
    last_root_poll: Option<Instant>,
    epoch: u64,
    failures: u32,
    jitter_seed: u64,
    last_public_result: Option<Reachability>,
    last_health_success: Option<(Instant, Duration)>,
    last_revision_success: Option<Instant>,
    retry_requested: bool,
}

impl ServiceState {
    fn pending(&self) -> bool {
        self.fallback_pending
            || matches!((&self.current, &self.observed), (Some(a), Some(b)) if a != b)
    }

    fn observe(&mut self, revision: Revision) {
        match &revision {
            Revision::Root(_) if self.saw_stamp => return, // temporary missing header
            Revision::Stamp(_) if !self.saw_stamp => {
                // The two revision sources are not comparable. Establish a new
                // baseline rather than claiming a deployment that we cannot prove.
                self.fallback_pending = self.pending();
                self.saw_stamp = true;
                self.current = Some(revision.clone());
            }
            _ => {}
        }

        if self.current.is_none() {
            self.current = Some(revision.clone());
        }
        self.observed = Some(revision);
    }

    fn mark_refreshed(&mut self) {
        // Acknowledge only a revision already observed, never predict a future one.
        self.current = self.observed.clone();
        self.fallback_pending = false;
        // Discard a request started before the explicit refresh; its result may
        // describe a page older than the copy the user just requested.
        self.epoch = self.epoch.wrapping_add(1);
    }

    fn begin_poll(&mut self, now: Instant, interval: Duration) -> Option<u64> {
        if self
            .last_poll
            .is_some_and(|last| now.saturating_duration_since(last) < interval)
        {
            return None;
        }
        self.last_poll = Some(now);
        Some(self.epoch)
    }

    fn begin_root_poll(&mut self, now: Instant, epoch: u64) -> bool {
        if self.epoch != epoch || self.saw_stamp ||
            self.last_root_poll.is_some_and(|last| now.saturating_duration_since(last) < LEGACY_ROOT_INTERVAL) {
            return false;
        }
        self.last_root_poll = Some(now);
        true
    }

    fn finish_root_poll(&mut self, epoch: u64, revision: Revision, now: Instant) {
        if self.epoch == epoch && !self.saw_stamp && matches!(&revision, Revision::Root(_)) {
            self.observe(revision);
            self.last_revision_success = Some(now);
        }
    }

    fn finish_poll(&mut self, epoch: u64, revision: Revision) {
        if self.epoch == epoch {
            self.observe(revision);
        }
    }

    #[cfg(test)]
    fn interval(&self, resume: bool) -> Duration {
        self.resource_interval(resume, false)
    }

    fn resource_interval(&self, resume: bool, resource_saving: bool) -> Duration {
        if resume || self.retry_requested { RESUME_MIN_INTERVAL }
        else {
            let interval = retry_interval(self.failures, self.jitter_seed);
            if resource_saving { interval.max(Duration::from_secs(60)) } else { interval }
        }
    }

    fn record_probe(&mut self, result: &ProbeResult, now: Instant, active: bool, epoch: u64) {
        if self.epoch != epoch { return; }
        self.record_health(result.reachability, active);
        self.last_public_result = Some(result.reachability);
        if result.reachability == Reachability::Connected {
            self.failures = 0;
            if let Some(latency) = result.health_latency {
                self.last_health_success = Some((now, latency));
            }
            if result.revision.is_some() { self.last_revision_success = Some(now); }
        } else {
            self.failures = self.failures.saturating_add(1);
        }
    }

    fn invalidate_health(&mut self) {
        self.health = Reachability::Unknown;
    }

    fn record_health(&mut self, health: Reachability, foreground: bool) {
        self.health = if foreground {
            health
        } else {
            Reachability::Unknown
        };
    }
}

#[derive(Default)]
struct State {
    services: [ServiceState; 2],
    resource_saving: bool,
}

impl State {
    fn get(&self, service: Service) -> &ServiceState {
        &self.services[service.index()]
    }

    fn get_mut(&mut self, service: Service) -> &mut ServiceState {
        &mut self.services[service.index()]
    }
}

fn public_client() -> reqwest::Result<Client> {
    Client::builder()
        .redirect(Policy::none())
        .connect_timeout(REQUEST_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .user_agent("Pidailey Desktop deployment monitor")
        // reqwest's cookie feature is intentionally not enabled.
        .build()
}

struct ProbeResult {
    reachability: Reachability,
    revision: Option<Revision>,
    health_latency: Option<Duration>,
}

fn poll_deployed(
    client: &Client,
    service: Service,
    allow_fallback: bool,
    still_foreground: impl FnOnce() -> bool,
    on_health: impl FnOnce(ProbeResult),
) -> Option<Revision> {
    let origin = service.origin();
    let started = Instant::now();
    let unreachable = ProbeResult {
        reachability: Reachability::Unreachable,
        revision: None,
        health_latency: None,
    };
    let Ok(response) = client
        .head(format!("{origin}/healthz"))
        .header(header::CACHE_CONTROL, "no-cache, no-store")
        .send()
    else {
        on_health(unreachable);
        return None;
    };

    if response.status() != StatusCode::OK {
        on_health(unreachable);
        return None;
    }
    let health_latency = Some(started.elapsed());
    // Health and revision evidence are independent: HTTP 200 is reachable
    // even if the revision header is malformed, missing, or fallback fails.
    let missing_stamp = response.headers().get(REVISION_HEADER).is_none();
    let revision = response.headers().get(REVISION_HEADER)
        .and_then(|stamp| stamp.to_str().ok()).and_then(parse_stamp);
    drop(response); // the same credential-free Client retains its connection pool
    // Publish actual HEAD evidence before even considering the slower legacy GET.
    on_health(ProbeResult {
        reachability: Reachability::Connected,
        revision,
        health_latency,
    });
    // An absent stamp permits legacy fallback; malformed or previously valid
    // stamps do not. The foreground gate also checks epoch and separate cooldown.
    if missing_stamp && allow_fallback && still_foreground() {
        root_revision(client, service)
    } else {
        None
    }
}

fn root_revision(client: &Client, service: Service) -> Option<Revision> {
    let origin = service.origin();

    // Legacy deployment compatibility. Only the public document is sampled.
    // This covers the Workflow root's content-addressed app/style URLs and the
    // Console's public lock page; the header is required for full Console UI
    // detection. No scripts execute and no authenticated endpoint is requested.
    let response = client
        .get(format!("{origin}/"))
        .header(header::CACHE_CONTROL, "no-cache, no-store")
        .header(header::ACCEPT, "text/html")
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .ok()?;
    if response.status() != StatusCode::OK
        || !response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .is_some_and(|t| t.trim().eq_ignore_ascii_case("text/html"))
            })
        || response.content_length().is_some_and(|n| n > ROOT_LIMIT)
        || response
            .headers()
            .get(header::CONTENT_ENCODING)
            .is_some_and(|v| !v.to_str().is_ok_and(|s| s.eq_ignore_ascii_case("identity")))
    {
        return None;
    }
    let mut body = Vec::new();
    response.take(ROOT_LIMIT + 1).read_to_end(&mut body).ok()?;
    if body.is_empty() || body.len() as u64 > ROOT_LIMIT {
        return None;
    }
    Some(Revision::Root(Sha256::digest(&body).into()))
}

fn is_foreground(window: &MainWindow) -> bool {
    window.is_visible().unwrap_or(false)
        && window.is_focused().unwrap_or(false)
        && !window.is_minimized().unwrap_or(true)
}

fn active_service(window: &MainWindow) -> Option<Service> {
    window.url().ok().as_ref().and_then(Service::from_url)
}

/// Event-directed wait signal with a generation counter so an event arriving
/// during a bounded HTTP request cannot be lost before the worker waits.
#[derive(Default)]
struct WakeSignal {
    generation: Mutex<u64>,
    changed: Condvar,
}

impl WakeSignal {
    fn notify(&self) {
        if let Ok(mut generation) = self.generation.lock() {
            *generation = generation.wrapping_add(1);
            self.changed.notify_one();
        }
    }

    fn generation(&self) -> Option<u64> {
        self.generation.lock().ok().map(|generation| *generation)
    }

    fn wait(&self, previous: u64, timeout: Duration) {
        if let Ok(generation) = self.generation.lock() {
            let _wait = self.changed.wait_timeout_while(generation, timeout, |current| {
                *current == previous
            });
        }
    }
}

#[derive(Clone)]
pub struct Monitor {
    window: MainWindow,
    state: Arc<Mutex<State>>,
    signal: Arc<WakeSignal>,
}

impl Monitor {
    /// Notify the monitor of native focus, visibility, tray or navigation changes.
    /// Does not issue any network request on its own.
    pub fn wake(&self) {
        self.signal.notify();
    }

    /// Snapshot of public edge observations only. No network calls, raw path,
    /// account data or credentials. Age uses monotonic time.
    pub fn diagnostics_text(&self) -> String {
        let Some(service) = active_service(&self.window) else {
            return "Pidailey • Connection\nNo public endpoint selected.".into();
        };
        let foreground = is_foreground(&self.window);
        let Ok(state) = self.state.lock() else {
            return "Pidailey • Connection\nConnection information unavailable.".into();
        };
        let site = state.get(service);
        let name = match service { Service::Workflow => "Workflow", Service::Console => "Console" };
        let status = if !foreground {
            match site.last_public_result {
                Some(Reachability::Connected) => "Paused · Last check connected",
                Some(Reachability::Unreachable) => "Paused · Last check offline",
                _ => "Paused",
            }
        } else {
            match site.health {
                Reachability::Connected => "Connected",
                Reachability::Unreachable => "Offline — public server unreachable",
                Reachability::Paused => "Paused",
                Reachability::Unknown => "Checking",
            }
        };
        let health = site.last_health_success.map(|(at, latency)|
            format!("{}s ago · {} ms", at.elapsed().as_secs(), latency.as_millis()))
            .unwrap_or_else(|| "Not observed".into());
        let revision = site.last_revision_success.map(|at| format!("{}s ago", at.elapsed().as_secs()))
            .unwrap_or_else(|| "Not observed".into());
        format!("Pidailey • {name}\n{status}\n\nLast successful public health check: {health}\nLast successful revision check: {revision}\n\nChecks pause in the background. Retry checks the server without reloading your workspace.")
    }

    /// Native setting: reduce the healthy foreground cadence; no background
    /// requests are enabled by either mode.
    pub fn set_resource_saving(&self, enabled: bool) {
        if let Ok(mut state) = self.state.lock() {
            state.resource_saving = enabled;
        }
        self.wake();
    }

    /// Explicit retry, still foreground-only and rate-limited per origin.
    pub fn retry(&self) {
        if let Some(service) = active_service(&self.window) {
            if let Ok(mut state) = self.state.lock() {
                state.get_mut(service).retry_requested = true;
            }
        }
        self.wake();
    }

    /// Called only after a user requests a reload. The awakened worker clears
    /// the observed revision indicator. No network or navigation occurs here.
    pub fn mark_refreshed(&self) {
        if let Some(service) = active_service(&self.window) {
            if let Ok(mut state) = self.state.lock() {
                state.get_mut(service).mark_refreshed();
            }
        }
        self.wake();
    }
}

/// Start one monitor. The callback runs on its worker thread and only when the
/// combined reachability or pending revision changes. Dispatch UI operations
/// to the main thread if required by the native platform.
pub fn start(
    window: MainWindow,
    on_status: impl Fn(Status) + Send + Sync + 'static,
) -> Monitor {
    let monitor = Monitor {
        window: window.clone(),
        state: Arc::default(),
        signal: Arc::default(),
    };
    let worker_state = Arc::clone(&monitor.state);
    let signal = Arc::clone(&monitor.signal);

    // No browser cookies, native credential store or remote filesystem access.
    // Failure to initialize leaves the manual Refresh action usable.
    let _ = thread::Builder::new()
        .name("pidailey-deployment-check".into())
        .spawn(move || {
            let Ok(client) = public_client() else {
                return;
            };
            let mut last_status = None;
            let mut previous_active = None;
            let mut resume_pending = false;
            loop {
                let Some(wake_generation) = signal.generation() else {
                    break;
                };
                let visible = match window.is_visible() {
                    Ok(value) => value,
                    Err(_) => break, // app window closed
                };
                let foreground = visible
                    && window.is_focused().unwrap_or(false)
                    && !window.is_minimized().unwrap_or(true);
                let selected = active_service(&window);
                let active = selected.filter(|_| foreground);

                let status = {
                    let Ok(mut state) = worker_state.lock() else {
                        break;
                    };
                    if previous_active != active {
                        if let Some(previous) = previous_active {
                            state.get_mut(previous).invalidate_health();
                        }
                        if let Some(current) = active {
                            state.get_mut(current).invalidate_health();
                        }
                        // Returning from idle requires a fresh check. Brief
                        // focus flapping cannot cause more than one request
                        // per five seconds for the same origin.
                        previous_active = active;
                        resume_pending = active.is_some();
                    }
                    Status {
                        reachability: if !foreground {
                            Reachability::Paused
                        } else {
                            active
                                .map(|service| state.get(service).health)
                                .unwrap_or(Reachability::Unknown)
                        },
                        update_available: selected
                            .is_some_and(|service| state.get(service).pending()),
                    }
                };

                if last_status != Some(status) {
                    last_status = Some(status);
                    on_status(status);
                }

                if let Some(service) = active {
                    let interval = worker_state.lock().ok()
                        .map(|state| state.get(service).resource_interval(resume_pending, state.resource_saving))
                        .unwrap_or(CHECK_INTERVAL);
                    let check = worker_state.lock().ok().and_then(|mut state| {
                        let site = state.get_mut(service);
                        let epoch = site.begin_poll(Instant::now(), interval)?;
                        // Process-specific mix avoids synchronized fleet retry bursts.
                        site.jitter_seed = site.jitter_seed.wrapping_add(
                            (std::process::id() as u64).wrapping_mul(0x9e3779b9)
                            ^ service.index() as u64 ^ wake_generation
                        );
                        site.retry_requested = false;
                        Some((epoch, !site.saw_stamp))
                    });

                    if let Some((epoch, allow_fallback)) = check {
                        // Do not initiate a new HEAD if a native hide/focus
                        // event arrived between state inspection and dispatch.
                        if !is_foreground(&window) || active_service(&window) != Some(service) {
                            continue;
                        }
                        resume_pending = false;
                        let fallback = poll_deployed(
                            &client,
                            service,
                            allow_fallback,
                            || {
                                if !is_foreground(&window) || active_service(&window) != Some(service) {
                                    return false;
                                }
                                let due = worker_state.lock().ok().is_some_and(|mut state| {
                                    state.get_mut(service).begin_root_poll(Instant::now(), epoch)
                                });
                                due && is_foreground(&window) && active_service(&window) == Some(service)
                            },
                            |result| {
                                let still_active =
                                    is_foreground(&window) && active_service(&window) == Some(service);
                                let immediate = worker_state.lock().ok().and_then(|mut state| {
                                    let site = state.get_mut(service);
                                    // An in-flight HEAD may finish after hide; its
                                    // revision remains useful but its health is not fresh.
                                    if site.epoch != epoch { return None; }
                                    site.record_probe(&result, Instant::now(), still_active, epoch);
                                    if let Some(revision) = result.revision {
                                        site.finish_poll(epoch, revision);
                                    }
                                    still_active.then(|| Status {
                                        reachability: site.health,
                                        update_available: site.pending(),
                                    })
                                });
                                // The state lock is dropped before any UI callback.
                                // No root response is needed to show verified reachability.
                                if let Some(status) = immediate {
                                    if last_status != Some(status) {
                                        last_status = Some(status);
                                        on_status(status);
                                    }
                                }
                            },
                        );
                        if let Some(revision) = fallback {
                            if let Ok(mut state) = worker_state.lock() {
                                // Legacy revision can still be observed after hide,
                                // but never mutates health or bypasses refresh fencing.
                                state.get_mut(service).finish_root_poll(epoch, revision, Instant::now());
                            }
                        }
                        // Re-evaluate foreground and publish status immediately
                        // instead of waiting for another event/timer.
                        continue;
                    }

                    let remaining = worker_state
                        .lock()
                        .ok()
                        .and_then(|state| state.get(service).last_poll)
                        .map(|last| interval.saturating_sub(last.elapsed()))
                        .unwrap_or(EVENT_RECHECK);
                    // Event-aware wake. The slow fallback is only to cover
                    // platforms which miss a native visibility/navigation event.
                    signal.wait(wake_generation, remaining.min(EVENT_RECHECK));
                } else {
                    // Idle/tray has no scheduled network checks whatsoever.
                    signal.wait(wake_generation, IDLE_EVENT_RECHECK);
                }
            }
        });

    monitor
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(byte: u8) -> Revision {
        Revision::Root([byte; 32])
    }

    fn stamp(hex_digit: char) -> Revision {
        parse_stamp(&hex_digit.to_string().repeat(64)).unwrap()
    }

    #[test]
    fn restricts_checks_to_exact_owned_https_origins() {
        for valid in [
            "https://workflow.pidailey.workers.dev/",
            "https://console.pidailey.workers.dev:443/dashboard",
        ] {
            assert!(Service::from_url(&Url::parse(valid).unwrap()).is_some());
        }
        for invalid in [
            "http://workflow.pidailey.workers.dev/",
            "https://workflow.pidailey.workers.dev.evil.example/",
            "https://evil.example/?target=workflow.pidailey.workers.dev",
            "https://workflow.pidailey.workers.dev:8443/",
            "https://someone@workflow.pidailey.workers.dev/",
            "file:///tmp/test",
            "https://workflow.pidailey.workers.dev./",
        ] {
            assert!(Service::from_url(&Url::parse(invalid).unwrap()).is_none());
        }
    }

    #[test]
    fn validates_public_stamp_shape() {
        assert!(parse_stamp(&"a".repeat(64)).is_some());
        for invalid in ["", "secret", "abcd XYZ", &"G".repeat(64), &"a".repeat(63)] {
            assert!(parse_stamp(invalid).is_none());
        }
    }

    #[test]
    fn first_observations_and_identical_revisions_are_not_updates() {
        let mut state = ServiceState::default();
        assert!(!state.pending());
        state.observe(root(1));
        assert!(!state.pending());
        state.observe(root(1));
        assert!(!state.pending());
        state.observe(stamp('a'));
        assert!(!state.pending());
        state.observe(stamp('a'));
        assert!(!state.pending());
    }

    #[test]
    fn changed_deployment_pending_until_user_refresh() {
        let mut state = ServiceState::default();
        state.observe(stamp('a'));
        state.observe(stamp('b'));
        assert!(state.pending());
        state.observe(stamp('b'));
        assert!(state.pending());
        // Missing header must not clear or fabricate a pending revision.
        state.observe(root(9));
        assert!(state.pending());
        state.mark_refreshed();
        assert!(!state.pending());
        state.observe(root(10));
        assert!(!state.pending());
        state.observe(stamp('c'));
        assert!(state.pending());
    }

    #[test]
    fn fallback_to_stamp_preserves_proven_change_but_not_false_positive() {
        let mut state = ServiceState::default();
        state.observe(root(1));
        state.observe(root(2));
        assert!(state.pending());
        state.observe(stamp('a'));
        assert!(state.pending());
        state.mark_refreshed();
        assert!(!state.pending());
        state.observe(stamp('a'));
        assert!(!state.pending());
    }

    #[test]
    fn separate_origins_and_thirty_second_cooldown() {
        let mut state = State::default();
        let t = Instant::now();
        let workflow = state.get_mut(Service::Workflow);
        assert_eq!(workflow.begin_poll(t, CHECK_INTERVAL), Some(0));
        workflow.observe(root(1));
        workflow.observe(root(2));
        assert_eq!(workflow.begin_poll(t + Duration::from_secs(29), CHECK_INTERVAL), None);
        assert_eq!(workflow.begin_poll(t + CHECK_INTERVAL, CHECK_INTERVAL), Some(0));
        let console = state.get_mut(Service::Console);
        assert_eq!(console.begin_poll(t, CHECK_INTERVAL), Some(0));
        assert!(!console.pending());
        assert!(state.get(Service::Workflow).pending());
    }

    #[test]
    fn ignores_in_flight_result_from_before_manual_reload() {
        let mut state = ServiceState::default();
        state.observe(stamp('a'));
        let t = Instant::now();
        let epoch = state.begin_poll(t, CHECK_INTERVAL).unwrap();
        state.mark_refreshed();
        state.finish_poll(epoch, stamp('b'));
        assert!(!state.pending());
        let later = state.begin_poll(t + CHECK_INTERVAL, CHECK_INTERVAL).unwrap();
        state.finish_poll(later, stamp('b'));
        assert!(state.pending());
    }

    #[test]
    fn reachability_is_independent_of_pending_revision_and_pauses_safely() {
        let mut state = ServiceState::default();
        assert_eq!(state.health, Reachability::Unknown);
        state.observe(stamp('a'));
        state.observe(stamp('b'));
        state.record_health(Reachability::Connected, true);
        assert_eq!(state.health, Reachability::Connected);
        assert!(state.pending());
        state.record_health(Reachability::Unreachable, true);
        assert_eq!(state.health, Reachability::Unreachable);
        assert!(state.pending());
        state.invalidate_health();
        assert_eq!(state.health, Reachability::Unknown);
        state.record_health(Reachability::Connected, false);
        assert_eq!(state.health, Reachability::Unknown);
        assert!(state.pending());
    }

    #[test]
    fn returning_foreground_cannot_bypass_minimum_poll_interval() {
        let mut state = ServiceState::default();
        let t = Instant::now();
        assert_eq!(state.begin_poll(t, CHECK_INTERVAL), Some(0));
        assert_eq!(state.begin_poll(t + Duration::from_secs(4), RESUME_MIN_INTERVAL), None);
        assert_eq!(state.begin_poll(t + RESUME_MIN_INTERVAL, RESUME_MIN_INTERVAL), Some(0));
        assert_eq!(state.begin_poll(t + Duration::from_secs(10), CHECK_INTERVAL), None);
    }

    #[test]
    fn retries_are_bounded_and_recover_to_healthy_cadence() {
        for seed in [0, 1, u64::MAX, 12345] {
            assert_eq!(retry_interval(0, seed), CHECK_INTERVAL);
            let values: Vec<_> = (1..=20).map(|n| retry_interval(n, seed)).collect();
            assert!(values.windows(2).all(|pair| pair[0] <= pair[1]));
            assert!(values.iter().all(|d| *d >= CHECK_INTERVAL && *d <= Duration::from_secs(300)));
        }
        let mut state = ServiceState::default();
        let failure = ProbeResult { reachability: Reachability::Unreachable, revision: None, health_latency: None };
        let ok = ProbeResult { reachability: Reachability::Connected, revision: Some(stamp('a')), health_latency: Some(Duration::from_millis(100)) };
        state.record_probe(&failure, Instant::now(), true, 0);
        state.record_probe(&failure, Instant::now(), true, 0);
        assert!(state.interval(false) >= Duration::from_secs(60));
        state.record_probe(&ok, Instant::now(), true, 0);
        assert_eq!(state.interval(false), CHECK_INTERVAL);
        assert_eq!(state.resource_interval(false, true), Duration::from_secs(60));
        assert_eq!(state.resource_interval(true, true), RESUME_MIN_INTERVAL);
        assert!(state.last_health_success.is_some());
        assert!(state.last_revision_success.is_some());
    }

    #[test]
    fn explicit_retry_waits_for_minimum_interval_and_stale_probe_does_not_overwrite() {
        let mut state = ServiceState::default();
        let t = Instant::now();
        state.begin_poll(t, CHECK_INTERVAL).unwrap();
        state.retry_requested = true;
        assert_eq!(state.interval(false), RESUME_MIN_INTERVAL);
        let interval = state.interval(false);
        assert!(state.begin_poll(t + Duration::from_secs(4), interval).is_none());
        state.mark_refreshed();
        let failure = ProbeResult { reachability: Reachability::Unreachable, revision: None, health_latency: None };
        state.record_probe(&failure, t, true, 0);
        assert_eq!(state.failures, 0);
        assert_eq!(state.health, Reachability::Unknown);
    }

    #[test]
    fn legacy_root_sampling_is_separate_and_rate_limited() {
        let mut state = ServiceState::default();
        let t = Instant::now();
        assert!(state.begin_root_poll(t, 0));
        // Resume/server Retry may perform a HEAD after five seconds, not a GET.
        state.retry_requested = true;
        assert!(!state.begin_root_poll(t + RESUME_MIN_INTERVAL, 0));
        assert!(!state.begin_root_poll(t + CHECK_INTERVAL, 0));
        assert!(state.begin_root_poll(t + LEGACY_ROOT_INTERVAL, 0));
        state.observe(stamp('a'));
        assert!(!state.begin_root_poll(t + LEGACY_ROOT_INTERVAL * 2, 0));
    }

    #[test]
    fn stale_or_new_stamp_never_accepts_legacy_root_result() {
        let mut state = ServiceState::default();
        let t = Instant::now();
        assert!(state.begin_root_poll(t, 0));
        state.record_health(Reachability::Connected, true);
        state.finish_root_poll(0, root(1), t);
        assert_eq!(state.last_revision_success, Some(t));
        assert_eq!(state.health, Reachability::Connected);
        state.mark_refreshed();
        assert!(!state.begin_root_poll(t + LEGACY_ROOT_INTERVAL, 0));
        state.finish_root_poll(0, root(2), t + LEGACY_ROOT_INTERVAL);
        assert!(!state.pending());
        let epoch = state.epoch;
        assert!(state.begin_root_poll(t + LEGACY_ROOT_INTERVAL, epoch));
        state.observe(stamp('a'));
        state.finish_root_poll(epoch, root(3), t + LEGACY_ROOT_INTERVAL * 2);
        assert_eq!(state.last_revision_success, Some(t));
        assert!(!state.pending());
    }

    #[test]
    fn wake_signal_tracks_event_generation_without_losing_a_notification() {
        let signal = WakeSignal::default();
        let before = signal.generation().unwrap();
        signal.notify();
        assert_ne!(signal.generation(), Some(before));
        // A signal delivered before wait must make the condition false.
        signal.wait(before, Duration::from_secs(1));
    }

}
