//! Isolated bundled workspace; never navigate into a remote origin.
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use tauri::{Manager, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    webview::{NewWindowResponse, PageLoadEvent}};

pub const LABEL: &str = "local-workspace";
const PAGE: &str = "/workflow-local.html";

pub fn exact_page(url: &Url) -> bool {
    url.path() == PAGE
        && url.query().is_none() && url.fragment().is_none()
        && url.username().is_empty() && url.password().is_none()
        && url.port().is_none()
        && ((url.scheme()=="tauri" && url.host_str()==Some("localhost"))
            || (matches!(url.scheme(), "http" | "https")
                && url.host_str()==Some("tauri.localhost")))
}

pub fn require_local(window: &WebviewWindow) -> Result<(), &'static str> {
    if window.label() == LABEL && window.url().ok().is_some_and(|url| exact_page(&url)) {
        Ok(())
    } else {
        Err("Local workspace command is unavailable in this window.")
    }
}

pub fn require_visible(window:&WebviewWindow)->Result<(), &'static str>{
    require_local(window)?;
    if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true) {
        Ok(())
    } else { Err("Local workspace is paused while hidden.") }
}

// Called only from the native menu, independently of the existing remote preview.
static OPENING: AtomicBool=AtomicBool::new(false);
pub fn open_from_menu(app:&tauri::AppHandle){
    if OPENING.swap(true,Ordering::AcqRel){return;}
    let handle=app.clone();
    // Tauri/wry window construction may block on the Windows event loop.
    // Never perform it synchronously inside the native menu callback.
    tauri::async_runtime::spawn_blocking(move||{
        struct Gate;
        impl Drop for Gate {fn drop(&mut self){OPENING.store(false,Ordering::Release);}}
        let _gate=Gate;
        let _=open(&handle);
    });
}
fn open(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(LABEL) {
        if require_local(&window).is_ok() {
            window.show()?;
            window.unminimize()?;
            window.set_focus()?;
            return Ok(());
        }
        window.close()?;
        return Ok(());
    }
    build(app, true, None)?;
    Ok(())
}

#[cfg(target_os="windows")]
fn request_local_caption(app:&tauri::AppHandle){
    let handle=app.clone();
    let _=app.run_on_main_thread(move||{
        if let Some(window)=handle.get_webview_window(LABEL){
            let _=crate::windows_chrome::install_local_caption(&window);
        }
    });
}

fn build(app:&tauri::AppHandle, visible:bool, startup:Option<Arc<crate::startup::Startup>>)->tauri::Result<WebviewWindow>{
    let preview=startup.is_some();
    let window=WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("workflow-local.html".into()))
        .title("Pidailey")
        .inner_size(1240.0, 780.0)
        .min_inner_size(620.0, 466.0)
        .center()
        .visible(visible)
        .focused(visible)
        .theme(Some(Theme::Dark))
        .background_color(tauri::webview::Color(0, 0, 0, 255))
        .devtools(false)
        .on_navigation(exact_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .on_page_load(move|window,payload|{
            #[cfg(target_os="windows")]
            if payload.event()==PageLoadEvent::Finished && exact_page(payload.url()) {
                request_local_caption(window.app_handle());
            }
            if let Some(gate)=startup.as_ref() {
                if payload.event()==PageLoadEvent::Finished && exact_page(payload.url()) {
                    gate.request();
                    request_preview_reveal(window.app_handle());
                }
            }
        })
        .build()?;
    let handle=app.clone();
    window.on_window_event(move|event|{
        // Losing focus, closing/destruction, or a resize (platform minimize
        // events differ) revokes only a pending native Server review. No UI
        // geometry/focus query or blocking authentication lock in callback.
        if matches!(event,WindowEvent::Focused(false)|WindowEvent::Resized(_)|WindowEvent::CloseRequested{..}|WindowEvent::Destroyed){
            if let Some(bridge)=handle.try_state::<crate::local_workspace_bridge::Bridge>(){bridge.invalidate_server_lifecycle_review();}
        }
        if matches!(event,WindowEvent::CloseRequested{..}|WindowEvent::Destroyed){
            if let Some(bridge)=handle.try_state::<crate::local_workspace_bridge::Bridge>(){bridge.cancel_mcp();}
            if preview {handle.exit(0);}
        }
    });
    Ok(window)
}

