//! System-owned Windows frame. Only opt-in compositor caption colors are adjusted.
//! No child WebView, hit-test replacement, region or client-area extension.
use std::mem::size_of;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::{Dwm::*, Gdi::*},
    UI::{Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON}, Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*},
};
const LOCAL_CAPTION_SUBCLASS:usize=0x6d04;
fn rgb(r:u8,g:u8,b:u8)->u32{r as u32|((g as u32)<<8)|((b as u32)<<16)}
unsafe fn contrast() -> Option<bool> {
    let mut hc = HIGHCONTRASTW::default();
    hc.cbSize = size_of::<HIGHCONTRASTW>() as u32;
    (SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&mut hc as *mut HIGHCONTRASTW).cast(), 0) != 0)
        .then_some(hc.dwFlags & HCF_HIGHCONTRASTON != 0)
}
unsafe fn palette() -> (u32, u32, bool) {
    if contrast() != Some(false) { (GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_WINDOWTEXT), true) }
    else { (rgb(0,0,0), rgb(245,245,245), false) }
}
unsafe fn set_dwm_color(hwnd: HWND, attribute: u32, color: u32) -> bool {
    DwmSetWindowAttribute(hwnd, attribute, (&color as *const u32).cast(), size_of::<u32>() as u32) >= 0
}
unsafe fn paint_colors(hwnd: HWND) -> bool {
    let (bg,fg,hc) = palette();
    if !hc && set_dwm_color(hwnd, 35, bg) && set_dwm_color(hwnd, 36, fg) { return true; }
    let _ = set_dwm_color(hwnd,35,0xffff_ffff);
    let _ = set_dwm_color(hwnd,36,0xffff_ffff);
    hc
}
unsafe extern "system" fn local_caption_proc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM,id:usize,_data:usize)->LRESULT{
    if msg==WM_NCDESTROY{
        let _=RemoveWindowSubclass(hwnd,Some(local_caption_proc),id);
        return DefSubclassProc(hwnd,msg,w,l);
    }
    let result=DefSubclassProc(hwnd,msg,w,l);
    if matches!(msg,WM_SETTINGCHANGE|WM_THEMECHANGED|WM_SYSCOLORCHANGE|WM_DWMCOMPOSITIONCHANGED){
        let _=paint_colors(hwnd);
    }
    result
}
// This function is invoked only on the GUI thread after the exact bundled
// page is loaded. Unsupported color attributes leave system defaults intact.
pub fn install_local_caption(window:&tauri::WebviewWindow)->bool{
    if crate::local_workspace_window::require_local(window).is_err(){return false;}
    let Ok(h)=window.hwnd()else{return false};
    let hwnd=h.0 as HWND;
    unsafe{
        if hwnd.is_null(){return false;}
        let mut composition=0;
        if DwmIsCompositionEnabled(&mut composition)<0||composition==0{return false;}
        let mut data=0;
        if GetWindowSubclass(hwnd,Some(local_caption_proc),LOCAL_CAPTION_SUBCLASS,&mut data)==0
            && SetWindowSubclass(hwnd,Some(local_caption_proc),LOCAL_CAPTION_SUBCLASS,0)==0{return false;}
        paint_colors(hwnd)
    }
}
