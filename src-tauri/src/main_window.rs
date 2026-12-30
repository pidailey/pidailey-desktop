//! Main workspace facade. Windows hosts the same single remote webview below
//! native chrome; all other targets retain Tauri's ordinary WebviewWindow.
use std::ops::Deref;
#[cfg(target_os = "windows")]
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, Url};
use crate::updates::Reachability;

#[derive(Clone)]
pub struct MainWindow {
    #[cfg(target_os = "windows")]
    window: tauri::Window,
    #[cfg(target_os = "windows")]
    webview: tauri::Webview,
    // A hint only: suppress a duplicate set_bounds after a fresh native
    // readback verifies matching physical values. Failed writes aren't cached.
    #[cfg(target_os = "windows")]
    bounds_hint: Arc<Mutex<Option<(u32, u32, u32)>>>,
    #[cfg(not(target_os = "windows"))]
    inner: tauri::WebviewWindow,
}

impl MainWindow {
    #[cfg(target_os = "windows")]
    pub fn new(window: tauri::Window, webview: tauri::Webview) -> Self { Self { window, webview, bounds_hint: Arc::new(Mutex::new(None)) } }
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
            let desired=(top,size.width,size.height-top);
            let repeat=self.bounds_hint.lock().map(|last| *last==Some(desired)).unwrap_or(false);
            // On actual geometry changes, submit immediately. A same-size
            // Focused/Resized/DPI duplicate is skipped only when the child's
            // current bounds read back exactly in physical pixels.
            if repeat && self.webview.bounds().ok().is_some_and(|bounds|
                matches!(bounds.position, tauri::Position::Physical(p) if p.x==0 && p.y==top as i32)
                && matches!(bounds.size, tauri::Size::Physical(s) if s.width==desired.1 && s.height==desired.2)
            ) { return; }
            let result = self.webview.set_bounds(tauri::Rect {
                position: tauri::PhysicalPosition::new(0i32, top as i32).into(),
                size: tauri::PhysicalSize::new(size.width, size.height - top).into(),
            });
            if let Ok(mut last)=self.bounds_hint.lock() {
                *last=result.ok().map(|_| desired);
            }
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