// Explicit cold preview only: no main window, remote service, monitor, tray,
// notifications or download actions. Both windows use bundled exact origins.
// Settings in this profile intentionally have no ordinary DesktopControls
// instance (which owns remote monitors and actions). Reuse the native panel's
// scoped navigation/reducer and existing nonsecret appearance preference.
static SETTINGS_OPENING:AtomicBool=AtomicBool::new(false);
fn preview_settings_data(prefs:&crate::desktop_preferences::Preferences)->crate::desktop_panel::PanelData{
    crate::desktop_panel::PanelData{
        settings:format!("{}\n\nOrdinary desktop startup registration: {}\nStartup changes are unavailable in the bundled preview.",prefs.local_preview_summary(),crate::desktop_autostart::status().label()),
        notifications:"Remote notifications are disabled in this bundled preview. No pairing, resumption or background monitor is started here. Existing notification registrations are unchanged.".into(),
        about:format!("Pidailey Desktop\nVersion {} · {} {}\nCopyright © Subhajit Maji\nTypeface: Google Sans, SIL Open Font License 1.1\n\n{}",env!("CARGO_PKG_VERSION"),std::env::consts::OS,std::env::consts::ARCH,crate::desk_actions::update_status_text()),
        high_contrast:prefs.high_contrast(),
        ..Default::default()
    }
}
fn preview_settings(app:&tauri::AppHandle,prefs:crate::desktop_preferences::Preferences,section:crate::desktop_panel::Section){
    if SETTINGS_OPENING.swap(true,Ordering::AcqRel){return;}
    let handle=app.clone();
    // Avoid constructing a secondary WebView synchronously in the native
    // Windows menu callback. The only source of this request is that menu.
    tauri::async_runtime::spawn_blocking(move||{
        struct Gate;
        impl Drop for Gate{fn drop(&mut self){SETTINGS_OPENING.store(false,Ordering::Release);}}
        let _gate=Gate;
        // A late settings intent must not recreate a window after Quit.
        let Some(workspace)=handle.get_webview_window(LABEL)else{return;};
        if require_visible(&workspace).is_err(){return;}
        let read=prefs.clone();
        let action=move|what|match what{
            crate::desktop_panel::PanelAction::AppearanceOled=>{let _=prefs.set_high_contrast(false);}
            crate::desktop_panel::PanelAction::AppearanceContrast=>{let _=prefs.set_high_contrast(true);}
            _=>{} // section selection and every other action are non-mutating.
        };
        if crate::desktop_panel::show_local_preview(&handle,section,move |_|preview_settings_data(&read),action).is_err(){
            eprintln!("Pidailey could not open its local settings.");
        }
    });
}

