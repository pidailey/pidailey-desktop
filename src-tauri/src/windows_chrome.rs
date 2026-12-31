//! Native Windows-only extended frame. The main WebView is a separately
//! bounded single remote child, never a privileged chrome surface.
//! No IPC, hooks into browser content, extra renderer or polling timer.
//! See Microsoft DWM customframe and Snap Layouts guidance.
use crate::{titlebar_layout::{self, ButtonPlacement, Geometry, Rect as LayoutRect}, updates::Reachability};
use std::{cell::Cell, ffi::c_void, mem::size_of, ptr::{null, null_mut}, rc::Rc};
use tauri::{menu::Menu, Manager, PhysicalPosition, Window};
use windows_sys::Win32::{
    Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{Dwm::*, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON},
        Controls::{BeginBufferedPaint, BufferedPaintInit, BufferedPaintSetAlpha, BufferedPaintUnInit,
            EndBufferedPaint, BPBF_TOPDOWNDIB, DRAWITEMSTRUCT, MARGINS, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{TrackMouseEvent, TRACKMOUSEEVENT, TME_LEAVE},
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[path = "windows_corners.rs"]
mod windows_corners;

const HEADER_SUBCLASS: usize = 0x6d00;
const MENU_ID: u16 = 0x6d01;
const TERMINAL_ID: u16 = 0x6d02;
const BUTTON_SUBCLASS: usize = 0x6d03;
const LOCAL_CAPTION_SUBCLASS: usize = 0x6d04;
const BUTTON_HOVER_PROP: &[u16] = &[80,105,100,97,105,108,101,121,67,104,114,111,109,101,72,111,118,101,114,0];

// An exact regular instance of the website's OFL font, embedded in the
// executable. GDI adds a non-enumerable process-private memory font only;
// no system installation, registry, filesystem lookup or network request.
const CAPTION_FONT: &[u8] = include_bytes!("../../frontend/fonts/PidaileyUISans-Regular.ttf");
const CAPTION_FACE: &str = "Pidailey UI Sans";
struct CaptionFont(HANDLE);
impl CaptionFont {
    unsafe fn register() -> Option<Self> {
        let mut count = 0u32;
        let handle = AddFontMemResourceEx(CAPTION_FONT.as_ptr().cast(), CAPTION_FONT.len() as u32, null_mut(), &mut count);
        if handle.is_null() { return None; }
        if count != 1 { let _ = RemoveFontMemResourceEx(handle); return None; }
        Some(Self(handle))
    }
}
impl Drop for CaptionFont {
    fn drop(&mut self) { unsafe { let _ = RemoveFontMemResourceEx(self.0); } }
}

struct State {
    window: Window,
    menu: Menu<tauri::Wry>,
    enabled: Cell<bool>,
    status: Cell<Reachability>,
    logo: HWND,
    terminal: HWND,
    logo_placement: Cell<ButtonPlacement>,
    terminal_placement: Cell<ButtonPlacement>,
    last_geometry: Cell<Option<Geometry>>,
    placing: Cell<bool>,
    caption_font: Option<CaptionFont>,
    // Native original HWND style restored if DWM/glass setup fails.
    old_style: isize,
    buffers: bool,
    retry_message: u32,
    bounds_retry_used: Cell<bool>,
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
fn rgb(r: u8, g: u8, b: u8) -> u32 { r as u32 | ((g as u32) << 8) | ((b as u32) << 16) }

unsafe fn dpi(hwnd: HWND) -> u32 { let d=GetDpiForWindow(hwnd); if d==0 {96} else {d.clamp(48,768)} }
unsafe fn frame_height_for(dpi: u32) -> i32 {
    let top = GetSystemMetricsForDpi(SM_CYCAPTION, dpi)
        + GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
    titlebar_layout::scale(36, dpi).max(top)
}
unsafe fn frame_height(hwnd: HWND) -> i32 { frame_height_for(dpi(hwnd)) }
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
// Prefer the compositor-owned small radius. It is a hint rather than a
// geometry change: DWM retains the native resize hit targets, shadows,
// maximized and snapped window policy. Windows 10 does not support this
// attribute; only the separately gated Win10 client path may apply a
// minimal region after the native request is rejected.
unsafe fn request_small_corners(hwnd: HWND) {
    let preference = DWMWCP_ROUNDSMALL;
    if DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE as u32,
        (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
        size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
    ) < 0 { windows_corners::install(hwnd); }
}
unsafe fn paint_colors(hwnd: HWND) -> bool {
    let (bg,fg,hc) = palette();
    if !hc && set_dwm_color(hwnd, 35, bg) && set_dwm_color(hwnd, 36, fg) { return true; }
    let _ = set_dwm_color(hwnd,35,0xffff_ffff);
    let _ = set_dwm_color(hwnd,36,0xffff_ffff);
    hc
}
unsafe fn extend(hwnd: HWND, height: i32) -> bool {
    let margins = MARGINS { cxLeftWidth:0, cxRightWidth:0, cyTopHeight:height, cyBottomHeight:0 };
    DwmExtendFrameIntoClientArea(hwnd,&margins) >= 0
}
unsafe fn frame_changed(hwnd: HWND) {
    SetWindowPos(hwnd,null_mut(),0,0,0,0,SWP_FRAMECHANGED|SWP_NOMOVE|SWP_NOSIZE|SWP_NOZORDER|SWP_NOACTIVATE);
}
unsafe fn client(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    GetClientRect(hwnd, &mut rect);
    rect
}
unsafe fn caption_left(hwnd: HWND, width:i32) -> Option<i32> {
    let mut bounds = RECT::default();
    let mut outer = RECT::default();
    let mut origin = POINT { x:0,y:0 };
    if DwmGetWindowAttribute(hwnd,DWMWA_CAPTION_BUTTON_BOUNDS as u32,(&mut bounds as *mut RECT).cast(),size_of::<RECT>() as u32) < 0
        || GetWindowRect(hwnd,&mut outer)==0 || ClientToScreen(hwnd,&mut origin)==0
        || bounds.right <= bounds.left || bounds.bottom <= bounds.top { return None; }
    let x=outer.left.saturating_add(bounds.left).saturating_sub(origin.x);
    (0 < x && x < width).then_some(x)
}
unsafe fn geometry_for(hwnd: HWND, d:u32, height:i32) -> Geometry {
    let width = client(hwnd).right.max(0);
    let fallback = width.saturating_sub(GetSystemMetricsForDpi(SM_CXSIZE,d).max(1)*3);
    let actual = caption_left(hwnd,width);
    Geometry {
        layout: titlebar_layout::layout(width,height,d,actual.unwrap_or(fallback)),
        dpi: d,
        measured: actual.is_some(),
        renderable: IsWindowVisible(hwnd)!=0 && IsIconic(hwnd)==0,
    }
}
unsafe fn geometry(hwnd: HWND) -> Geometry {
    let d=dpi(hwnd);
    geometry_for(hwnd,d,frame_height_for(d))
}
fn win_rect(r:LayoutRect) -> RECT { RECT {left:r.left,top:r.top,right:r.right,bottom:r.bottom} }
fn layout_rect(r:RECT) -> LayoutRect { LayoutRect {left:r.left,top:r.top,right:r.right,bottom:r.bottom} }
unsafe fn set_button(hwnd:HWND, cache:&Cell<ButtonPlacement>, r:Option<LayoutRect>) -> bool {
    if hwnd.is_null() {return false;}
    if cache.get()==ButtonPlacement::desired(r) {return true;}
    let ok = if let Some(r)=r {
        SetWindowPos(hwnd,null_mut(),r.left,r.top,r.width(),r.height(),SWP_NOZORDER|SWP_NOACTIVATE|SWP_SHOWWINDOW)!=0
    } else {
        SetWindowPos(hwnd,null_mut(),0,0,0,0,SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_HIDEWINDOW)!=0
    };
    cache.set(ButtonPlacement::after(r,ok));
    if ok && r.is_none() { RemovePropW(hwnd,BUTTON_HOVER_PROP.as_ptr()); }
    ok
}
unsafe fn apply_geometry(hwnd:HWND,s:&State,g:Geometry) {
    if !s.enabled.get()||s.placing.replace(true){return}
    // Both WM_SIZE and WM_WINDOWPOSCHANGED may describe the same placement.
    // A failed native move is never cached: give the whole frame back to DWM
    // rather than leave a misplaced child over system controls.
    let placed=set_button(s.logo,&s.logo_placement,g.logo()) &&
        set_button(s.terminal,&s.terminal_placement,g.terminal());
    s.placing.set(false);
    if !placed { fallback(hwnd,s);return; }
    let previous=s.last_geometry.replace(Some(g));
    if previous!=Some(g) {
        if g.renderable {
            let rect=win_rect(g.layout.header);
            InvalidateRect(hwnd,&rect,0);
            if previous.is_none_or(|old| !old.renderable || old.dpi!=g.dpi) {
                InvalidateRect(s.logo,null(),0);InvalidateRect(s.terminal,null(),0);
            }
        } else if previous.is_some_and(|old| old.renderable) {
            // Parent hide/minimize may not deliver a leave to hidden children.
            RemovePropW(s.logo,BUTTON_HOVER_PROP.as_ptr());
            RemovePropW(s.terminal,BUTTON_HOVER_PROP.as_ptr());
        }
    }
}
unsafe fn layout_buttons(hwnd:HWND,s:&State) {
    if s.enabled.get(){apply_geometry(hwnd,s,geometry(hwnd));}
}
unsafe fn fallback(hwnd:HWND,s:&State) {
    if !s.enabled.replace(false){return}
    ShowWindow(s.logo,SW_HIDE); ShowWindow(s.terminal,SW_HIDE);
    s.logo_placement.set(ButtonPlacement::Unknown);
    s.terminal_placement.set(ButtonPlacement::Unknown);
    s.last_geometry.set(None);
    let _=extend(hwnd,0);
    let _=set_dwm_color(hwnd,35,0xffff_ffff);
    let _=set_dwm_color(hwnd,36,0xffff_ffff);
    SetWindowLongPtrW(hwnd,GWL_STYLE,s.old_style);
    let _=s.window.show_menu();
    frame_changed(hwnd);
    // Change in frame top inset is propagated to the one remote child by
    // the host's existing WindowEvent::Resized/ScaleFactorChanged listener.
    InvalidateRect(hwnd,null(),1);
    if let Some(main)=crate::main_window::MainWindow::get(s.window.app_handle()){main.layout();}
}

unsafe fn fill(hdc:HDC,rect:&RECT,color:u32) {
    let b=CreateSolidBrush(color);
    if !b.is_null(){FillRect(hdc,rect,b);DeleteObject(b);}
}
unsafe fn text(hdc:HDC,rect:&mut RECT,value:&str,color:u32,dpi:u32,private_font:bool) {
    let mut w=wide(value);
    let mut font=LOGFONTW::default();
    font.lfHeight=-titlebar_layout::scale(13,dpi).max(1);
    font.lfWeight=400;
    for (slot,ch) in font.lfFaceName.iter_mut().zip((if private_font { CAPTION_FACE } else { "Segoe UI" }).encode_utf16()){*slot=ch;}
    let created=CreateFontIndirectW(&font);
    let old_font=SelectObject(hdc,if created.is_null(){GetStockObject(DEFAULT_GUI_FONT)}else{created});
    let old_color=SetTextColor(hdc,color);
    let old_mode=SetBkMode(hdc,TRANSPARENT as i32);
    DrawTextW(hdc,w.as_mut_ptr(),-1,rect,DT_SINGLELINE|DT_VCENTER|DT_LEFT|DT_NOPREFIX);
    SetBkMode(hdc,old_mode);SetTextColor(hdc,old_color);
    if !old_font.is_null(){SelectObject(hdc,old_font);}
    if !created.is_null(){DeleteObject(created);}
}
fn status_color(s:Reachability)->u32 {
    match s {
        Reachability::Connected=>rgb(69,203,133),
        Reachability::Unreachable=>rgb(255,102,116),
        Reachability::Unknown|Reachability::Paused=>rgb(166,166,166),
    }
}
unsafe fn dot(hdc:HDC,cx:i32,cy:i32,rad:i32,bg:u32,fg:u32) {
    // Small antialiased native circle: blend edge coverage over opaque fill.
    // At 100% DPI this is about 100 pixels per actual repaint, never a timer.
    let radius=rad.max(2) as f32;
    for y in -rad-1..=rad+1 {
        for x in -rad-1..=rad+1 {
            let coverage=(radius+0.5-((x*x+y*y) as f32).sqrt()).clamp(0.0,1.0);
            if coverage>0.0 {
                let blend=|shift:u32| (((((fg>>shift)&255) as f32)*coverage+(((bg>>shift)&255) as f32)*(1.0-coverage)).round() as u32)<<shift;
                SetPixelV(hdc,cx+x,cy+y,blend(0)|blend(8)|blend(16));
            }
        }
    }
}
unsafe fn paint_header(hwnd:HWND,s:&State,g:Geometry) {
    let l=g.layout;
    let mut ps=PAINTSTRUCT::default();
    let dc=BeginPaint(hwnd,&mut ps);
    if dc.is_null(){EndPaint(hwnd,&ps);return}
    // Bound buffer allocation to the actual invalidated rectangle, in
    // physical client pixels, never the remote child or DWM caption buttons.
    if let Some(damage)=g.damage(layout_rect(ps.rcPaint)) {
        let rect=win_rect(damage);
        let (bg,fg,hc)=palette();
        let mut buffer_dc=null_mut();
        let buffer=if s.buffers {BeginBufferedPaint(dc,&rect,BPBF_TOPDOWNDIB,null(),&mut buffer_dc)} else {0};
        let target=if buffer!=0&&!buffer_dc.is_null(){buffer_dc}else{dc};
        fill(target,&rect,bg);
        if let Some(r)=l.server.filter(|r| g.measured && g.renderable && r.intersection(damage).is_some()) {
            let d=g.dpi;
            let cx=r.left+titlebar_layout::scale(7,d);
            let cy=(r.top+r.bottom)/2;
            dot(target,cx,cy,titlebar_layout::scale(4,d),bg,if hc{fg}else{status_color(s.status.get())});
            let mut tr=win_rect(r);
            tr.left=cx+titlebar_layout::scale(11,d);
            let label=if hc {match s.status.get(){Reachability::Connected=>"Online",Reachability::Unreachable=>"Offline",Reachability::Unknown=>"Checking",Reachability::Paused=>"Paused"}}else{"Server"};
            text(target,&mut tr,label,fg,d,s.caption_font.is_some());
        }
        if buffer!=0 {
            if !buffer_dc.is_null(){let _=BufferedPaintSetAlpha(buffer,null(),255);let _=EndBufferedPaint(buffer,1);}
            else {let _=EndBufferedPaint(buffer,0);}
        }
    }
    EndPaint(hwnd,&ps);
}
unsafe fn draw_button(hwnd:HWND,s:&State,d:&DRAWITEMSTRUCT) {
    let (bg,fg,hc)=palette();
    let hover=!GetPropW(d.hwndItem,BUTTON_HOVER_PROP.as_ptr()).is_null();
    let press=d.itemState&ODS_SELECTED!=0;
    let color=if press||hover {if hc{GetSysColor(COLOR_HIGHLIGHT)}else if press{rgb(51,51,51)}else{rgb(28,28,28)}}else{bg};
    let fg=if hc&&(press||hover){GetSysColor(COLOR_HIGHLIGHTTEXT)}else{fg};
    fill(d.hDC,&d.rcItem,color);
    let cx=(d.rcItem.left+d.rcItem.right)/2;let cy=(d.rcItem.top+d.rcItem.bottom)/2;
    let scale=|v|titlebar_layout::scale(v,dpi(hwnd));
    if d.hwndItem==s.logo {
        let small=SendMessageW(hwnd,WM_GETICON,ICON_SMALL as usize,0);
        let icon=if small!=0 {small}else {let big=SendMessageW(hwnd,WM_GETICON,ICON_BIG as usize,0);if big!=0{big}else{GetClassLongPtrW(hwnd,GCLP_HICONSM) as isize}};
        if icon!=0 {let n=scale(20);DrawIconEx(d.hDC,cx-n/2,cy-n/2,icon as _,n,n,0,null_mut(),DI_NORMAL);}
    } else {
        let pen=CreatePen(PS_SOLID,scale(1).max(1),fg);
        if !pen.is_null() {
            let prev=SelectObject(d.hDC,pen);
            let old_brush=SelectObject(d.hDC,GetStockObject(NULL_BRUSH));
            Rectangle(d.hDC,cx-scale(9),cy-scale(7),cx+scale(9),cy+scale(7));
            MoveToEx(d.hDC,cx-scale(5),cy-scale(3),null_mut());LineTo(d.hDC,cx-scale(1),cy);LineTo(d.hDC,cx-scale(5),cy+scale(3));
            MoveToEx(d.hDC,cx+scale(1),cy+scale(3),null_mut());LineTo(d.hDC,cx+scale(6),cy+scale(3));
            if !old_brush.is_null(){SelectObject(d.hDC,old_brush);}
            if !prev.is_null(){SelectObject(d.hDC,prev);}
            DeleteObject(pen);
        }
    }
    if d.itemState&ODS_FOCUS!=0 {DrawFocusRect(d.hDC,&d.rcItem);}
}

unsafe extern "system" fn button_proc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM,id:usize,_:usize)->LRESULT {
    match msg {
        WM_MOUSEMOVE=>{
            if GetPropW(hwnd,BUTTON_HOVER_PROP.as_ptr()).is_null(){
                let mut track=TRACKMOUSEEVENT {cbSize:size_of::<TRACKMOUSEEVENT>() as u32,dwFlags:TME_LEAVE,hwndTrack:hwnd,dwHoverTime:0};
                if TrackMouseEvent(&mut track)!=0 {
                    if SetPropW(hwnd,BUTTON_HOVER_PROP.as_ptr(),1usize as *mut c_void)!=0 {
                        InvalidateRect(hwnd,null(),0);
                    }
                }
            }
        }
        WM_MOUSELEAVE=>{if !RemovePropW(hwnd,BUTTON_HOVER_PROP.as_ptr()).is_null(){InvalidateRect(hwnd,null(),0);}}
        WM_NCDESTROY=>{RemovePropW(hwnd,BUTTON_HOVER_PROP.as_ptr());RemoveWindowSubclass(hwnd,Some(button_proc),id);}
        _=>{}
    }
    DefSubclassProc(hwnd,msg,w,l)
}
unsafe fn button(hwnd:HWND,id:u16,name:&str)->HWND{
    let b=CreateWindowExW(0,wide("BUTTON").as_ptr(),wide(name).as_ptr(),WS_CHILD|WS_TABSTOP|BS_OWNERDRAW as u32,0,0,1,1,hwnd,id as usize as _,GetModuleHandleW(null()),null());
    if !b.is_null(){let _=SetWindowSubclass(b,Some(button_proc),BUTTON_SUBCLASS,0);}
    b
}

unsafe extern "system" fn host_proc(hwnd:HWND,msg:u32,w:WPARAM,l:LPARAM,id:usize,data:usize)->LRESULT {
    // A temporary strong reference survives nested window messages (menu/resize
    // can re-enter this callback). WM_NCDESTROY releases the installed reference.
    let raw=data as *const State;
    if raw.is_null(){return DefSubclassProc(hwnd,msg,w,l)}
    Rc::increment_strong_count(raw);
    let s=Rc::from_raw(raw);
    if msg==WM_NCDESTROY {
        RemoveWindowSubclass(hwnd,Some(host_proc),id);
        drop(Rc::from_raw(raw));
        if s.buffers {let _=BufferedPaintUnInit();}
        return DefSubclassProc(hwnd,msg,w,l);
    }
    if !s.enabled.get(){return DefSubclassProc(hwnd,msg,w,l)}
    if msg==s.retry_message&&s.retry_message!=0 {
        // One posted retry per missing visible DWM measurement; no timer/poll.
        layout_buttons(hwnd,&s);
        return 0;
    }
    // Required first for system-drawn native caption buttons and hover/Snap.
    // Forward unhandled messages to the original Tauri/Tao subclass chain.
    if msg==WM_NCHITTEST||msg==WM_NCMOUSELEAVE||msg==WM_NCMOUSEMOVE||msg==WM_NCLBUTTONDOWN||msg==WM_NCLBUTTONUP {
        let mut result=0;
        if DwmDefWindowProc(hwnd,msg,w,l,&mut result)!=0{return result;}
    }
    match msg {
        WM_NCCALCSIZE if w!=0&&l!=0=>{
            // Preserve OS resize margins and maximized work-area adjustment.
            // Remove only the caption's top inset, not native styles.
            let p=l as *mut NCCALCSIZE_PARAMS;
            let original_top=(*p).rgrc[0].top;
            let _=DefSubclassProc(hwnd,msg,w,l);
            let d=dpi(hwnd);
            // Preserve any work-area/taskbar correction computed by the OS.
            let caption=GetSystemMetricsForDpi(SM_CYCAPTION,d).max(0);
            (*p).rgrc[0].top=(*p).rgrc[0].top.saturating_sub(caption).max(original_top);
            return 0;
        }
        WM_NCHITTEST=>{
            let result=DefSubclassProc(hwnd,msg,w,l);
            if result!=HTCLIENT as isize{return result}
            let mut pt=POINT{x:(l as u16 as i16) as i32,y:((l as usize>>16) as u16 as i16) as i32};
            let d=dpi(hwnd);
            let height=frame_height_for(d);
            // Avoid DWM caption measurement for pointer traffic over web content.
            if ScreenToClient(hwnd,&mut pt)!=0&&pt.y>=0&&pt.y<height {
                let g=geometry_for(hwnd,d,height);
                let hit=|r:LayoutRect|r.contains(pt.x,pt.y);
                // Never treat a hidden/unmeasured terminal as a hit target.
                if g.logo().is_some_and(hit)||g.terminal().is_some_and(hit){return HTCLIENT as isize;}
                if g.measured && pt.x<g.layout.caption_left{return HTCAPTION as isize;}
            }
            return result;
        }
        WM_PAINT=>{
            // SetWindowPos can synchronously dispatch owner-draw/paint. Never
            // re-enter child placement. The outer pass will invalidate fresh
            // geometry after successful placement.
            if s.placing.get() {
                s.last_geometry.set(None);
                let mut ps=PAINTSTRUCT::default();BeginPaint(hwnd,&mut ps);EndPaint(hwnd,&ps);return 0;
            }
            // The DWM rectangle is undefined for minimized/hidden windows.
            // If it cannot be measured when actually drawable, restore the
            // complete native frame instead of covering system controls.
            let g=geometry(hwnd);
            if g.renderable&&!g.measured {
                s.last_geometry.set(None);
                s.placing.set(true);
                let hidden=set_button(s.terminal,&s.terminal_placement,None);
                s.placing.set(false);
                if !hidden {
                    fallback(hwnd,&s);return DefSubclassProc(hwnd,msg,w,l);
                }
                if !s.bounds_retry_used.replace(true)&&s.retry_message!=0&&PostMessageW(hwnd,s.retry_message,0,0)!=0 {
                    let mut ps=PAINTSTRUCT::default();BeginPaint(hwnd,&mut ps);EndPaint(hwnd,&ps);return 0;
                }
                fallback(hwnd,&s);
                return DefSubclassProc(hwnd,msg,w,l);
            }
            s.bounds_retry_used.set(false);
            // DWM may update caption bounds during reveal without another
            // size event. Reconcile the same measured snapshot before paint;
            // cached successful placements make the steady path a no-op.
            if g.renderable && g.measured {
                apply_geometry(hwnd,&s,g);
                if !s.enabled.get(){return DefSubclassProc(hwnd,msg,w,l);}
            }
            paint_header(hwnd,&s,g);
            return 0;
        }
        WM_DRAWITEM if l!=0=>{
            let draw=&*(l as *const DRAWITEMSTRUCT);
            if draw.hwndItem==s.logo||draw.hwndItem==s.terminal {draw_button(hwnd,&s,draw);return 1}
        }
        WM_COMMAND=>{
            let id=(w&0xffff) as u16;
            let code=(w>>16)&0xffff;
            if code==BN_CLICKED as usize&&id==TERMINAL_ID&&l as HWND==s.terminal {
                if crate::terminal::open_sdk_terminal().is_err(){show_terminal_error(&s.window);}
                return 0;
            }
            if code==BN_CLICKED as usize&&id==MENU_ID&&l as HWND==s.logo {
                let window=s.window.clone();let menu=s.menu.clone();
                let _=window.popup_menu_at(&menu,PhysicalPosition::new(0,frame_height(hwnd)));
                return 0;
            }
        }
        WM_SIZE|WM_WINDOWPOSCHANGED|WM_SHOWWINDOW=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get(){layout_buttons(hwnd,&s);}return r;
        }
        WM_DPICHANGED|WM_DWMCOMPOSITIONCHANGED|WM_SETTINGCHANGE|WM_THEMECHANGED|WM_SYSCOLORCHANGE=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get() {
                if !extend(hwnd,frame_height(hwnd))||!paint_colors(hwnd){fallback(hwnd,&s);}
                else{
                    // Theme and DPI events must repaint even if geometry is identical.
                    s.last_geometry.set(None);
                    layout_buttons(hwnd,&s);
                    if s.enabled.get() {
                        InvalidateRect(s.logo,null(),0);InvalidateRect(s.terminal,null(),0);
                    }
                }
            }
            return r;
        }
        WM_NCACTIVATE=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get(){let g=geometry(hwnd);if g.renderable{let rect=win_rect(g.layout.header);InvalidateRect(hwnd,&rect,0);}}return r;
        }
        _=>{}
    }
    DefSubclassProc(hwnd,msg,w,l)
}

