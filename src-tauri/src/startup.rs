//! The splash is a one-time native launch surface, not a remote web overlay.
//! A real main-page load reveals the app when setup is ready. A bounded
//! watchdog handles slow/offline startup; manual window actions retire it.
use std::{sync::{Condvar, Mutex}, time::{Duration, Instant}};

// Exact, native-only cold launch option. No path, URL, env or argv[0]
// content can select this profile; extra flags never activate it.
pub fn local_workspace_preview<A:AsRef<std::ffi::OsStr>>(argv:&[A])->bool {
    argv.len()==2 && argv[1].as_ref()==std::ffi::OsStr::new("--local-workspace-preview")
}

pub const STARTUP_LIMIT: Duration = Duration::from_secs(12);

#[derive(Debug)]
struct State { pending: bool, ready: bool, requested: bool }
pub struct Startup {
    state: Mutex<State>,
    changed: Condvar,
    created: Instant,
}
impl Startup {
    pub fn new() -> Self {
        Self { state: Mutex::new(State { pending: true, ready: false, requested: false }),
            changed: Condvar::new(), created: Instant::now() }
    }
    pub fn pending(&self) -> bool { self.state.lock().map(|s| s.pending).unwrap_or(false) }
    pub fn request(&self) {
        if let Ok(mut s) = self.state.lock() { if s.pending { s.requested = true; } }
    }
    pub fn setup_complete(&self) {
        if let Ok(mut s) = self.state.lock() { s.ready = true; }
    }
    pub fn should_reveal(&self) -> bool {
        self.state.lock().map(|s| s.pending && s.ready && s.requested).unwrap_or(false)
    }
    // Idempotent. Called on the UI thread after the main window was shown,
    // or after a deliberate native hide. Wakes the watchdog immediately.
    pub fn finish(&self) {
        if let Ok(mut s) = self.state.lock() {
            s.pending = false;
            self.changed.notify_all();
        }
    }
    // True iff the startup remains pending at the real elapsed deadline.
    pub fn wait_for_deadline(&self) -> bool {
        self.wait_for(STARTUP_LIMIT.saturating_sub(self.created.elapsed()))
    }
    fn wait_for(&self, duration: Duration) -> bool {
        let Ok(s) = self.state.lock() else { return false };
        self.changed.wait_timeout_while(s, duration, |state| state.pending)
            .map(|(state, timeout)| state.pending && timeout.timed_out()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn fast_load_waits_only_for_actual_setup() {
        let startup=Startup::new();
        startup.request(); assert!(!startup.should_reveal());
        startup.setup_complete(); assert!(startup.should_reveal());
        startup.finish(); assert!(!startup.should_reveal());
    }
    #[test] fn canonical_page_after_setup_reveals_immediately() {
        let startup=Startup::new();
        startup.setup_complete(); assert!(!startup.should_reveal());
        startup.request(); assert!(startup.should_reveal());
    }
    #[test] fn manual_action_or_failed_splash_retires_startup() {
        let startup=Startup::new();
        startup.finish(); startup.setup_complete(); startup.request();
        assert!(!startup.pending()); assert!(!startup.should_reveal());
        assert!(!startup.wait_for(Duration::from_secs(10)));
    }
    #[test] fn watchdog_is_bounded_and_can_be_cancelled() {
        let startup=std::sync::Arc::new(Startup::new());
        assert!(startup.wait_for(Duration::ZERO));
        let watcher=startup.clone();
        let thread=std::thread::spawn(move || watcher.wait_for(Duration::from_secs(2)));
        startup.finish(); assert!(!thread.join().unwrap());
    }
}
