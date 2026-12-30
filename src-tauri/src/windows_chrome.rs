//! Native Windows-only extended frame. The main WebView is a separately
//! bounded single remote child, never a privileged chrome surface.
//! No IPC, hooks into browser content, extra renderer or polling timer.
//! See Microsoft DWM customframe and Snap Layouts guidance.
use crate::{titlebar_layout::{self, Layout, Rect as LayoutRect}, updates::Reachability};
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

const HEADER_SUBCLASS: usize = 0x6d00;
const MENU_ID: u16 = 0x6d01;
const TERMINAL_ID: u16 = 0x6d02;
const BUTTON_SUBCLASS: usize = 0x6d03;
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
unsafe fn frame_height(hwnd: HWND) -> i32 {
    let dpi = dpi(hwnd);
    let top = GetSystemMetricsForDpi(SM_CYCAPTION, dpi)
        + GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
    titlebar_layout::scale(36, dpi).max(top)
}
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
unsafe fn dimensions(hwnd: HWND) -> Layout {
    let width = client(hwnd).right.max(0);
    let fallback = width.saturating_sub(GetSystemMetricsForDpi(SM_CXSIZE,dpi(hwnd)).max(1)*3);
    titlebar_layout::layout(width,frame_height(hwnd),dpi(hwnd),caption_left(hwnd,width).unwrap_or(fallback))
}
fn win_rect(r:LayoutRect) -> RECT { RECT {left:r.left,top:r.top,right:r.right,bottom:r.bottom} }
unsafe fn set_button(hwnd:HWND, r:Option<LayoutRect>) {
    if hwnd.is_null() {return;}
    if let Some(r)=r {
        SetWindowPos(hwnd,null_mut(),r.left,r.top,r.right-r.left,r.bottom-r.top,SWP_NOZORDER|SWP_NOACTIVATE|SWP_SHOWWINDOW);
    } else { ShowWindow(hwnd,SW_HIDE); }
}
unsafe fn layout_buttons(hwnd:HWND,s:&State) {
    if !s.enabled.get(){return}
    let l=dimensions(hwnd);
    set_button(s.logo,(!l.logo.is_empty()).then_some(l.logo));
    // Never expose an estimated terminal rectangle over system buttons while visible.
    let measured=IsWindowVisible(hwnd)==0||caption_left(hwnd,client(hwnd).right).is_some();
    set_button(s.terminal,if measured{l.terminal}else{None});
    let rect=win_rect(l.header);
    InvalidateRect(hwnd,&rect,0);
}
unsafe fn fallback(hwnd:HWND,s:&State) {
    if !s.enabled.replace(false){return}
    ShowWindow(s.logo,SW_HIDE); ShowWindow(s.terminal,SW_HIDE);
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
unsafe fn paint_header(hwnd:HWND,s:&State) {
    let l=dimensions(hwnd);
    let mut ps=PAINTSTRUCT::default();
    let dc=BeginPaint(hwnd,&mut ps);
    if dc.is_null(){EndPaint(hwnd,&ps);return}
    let (bg,fg,hc)=palette();
    let mut rect=win_rect(l.header);
    // Do not touch DWM-owned caption button rectangle.
    rect.right=rect.right.min(l.caption_left);
    if rect.right>rect.left && rect.bottom>rect.top {
        let mut buffer_dc=null_mut();
        let buffer=if s.buffers {BeginBufferedPaint(dc,&rect,BPBF_TOPDOWNDIB,null(),&mut buffer_dc)} else {0};
        let target=if buffer!=0&&!buffer_dc.is_null(){buffer_dc}else{dc};
        fill(target,&rect,bg);
        if let Some(r)=l.server {
            let d=dpi(hwnd);
            let cx=r.left+titlebar_layout::scale(7,d);
            let cy=(r.top+r.bottom)/2;
            dot(target,cx,cy,titlebar_layout::scale(4,d),bg,if hc{fg}else{status_color(s.status.get())});
            let mut tr=win_rect(r);
            tr.left=cx+titlebar_layout::scale(11,d);
            let label=if hc {match s.status.get(){Reachability::Connected=>"Online",Reachability::Unreachable=>"Offline",Reachability::Unknown=>"Checking",Reachability::Paused=>"Paused"}}else{"Server"};
            text(target,&mut tr,label,fg,d,s.caption_font.is_some());
        }
        if buffer!=0 {
            if !buffer_dc.is_null(){let _=BufferedPaintSetAlpha(buffer,&rect,255);let _=EndBufferedPaint(buffer,1);}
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
                    SetPropW(hwnd,BUTTON_HOVER_PROP.as_ptr(),1usize as *mut c_void);
                    InvalidateRect(hwnd,null(),0);
                }
            }
        }
        WM_MOUSELEAVE=>{RemovePropW(hwnd,BUTTON_HOVER_PROP.as_ptr());InvalidateRect(hwnd,null(),0);}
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
            if ScreenToClient(hwnd,&mut pt)!=0&&pt.y>=0&&pt.y<frame_height(hwnd) {
                let layout=dimensions(hwnd);
                let hit=|r:LayoutRect|pt.x>=r.left&&pt.x<r.right&&pt.y>=r.top&&pt.y<r.bottom;
                if hit(layout.logo)||layout.terminal.is_some_and(hit){return HTCLIENT as isize;}
                if pt.x<layout.caption_left{return HTCAPTION as isize;}
            }
            return result;
        }
        WM_PAINT=>{
            // The DWM rectangle is undefined for minimized/hidden windows.
            // If it cannot be measured when actually drawable, restore the
            // complete native frame instead of covering system controls.
            if IsWindowVisible(hwnd)!=0&&IsIconic(hwnd)==0&&caption_left(hwnd,client(hwnd).right).is_none() {
                ShowWindow(s.terminal,SW_HIDE);
                if !s.bounds_retry_used.replace(true)&&s.retry_message!=0&&PostMessageW(hwnd,s.retry_message,0,0)!=0 {
                    let mut ps=PAINTSTRUCT::default();BeginPaint(hwnd,&mut ps);EndPaint(hwnd,&ps);return 0;
                }
                fallback(hwnd,&s);
                return DefSubclassProc(hwnd,msg,w,l);
            }
            s.bounds_retry_used.set(false);
            paint_header(hwnd,&s);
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
        WM_SIZE|WM_WINDOWPOSCHANGED=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get(){layout_buttons(hwnd,&s);}return r;
        }
        WM_DPICHANGED|WM_DWMCOMPOSITIONCHANGED|WM_SETTINGCHANGE|WM_THEMECHANGED|WM_SYSCOLORCHANGE=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get() {
                if !extend(hwnd,frame_height(hwnd))||!paint_colors(hwnd){fallback(hwnd,&s);}
                else{layout_buttons(hwnd,&s);}
            }
            return r;
        }
        WM_NCACTIVATE=>{
            let r=DefSubclassProc(hwnd,msg,w,l);
            if s.enabled.get(){let rect=win_rect(dimensions(hwnd).header);InvalidateRect(hwnd,&rect,0);}return r;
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

// Called on the native main thread, before showing the window and before
// creating its remote child. The default frame stays if initialization fails.
pub fn install(window:&Window,menu:&Menu<tauri::Wry>)->bool{
    let Ok(h)=window.hwnd()else{return false};
    let hwnd=h.0 as HWND;
    unsafe {
        if hwnd.is_null() {return false}
        let mut composition=0;
        if DwmIsCompositionEnabled(&mut composition)<0||composition==0{return false}
        let logo=button(hwnd,MENU_ID,"Pidailey menu");
        let terminal=button(hwnd,TERMINAL_ID,"Open Pidailey SDK terminal");
        if logo.is_null()||terminal.is_null() {
            if !logo.is_null(){DestroyWindow(logo);}if !terminal.is_null(){DestroyWindow(terminal);}return false
        }
        let old_style=GetWindowLongPtrW(hwnd,GWL_STYLE);
        let buffers=BufferedPaintInit()>=0;
        let retry_message=RegisterWindowMessageW(wide("Pidailey.NativeChrome.BoundsRetry.1").as_ptr());
        let s=Rc::new(State{window:window.clone(),menu:menu.clone(),enabled:Cell::new(true),status:Cell::new(Reachability::Unknown),logo,terminal,caption_font:CaptionFont::register(),old_style,buffers,retry_message,bounds_retry_used:Cell::new(false)});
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
        true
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
                let rect=win_rect(dimensions(hwnd).header);InvalidateRect(hwnd,&rect,0);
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
