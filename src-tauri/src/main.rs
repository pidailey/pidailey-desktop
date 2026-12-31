#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod main_window;
mod local_workspace_window;
mod local_workspace_bridge;
mod desktop_auth;
mod server_lifecycle;
mod desktop_session_vault;
mod sdk_handoff;
#[cfg(any(target_os="linux",target_os="windows"))]
mod sdk_handoff_write;
mod desktop_mcp_broker;
mod desktop_mcp_external;
mod desktop_mcp_socket_recovery;
#[cfg(target_os="windows")]
mod desktop_mcp_windows;
mod local_mcp_pair;
mod desktop_mcp_agent_broker;
mod local_agent_grant;
mod local_agent_pair;
mod local_agent_worker;
mod local_runtime_process;
#[cfg(target_os="windows")]
mod local_runtime_windows;
mod window_state;
mod startup_idle;
mod native_icons;
mod downloads;
mod desk_actions;
mod desktop_actions;
mod deep_link;
mod desktop_autostart;
mod desktop_controls;
mod desktop_panel;
mod desktop_preferences;
mod sdk_manager;
mod notification_vault;
mod terminal;
#[cfg(any(target_os = "windows", test))]
mod titlebar_layout;
#[cfg(target_os = "windows")]
mod windows_chrome;
mod notifications;
#[cfg(test)]
mod local_workspace_fixtures;
#[cfg(test)]
mod native_read_contract_fixture;
mod shell_policy;
mod startup;
mod updates;
// Compile the local static preview table in tests only. No runtime registration.
#[cfg(test)]
mod local_workflow_static;

use shell_policy::{external_destination, startup_url, Service};
use main_window::MainWindow;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    image::Image,
    menu::{IconMenuItemBuilder, MenuBuilder, MenuItem, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent},
    webview::{NewWindowResponse, PageLoadEvent},
    Manager, Theme, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use updates::{Reachability, Status};

fn browser_open(url: &Url) {
    // Never log URLs: even normal links can refer to private user resources.
    if open::that_detached(url.as_str()).is_err() {
        eprintln!("Pidailey could not open the default browser.");
    }
}

const INITIAL_STATUS: Status = Status {
    reachability: Reachability::Unknown,
    update_available: false,
};

fn reachability_text(reachability: Reachability) -> &'static str {
    match reachability {
        Reachability::Connected => "Server — Connected",
        Reachability::Unreachable => "Server — Unreachable",
        Reachability::Unknown => "Server — Checking",
        Reachability::Paused => "Server — Paused",
    }
}

fn title(status: Status) -> String {
    let update = if status.update_available { " · Update available" } else { "" };
    format!("Pidailey · {}{update}", reachability_text(status.reachability))
}

fn refresh_text(available: bool) -> &'static str {
    if available { "Update available — Refresh website" } else { "Refresh website" }
}

fn terminal_menu_icon() -> Image<'static> {
    Image::new_owned(native_icons::terminal_rgba(), native_icons::TERMINAL_SIZE, native_icons::TERMINAL_SIZE)
}

fn tray_image(reachability: Reachability) -> tauri::Result<Image<'static>> {
    let png: &'static [u8] = match reachability {
        Reachability::Connected => include_bytes!("../icons/tray-healthy.png"),
        Reachability::Unreachable => include_bytes!("../icons/tray-offline.png"),
        Reachability::Unknown | Reachability::Paused => include_bytes!("../icons/tray-unknown.png"),
    };
    Image::from_bytes(png)
}

fn is_foreground(window: &MainWindow) -> bool {
    window.is_visible().unwrap_or(false)
        && window.is_focused().unwrap_or(false)
        && !window.is_minimized().unwrap_or(true)
}

#[derive(Clone)]
struct TrayUi {
    icon: TrayIcon,
    refresh: MenuItem<tauri::Wry>,
    status: MenuItem<tauri::Wry>,
    notification_status: MenuItem<tauri::Wry>,
    notification_toggle: MenuItem<tauri::Wry>,
}

#[derive(Clone)]
struct NotificationUi {
    status: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    tray: Option<(MenuItem<tauri::Wry>, MenuItem<tauri::Wry>)>,
    // Native menu handles share one non-secret last-rendered state. PairCode
    // is always refreshed and never copied into this cache.
    rendered: Arc<Mutex<Option<(std::mem::Discriminant<notifications::Display>, bool)>>>,
}
impl NotificationUi {
    fn apply(&self, display: notifications::Display, enabled: bool) {
        let key = (!matches!(&display, notifications::Display::PairCode(_)))
            .then(|| (std::mem::discriminant(&display), enabled));
        if key.is_some() && self.rendered.lock().ok().is_some_and(|rendered| *rendered == key) {
            return;
        }
        let label = display.label();
        let action = if enabled { "Disable notifications" } else { "Enable notifications…" };
        // Do not hold a lock while calling UI operations. A failed setter is
        // retried on a later publish; it must not be recorded as rendered.
        let mut rendered = self.status.set_text(&label).is_ok();
        rendered &= self.toggle.set_text(action).is_ok();
        if let Some((status, toggle)) = &self.tray {
            rendered &= status.set_text(&label).is_ok();
            rendered &= toggle.set_text(action).is_ok();
        }
        if let Ok(mut previous) = self.rendered.lock() {
            *previous = if rendered { key } else { None };
        }
    }
}

