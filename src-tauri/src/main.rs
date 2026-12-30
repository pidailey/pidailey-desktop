#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod main_window;
mod native_icons;
mod terminal;
#[cfg(any(target_os = "windows", test))]
mod titlebar_layout;
#[cfg(target_os = "windows")]
mod windows_chrome;
mod notifications;
mod shell_policy;
mod startup;
mod updates;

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
}
impl NotificationUi {
    fn apply(&self, display: notifications::Display, enabled: bool) {
        let label = display.label();
        let action = if enabled { "Disable notifications" } else { "Enable notifications" };
        let _ = self.status.set_text(&label);
        let _ = self.toggle.set_text(action);
        if let Some((status, toggle)) = &self.tray {
            let _ = status.set_text(&label);
            let _ = toggle.set_text(action);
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
    fn new() -> Self {
        Self {
            selected: Arc::new(Mutex::new(Service::Workflow)),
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

fn show_window(window: &MainWindow) {
    if window.show().is_ok() { retire_startup(window); }
    let _ = window.unminimize();
    let _ = window.set_focus();
}

fn hide_window(window: &MainWindow, can_hide_to_tray: bool) {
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
                if main.show().is_ok() { retire_startup(&main); }
                let _ = main.unminimize();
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
    let notification_toggle = MenuItemBuilder::with_id("tray_notification_toggle", "Enable notifications").build(app)?;
    let notification_pair = MenuItemBuilder::with_id("tray_notification_pair", "Open pairing settings").build(app)?;
    let terminal = IconMenuItemBuilder::with_id("tray_terminal", "Open Pidailey SDK terminal").icon(terminal_menu_icon()).build(app)?;
    #[cfg(target_os = "macos")]
    let _ = terminal.set_icon_templated(Some(terminal_menu_icon()));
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
        .item(&notification_toggle)
        .item(&notification_pair)
        .item(&terminal)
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
    let app = tauri::Builder::default()
        .setup(|app| {
            let state = ShellState::new();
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
            let notification_toggle = MenuItemBuilder::with_id("notification_toggle", "Enable notifications").build(app)?;
            let notification_pair = MenuItemBuilder::with_id("notification_pair", "Open pairing settings").build(app)?;
            let terminal = IconMenuItemBuilder::with_id("terminal", "Open Pidailey SDK terminal").icon(terminal_menu_icon())
                .accelerator("CmdOrCtrl+Shift+T").build(app)?;
            #[cfg(target_os = "macos")]
            let _ = terminal.set_icon_templated(Some(terminal_menu_icon()));
            let workspace_menu = SubmenuBuilder::new(app, "Pidailey")
                .item(&status)
                .separator()
                .item(&workflow).item(&console)
                .separator()
                .item(&refresh).item(&browser)
                .separator()
                .item(&notification_status).item(&notification_toggle).item(&notification_pair).item(&terminal)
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
            let splash = WebviewWindowBuilder::new(app, "startup", WebviewUrl::App("splash.html".into()))
                .title("Pidailey")
                .inner_size(340.0, 250.0)
                .center()
                .resizable(false)
                .decorations(false)
                .skip_taskbar(true)
                .theme(Some(Theme::Dark))
                .background_color(tauri::webview::Color(13, 13, 13, 255))
                .disable_javascript()
                .devtools(false)
                .on_navigation(startup_url)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build().ok();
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
            let popup_state = state.clone();
            let title_status = current_status.clone();
            let load_pending = pending_load.clone();
            let load_monitor = monitor_slot.clone();
            let navigation_monitor = monitor_slot.clone();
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
            let builder = tauri::webview::WebviewBuilder::new("main", WebviewUrl::External(Service::Workflow.url()))
                .focused(false)
                .background_color(tauri::webview::Color(0, 0, 0, 255));
            #[cfg(not(target_os = "windows"))]
            let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(Service::Workflow.url()))
                .title(title(INITIAL_STATUS))
                .inner_size(1280.0, 800.0)
                .visible(splash.is_none())
                .focused(splash.is_none())
                .background_color(tauri::webview::Color(0, 0, 0, 255))
                .min_inner_size(620.0, 430.0)
                .theme(Some(Theme::Dark));
            let builder = builder
                .devtools(false)
                // Keep ordinary website file inputs and drag/drop behavior. No
                // native file APIs, plugins or JS bridge commands are registered.
                .disable_drag_drop_handler()
                .on_navigation(move |url| {
                    if let Some(service) = Service::from_url(url) {
                        if navigation_state.selected() != service {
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
                .on_new_window(move |url, _| {
                    popup_state.open_external(&url, true);
                    NewWindowResponse::Deny
                })
                .on_page_load(move |window, payload| {
                    wake(&load_monitor);
                    if payload.event() != PageLoadEvent::Finished { return }
                    let Some(service) = Service::from_url(payload.url()) else { return };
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
                let window = MainWindow::new(host, view);
                if splash.is_none() { let _ = window.show(); window.layout(); let _ = window.set_focus(); }
                window
            };
            #[cfg(not(target_os = "windows"))]
            let window = MainWindow::new(builder.build()?);

            // Some Linux desktop environments lack a visible status notifier
            // host even if AppIndicator construction succeeds. Never make the
            // last window unreachable in such an environment. A tray creation
            // error on any platform leaves an ordinary app window and Quit.
            let tray = build_tray(app, monitor_slot.clone()).ok();
            let can_hide_to_tray = tray.is_some() && !cfg!(target_os = "linux");
            if can_hide_to_tray { let _ = hide.set_text("Hide to tray"); }
            let notification_ui = NotificationUi {
                status: notification_status,
                toggle: notification_toggle,
                tray: tray.as_ref().map(|t| (t.notification_status.clone(), t.notification_toggle.clone())),
            };
            let notice_slot = Arc::new(Mutex::new(None::<notifications::Monitor>));
            let notice_publish_slot = notice_slot.clone();
            let notice_publish_ui = notification_ui.clone();
            let notice_handle = app.handle().clone();
            let notice_monitor = notifications::Monitor::start(move |epoch, display| {
                let slot = notice_publish_slot.clone();
                let ui = notice_publish_ui.clone();
                let _ = notice_handle.run_on_main_thread(move || {
                    if let Some(monitor) = slot.lock().ok().and_then(|value| value.clone()) {
                        if monitor.epoch_is(epoch) {
                            ui.apply(display, monitor.enabled());
                        }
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
            let monitor = updates::start(window.clone(), move |status| {
                if monitor_window.url().ok().and_then(|url| Service::from_url(&url)) == Some(monitor_state.selected()) {
                    monitor_ui.publish(status);
                }
            });
            if let Ok(mut slot) = monitor_slot.lock() { *slot = Some(monitor); }
            let quitting = Arc::new(AtomicBool::new(false));
            let close_quitting = quitting.clone();
            let event_window = window.clone();
            let event_ui = ui.clone();
            let event_state = state.clone();
            let event_monitor = monitor_slot.clone();
            window.on_window_event(move |event| {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        if can_hide_to_tray && !close_quitting.load(Ordering::Acquire) {
                            api.prevent_close();
                            event_state.active.store(false, Ordering::Release);
                            event_ui.pause();
                            hide_window(&event_window, true);
                            wake(&event_monitor);
                        }
                    }
                    WindowEvent::Focused(false) => {
                        event_state.active.store(false, Ordering::Release);
                        event_ui.pause();
                        wake(&event_monitor);
                    }
                    WindowEvent::Focused(true) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                        event_window.layout();
                        event_state.active.store(is_foreground(&event_window), Ordering::Release);
                        event_ui.visibility_changed();
                        wake(&event_monitor);
                    }
                    _ => {}
                }
            });

            window.layout();
            state.active.store(is_foreground(&window), Ordering::Release);

            // The native menu and tray menu use unique IDs and a single handler.
            // Explicit tray actions restore the real existing webview (no reload
            // on Show/Hide), and only explicit Refresh reloads the current page.
            app.on_menu_event(move |handle, event| {
                let Some(window) = MainWindow::get(handle) else { return };
                let id = event.id().as_ref();
                match id {
                    "workflow" | "console" | "tray_workflow" | "tray_console" => {
                        show_window(&window);
                        let service = if matches!(id, "workflow" | "tray_workflow") { Service::Workflow } else { Service::Console };
                        if window.url().ok().and_then(|url| Service::from_url(&url)) != Some(service) {
                            ui.origin_changed();
                            if let Ok(mut pending) = pending_load.lock() { *pending = Some(service); }
                            if window.navigate(service.url()).is_err() {
                                if let Ok(mut pending) = pending_load.lock() { *pending = None; }
                            }
                        }
                        wake(&monitor_slot);
                    }
                    "refresh" | "tray_refresh" => {
                        show_window(&window);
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
                            eprintln!("Pidailey SDK terminal could not open. Check that the SDK is installed.");
                        }
                    }
                    "notification_toggle" | "tray_notification_toggle" => {
                        let (_, display) = notice_monitor.toggle();
                        notification_ui.apply(display, notice_monitor.enabled());
                    }
                    "notification_pair" | "tray_notification_pair" => {
                        // The human enters only the short pairing code on the
                        // existing authenticated Workflow site. No secrets or
                        // browser sessions are passed to native code.
                        show_window(&window);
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
                        show_window(&window);
                        ui.visibility_changed();
                        wake(&monitor_slot);
                    }
                    "hide" | "tray_hide" => {
                        state.active.store(false, Ordering::Release);
                        ui.pause();
                        hide_window(&window, can_hide_to_tray);
                        wake(&monitor_slot);
                    }
                    "quit_app" | "tray_quit" => {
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
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Pidailey Desktop could not start");
    app.run(|_handle, _event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { has_visible_windows: false, .. } = _event {
            if let Some(window) = MainWindow::get(_handle) { show_window(&window); }
        }
    });
}
