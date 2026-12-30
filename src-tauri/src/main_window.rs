//! Main workspace facade. Windows hosts the same single remote webview below
//! native chrome; all other targets retain Tauri's ordinary WebviewWindow.
use std::ops::Deref;
use tauri::{AppHandle, Manager, Url};
use crate::updates::Reachability;

#[derive(Clone)]
pub struct MainWindow {
    #[cfg(target_os = "windows")]
    window: tauri::Window,
    #[cfg(target_os = "windows")]
    webview: tauri::Webview,
    #[cfg(not(target_os = "windows"))]
    inner: tauri::WebviewWindow,
}

impl MainWindow {
    #[cfg(target_os = "windows")]
    pub fn new(window: tauri::Window, webview: tauri::Webview) -> Self { Self { window, webview } }
    #[cfg(not(target_os = "windows"))]
    pub fn new(inner: tauri::WebviewWindow) -> Self { Self { inner } }

    pub fn get(app: &AppHandle) -> Option<Self> {
        #[cfg(target_os = "windows")]
        { Some(Self::new(app.get_window("main")?, app.get_webview("main")?)) }
        #[cfg(not(target_os = "windows"))]
        { app.get_webview_window("main").map(Self::new) }
    }

    pub fn url(&self) -> tauri::Result<Url> {
        #[cfg(target_os = "windows")]
        { self.webview.url() }
        #[cfg(not(target_os = "windows"))]
        { self.inner.url() }
    }
    pub fn navigate(&self, url: Url) -> tauri::Result<()> {
        #[cfg(target_os = "windows")]
        { self.webview.navigate(url) }
        #[cfg(not(target_os = "windows"))]
        { self.inner.navigate(url) }
    }
    pub fn reload(&self) -> tauri::Result<()> {
        #[cfg(target_os = "windows")]
        { self.webview.reload() }
        #[cfg(not(target_os = "windows"))]
        { self.inner.reload() }
    }

    pub fn layout(&self) {
        #[cfg(target_os = "windows")]
        {
            let Ok(size) = self.window.inner_size() else { return };
            if size.width == 0 || size.height == 0 { return; }
            let top = crate::windows_chrome::header_height(&self.window).min(size.height.saturating_sub(1));
            let _ = self.webview.set_bounds(tauri::Rect {
                position: tauri::PhysicalPosition::new(0i32, top as i32).into(),
                size: tauri::PhysicalSize::new(size.width, size.height - top).into(),
            });
        }
    }

    pub fn set_status(&self, reachability: Reachability) {
        #[cfg(target_os = "windows")]
        crate::windows_chrome::set_status(&self.window, reachability);
        #[cfg(not(target_os = "windows"))]
        let _ = reachability;
    }

    pub fn set_focus(&self) -> tauri::Result<()> {
        #[cfg(target_os = "windows")]
        { self.window.set_focus()?; self.webview.set_focus() }
        #[cfg(not(target_os = "windows"))]
        { self.inner.set_focus() }
    }
}

#[cfg(target_os = "windows")]
impl Deref for MainWindow {
    type Target = tauri::Window;
    fn deref(&self) -> &Self::Target { &self.window }
}
#[cfg(not(target_os = "windows"))]
impl Deref for MainWindow {
    type Target = tauri::WebviewWindow;
    fn deref(&self) -> &Self::Target { &self.inner }
}