#[derive(Clone)]
struct Indicator {
    window: MainWindow,
    current: Arc<Mutex<Status>>,
    // Drop a queued foreground result if hide/restore changed the window epoch.
    visibility_epoch: Arc<AtomicU64>,
    refresh: MenuItem<tauri::Wry>,
    status: MenuItem<tauri::Wry>,
    tray: Option<TrayUi>,
}

impl Indicator {
    fn status_now(&self) -> Status {
        self.current.lock().map(|value| *value).unwrap_or(INITIAL_STATUS)
    }

    /// Runs on the application's main thread. Never hold the state lock while
    /// invoking a platform UI operation; menu/tray setters can dispatch to it.
    fn apply(&self, mut status: Status) {
        if !is_foreground(&self.window) {
            status.reachability = Reachability::Paused;
        }
        let Some(previous) = self.current.lock().ok().map(|mut current| {
            let previous = *current;
            *current = status;
            previous
        }) else { return };
        if previous == status {
            return;
        }
        let _ = self.window.set_title(&title(status));
        self.window.set_status(status.reachability);
        let _ = self.status.set_text(reachability_text(status.reachability));
        let _ = self.refresh.set_text(refresh_text(status.update_available));
        if let Some(tray) = &self.tray {
            let _ = tray.status.set_text(reachability_text(status.reachability));
            let _ = tray.refresh.set_text(refresh_text(status.update_available));
            let _ = tray.icon.set_tooltip(Some(title(status)));
            if previous.reachability != status.reachability {
                if let Ok(image) = tray_image(status.reachability) {
                    let _ = tray.icon.set_icon(Some(image));
                }
            }
        }
    }

    /// Native hide/focus-loss events blank health before the platform's
    /// visibility/focus query necessarily catches up with the event.
    fn pause(&self) {
        self.visibility_epoch.fetch_add(1, Ordering::AcqRel);
        let mut status = self.status_now();
        status.reachability = Reachability::Paused;
        self.apply(status);
    }

    /// Native visibility events blank stale health immediately without fetching.
    fn visibility_changed(&self) {
        let mut status = self.status_now();
        let next = if !is_foreground(&self.window) {
            Reachability::Paused
        } else if status.reachability == Reachability::Paused {
            Reachability::Unknown
        } else {
            status.reachability
        };
        if status.reachability != next {
            self.visibility_epoch.fetch_add(1, Ordering::AcqRel);
            status.reachability = next;
            self.apply(status);
        }
    }

    /// A site switch invalidates the previous site's displayed health before
    /// the new origin has been checked; never paint its old green status.
    fn origin_changed(&self) {
        self.visibility_epoch.fetch_add(1, Ordering::AcqRel);
        self.publish(INITIAL_STATUS);
    }

    /// The health thread may publish from outside the native event loop.
    fn publish(&self, status: Status) {
        let epoch = self.visibility_epoch.load(Ordering::Acquire);
        let ui = self.clone();
        let _ = self.window.run_on_main_thread(move || {
            if ui.visibility_epoch.load(Ordering::Acquire) == epoch {
                ui.apply(status);
            }
        });
    }
}

#[derive(Clone)]
struct ShellState {
    selected: Arc<Mutex<Service>>,
    last_browser_open: Arc<Mutex<Option<Instant>>>,
    // Do not launch external pages from a hidden/inactive workspace.
    active: Arc<AtomicBool>,
}

impl ShellState {
    fn new(initial_service: Service) -> Self {
        Self {
            selected: Arc::new(Mutex::new(initial_service)),
            last_browser_open: Arc::new(Mutex::new(None)),
            active: Arc::new(AtomicBool::new(false)),
        }
    }

    fn selected(&self) -> Service {
        self.selected.lock().map(|value| *value).unwrap_or(Service::Workflow)
    }

    fn select(&self, service: Service) {
        if let Ok(mut selected) = self.selected.lock() {
            *selected = service;
        }
    }

    fn open_external(&self, url: &Url, popup: bool) {
        if !self.active.load(Ordering::Acquire) { return }
        let Some(destination) = external_destination(url, self.selected(), popup) else { return };
        // Prevent redirect/pop-up bursts spawning many browser windows.
        // Explicit native Open in browser is not throttled.
        let Ok(mut last) = self.last_browser_open.lock() else { return };
        let now = Instant::now();
        if last.is_some_and(|value| now.duration_since(value) < Duration::from_secs(2)) {
            return;
        }
        *last = Some(now);
        drop(last);
        browser_open(&destination);
    }
}

type MonitorSlot = Arc<Mutex<Option<updates::Monitor>>>;

fn wake(slot: &MonitorSlot) {
    if let Some(monitor) = slot.lock().ok().and_then(|value| value.clone()) {
        monitor.wake();
    }
}

fn retire_startup(window: &MainWindow) {
    if let Some(state) = window.try_state::<Arc<startup::Startup>>() { state.finish(); }
    if let Some(splash) = window.app_handle().get_webview_window("startup") {
        let _ = splash.destroy();
    }
}

fn show_window(window: &MainWindow) -> bool { show_window_for(window, None) }

// True means this native action owns the first idle activation; callers must
// not issue a second navigation/reload in the same action.
fn show_window_for(window: &MainWindow, service: Option<Service>) -> bool {
    let was_idle = startup_idle::is_idle(window);
    let shown = window.show().is_ok();
    let _ = window.unminimize();
    if shown {
        if was_idle { startup_idle::activate(window, service); }
        window_state::apply_pending(window);
        retire_startup(window);
    }
    let _ = window.set_focus();
    was_idle
}

