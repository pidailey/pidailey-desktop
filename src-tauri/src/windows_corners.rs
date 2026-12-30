//! Windows 10 1903+ only. Optional compositor-independent *small* radius on
//! ordinary restored windows. The native frame remains responsible for drawing,
//! shadows and non-client hit testing; the tiny clipped corners are not hit
//! targets. Actual Win10 edge appearance/Snap QA remains a device requirement.
//! There is no system-wide setting, timer, layered window, shadow emulation,
//! window position/size change or webview access.
use std::{cell::Cell, mem::{size_of, transmute}, ptr::null_mut, rc::Rc};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::{Dwm::DwmIsCompositionEnabled, Gdi::*},
    System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
    UI::{
        HiDpi::{GetAwarenessFromDpiAwarenessContext, GetDpiForWindow, GetThreadDpiAwarenessContext, DPI_AWARENESS_PER_MONITOR_AWARE},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const SUBCLASS: usize = 0x6d04;
// GetWindowRgn/GetWindowRgnBox documented ERROR result.
const REGION_ERROR: i32 = 0;
type IsArranged = unsafe extern "system" fn(HWND) -> i32;
type GetVersion = unsafe extern "system" fn(*mut OsVersionInfoExW) -> i32;

// The documented RTL_OSVERSIONINFOEXW ABI; RtlGetVersion is obtained only
// from the already-loaded system module. Unknown version/product => square.
#[repr(C)]
struct OsVersionInfoExW {
    size: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
    sp_major: u16,
    sp_minor: u16,
    suite_mask: u16,
    product_type: u8,
    reserved: u8,
}
impl OsVersionInfoExW {
    fn windows10_client(&self) -> bool {
        self.major == 10 && self.minor == 0 && (18362..22000).contains(&self.build)
            && self.platform == 2 && self.product_type == 1
    }
}
unsafe fn legacy_api() -> Option<IsArranged> {
    // No version registry, file search or load from an untrusted path.
    let ntdll = GetModuleHandleW(super::wide("ntdll.dll").as_ptr());
    let user32 = GetModuleHandleW(super::wide("user32.dll").as_ptr());
    if ntdll.is_null() || user32.is_null() { return None; }
    let get_version: GetVersion = transmute(GetProcAddress(ntdll, b"RtlGetVersion\0".as_ptr())?);
    let mut info: OsVersionInfoExW = std::mem::zeroed();
    info.size = size_of::<OsVersionInfoExW>() as u32;
    if get_version(&mut info) != 0 || !info.windows10_client() { return None; }
    // Documented by Microsoft since Win10 1903. SW_SHOWNORMAL alone
    // cannot distinguish an arranged (snapped) window from a restored one.
    Some(transmute(GetProcAddress(user32, b"IsWindowArranged\0".as_ptr())?))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Shape { width: i32, height: i32, diameter: i32 }
fn shape_for_geometry(rect: RECT, work: RECT, dpi: u32) -> Option<Shape> {
    // Fail square for work-area edges, offscreen/straddling windows, or
    // ambiguous bounds. IsWindowArranged supplies the actual OS snap state.
    if !(48..=768).contains(&dpi) || rect.left <= work.left || rect.top <= work.top
        || rect.right >= work.right || rect.bottom >= work.bottom { return None; }
    let width = rect.right.checked_sub(rect.left)?;
    let height = rect.bottom.checked_sub(rect.top)?;
    let diameter = crate::titlebar_layout::scale(6, dpi).checked_mul(2)?;
    if diameter < 2 || width < diameter * 2 || height < diameter * 2
        || width > 32768 || height > 32768 { return None; }
    Some(Shape { width, height, diameter })
}

struct Legacy {
    arranged: IsArranged,
    refresh_message: u32,
    queued: Cell<bool>,
    moving: Cell<bool>,
    applying: Cell<bool>,
    disabled: Cell<bool>,
    applied: Cell<Option<Shape>>,
}
impl Legacy {
    unsafe fn target(&self, hwnd: HWND) -> Option<Shape> {
        if self.disabled.get() || self.moving.get() || IsWindow(hwnd) == 0
            || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || IsZoomed(hwnd) != 0
            || (self.arranged)(hwnd) != 0 || super::contrast() != Some(false)
        { return None; }
        let mut composition = 0;
        if DwmIsCompositionEnabled(&mut composition) < 0 || composition == 0 { return None; }
        let mut placement = WINDOWPLACEMENT::default();
        placement.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetWindowPlacement(hwnd, &mut placement) == 0 || placement.showCmd != SW_SHOWNORMAL as u32 {
            return None;
        }
        // GetWindowRect is DPI virtualized otherwise. Do not guess scaling.
        if GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext())
            != DPI_AWARENESS_PER_MONITOR_AWARE { return None; }
        let dpi = GetDpiForWindow(hwnd);
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 { return None; }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL);
        if monitor.is_null() { return None; }
        let mut info = MONITORINFO::default();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) == 0 { return None; }
        shape_for_geometry(rect, info.rcWork, dpi)
    }

    unsafe fn owned_region_matches(&self, hwnd: HWND, shape: Shape) -> bool {
        // GetWindowRgn copies into a caller-owned HRGN. Compare to our last
        // applied region; never erase a replacement installed by other code.
        let actual = CreateRectRgn(0, 0, 0, 0);
        let expected = CreateRoundRectRgn(0, 0, shape.width, shape.height, shape.diameter, shape.diameter);
        let matches = !actual.is_null() && !expected.is_null()
            && GetWindowRgn(hwnd, actual) != REGION_ERROR
            && EqualRgn(actual, expected) != 0;
        if !actual.is_null() { let _ = DeleteObject(actual); }
        if !expected.is_null() { let _ = DeleteObject(expected); }
        matches
    }

    // A successful non-null SetWindowRgn transfers ownership to Windows; a
    // failed call leaves the region ours and must be deleted. Clearing uses
    // NULL, not a rectangle with stale bounds. Reentrancy is suppressed before
    // calling SetWindowRgn, which synchronously emits window position messages.
    unsafe fn apply(&self, hwnd: HWND, desired: Option<Shape>) {
        if self.applying.get() || self.applied.get() == desired { return; }
        if let Some(previous) = self.applied.get() {
            if !self.owned_region_matches(hwnd, previous) {
                self.disabled.set(true);
                // No longer provably owned: abandon without mutating it.
                self.applied.set(None);
                return;
            }
        } else if desired.is_some() {
            let mut existing = RECT::default();
            if GetWindowRgnBox(hwnd, &mut existing) != REGION_ERROR {
                self.disabled.set(true);
                return;
            }
        }
        self.applying.set(true);
        if let Some(shape) = desired {
            if !self.disabled.get() {
                let region = CreateRoundRectRgn(0, 0, shape.width, shape.height, shape.diameter, shape.diameter);
                if region.is_null() {
                    self.disabled.set(true);
                } else if SetWindowRgn(hwnd, region, 1) != 0 {
                    self.applied.set(Some(shape));
                } else {
                    let _ = DeleteObject(region);
                    self.disabled.set(true);
                }
            }
        }
        // If installing fails, immediately attempt to remove any previously
        // owned region. If a clear fails, don't lie about state; disable
        // rounding permanently and retry only the clear on the next event.
        if (desired.is_none() || self.disabled.get()) && self.applied.get().is_some() {
            if SetWindowRgn(hwnd, null_mut(), 1) != 0 {
                self.applied.set(None);
            } else {
                self.disabled.set(true);
            }
        }
        self.applying.set(false);
    }

    unsafe fn square(&self, hwnd: HWND) { self.apply(hwnd, None); }

    unsafe fn schedule(&self, hwnd: HWND) {
        if self.disabled.get() && self.applied.get().is_none() { return; }
        if self.applying.get() || self.moving.get() || self.queued.replace(true) { return; }
        // One coalesced native message, not polling: see stable OS state after
        // the original geometry transaction completes, especially keyboard Snap.
        if PostMessageW(hwnd, self.refresh_message, 0, 0) == 0 {
            self.queued.set(false);
            self.square(hwnd);
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, data: usize) -> LRESULT {
    let raw = data as *const Legacy;
    if raw.is_null() { return DefSubclassProc(hwnd, msg, w, l); }
    // Temporary reference survives nested SetWindowRgn position messages.
    Rc::increment_strong_count(raw);
    let state = Rc::from_raw(raw);
    if msg == WM_NCDESTROY {
        RemoveWindowSubclass(hwnd, Some(proc), id);
        drop(Rc::from_raw(raw));
        // The window manager owns any successfully applied region and
        // destroys it with the HWND. No GDI call on a destroying window.
        return DefSubclassProc(hwnd, msg, w, l);
    }
    if state.applying.get() { return DefSubclassProc(hwnd, msg, w, l); }
    if msg == state.refresh_message {
        state.queued.set(false);
        let desired = state.target(hwnd);
        state.apply(hwnd, desired);
        return 0;
    }

    match msg {
        WM_ENTERSIZEMOVE => { state.moving.set(true); state.square(hwnd); }
        WM_WINDOWPOSCHANGING if l != 0 => {
            let flags = (*(l as *const WINDOWPOS)).flags;
            if flags & SWP_NOMOVE == 0 || flags & SWP_NOSIZE == 0 || flags & SWP_HIDEWINDOW != 0 {
                state.square(hwnd);
            }
        }
        WM_SHOWWINDOW if w == 0 => state.square(hwnd),
        WM_SIZE if w == SIZE_MAXIMIZED as usize || w == SIZE_MINIMIZED as usize => state.square(hwnd),
        WM_DPICHANGED | WM_DWMCOMPOSITIONCHANGED | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DISPLAYCHANGE => state.square(hwnd),
        _ => {}
    }
    let result = DefSubclassProc(hwnd, msg, w, l);
    if IsWindow(hwnd) != 0 {
        match msg {
            WM_EXITSIZEMOVE => { state.moving.set(false); state.schedule(hwnd); }
            WM_WINDOWPOSCHANGED | WM_SIZE | WM_SHOWWINDOW | WM_DPICHANGED | WM_DWMCOMPOSITIONCHANGED
                | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DISPLAYCHANGE => state.schedule(hwnd),
            _ => {}
        }
    }
    result
}

/// Called only if the native DWM corner request is unavailable, before the
/// main custom-caption subclass. Separate ownership keeps the Win10 path
/// working even when unsupported caption-color attributes restore the native
/// frame. No changes to native frame hit testing or resize styles.
pub(super) unsafe fn install(hwnd: HWND) {
    let Some(arranged) = legacy_api() else { return; };
    // Do not replace a pre-existing region (a newly built normal host has
    // none); GetWindowRgnBox reports ERROR when no region exists.
    let mut existing = RECT::default();
    if GetWindowRgnBox(hwnd, &mut existing) != REGION_ERROR { return; }
    let refresh_message = RegisterWindowMessageW(super::wide("Pidailey.NativeChrome.CornerRefresh.1").as_ptr());
    if refresh_message == 0 { return; }
    let state = Rc::new(Legacy {
        arranged, refresh_message, queued: Cell::new(false), moving: Cell::new(false),
        applying: Cell::new(false), disabled: Cell::new(false), applied: Cell::new(None),
    });
    let raw = Rc::into_raw(state.clone());
    if SetWindowSubclass(hwnd, Some(proc), SUBCLASS, raw as usize) == 0 {
        drop(Rc::from_raw(raw));
        return;
    }
    state.schedule(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;
    const fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }
    #[test]
    fn shape_is_small_dpi_scaled_and_uses_actual_outer_bounds() {
        let work = r(-1920,0,1920,1040);
        assert_eq!(shape_for_geometry(r(-1200,100,-560,600),work,96), Some(Shape{width:640,height:500,diameter:12}));
        assert_eq!(shape_for_geometry(r(-1200,100,-560,600),work,144), Some(Shape{width:640,height:500,diameter:18}));
    }
    #[test]
    fn uncertain_or_edge_aligned_geometry_stays_square() {
        let work=r(0,0,1920,1040);
        for rect in [r(0,100,900,900),r(9,0,900,900),r(10,100,1920,900),r(10,100,900,1040),r(-2,0,200,900),r(900,900,910,910),r(800,800,100,100)] {
            assert_eq!(shape_for_geometry(rect,work,96),None);
        }
        assert_eq!(shape_for_geometry(r(100,100,900,900),work,0),None);
    }
    #[test]
    fn actual_gdi_shape_keeps_center_edges_and_clips_only_small_corner() {
        unsafe {
            let region=CreateRoundRectRgn(0,0,640,500,12,12);
            assert!(!region.is_null());
            let clipped=PtInRegion(region,0,0)==0;
            let edge=PtInRegion(region,0,250)!=0 && PtInRegion(region,320,0)!=0;
            let resize_corner=PtInRegion(region,5,5)!=0;
            let _=DeleteObject(region);
            assert!(clipped && edge && resize_corner);
        }
    }
    #[test]
    fn only_supported_win10_client_versions_are_eligible() {
        let mut version: OsVersionInfoExW = unsafe { std::mem::zeroed() };
        version.major=10; version.platform=2; version.product_type=1;
        for (build,allowed) in [(17763,false),(18361,false),(18362,true),(19045,true),(22000,false),(26100,false)] {
            version.build=build; assert_eq!(version.windows10_client(),allowed);
        }
        version.build=19045; version.product_type=3; assert!(!version.windows10_client());
    }
}