unsafe fn state(hwnd:HWND)->Option<Rc<State>>{
    let mut data=0usize;
    if GetWindowSubclass(hwnd,Some(host_proc),HEADER_SUBCLASS,&mut data)==0||data==0{return None}
    let raw=data as *const State;Rc::increment_strong_count(raw);Some(Rc::from_raw(raw))
}

// Bundled local workspace retains the system-owned nonclient frame. Unlike
// the remote host, its single WebviewWindow has no separately bounded child.
// Never install host_proc there or change its client geometry or commands.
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

// Called on the native main thread, before showing the window and before
// creating its remote child. The default frame stays if initialization fails.
pub fn install(window:&Window,menu:&Menu<tauri::Wry>)->bool{
    let Ok(h)=window.hwnd()else{return false};
    let hwnd=h.0 as HWND;
    unsafe {
        if hwnd.is_null() {return false}
        let mut composition=0;
        if DwmIsCompositionEnabled(&mut composition)<0||composition==0{return false}
        request_small_corners(hwnd);
        let logo=button(hwnd,MENU_ID,"Pidailey menu");
        let terminal=button(hwnd,TERMINAL_ID,"Open Pidailey SDK terminal");
        if logo.is_null()||terminal.is_null() {
            if !logo.is_null(){DestroyWindow(logo);}if !terminal.is_null(){DestroyWindow(terminal);}return false
        }
        let old_style=GetWindowLongPtrW(hwnd,GWL_STYLE);
        let buffers=BufferedPaintInit()>=0;
        let retry_message=RegisterWindowMessageW(wide("Pidailey.NativeChrome.BoundsRetry.1").as_ptr());
        let s=Rc::new(State{window:window.clone(),menu:menu.clone(),enabled:Cell::new(true),status:Cell::new(Reachability::Unknown),logo,terminal,logo_placement:Cell::new(ButtonPlacement::Unknown),terminal_placement:Cell::new(ButtonPlacement::Unknown),last_geometry:Cell::new(None),placing:Cell::new(false),caption_font:CaptionFont::register(),old_style,buffers,retry_message,bounds_retry_used:Cell::new(false)});
        let raw=Rc::into_raw(s.clone());
        if SetWindowSubclass(hwnd,Some(host_proc),HEADER_SUBCLASS,raw as usize)==0 {
            drop(Rc::from_raw(raw));if buffers{let _=BufferedPaintUnInit();}
            DestroyWindow(logo);DestroyWindow(terminal);return false
        }
        SetWindowLongPtrW(hwnd,GWL_STYLE,old_style|WS_CLIPCHILDREN as isize);
        if window.hide_menu().is_err()||!GetMenu(hwnd).is_null()||!extend(hwnd,frame_height(hwnd))||!paint_colors(hwnd) {
            fallback(hwnd,&s);return false
        }
        frame_changed(hwnd);layout_buttons(hwnd,&s);
        s.enabled.get()
    }
}
pub fn header_height(window:&Window)->u32{
    let Ok(h)=window.hwnd()else{return 0};
    let hwnd=h.0 as HWND;
    unsafe{if state(hwnd).is_some_and(|s|s.enabled.get()){frame_height(hwnd).max(0) as u32}else{0}}
}
pub fn set_status(window:&Window,reachability:Reachability){
    let Ok(h)=window.hwnd()else{return};
    let hwnd=h.0 as HWND;
    unsafe{
        if let Some(s)=state(hwnd){
            if s.enabled.get()&&s.status.replace(reachability)!=reachability {
                let g=geometry(hwnd);
                // Store status even when hidden; repaint only the current
                // measured status rectangle, never the whole title bar.
                if g.renderable {
                    let region=if g.measured {g.layout.server} else {Some(g.layout.header)};
                    if let Some(region)=region {
                        let rect=win_rect(region);InvalidateRect(hwnd,&rect,0);
                    }
                }
            }
        }
    }
}