// Fixed native navigation only; a current service's working document is kept.
fn open_fixed_service(app: &tauri::AppHandle, service: Service) {
    if let Some(tracker) = app.try_state::<Arc<Mutex<downloads::Downloads>>>() {
        if let Ok(mut tracker) = tracker.lock() { tracker.cancel_approval(); }
    }
    desktop_panel::close(app);
    let Some(window) = MainWindow::get(app) else { return };
    if !show_window_for(&window, Some(service))
        && window.url().ok().and_then(|url| Service::from_url(&url)) != Some(service) {
        let _ = window.navigate(service.url());
    }
}
fn show_existing_main(app: &tauri::AppHandle) {
    if let Some(window) = MainWindow::get(app) { show_window(&window); }
}

fn hide_window(window: &MainWindow, can_hide_to_tray: bool) {
    window_state::checkpoint(window, false);
    if let Some(state) = window.try_state::<Arc<startup::Startup>>() {
        if state.pending() {
            // Explicit hide during startup must not be undone by a late page
            // load or watchdog. On Linux ensure a recoverable taskbar window.
            if window.show().is_err() { return; }
            retire_startup(window);
        }
    }
    if can_hide_to_tray {
        let _ = window.hide();
    } else {
        // Linux desktop environments do not uniformly expose a tray host;
        // a normal taskbar/dock minimization is always recoverable.
        let _ = window.minimize();
    }
}

fn reveal_startup(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<Arc<startup::Startup>>() {
        if state.should_reveal() {
            if let Some(main) = MainWindow::get(app) {
                // Don't steal focus from another application while loading.
                let owns_focus = app.get_webview_window("startup")
                    .is_some_and(|splash| splash.is_focused().unwrap_or(false));
                let shown = main.show().is_ok();
                let _ = main.unminimize();
                if shown {
                    if owns_focus { window_state::apply_pending(&main); }
                    retire_startup(&main);
                }
                if owns_focus { let _ = main.set_focus(); }
            }
        }
    }
}

fn request_startup(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<Arc<startup::Startup>>() else { return };
    if !state.pending() { return; }
    state.request();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || reveal_startup(&handle));
}

fn build_tray(app: &tauri::App, monitor_slot: MonitorSlot) -> tauri::Result<TrayUi> {
    let status = MenuItemBuilder::with_id("tray_status", reachability_text(INITIAL_STATUS.reachability))
        .enabled(false)
        .build(app)?;
    let show = MenuItemBuilder::with_id("tray_show", "Show Pidailey").build(app)?;
    let hide_label = if cfg!(target_os = "linux") { "Minimize" } else { "Hide to tray" };
    let hide = MenuItemBuilder::with_id("tray_hide", hide_label).build(app)?;
    let workflow = MenuItemBuilder::with_id("tray_workflow", "Open Workflow").build(app)?;
    let console = MenuItemBuilder::with_id("tray_console", "Open Console").build(app)?;
    let refresh = MenuItemBuilder::with_id("tray_refresh", refresh_text(false)).build(app)?;
    let browser = MenuItemBuilder::with_id("tray_browser", "Open in browser").build(app)?;
    let notification_status = MenuItemBuilder::with_id("tray_notification_status", "Notifications — Off")
        .enabled(false).build(app)?;
    let notification_toggle = MenuItemBuilder::with_id("tray_notification_toggle", "Enable notifications…").build(app)?;
    let notification_pair = MenuItemBuilder::with_id("tray_notification_pair", "Open Workflow for pairing").build(app)?;
    let notification_center = MenuItemBuilder::with_id("tray_desktop_notifications", "Notification center").build(app)?;
    let terminal = IconMenuItemBuilder::with_id("tray_terminal", "Open Pidailey SDK terminal").icon(terminal_menu_icon()).build(app)?;
    #[cfg(target_os = "macos")]
    let _ = terminal.set_icon_templated(Some(terminal_menu_icon()));
    let tools = SubmenuBuilder::new(app, "Desktop tools")
        .item(&MenuItemBuilder::with_id("tray_local_workspace", "Local workspace").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_desktop_settings", "Settings").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_desktop_sdk", "Python SDK").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_desktop_downloads", "Downloads").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_allow_download", "Allow next website download (90 sec)").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_connection_diagnostics", "Connection diagnostics").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_desktop_palette", "Command palette").build(app)?)
        .item(&MenuItemBuilder::with_id("tray_desktop_about", "About Pidailey").build(app)?)
        .build()?;
    let quit = MenuItemBuilder::with_id("tray_quit", "Quit Pidailey").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&status)
        .separator()
        .item(&show)
        .item(&hide)
        .separator()
        .item(&workflow)
        .item(&console)
        .item(&refresh)
        .item(&browser)
        .separator()
        .item(&notification_status)
        .item(&notification_center)
        .item(&notification_toggle)
        .item(&notification_pair)
        .separator()
        .item(&terminal)
        .item(&tools)
        .separator()
        .item(&quit)
        .build()?;

    let builder = TrayIconBuilder::with_id("pidailey-status")
        .icon(tray_image(Reachability::Unknown)?)
        .tooltip(title(INITIAL_STATUS))
        .menu(&menu)
        .on_tray_icon_event(move |tray, event| {
            // On Linux tray click events are not emitted by default. The tray
            // menu is the supported restore path. macOS left click keeps the
            // ordinary menu; on Windows left click restores the window.
            if cfg!(target_os = "windows") && matches!(event,
                TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }
                | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. }) {
                if let Some(window) = MainWindow::get(tray.app_handle()) {
                    show_window(&window);
                    wake(&monitor_slot);
                }
            }
        });
    #[cfg(target_os = "windows")]
    let builder = builder.show_menu_on_left_click(false);
    let icon = builder.build(app)?;
    Ok(TrayUi { icon, refresh, status, notification_status, notification_toggle })
}