pub fn setup_preview(app:&tauri::App)->tauri::Result<()> {
    let gate=Arc::new(crate::startup::Startup::new());
    app.manage(gate.clone());
    let quit=tauri::menu::MenuItemBuilder::with_id("local_preview_quit","Quit Pidailey")
        .accelerator("CmdOrCtrl+Q").build(app)?;
    let settings=tauri::menu::MenuItemBuilder::with_id("local_preview_settings","Settings")
        .accelerator("CmdOrCtrl+Shift+S").build(app)?;
    let about=tauri::menu::MenuItemBuilder::with_id("local_preview_about","About Pidailey").build(app)?;
    let submenu=tauri::menu::SubmenuBuilder::new(app,"Pidailey").item(&settings).item(&about).separator().item(&quit).build()?;
    let menu=tauri::menu::MenuBuilder::new(app).item(&submenu).build()?;
    app.set_menu(menu)?;
    let prefs=crate::desktop_preferences::Preferences::load(app.path().app_config_dir().ok());
    app.on_menu_event(move|handle,event|{
        match event.id().as_ref(){
            "local_preview_quit"=>handle.exit(0),
            "local_preview_settings"=>preview_settings(handle,prefs.clone(),crate::desktop_panel::Section::Settings),
            "local_preview_about"=>preview_settings(handle,prefs.clone(),crate::desktop_panel::Section::About),
            _=>{}
        }
    });
    let splash=WebviewWindowBuilder::new(app,"startup",WebviewUrl::App("splash.html".into()))
        .title("Pidailey")
        .inner_size(340.0,250.0)
        .center()
        .resizable(false)
        .decorations(false)
        .skip_taskbar(true)
        .theme(Some(Theme::Dark))
        .background_color(tauri::webview::Color(0,0,0,255))
        .disable_javascript()
        .devtools(false)
        .on_navigation(crate::shell_policy::startup_url)
        .on_new_window(|_,_|NewWindowResponse::Deny)
        .build().ok();
    if let Some(ref splash)=splash {
        #[cfg(not(target_os="macos"))]
        let _=splash.hide_menu();
        let handle=app.handle().clone();
        splash.on_window_event(move|event|{
            if matches!(event,WindowEvent::CloseRequested { .. }){handle.exit(0);}
        });
    } else {gate.finish();}
    let result=build(app.handle(),splash.is_none(),Some(gate.clone()));
    if let Err(err)=result {
        gate.finish();
        if let Some(splash)=splash {let _=splash.destroy();}
        // Propagate failure to caller; never fall back to a remote window.
        return Err(err);
    }
    gate.setup_complete();
    if gate.should_reveal(){show_preview(app.handle());}
    if gate.pending(){
        let watchdog=gate.clone();
        let handle=app.handle().clone();
        if std::thread::Builder::new().name("pidailey-local-preview-startup".into()).spawn(move||{
            if watchdog.wait_for_deadline(){request_preview_reveal(&handle);}
        }).is_err(){request_preview_reveal(app.handle());}
    }
    Ok(())
}

fn request_preview_reveal(handle:&tauri::AppHandle){
    let Some(gate)=handle.try_state::<Arc<crate::startup::Startup>>() else{return;};
    if !gate.pending(){return;}
    gate.request();
    let dispatch=handle.clone();
    let _=handle.run_on_main_thread(move||{
        if dispatch.try_state::<Arc<crate::startup::Startup>>().is_some_and(|gate|gate.should_reveal()){
            show_preview(&dispatch);
        }
    });
}

pub fn show_preview(app:&tauri::AppHandle){
    if let Some(window)=app.get_webview_window(LABEL) {
        if require_local(&window).is_ok() && window.show().is_ok() {
            let _=window.unminimize();
            // Do not steal focus if the splash lost focus to another app.
            let owns_focus=app.get_webview_window("startup").is_none_or(|s|s.is_focused().unwrap_or(false));
            if let Some(gate)=app.try_state::<Arc<crate::startup::Startup>>(){gate.finish();}
            if let Some(splash)=app.get_webview_window("startup"){let _=splash.destroy();}
            if owns_focus{let _=window.set_focus();}
            return;
        }
    }
    // A failed reveal is not a reason to navigate into another origin.
    if let Some(gate)=app.try_state::<Arc<crate::startup::Startup>>(){gate.finish();}
    if let Some(splash)=app.get_webview_window("startup"){let _=splash.destroy();}
    eprintln!("Pidailey could not open its bundled workspace.");
    app.exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_exact_bundled_workspace_page_is_allowed() {
        for input in ["tauri://localhost/workflow-local.html",
            "http://tauri.localhost/workflow-local.html", "https://tauri.localhost/workflow-local.html"] {
            assert!(exact_page(&Url::parse(input).unwrap()), "{input}");
        }
        for input in ["https://workflow.pidailey.workers.dev/workflow-local.html",
            "https://tauri.localhost.evil.test/workflow-local.html",
            "http://tauri.localhost:1234/workflow-local.html",
            "tauri://localhost/splash.html", "tauri://localhost/workflow-local.html?x=1",
            "tauri://localhost/workflow-local.html#x", "file:///workflow-local.html",
            "https://user@tauri.localhost/workflow-local.html"] {
            assert!(!exact_page(&Url::parse(input).unwrap()), "{input}");
        }
    }
}
