//! One native dispatcher for the on-demand local desktop panel and fixed menus.
//! No actions are registered as commands for the remote workspace.
use crate::{
    desktop_autostart, desktop_panel::{self, PanelAction, PanelData, Section},
    desktop_preferences::Preferences, desk_actions::{self, DeskAction},
    downloads::Downloads, notifications, sdk_manager::SdkManager,
    browser_open, is_foreground, open_fixed_service, show_existing_main,
    show_window, startup_idle, wake, Indicator, MainWindow, MonitorSlot, NotificationUi,
    Service, ShellState,
};
use std::sync::{atomic::Ordering, Arc, Mutex};
use std::time::Instant;
use tauri::AppHandle;

#[derive(Clone)]
pub(crate) struct DesktopControls {
    pub prefs: Preferences,
    pub sdk: SdkManager,
    pub notices: notifications::Monitor,
    pub notice_ui: NotificationUi,
    pub downloads: Arc<Mutex<Downloads>>,
    pub monitor: MonitorSlot,
    pub window_state: ShellState,
    pub indicator: Indicator,
    pub pending_load: Arc<Mutex<Option<Service>>>,
}
impl DesktopControls {
    fn active_monitor(&self) -> Option<crate::updates::Monitor> {
        self.monitor.lock().ok().and_then(|slot| slot.clone())
    }
    fn cancel_download_approval(&self) {
        if let Ok(mut tracker) = self.downloads.lock() { tracker.cancel_approval(); }
    }
    fn panel_data(&self) -> PanelData {
        let diagnostics = self.active_monitor()
            .map(|monitor| monitor.diagnostics_text())
            .unwrap_or_else(|| "Pidailey • Connection\nConnection information unavailable.".into());
        let downloads = self.downloads.lock().map(|mut tracker| tracker.summary(Instant::now()))
            .unwrap_or_else(|_| "Download status unavailable.".into());
        PanelData {
            settings: format!("{}\n\nStartup registration: {}\n\nSigned native updates: disabled until release trust is provisioned. Website updates are independent.",
                self.prefs.summary(), desktop_autostart::status().label()),
            sdk: self.sdk.summary(),
            notifications: self.notices.panel_summary(),
            downloads,
            about: desk_actions::about_text(),
            palette: desk_actions::palette_text().into(),
            diagnostics,
            high_contrast: self.prefs.high_contrast(),
        }
    }
    pub fn refresh_open(&self, app: &AppHandle) {
        if desktop_panel::is_open(app) {
            desktop_panel::refresh_open(app, &self.panel_data());
        }
    }
    pub fn show_panel(&self, app: &AppHandle, section: Section) {
        if section != Section::Downloads { self.cancel_download_approval(); }
        // A local panel acquires focus. Pause remote authorization immediately,
        // without waiting for the native Focused(false) event.
        self.window_state.active.store(false, Ordering::Release);
        self.indicator.pause();
        wake(&self.monitor);
        if section == Section::Sdk { self.sdk.detect(); }
        let refresh = self.clone();
        let actions = self.clone();
        let action_app = app.clone();
        if desktop_panel::show(app, section,
            move |_| refresh.panel_data(),
            move |action| actions.action(&action_app, action)).is_err() {
            if let Some(window) = MainWindow::get(app) {
                self.window_state.active.store(is_foreground(&window), Ordering::Release);
                self.indicator.visibility_changed();
                wake(&self.monitor);
            }
        }
    }
    fn apply_notice(&self, result: (u64, notifications::Display)) {
        self.notice_ui.apply(result.1, self.notices.enabled());
    }
    fn sdk_complete(&self, app: &AppHandle, latest: bool) {
        let controls = self.clone();
        let handle = app.clone();
        let done = move || {
            let dispatch = handle.clone();
            let _ = handle.run_on_main_thread(move || controls.refresh_open(&dispatch));
        };
        if latest { let _ = self.sdk.check_latest(done); }
        else { let _ = self.sdk.check_version(done); }
    }
    fn retry(&self, app: &AppHandle) {
        desktop_panel::close(app);
        show_existing_main(app);
        if let Some(monitor) = self.active_monitor() { monitor.retry(); }
    }
    fn refresh_website(&self, app: &AppHandle) {
        self.cancel_download_approval();
        desktop_panel::close(app);
        let Some(window) = MainWindow::get(app) else { return };
        if show_window(&window) { wake(&self.monitor); return; }
        if let Some(service) = window.url().ok().and_then(|url| Service::from_url(&url)) {
            if let Ok(mut pending) = self.pending_load.lock() { *pending = Some(service); }
            if window.reload().is_err() {
                if let Ok(mut pending) = self.pending_load.lock() { *pending = None; }
            }
        }
    }
    fn launch_terminal(&self, app: &AppHandle) {
        if crate::terminal::open_sdk_terminal().is_err() {
            #[cfg(target_os = "windows")]
            if let Some(window) = MainWindow::get(app) { crate::windows_chrome::show_terminal_error(&window); }
            self.sdk.detect();
            #[cfg(not(target_os = "windows"))]
            self.show_panel(app, Section::Sdk);
        }
    }
    fn allow_next_download(&self, app: &AppHandle) -> bool {
        let Some(window) = MainWindow::get(app) else { return false };
        // Bind approval to the actual current site, never the saved selection.
        // The callback independently enforces actual native foreground.
        let Some(service) = window.url().ok().and_then(|url| Service::from_url(&url)) else { return false };
        if startup_idle::is_idle(&window) { return false }
        let allowed = self.downloads.lock().map(|mut tracker| tracker.arm(service, Instant::now())).unwrap_or(false);
        if allowed { desktop_panel::close(app); show_existing_main(app); }
        allowed
    }
    fn open_service(&self, app: &AppHandle, service: Service) {
        self.cancel_download_approval();
        desktop_panel::close(app);
        open_fixed_service(app, service);
        wake(&self.monitor);
    }
    pub fn action(&self, app: &AppHandle, action: PanelAction) {
        use PanelAction::*;
        match action {
            Section(section) => {
                if section != desktop_panel::Section::Downloads { self.cancel_download_approval(); }
                if section == desktop_panel::Section::Sdk { self.sdk.detect(); }
            }
            SdkDetect => self.sdk.detect(),
            SdkCheckVersion => self.sdk_complete(app, false),
            SdkCheckLatest => self.sdk_complete(app, true),
            Terminal => self.launch_terminal(app),
            StartupEnable => { let _ = desktop_autostart::set_registered(true); }
            StartupDisable => { let _ = desktop_autostart::set_registered(false); }
            ResourceStandard | ResourceSaving => {
                if self.prefs.set_resource_saving(matches!(action, ResourceSaving)) {
                    if let Some(monitor) = self.active_monitor() { monitor.set_resource_saving(self.prefs.resource_saving()); }
                }
            }
            AppearanceOled | AppearanceContrast => {
                let _ = self.prefs.set_high_contrast(matches!(action, AppearanceContrast));
            }
            NotificationEnable => self.apply_notice(self.notices.enable()),
            NotificationRemember => self.apply_notice(self.notices.start_remembered()),
            NotificationResume => self.apply_notice(self.notices.resume_saved()),
            NotificationDisable => self.apply_notice(self.notices.disable()),
            NotificationForget => self.apply_notice(self.notices.forget_saved()),
            NotificationClear => self.notices.clear_center(),
            NotificationOpenWorkflow | Workflow => self.open_service(app, Service::Workflow),
            NotificationOpenConsole | Console => self.open_service(app, Service::Console),
            Refresh => self.refresh_website(app),
            Browser => browser_open(&self.window_state.selected().url()),
            NotificationToggle => self.apply_notice(self.notices.toggle()),
            RetryConnection => self.retry(app),
            DownloadAllowNext => { let _ = self.allow_next_download(app); }
            DownloadCancelApproval => self.cancel_download_approval(),
            DownloadRefresh => {},
            DownloadOpenFolder => { let _ = desk_actions::run(app, DeskAction::OpenDownloadsFolder); }
            ReleaseNotes => { let _ = desk_actions::run(app, DeskAction::ReleaseNotes); }
            FeedbackDraft => { let _ = desk_actions::run(app, DeskAction::FeedbackDraft); }
        }
    }
    pub fn handle_menu(&self, app: &AppHandle, id: &str) -> bool {
        let section = match id {
            "desktop_settings" | "tray_desktop_settings" => Section::Settings,
            "desktop_sdk" | "tray_desktop_sdk" => Section::Sdk,
            "desktop_notifications" | "tray_desktop_notifications" => Section::Notifications,
            "desktop_downloads" | "tray_desktop_downloads" => Section::Downloads,
            "desktop_about" | "tray_desktop_about" => Section::About,
            "desktop_palette" | "tray_desktop_palette" => Section::Palette,
            "connection_diagnostics" | "tray_connection_diagnostics" => Section::Diagnostics,
            "allow_download" | "tray_allow_download" => {
                if !self.allow_next_download(app) { self.show_panel(app, Section::Downloads); }
                return true
            }
            _ => return false,
        };
        self.show_panel(app, section);
        true
    }
}
