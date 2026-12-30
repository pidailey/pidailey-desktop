//! Single on-demand bundled native settings surface, with no remote IPC.
use serde::Serialize;
use std::sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}, Mutex};
use tauri::{Manager, Theme, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    webview::{NewWindowResponse, PageLoadEvent}};

pub const LABEL: &str = "desktop-settings";
const PAGE: &str = "/desktop-settings.html";
const PREFIX: &str = "/desktop-panel-action/";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Section { Settings, Sdk, Notifications, Downloads, About, Palette, Diagnostics }
impl Section {
    fn key(self) -> &'static str {
        match self {
            Self::Settings => "settings", Self::Sdk => "sdk", Self::Notifications => "notifications",
            Self::Downloads => "downloads", Self::About => "about", Self::Palette => "palette", Self::Diagnostics => "diagnostics",
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PanelAction {
    Section(Section), SdkDetect, SdkCheckVersion, SdkCheckLatest, Terminal,
    StartupEnable, StartupDisable, ResourceStandard, ResourceSaving,
    AppearanceOled, AppearanceContrast,
    NotificationEnable, NotificationRemember, NotificationResume, NotificationDisable,
    NotificationForget, NotificationClear, NotificationOpenWorkflow, NotificationOpenConsole,
    Workflow, Console, Refresh, Browser, NotificationToggle, RetryConnection,
    DownloadAllowNext, DownloadCancelApproval, DownloadOpenFolder, DownloadRefresh,
    ReleaseNotes, FeedbackDraft,
}

fn local_origin(url: &Url) -> bool {
    url.query().is_none() && url.fragment().is_none()
        && url.username().is_empty() && url.password().is_none() && url.port().is_none()
        && ((url.scheme() == "tauri" && url.host_str() == Some("localhost"))
            || (matches!(url.scheme(), "http" | "https") && url.host_str() == Some("tauri.localhost")))
}
pub fn panel_url(url: &Url) -> bool { local_origin(url) && url.path() == PAGE }

fn action_url(url: &Url) -> Option<PanelAction> {
    if !local_origin(url) { return None }
    use PanelAction::*;
    Some(match url.path().strip_prefix(PREFIX)? {
        "settings" => Section(self::Section::Settings), "sdk" => Section(self::Section::Sdk),
        "notifications" => Section(self::Section::Notifications), "downloads" => Section(self::Section::Downloads),
        "about" => Section(self::Section::About), "palette" => Section(self::Section::Palette),
        "diagnostics" => Section(self::Section::Diagnostics),
        "sdk-detect" => SdkDetect, "sdk-check-version" => SdkCheckVersion,
        "sdk-check-latest" => SdkCheckLatest, "terminal" => Terminal,
        "startup-enable" => StartupEnable, "startup-disable" => StartupDisable,
        "resource-standard" => ResourceStandard, "resource-saving" => ResourceSaving,
        "appearance-oled" => AppearanceOled, "appearance-contrast" => AppearanceContrast,
        "notification-enable" => NotificationEnable, "notification-remember" => NotificationRemember,
        "notification-resume" => NotificationResume, "notification-disable" => NotificationDisable,
        "notification-forget" => NotificationForget, "notification-clear" => NotificationClear,
        "notification-open-workflow" => NotificationOpenWorkflow, "notification-open-console" => NotificationOpenConsole,
        "workflow" => Workflow, "console" => Console, "refresh" => Refresh, "browser" => Browser,
        "notification_toggle" => NotificationToggle, "retry_connection" => RetryConnection,
        "download_allow_next" => DownloadAllowNext, "download_cancel_approval" => DownloadCancelApproval,
        "download_open_folder" => DownloadOpenFolder, "download_refresh" => DownloadRefresh,
        "release_notes" => ReleaseNotes, "feedback_draft" => FeedbackDraft,
        _ => return None,
    })
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PanelData {
    // Only fixed local display summaries. Never pass credentials, session/cookie
    // data, run names, arbitrary provider text or raw URL/path values.
    pub settings: String,
    pub sdk: String,
    pub notifications: String,
    pub downloads: String,
    pub about: String,
    pub diagnostics: String,
    pub palette: String,
    pub high_contrast: bool,
}
/// Render only the exact trusted packaged local window. Every value becomes
/// textContent; section and appearance have fixed enumerated meanings.
pub fn update(app: &tauri::AppHandle, section: Section, data: &PanelData) {
    let Some(window) = app.get_webview_window(LABEL) else { return };
    if window.label() != LABEL || !window.url().ok().is_some_and(|u| panel_url(&u)) { return }
    let Ok(encoded) = serde_json::to_string(&(section.key(), data)) else { return };
    // U+2028/U+2029 are valid JSON string characters but escape them for older JS runtimes.
    let encoded = encoded.replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029");
    let script = format!(r#"(()=>{{const [section,data]={encoded};for(const key of ['settings','sdk','notifications','downloads','about','diagnostics','palette']){{const target=document.getElementById(key+'-summary');if(target)target.textContent=data[key]||'';const block=document.getElementById('section-'+key);if(block)block.hidden=key!==section;const nav=document.getElementById('nav-'+key);if(nav){{if(key===section)nav.setAttribute('aria-current','page');else nav.removeAttribute('aria-current');}}}}document.body.classList.toggle('high-contrast',data.high_contrast===true);}})()"#);
    // This is the single eval exception in the shell: the exact local panel,
    // rechecked above. No website JS, remote IPC, or untrusted script data.
    if window.label() != LABEL || !window.url().ok().is_some_and(|u| panel_url(&u)) { return }
    let _ = window.eval(&script);
}
pub fn is_open(app: &tauri::AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some_and(|w| w.label() == LABEL
        && w.url().ok().is_some_and(|u| panel_url(&u)))
}
pub fn invalidate_pending(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<PanelState>() { state.intent.fetch_add(1, Ordering::AcqRel); }
}
pub fn close(app: &tauri::AppHandle) {
    invalidate_pending(app);
    if let Some(w) = app.get_webview_window(LABEL) { let _ = w.close(); }
}

#[derive(Clone)]
struct PanelState { section: Arc<Mutex<Section>>, alive: Arc<AtomicBool>, epoch: Arc<AtomicU64>, intent: Arc<AtomicU64> }
impl PanelState {
    fn current(&self, instance: u64) -> bool { self.alive.load(Ordering::Acquire) && self.epoch.load(Ordering::Acquire) == instance }
    fn latest(&self, intent: u64) -> bool { self.intent.load(Ordering::Acquire) == intent }
    fn section(&self) -> Section { self.section.lock().map(|s| *s).unwrap_or(Section::Settings) }
    fn set_section(&self, section: Section) { if let Ok(mut s) = self.section.lock() { *s=section; } }
}
/// Main-thread native call only. The supplied callbacks are not exposed to the
/// remote webview; they capture only trusted native state.
pub fn show(
    app: &tauri::AppHandle, section: Section,
    refresh: impl Fn(Section) -> PanelData + Send + Sync + 'static,
    action: impl Fn(PanelAction) + Send + Sync + 'static,
) -> tauri::Result<()> {
    if let Some(existing) = app.get_webview_window(LABEL) {
        // Section navigation is explicitly fixed; reuse only the exact local panel.
        if existing.url().ok().is_some_and(|u| panel_url(&u)) {
            if let Some(state) = app.try_state::<PanelState>() { state.set_section(section); }
            update(app, section, &refresh(section));
            let _ = existing.show(); let _ = existing.set_focus();
            return Ok(())
        }
        let _ = existing.close();
        return Ok(())
    }
    // Store only panel lifecycle state, not web contents or sensitive data.
    let state = if let Some(state) = app.try_state::<PanelState>() {
        let state = state.inner().clone();
        state.set_section(section);
        state.epoch.fetch_add(1, Ordering::AcqRel);
        state.intent.fetch_add(1, Ordering::AcqRel);
        state.alive.store(true, Ordering::Release);
        state
    } else {
        let state = PanelState { section: Arc::new(Mutex::new(section)), alive: Arc::new(AtomicBool::new(true)), epoch: Arc::new(AtomicU64::new(1)), intent: Arc::new(AtomicU64::new(0)) };
        app.manage(state.clone()); state
    };
    let instance = state.epoch.load(Ordering::Acquire);
    let refresh = Arc::new(refresh); let action = Arc::new(action);
    let nav_app = app.clone(); let nav_state = state.clone();
    let nav_refresh = refresh.clone(); let nav_action = action.clone();
    let page_state = state.clone(); let page_refresh = refresh.clone();
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("desktop-settings.html".into()))
        .title("Pidailey Desktop settings").inner_size(720.0, 620.0).min_inner_size(440.0, 400.0)
        .theme(Some(Theme::Dark)).devtools(false)
        .on_navigation(move |url| {
            if panel_url(url) { return nav_state.current(instance) }
            let Some(what) = action_url(url) else { return false };
            if !nav_state.current(instance) { return false }
            // Superseded queued actions cannot reverse a newer local choice.
            let intent = nav_state.intent.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
            let handle = nav_app.clone(); let state = nav_state.clone();
            let refresh = nav_refresh.clone(); let action = nav_action.clone();
            // Post from the async runtime, not synchronously from Wry's
            // navigation callback (run_on_main_thread can run inline).
            let _ = tauri::async_runtime::spawn(async move {
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if !state.current(instance) || !is_open(&dispatch) { return }
                    if !state.latest(intent) { return }
                    if let PanelAction::Section(next) = what {
                        state.set_section(next);
                        action(what);
                    } else { action(what); }
                    let section = state.section();
                    update(&dispatch, section, &refresh(section));
                });
            });
            false
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_page_load(move |webview, payload| {
            if payload.event() != PageLoadEvent::Finished || !panel_url(payload.url())
                || !page_state.current(instance) { return }
            let app = webview.app_handle().clone(); let state = page_state.clone(); let refresh = page_refresh.clone();
            let _ = tauri::async_runtime::spawn(async move {
                let dispatch = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if state.current(instance) && is_open(&dispatch) {
                        let section = state.section();
                        update(&dispatch, section, &refresh(section));
                    }
                });
            });
        })
        .build()?;
    // Native panel closes/destroys; never hide a second resident webview.
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) && state.current(instance) {
            state.alive.store(false, Ordering::Release);
        }
    });
    Ok(())
}