/// Common fixed failure UI; no raw path, credential, or subprocess error text.
pub fn show_terminal_error(window:&Window){
    let Ok(h)=window.hwnd()else{return};
    unsafe{MessageBoxW(h.0 as HWND,wide("The Pidailey SDK terminal could not be opened. Check that the SDK is installed and its executable directory is on PATH.").as_ptr(),wide("Pidailey").as_ptr(),MB_OK|MB_ICONINFORMATION);}
}


// A Windows runner can verify the actual embedded GDI face without a window,
// network, or a personal device. Interactive GUI/Snap QA remains separate.
#[cfg(test)]
mod font_tests {
    use super::*;

    #[test]
    fn embedded_google_sans_caption_resolves_in_gdi() {
        unsafe {
            let resource = CaptionFont::register().expect("private caption font registration");
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let mut font = LOGFONTW::default();
            font.lfHeight = -13;
            font.lfWeight = 400;
            for (slot, ch) in font.lfFaceName.iter_mut().zip(CAPTION_FACE.encode_utf16()) {
                *slot = ch;
            }
            let created = CreateFontIndirectW(&font);
            assert!(!created.is_null());
            let previous = SelectObject(dc, created);
            let mut name = [0u16; 64];
            let count = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr());
            let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            let selected = String::from_utf16_lossy(&name[..end]);
            SelectObject(dc, previous);
            DeleteObject(created);
            DeleteDC(dc);
            drop(resource);
            assert!(count > 0);
            assert_eq!(selected, CAPTION_FACE);
        }
    }
}
