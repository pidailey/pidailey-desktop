//! Isolated bundled workspace; never navigate into a remote origin.
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Manager, Theme, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    webview::NewWindowResponse};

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
    let window=WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("workflow-local.html".into()))
        .title("Pidailey")
        .inner_size(1240.0, 780.0)
        .min_inner_size(620.0, 466.0)
        .center()
        .theme(Some(Theme::Dark))
        .background_color(tauri::webview::Color(0, 0, 0, 255))
        .devtools(false)
        .on_navigation(exact_page)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|_, _| false)
        .build()?;
    let handle=app.clone();
    window.on_window_event(move|event|{
        if matches!(event,WindowEvent::CloseRequested{..}|WindowEvent::Destroyed){
            if let Some(bridge)=handle.try_state::<crate::local_workspace_bridge::Bridge>(){bridge.mcp.cancel();}
        }
    });
    Ok(())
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