/// Asynchronous completion: update whichever section is still open, without
/// selecting a new section or opening a hidden panel.
pub fn refresh_open(app: &tauri::AppHandle, data: &PanelData) {
    if !is_open(app) { return }
    if let Some(state) = app.try_state::<PanelState>() { update(app, state.section(), data); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn u(s: &str) -> Url { Url::parse(s).unwrap() }
    #[test] fn newer_native_intent_supersedes_queued_actions_without_reviving_closed_panel() {
        let state = PanelState { section: Arc::new(Mutex::new(Section::Settings)), alive: Arc::new(AtomicBool::new(true)), epoch: Arc::new(AtomicU64::new(1)), intent: Arc::new(AtomicU64::new(0)) };
        let old = state.intent.fetch_add(1,Ordering::AcqRel).wrapping_add(1);
        let new = state.intent.fetch_add(1,Ordering::AcqRel).wrapping_add(1);
        assert!(state.current(1) && state.latest(new));
        assert!(!state.latest(old));
        state.alive.store(false,Ordering::Release);
        assert!(!state.current(1));
        state.epoch.fetch_add(1,Ordering::AcqRel);
        state.alive.store(true,Ordering::Release);
        assert!(!state.current(1));
    }
    #[test] fn exact_panel_page_only() {
        for url in ["tauri://localhost/desktop-settings.html","http://tauri.localhost/desktop-settings.html","https://tauri.localhost/desktop-settings.html"] {
            assert!(panel_url(&u(url)));
        }
        for url in ["https://workflow.pidailey.workers.dev/desktop-settings.html","https://tauri.localhost.evil.test/desktop-settings.html",
            "http://user@tauri.localhost/desktop-settings.html","http://tauri.localhost:1234/desktop-settings.html",
            "http://tauri.localhost/desktop-settings.html?x=1","tauri://localhost/desktop-settings.html#x","tauri://localhost/splash.html"] {
            assert!(!panel_url(&u(url)), "{url}");
        }
    }
    #[test] fn fixed_action_routes_only() {
        assert_eq!(action_url(&u("tauri://localhost/desktop-panel-action/terminal")),Some(PanelAction::Terminal));
        for url in ["https://workflow.pidailey.workers.dev/desktop-panel-action/terminal","https://tauri.localhost.evil.test/desktop-panel-action/terminal",
            "tauri://localhost/desktop-panel-action/terminal?args=x","tauri://localhost/desktop-panel-action/terminal#x",
            "tauri://localhost/desktop-panel-action/%74erminal","tauri://localhost/desktop-panel-action/terminal/extra",
            "tauri://localhost/desktop-panel-action/arbitrary","tauri://localhost/desktop-panel-action/terminal%2F",
            "http://user@tauri.localhost/desktop-panel-action/terminal","http://tauri.localhost:1234/desktop-panel-action/terminal"] {
            assert_eq!(action_url(&u(url)),None,"{url}");
        }
    }
}