fn main() {
    let argv=std::env::args_os().collect::<Vec<_>>();
    let local_preview=startup::local_workspace_preview(&argv);
    let cold_deep = deep_link::argv(&argv);
    let deep_inbox = deep_link::Inbox::default();
    let plugin_inbox = deep_inbox.clone();
    let setup_inbox = deep_inbox.clone();
    let _run_inbox = deep_inbox.clone();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(move |app, args, _cwd| {
            if local_preview {
                if args.len()==1 || startup::local_workspace_preview(&args) {
                    let handle=app.clone();
                    let dispatch=handle.clone();
                    let _=handle.run_on_main_thread(move||{
                        if dispatch.get_webview_window(local_workspace_window::LABEL).is_some()
                            && !dispatch.try_state::<Arc<startup::Startup>>().is_some_and(|gate|gate.pending()){
                            local_workspace_window::show_preview(&dispatch);
                        }
                    });
                }
                // This cold profile never accepts a remote deep link.
                return;
            }
            if startup::local_workspace_preview(&args){return;}
            if let Some(service) = deep_link::argv(&args) {
                let q = plugin_inbox.clone();
                let handle = app.clone();
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if let Some(service) = q.offer(service) { open_fixed_service(&dispatch, service); }
                });
            } else if args.len() == 1 {
                let handle = app.clone();
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || show_existing_main(&dispatch));
            }
            // Duplicate autostart and malformed/extra arguments do nothing.
        }))
        .invoke_handler(tauri::generate_handler![
            local_workspace_bridge::local_workspace_state,
            local_workspace_bridge::native_login,
            local_workspace_bridge::native_logout,
            local_workspace_bridge::local_create_run,
            local_workspace_bridge::local_delete_run,
            local_workspace_bridge::local_review_details,
            local_workspace_bridge::local_approve_gate,
            local_workspace_bridge::local_review_stage,
            local_workspace_bridge::local_retry_rejected,
            local_workspace_bridge::native_server_runs,
            local_workspace_bridge::native_server_framework_runs,
            local_workspace_bridge::native_server_lifecycle_prepare,
            local_workspace_bridge::native_server_lifecycle_confirm,
            local_workspace_bridge::native_server_lifecycle_cancel,
            local_workspace_bridge::native_cli,
            local_workspace_bridge::native_session_resume,
            local_workspace_bridge::native_session_remember,
            local_workspace_bridge::native_session_forget,
            local_workspace_bridge::native_cli_write_request,
            local_mcp_pair::native_mcp_start,
            local_mcp_pair::native_mcp_status,
            local_mcp_pair::native_mcp_decide,
            local_mcp_pair::native_mcp_cancel,
            local_agent_pair::native_agent_mcp_prepare,
            local_agent_pair::native_agent_mcp_confirm,
            local_agent_pair::native_agent_mcp_status,
            local_agent_pair::native_agent_mcp_decide,
            local_agent_pair::native_agent_mcp_cancel,
        ])
        .setup(move |app| {
            app.manage(local_workspace_bridge::Bridge::new(app.path().app_local_data_dir().ok()));
            // Return before constructing any remote-service state, windows
            // or background monitors in the explicit bundled-only preview.
            if local_preview {return local_workspace_window::setup_preview(app).map_err(Into::into);}
            let window_state = window_state::Store::open(app.path().app_config_dir().ok());
            let state = ShellState::new(cold_deep.unwrap_or_else(|| window_state.service()));
            let downloads = Arc::new(Mutex::new(downloads::Downloads::default()));
            app.manage(downloads.clone());
            let prefs = desktop_preferences::Preferences::load(app.path().app_config_dir().ok());
            let sdk = sdk_manager::SdkManager::default();
            let controls_slot = Arc::new(Mutex::new(None::<desktop_controls::DesktopControls>));
            let canonical_finished = Arc::new(AtomicBool::new(false));
            let offline_prompted = Arc::new(AtomicBool::new(false));
            app.manage(window_state.clone());
            let launch_gate = startup_idle::Gate::new(desktop_autostart::is_autostart_launch());
            let auto_launch = launch_gate.is_idle();
            app.manage(launch_gate.clone());
            let current_status = Arc::new(Mutex::new(INITIAL_STATUS));
            let pending_load = Arc::new(Mutex::new(None::<Service>));
            let monitor_slot: MonitorSlot = Arc::new(Mutex::new(None));
            let ui_slot = Arc::new(Mutex::new(None::<Indicator>));
            let navigation_ui = ui_slot.clone();
            let status = MenuItemBuilder::with_id("status", reachability_text(INITIAL_STATUS.reachability))
                .enabled(false)
                .build(app)?;
            let workflow = MenuItemBuilder::with_id("workflow", "Workflow")
                .accelerator("CmdOrCtrl+1").build(app)?;
            let console = MenuItemBuilder::with_id("console", "Console")
                .accelerator("CmdOrCtrl+2").build(app)?;
            let refresh = MenuItemBuilder::with_id("refresh", refresh_text(false))
                .accelerator("CmdOrCtrl+R").build(app)?;
            let browser = MenuItemBuilder::with_id("browser", "Open in browser")
                .accelerator("CmdOrCtrl+Shift+O").build(app)?;
            let hide = MenuItemBuilder::with_id("hide", "Minimize")
                .accelerator("CmdOrCtrl+Shift+H").build(app)?;
            let quit = MenuItemBuilder::with_id("quit_app", "Quit Pidailey")
                .accelerator("CmdOrCtrl+Q").build(app)?;
            let notification_status = MenuItemBuilder::with_id("notification_status", "Notifications — Off")
                .enabled(false).build(app)?;
            let notification_toggle = MenuItemBuilder::with_id("notification_toggle", "Enable notifications…").build(app)?;
            let notification_pair = MenuItemBuilder::with_id("notification_pair", "Open Workflow for pairing").build(app)?;
            let notification_center = MenuItemBuilder::with_id("desktop_notifications", "Notification center").build(app)?;
            let terminal = IconMenuItemBuilder::with_id("terminal", "Open Pidailey SDK terminal").icon(terminal_menu_icon())
                .accelerator("CmdOrCtrl+Shift+T").build(app)?;
            #[cfg(target_os = "macos")]
            let _ = terminal.set_icon_templated(Some(terminal_menu_icon()));
            let tools = SubmenuBuilder::new(app, "Desktop tools")
                .item(&MenuItemBuilder::with_id("local_workspace", "Local workspace").build(app)?)
                .item(&MenuItemBuilder::with_id("desktop_settings", "Settings").build(app)?)
                .item(&MenuItemBuilder::with_id("desktop_sdk", "Python SDK").build(app)?)
                .item(&MenuItemBuilder::with_id("desktop_downloads", "Downloads").accelerator("CmdOrCtrl+J").build(app)?)
                .item(&MenuItemBuilder::with_id("allow_download", "Allow next website download (90 sec)").accelerator("CmdOrCtrl+Shift+D").build(app)?)
                .item(&MenuItemBuilder::with_id("connection_diagnostics", "Connection diagnostics").build(app)?)
                .item(&MenuItemBuilder::with_id("desktop_palette", "Command palette").accelerator("CmdOrCtrl+Shift+P").build(app)?)
                .item(&MenuItemBuilder::with_id("desktop_about", "About Pidailey").build(app)?)
                .build()?;
            let workspace_menu = SubmenuBuilder::new(app, "Pidailey")
                .item(&status)
                .separator()
                .item(&workflow).item(&console)
                .separator()
                .item(&refresh).item(&browser)
                .separator()
                .item(&notification_status).item(&notification_center).item(&notification_toggle).item(&notification_pair)
                .separator()
                .item(&terminal).item(&tools)
                .separator()
                .item(&hide).item(&quit)
                .build()?;
            // Undo/redo predefined roles are macOS-only in Tauri.
            let edit_menu = SubmenuBuilder::new(app, "Edit");
            #[cfg(target_os = "macos")]
            let edit_menu = edit_menu.undo().redo().separator();
            let edit_menu = edit_menu.cut().copy().paste().select_all().build()?;
            let native_menu = MenuBuilder::new(app).item(&workspace_menu).item(&edit_menu).build()?;
            app.set_menu(native_menu.clone())?;

            // Bundled, offline, no-JavaScript branded launch window. The main
            // webview loads concurrently behind it, not after a fake delay.
            let startup = Arc::new(startup::Startup::new());
            app.manage(startup.clone());
            let splash = if auto_launch { None } else { WebviewWindowBuilder::new(app, "startup", WebviewUrl::App("splash.html".into()))
                .title("Pidailey")
                .inner_size(340.0, 250.0)
                .center()
                .resizable(false)
                .decorations(false)
                .skip_taskbar(true)
                .theme(Some(Theme::Dark))
                .background_color(tauri::webview::Color(0, 0, 0, 255))
                .disable_javascript()
                .devtools(false)
                .on_navigation(startup_url)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build().ok() };
            if let Some(splash) = &splash {
                #[cfg(not(target_os = "macos"))]
                let _ = splash.hide_menu();
                let handle = app.handle().clone();
                splash.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        if handle.try_state::<Arc<startup::Startup>>().is_some_and(|s| s.pending()) {
                            api.prevent_close();
                            request_startup(&handle);
                        }
                    }
                });
            } else { startup.finish(); }

            let navigation_state = state.clone();
            let navigation_downloads = downloads.clone();
            let download_tracker = downloads.clone();
            let download_shell = state.clone();
            let download_controls = controls_slot.clone();
            let load_canonical_finished = canonical_finished.clone();
            let popup_state = state.clone();
            let title_status = current_status.clone();
            let load_pending = pending_load.clone();
            let load_window_state = window_state.clone();
            let load_monitor = monitor_slot.clone();
            let navigation_monitor = monitor_slot.clone();
            let initial_url = launch_gate.initial_url(state.selected());
            let navigation_idle = launch_gate.clone();
            let popup_idle = launch_gate.clone();
            #[cfg(target_os = "windows")]
            let host = tauri::Window::builder(app, "main")
                .title(title(INITIAL_STATUS))
                .inner_size(1280.0, 800.0)
                .min_inner_size(620.0, 466.0)
                .visible(false)
                .focused(false)
                .theme(Some(Theme::Dark))
                .background_color(tauri::webview::Color(0, 0, 0, 255))
                .build()?;
            #[cfg(target_os = "windows")]
            let _custom_frame = {
                if let Some(icon) = app.default_window_icon() { let _ = host.set_icon(icon.clone()); }
                windows_chrome::install(&host, &native_menu)
            };
            #[cfg(target_os = "windows")]
            let builder = tauri::webview::WebviewBuilder::new("main", initial_url)
                .focused(false)
                .background_color(tauri::webview::Color(0, 0, 0, 255));
            #[cfg(not(target_os = "windows"))]
            let builder = WebviewWindowBuilder::new(app, "main", initial_url)
                .title(title(INITIAL_STATUS))
                .inner_size(1280.0, 800.0)
                .visible(splash.is_none() && !auto_launch)
                .focused(splash.is_none() && !auto_launch)
                .background_color(tauri::webview::Color(0, 0, 0, 255))
                .min_inner_size(620.0, 430.0)
                .theme(Some(Theme::Dark));
            let builder = builder
                .devtools(false)
                // Keep ordinary website file inputs and drag/drop behavior. No
                // native file APIs, plugins or JS bridge commands are registered.
                .disable_drag_drop_handler()
                .on_navigation(move |url| {
                    if navigation_idle.is_idle() { return navigation_idle.permits_idle(url); }
                    if let Some(service) = Service::from_url(url) {
                        if navigation_state.selected() != service {
                            if let Ok(mut tracker) = navigation_downloads.lock() { tracker.cancel_approval(); }
                            navigation_state.select(service);
                            if let Some(ui) = navigation_ui.lock().ok().and_then(|value| value.clone()) {
                                ui.origin_changed();
                            }
                        }
                        wake(&navigation_monitor);
                        true
                    } else {
                        navigation_state.open_external(url, false);
                        false
                    }
                })
                .on_download(move |view, event| {
                    if view.label() != "main" { return false; }
                    let service = view.url().ok().and_then(|url| Service::from_url(&url));
                    let native = view.window();
                    let foreground = download_shell.active.load(Ordering::Acquire)
                        && native.is_visible().unwrap_or(false) && native.is_focused().unwrap_or(false)
                        && !native.is_minimized().unwrap_or(true);
                    let finished = matches!(&event, tauri::webview::DownloadEvent::Finished { .. });
                    let allowed = download_tracker.lock().map(|mut d| d.handle(event, service, foreground)).unwrap_or(false);
                    if finished {
                        let handle = view.app_handle().clone();
                        let slot = download_controls.clone();
                        let dispatch = handle.clone();
                        let _ = tauri::async_runtime::spawn(async move {
                            let _ = handle.run_on_main_thread(move || {
                                let controls = slot.lock().ok().and_then(|v| v.clone());
                                if let Some(controls) = controls { controls.refresh_open(&dispatch); }
                            });
                        });
                    }
                    allowed
                })
                .on_new_window(move |url, _| {
                    if !popup_idle.is_idle() { popup_state.open_external(&url, true); }
                    NewWindowResponse::Deny
                })
                .on_page_load(move |window, payload| {
                    wake(&load_monitor);
                    if payload.event() != PageLoadEvent::Finished { return }
                    let Some(service) = Service::from_url(payload.url()) else { return };
                    load_canonical_finished.store(true, Ordering::Release);
                    load_window_state.note_service(service);
                    request_startup(window.app_handle());
                    let Ok(mut pending) = load_pending.lock() else { return };
                    if *pending != Some(service) { return }
                    *pending = None;
                    drop(pending);
                    if let Some(monitor) = load_monitor.lock().ok().and_then(|value| value.clone()) {
                        monitor.mark_refreshed();
                    }
                })
                .on_document_title_changed(move |view, _| {
                    let status = title_status.lock().map(|value| *value).unwrap_or(INITIAL_STATUS);
                    if let Some(window) = MainWindow::get(view.app_handle()) {
                        let _ = window.set_title(&title(status));
                    }
                });
            #[cfg(target_os = "windows")]
            let window = {
                let size = host.inner_size()?;
                let top = windows_chrome::header_height(&host).min(size.height.saturating_sub(1));
                let view = host.add_child(builder,
                    tauri::PhysicalPosition::new(0i32, top as i32),
                    tauri::PhysicalSize::new(size.width.max(1), size.height.saturating_sub(top).max(1)))?;
                MainWindow::new(host, view)
            };
            #[cfg(not(target_os = "windows"))]
            let window = MainWindow::new(builder.build()?);
            window_state.restore(&window);
            if splash.is_none() && !auto_launch { show_window(&window); }

            // Some Linux desktop environments lack a visible status notifier
            // host even if AppIndicator construction succeeds. Never make the
            // last window unreachable in such an environment. A tray creation
            // error on any platform leaves an ordinary app window and Quit.
            let tray = build_tray(app, monitor_slot.clone()).ok();
            let can_hide_to_tray = tray.is_some() && !cfg!(target_os = "linux");
            if can_hide_to_tray { let _ = hide.set_text("Hide to tray"); }
            // A hidden launch is useful only with a recoverable tray. Linux
            // or native tray failure falls back to the normal visible root.
            if auto_launch && !can_hide_to_tray { show_window(&window); }
            let notification_ui = NotificationUi {
                status: notification_status,
                toggle: notification_toggle,
                tray: tray.as_ref().map(|t| (t.notification_status.clone(), t.notification_toggle.clone())),
                rendered: Arc::new(Mutex::new(None)),
            };
            let notice_slot = Arc::new(Mutex::new(None::<notifications::Monitor>));
            let notice_publish_slot = notice_slot.clone();
            let notice_publish_ui = notification_ui.clone();
            let notice_handle = app.handle().clone();
            let notice_controls = controls_slot.clone();
            let action_slot = notice_slot.clone();
            let action_handle = app.handle().clone();
            let gate_path = app.path().app_config_dir().ok().map(|p| p.join("desktop-notification-resume.v1"));
            let notice_monitor = notifications::Monitor::start_with_actions(gate_path, move |epoch, display| {
                let slot = notice_publish_slot.clone();
                let ui = notice_publish_ui.clone();
                let controls = notice_controls.clone();
                let handle = notice_handle.clone();
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    let monitor = slot.lock().ok().and_then(|value| value.clone());
                    if let Some(monitor) = monitor {
                        if monitor.epoch_is(epoch) {
                            ui.apply(display, monitor.enabled());
                            let controls = controls.lock().ok().and_then(|v| v.clone());
                            if let Some(controls) = controls { controls.refresh_open(&dispatch); }
                        }
                    }
                });
            }, move |epoch, expires_at| {
                let slot = action_slot.clone();
                let handle = action_handle.clone();
                let dispatch = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    let current = slot.lock().ok().and_then(|v| v.clone());
                    if current.is_some_and(|m| m.action_is_current(epoch, expires_at)) {
                        desktop_panel::close(&dispatch);
                        open_fixed_service(&dispatch, Service::Workflow);
                    }
                });
            });
            if let Ok(mut slot) = notice_slot.lock() { *slot = Some(notice_monitor.clone()); }
            let ui = Indicator {
                window: window.clone(),
                current: current_status,
                visibility_epoch: Arc::new(AtomicU64::new(0)),
                refresh,
                status,
                tray,
            };
            if let Ok(mut slot) = ui_slot.lock() { *slot = Some(ui.clone()); }
            let monitor_ui = ui.clone();
            let monitor_state = state.clone();
            let monitor_window = window.clone();
            let offline_controls = controls_slot.clone();
            let offline_loaded = canonical_finished.clone();
            let offline_once = offline_prompted.clone();
            let offline_startup = startup.clone();
            let monitor = updates::start(window.clone(), move |status| {
                if monitor_window.url().ok().and_then(|url| Service::from_url(&url)) == Some(monitor_state.selected()) {
                    monitor_ui.publish(status);
                    // If the initial launch never finished a canonical document,
                    // show a single local diagnostic panel after actual failure.
                    // A later disconnection never replaces or reloads a page.
                    if status.reachability == Reachability::Unreachable && !offline_loaded.load(Ordering::Acquire)
                        && !offline_startup.pending() {
                        let window = monitor_window.clone();
                        let controls = offline_controls.clone();
                        let loaded = offline_loaded.clone();
                        let once = offline_once.clone();
                        let handle = window.app_handle().clone();
                        let dispatch = handle.clone();
                        let _ = handle.run_on_main_thread(move || {
                            if loaded.load(Ordering::Acquire) || !is_foreground(&window) || desktop_panel::is_open(&dispatch) { return; }
                            let controls = controls.lock().ok().and_then(|v| v.clone());
                            if let Some(controls) = controls {
                                if once.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).is_ok() {
                                    controls.show_panel(&dispatch, desktop_panel::Section::Diagnostics);
                                }
                            }
                        });
                    }
                }
            });
            monitor.set_resource_saving(prefs.resource_saving());
            if let Ok(mut slot) = monitor_slot.lock() { *slot = Some(monitor); }
            let controls = desktop_controls::DesktopControls {
                prefs, sdk, notices: notice_monitor.clone(), notice_ui: notification_ui.clone(),
                downloads: downloads.clone(), monitor: monitor_slot.clone(), window_state: state.clone(),
                indicator: ui.clone(), pending_load: pending_load.clone(),
            };
            if let Ok(mut slot) = controls_slot.lock() { *slot = Some(controls.clone()); }
            let quitting = Arc::new(AtomicBool::new(false));
            let close_quitting = quitting.clone();
            let event_window = window.clone();
            let event_ui = ui.clone();
            let event_state = state.clone();
            let event_monitor = monitor_slot.clone();
            let event_downloads = downloads.clone();
            window.on_window_event(move |event| {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        window_state::checkpoint(&event_window, !can_hide_to_tray || close_quitting.load(Ordering::Acquire));
                        if can_hide_to_tray && !close_quitting.load(Ordering::Acquire) {
                            api.prevent_close();
                            if let Ok(mut d) = event_downloads.lock() { d.cancel_approval(); }
                            event_state.active.store(false, Ordering::Release);
                            event_ui.pause();
                            hide_window(&event_window, true);
                            wake(&event_monitor);
                        }
                    }
                    WindowEvent::Focused(false) => {
                        window_state::checkpoint(&event_window, false);
                        event_state.active.store(false, Ordering::Release);
                        event_ui.pause();
                        wake(&event_monitor);
                    }
                    WindowEvent::Moved(_) => {
                        window_state::observe(&event_window);
                    }
                    WindowEvent::Focused(true) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        event_window.layout();
                        if !(matches!(event, WindowEvent::Focused(true)) && window_state::apply_pending(&event_window)) {
                            window_state::observe(&event_window);
                        }
                        event_state.active.store(is_foreground(&event_window), Ordering::Release);
                        event_ui.visibility_changed();
                        wake(&event_monitor);
                    }
                    _ => {}
                }
            });

            window.layout();
            window_state::observe(&window);
            state.active.store(is_foreground(&window), Ordering::Release);

            // The native menu and tray menu use unique IDs and a single handler.
            // Explicit tray actions restore the real existing webview (no reload
            // on Show/Hide), and only explicit Refresh reloads the current page.
            app.on_menu_event(move |handle, event| {
                let Some(window) = MainWindow::get(handle) else { return };
                let id = event.id().as_ref();
                desktop_panel::invalidate_pending(handle);
                if controls.handle_menu(handle, id) { return; }
                match id {
                    "local_workspace" | "tray_local_workspace" => {
                        local_workspace_window::open_from_menu(handle);
                    }
                    "workflow" | "console" | "tray_workflow" | "tray_console" => {
                        if let Ok(mut d) = downloads.lock() { d.cancel_approval(); }
                        desktop_panel::close(handle);
                        let service = if matches!(id, "workflow" | "tray_workflow") { Service::Workflow } else { Service::Console };
                        let was_idle = show_window_for(&window, Some(service));
                        if !was_idle && window.url().ok().and_then(|url| Service::from_url(&url)) != Some(service) {
                            ui.origin_changed();
                            if let Ok(mut pending) = pending_load.lock() { *pending = Some(service); }
                            if window.navigate(service.url()).is_err() {
                                if let Ok(mut pending) = pending_load.lock() { *pending = None; }
                            }
                        }
                        wake(&monitor_slot);
                    }
                    "refresh" | "tray_refresh" => {
                        if let Ok(mut d) = downloads.lock() { d.cancel_approval(); }
                        desktop_panel::close(handle);
                        if show_window(&window) { wake(&monitor_slot); return; }
                        if let Some(service) = window.url().ok().and_then(|url| Service::from_url(&url)) {
                            if let Ok(mut pending) = pending_load.lock() { *pending = Some(service); }
                            if window.reload().is_err() {
                                if let Ok(mut pending) = pending_load.lock() { *pending = None; }
                            }
                        }
                    }
                    "terminal" | "tray_terminal" => {
                        if crate::terminal::open_sdk_terminal().is_err() {
                            #[cfg(target_os = "windows")]
                            windows_chrome::show_terminal_error(&window);
                            #[cfg(not(target_os = "windows"))]
                            controls.show_panel(handle, desktop_panel::Section::Sdk);
                        }
                    }
                    "notification_toggle" | "tray_notification_toggle" => {
                        let (_, display) = notice_monitor.toggle();
                        notification_ui.apply(display, notice_monitor.enabled());
                    }
                    "notification_pair" | "tray_notification_pair" => {
                        if let Ok(mut d) = downloads.lock() { d.cancel_approval(); }
                        desktop_panel::close(handle);
                        // The human enters only the short pairing code on the
                        // existing authenticated Workflow site. No secrets or
                        // browser sessions are passed to native code.
                        if show_window_for(&window, Some(Service::Workflow)) { wake(&monitor_slot); return; }
                        let pairing = Url::parse("https://workflow.pidailey.workers.dev/")
                            .expect("fixed pairing settings URL");
                        if window.url().ok().as_ref() != Some(&pairing) {
                            let _ = window.navigate(pairing);
                        }
                        wake(&monitor_slot);
                    }
                    "browser" | "tray_browser" => {
                        // Start from a stable root. Browser authentication is
                        // independent; never export an OAuth callback or cookies.
                        browser_open(&state.selected().url());
                    }
                    "tray_show" => {
                        desktop_panel::close(handle);
                        show_window(&window);
                        ui.visibility_changed();
                        wake(&monitor_slot);
                    }
                    "hide" | "tray_hide" => {
                        if let Ok(mut d) = downloads.lock() { d.cancel_approval(); }
                        state.active.store(false, Ordering::Release);
                        ui.pause();
                        hide_window(&window, can_hide_to_tray);
                        wake(&monitor_slot);
                    }
                    "quit_app" | "tray_quit" => {
                        if let Ok(mut d) = downloads.lock() { d.cancel_approval(); }
                        window_state::checkpoint(&window, true);
                        quitting.store(true, Ordering::Release);
                        notice_monitor.stop();
                        handle.exit(0);
                    }
                    _ => {}
                }
            });
            // No minimum splash duration: real navigation can reveal it as
            // soon as native setup is complete. Offline startup is bounded.
            startup.setup_complete();
            if startup.should_reveal() {
                reveal_startup(app.handle());
            }
            if startup.pending() {
                let watchdog = startup.clone();
                let handle = app.handle().clone();
                if std::thread::Builder::new().name("pidailey-startup".into()).spawn(move || {
                    if watchdog.wait_for_deadline() { request_startup(&handle); }
                }).is_err() {
                    request_startup(app.handle());
                }
            }
            if let Some(service) = setup_inbox.ready() {
                open_fixed_service(app.handle(), service);
            }
            Ok(())
        })
        .build(tauri::generate_context!());
    let app=match app {
        Ok(app)=>app,
        Err(_) if local_preview=>{
            eprintln!("Pidailey could not start its bundled workspace.");
            std::process::exit(1);
        }
        Err(err)=>panic!("Pidailey Desktop could not start: {err}"),
    };
    app.run(move |_handle, _event| {
        if local_preview {
            #[cfg(target_os="macos")]
            if let tauri::RunEvent::Reopen {has_visible_windows:false,..}=&_event {
                local_workspace_window::show_preview(_handle);
            }
            return;
        }
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &_event {
            if let Some(service) = deep_link::opened(urls) {
                if let Some(service) = _run_inbox.offer(service) { open_fixed_service(_handle, service); }
            }
        }
        if matches!(&_event, tauri::RunEvent::Exit) {
            if let Some(store) = _handle.try_state::<window_state::Store>() { store.finish(); }
        }
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = _event {
            if let Some(window) = MainWindow::get(_handle) { show_window(&window); }
        }
    });
}
