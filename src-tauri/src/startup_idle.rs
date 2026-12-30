//! Native autostart idle gate. Before the first trusted native activation,
//! the single main WebView is an inert local document; it cannot navigate to
//! a remote or arbitrary local URL. No remote IPC or credentials are exposed.
use crate::{main_window::MainWindow, shell_policy::Service, window_state::Store};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use tauri::{Manager, Url, WebviewUrl};

#[derive(Clone)]
pub struct Gate(Arc<AtomicBool>);
impl Gate {
    pub fn new(autostart: bool) -> Self { Self(Arc::new(AtomicBool::new(autostart))) }
    pub fn is_idle(&self) -> bool { self.0.load(Ordering::Acquire) }
    pub fn initial_url(&self, service: Service) -> WebviewUrl {
        if self.is_idle() { WebviewUrl::App("startup-idle.html".into()) }
        else { WebviewUrl::External(service.url()) }
    }
    pub fn permits_idle(&self, url: &Url) -> bool { self.is_idle() && idle_url(url) }
    fn begin(&self) -> bool { self.0.swap(false, Ordering::AcqRel) }
    fn immediate_failure(&self) { self.0.store(true, Ordering::Release); }
}

// Same exact packaged protocol origins as the existing splash policy, with
// an independent path. No query/fragment/userinfo/ports or host aliases.
fn idle_url(url: &Url) -> bool {
    url.path() == "/startup-idle.html"
        && url.query().is_none() && url.fragment().is_none()
        && url.username().is_empty() && url.password().is_none() && url.port().is_none()
        && ((url.scheme() == "tauri" && url.host_str() == Some("localhost"))
            || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost")))
}
pub fn is_idle(window: &MainWindow) -> bool {
    window.try_state::<Gate>().is_some_and(|gate|gate.is_idle())
}

/// Native app menu/tray/reopen call sites only. Use a fixed Service enum and
/// never render an arbitrary URL. If dispatch immediately fails, keep the
/// local idle gate closed so a later native action can retry.
pub fn activate(window: &MainWindow, desired: Option<Service>) {
    let Some(gate)=window.try_state::<Gate>() else { return };
    if !gate.begin() {return;}
    let service=desired.or_else(||window.try_state::<Store>().map(|s|s.service())).unwrap_or(Service::Workflow);
    if window.navigate(service.url()).is_err() { gate.immediate_failure(); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn only_exact_bundled_idle_url_before_native_activation() {
        let gate=Gate::new(true);
        for allowed in ["tauri://localhost/startup-idle.html","http://tauri.localhost/startup-idle.html",
            "https://tauri.localhost/startup-idle.html"] {
            assert!(gate.permits_idle(&Url::parse(allowed).unwrap()));
        }
        for denied in ["https://workflow.pidailey.workers.dev/startup-idle.html",
            "http://tauri.localhost.evil.test/startup-idle.html","http://tauri.localhost/startup-idle.html?code=x",
            "https://tauri.localhost/startup-idle.html#secret","http://tauri.localhost/index.html",
            "http://user:pass@tauri.localhost/startup-idle.html","http://tauri.localhost:444/startup-idle.html",
            "https://console.pidailey.workers.dev/","file:///startup-idle.html"] {
            assert!(!gate.permits_idle(&Url::parse(denied).unwrap()),"{denied}");
        }
    }
    #[test] fn initial_url_uses_only_packaged_idle_or_fixed_service_root() {
        let idle=Gate::new(true);
        assert!(matches!(idle.initial_url(Service::Console),WebviewUrl::App(path) if path == std::path::PathBuf::from("startup-idle.html")));
        let ordinary=Gate::new(false);
        assert!(matches!(ordinary.initial_url(Service::Workflow),WebviewUrl::External(url) if url==Service::Workflow.url()));
        assert!(matches!(ordinary.initial_url(Service::Console),WebviewUrl::External(url) if url==Service::Console.url()));
    }
    #[test] fn native_activation_is_one_shot_and_dispatch_failure_retries() {
        let gate=Gate::new(true);
        let url=Url::parse("http://tauri.localhost/startup-idle.html").unwrap();
        assert!(gate.begin());
        assert!(!gate.is_idle()&&!gate.permits_idle(&url));
        assert!(!gate.begin());
        gate.immediate_failure();
        assert!(gate.permits_idle(&url));
        assert!(gate.begin());
        assert!(!gate.begin());
    }
}
