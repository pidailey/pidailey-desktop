"""Read-only Win11 interactive Pidailey titlebar geometry probe.
Exit 0: geometry passed only; 1: failed; 2: CLI error; 77: unsupported.
Use on a disposable clean user test session with the main window restored and foreground.
"""
import argparse
import ctypes as C
import sys
import time
from ctypes import wintypes as W


class Unsupported(Exception):
    pass


class Failure(Exception):
    pass


def require(condition, message):
    if not condition:
        raise Failure(message)


def run(pid):
    if sys.platform != "win32":
        raise Unsupported("requires Windows 11 client")
    ver = sys.getwindowsversion()
    if ver.product_type != 1 or ver.build < 22000:
        raise Unsupported("requires Windows 11 client; Server is not equivalent")
    u = C.WinDLL("user32", use_last_error=True)
    d = C.WinDLL("dwmapi", use_last_error=True)
    k = C.WinDLL("kernel32", use_last_error=True)

    def bind(dll, name, restype, *argtypes):
        f = getattr(dll, name)
        f.restype, f.argtypes = restype, argtypes
        return f

    H, B, P, U, D = W.HWND, W.BOOL, C.c_void_p, W.UINT, W.DWORD
    UP = C.c_size_t
    CB = C.WINFUNCTYPE(B, H, W.LPARAM)
    getinfo = bind(u, "GetUserObjectInformationW", B, H, C.c_int, P, D, C.POINTER(D))
    getstation = bind(u, "GetProcessWindowStation", H)
    getthread = bind(k, "GetCurrentThreadId", D)
    getdesktop = bind(u, "GetThreadDesktop", H, D)
    inputdesktop = bind(u, "OpenInputDesktop", H, D, B, D)
    closedesktop = bind(u, "CloseDesktop", B, H)
    compose = bind(d, "DwmIsCompositionEnabled", C.c_long, C.POINTER(B))
    dpi_context = bind(u, "SetThreadDpiAwarenessContext", P, P)
    dpi_for = bind(u, "GetDpiForWindow", U, H)

    def object_name(h):
        buf = C.create_unicode_buffer(256)
        used = D()
        if not h or not getinfo(h, 2, buf, C.sizeof(buf), C.byref(used)):
            return ""
        return buf.value.casefold()

    if object_name(getstation()) != "winsta0":
        raise Unsupported("not interactive window station")
    desk = inputdesktop(0, False, 1) # DESKTOP_READOBJECTS
    if not desk:
        raise Unsupported("input desktop unavailable")
    try:
        if object_name(desk) != "default" or object_name(getdesktop(getthread())) != "default":
            raise Unsupported("not on unlocked Default input desktop")
    finally:
        closedesktop(desk)
    enabled = B()
    if compose(C.byref(enabled)) != 0 or not enabled.value:
        raise Unsupported("DWM composition unavailable")
    # Applies to this probe thread only, not target app, user, or system.
    old_dpi = dpi_context(P(-4)) # PER_MONITOR_AWARE_V2
    if not old_dpi:
        raise Unsupported("PMv2 physical coordinate context unavailable")
    try:
        enum = bind(u, "EnumWindows", B, CB, W.LPARAM)
        children = bind(u, "EnumChildWindows", B, H, CB, W.LPARAM)
        getpid = bind(u, "GetWindowThreadProcessId", D, H, C.POINTER(D))
        visible = bind(u, "IsWindowVisible", B, H)
        iconic = bind(u, "IsIconic", B, H)
        zoomed = bind(u, "IsZoomed", B, H)
        foreground = bind(u, "GetForegroundWindow", H)
        title = bind(u, "GetWindowTextW", C.c_int, H, W.LPWSTR, C.c_int)
        cls = bind(u, "GetClassNameW", C.c_int, H, W.LPWSTR, C.c_int)
        rect = bind(u, "GetWindowRect", B, H, C.POINTER(W.RECT))
        ident = bind(u, "GetDlgCtrlID", C.c_int, H)
        style = bind(u, "GetWindowLongW", C.c_long, H, C.c_int)
        dwm = bind(d, "DwmGetWindowAttribute", C.c_long, H, D, P, D)
        sm = bind(u, "SendMessageTimeoutW", C.c_ssize_t, H, U, W.WPARAM,
                  W.LPARAM, U, U, C.POINTER(UP))

        def name(fn, hwnd):
            buf = C.create_unicode_buffer(1024)
            fn(hwnd, buf, len(buf))
            return buf.value

        def msg(hwnd, message, wp=0, lp=0):
            result = UP()
            require(sm(hwnd, message, wp, lp, 2, 200, C.byref(result)),
                    f"window query 0x{message:x} timed out or failed")
            return C.c_ssize_t(result.value).value

        def text(hwnd):
            # GetWindowText does not retrieve cross-process child button text.
            buf = C.create_unicode_buffer(256)
            msg(hwnd, 0x000D, len(buf), C.addressof(buf)) # WM_GETTEXT
            return buf.value

        def bounds(hwnd):
            r = W.RECT()
            require(rect(hwnd, C.byref(r)), "GetWindowRect failed")
            return (r.left, r.top, r.right, r.bottom)

        def nonempty(r):
            return r[0] < r[2] and r[1] < r[3]

        def disjoint(a, b):
            return a[2] <= b[0] or b[2] <= a[0] or a[3] <= b[1] or b[3] <= a[1]

        def contains(outer, inner):
            return outer[0] <= inner[0] < inner[2] <= outer[2] and outer[1] <= inner[1] < inner[3] <= outer[3]

        deadline = time.monotonic() + 15
        while True:
            handles = []
            @CB
            def visit(hwnd, _):
                handles.append(hwnd)
                return True
            require(enum(visit, 0), "EnumWindows failed")
            matches = []
            for hwnd in handles:
                actual = D()
                getpid(hwnd, C.byref(actual))
                if actual.value == pid and visible(hwnd):
                    label = name(title, hwnd)
                    if label.startswith("Pidailey") and "Server" in label:
                        matches.append(hwnd)
            if len(matches) == 1:
                break
            require(len(matches) <= 1, "multiple matching main windows")
            require(time.monotonic() < deadline, "candidate main window not found by exact PID")
            time.sleep(0.25)
        hwnd = matches[0]
        if foreground() != hwnd or iconic(hwnd) or zoomed(hwnd):
            raise Unsupported("candidate must be restored and foreground")
        st = style(hwnd, -16) & 0xFFFFFFFF
        require(st & 0x00C00000 == 0x00C00000, "missing WS_CAPTION")
        for label, bit in (("system menu", 0x80000), ("thick frame", 0x40000),
                           ("minimize", 0x20000), ("maximize", 0x10000)):
            require(st & bit, f"missing {label} style")
        outer = bounds(hwnd)
        require(nonempty(outer), "invalid main bounds")
        dpi = dpi_for(hwnd)
        require(dpi > 0, "target DPI unavailable")
        if (outer[2]-outer[0])*96 < 900*dpi:
            raise Unsupported("resize to a restored width of at least 900 DIP to test full header")
        raw = W.RECT()
        require(dwm(hwnd, 5, C.byref(raw), C.sizeof(raw)) == 0, "DWM caption bounds unavailable")
        cap = (outer[0]+raw.left, outer[1]+raw.top, outer[0]+raw.right, outer[1]+raw.bottom)
        require(nonempty(cap) and contains(outer,cap), f"invalid caption bounds {cap}, outer {outer}")

        def check_foreground():
            if foreground() != hwnd or iconic(hwnd) or zoomed(hwnd) or bounds(hwnd) != outer:
                raise Unsupported("foreground, state or bounds changed during probe")

        def hit(x, y):
            require(-32768 <= x <= 32767 and -32768 <= y <= 32767,
                    "coordinate cannot fit signed WM_NCHITTEST LPARAM")
            return msg(hwnd, 0x0084, 0, (x & 65535) | ((y & 65535) << 16))

        def sample(lo, hi, count=64):
            width = hi-lo
            if width <= 0:
                return []
            npoints = min(count,width)
            return sorted({lo+(width-1)*i//max(1,npoints-1) for i in range(npoints)}
                          | {lo,hi-1,(lo+hi)//2})

        cy = (cap[1]+cap[3])//2
        codes = {hit(x,cy) for x in sample(cap[0],cap[2])}
        require({8,9,20}.issubset(codes), f"native minimize/maximize/close hit codes absent: {codes}")

        handles = []
        @CB
        def child(hwnd_child, _):
            handles.append(hwnd_child)
            return True
        # EnumChildWindows return value is not a useful success indication.
        children(hwnd, child, 0)
        controls = {}
        expected = {0x6D01:"Pidailey menu", 0x6D02:"Open Pidailey SDK terminal"}
        for handle in handles:
            i = ident(handle)
            actual = D()
            getpid(handle, C.byref(actual))
            if i in expected and actual.value == pid:
                require(i not in controls, f"duplicate native control ID {i}")
                controls[i] = handle
        require(set(controls) == set(expected), "native menu or terminal control missing")
        brs = {}
        for i, handle in controls.items():
            require(name(cls,handle).casefold() == "button", f"{i}: not a native BUTTON")
            require(visible(handle) and text(handle) == expected[i], f"{i}: wrong name/visibility")
            require(style(handle,-16) & 0x10000, f"{i}: WS_TABSTOP missing")
            br = bounds(handle)
            require(contains(outer,br) and disjoint(cap,br), f"{i}: invalid/overlapping bounds {br}")
            require(br[2] <= cap[0] and br[1] < cap[3] and cap[1] < br[3], f"{i}: not left of caption area on same strip")
            brs[i] = br
        require(disjoint(brs[0x6D01],brs[0x6D02]), "native menu and terminal overlap")
        require(brs[0x6D01][2] <= brs[0x6D02][0], "native menu and terminal order")
        drag_start = brs[0x6D01][2]
        drag_end = brs[0x6D02][0]
        require(any(hit(x,cy)==2 for x in sample(drag_start,drag_end,16)), "blank header not draggable")

        # The actual invisible resize frame varies by OS/DPI. Check each side,
        # not a fixed border width. Corner codes can be checked manually.
        mx, my = (outer[0]+outer[2])//2, (outer[1]+outer[3])//2
        n = max(12, (20*dpi+95)//96)
        for code, points in (
            (10,[(x,my) for x in range(outer[0], min(outer[0]+n,mx))]),
            (11,[(x,my) for x in range(max(mx,outer[2]-n),outer[2])]),
            (12,[(mx,y) for y in range(outer[1],min(outer[1]+n,my))]),
            (15,[(mx,y) for y in range(max(my,outer[3]-n),outer[3])])):
            require(any(hit(x,y)==code for x,y in points), f"resize edge HT{code} absent")
        check_foreground()
        print(f"GEOMETRY_PASS dpi={dpi} native_caption={cap} native_controls={brs}")
        print("NOT_TESTED: visual paint, UIA/keyboard, pointer click, Snap flyout, multiple DPI, high contrast, terminal activation")
        return 0
    finally:
        dpi_context(old_dpi)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--pid", required=True, type=int, help="exact candidate process ID")
    args = p.parse_args()
    if not 1 <= args.pid <= 0xFFFFFFFF:
        p.error("--pid must be a positive DWORD")
    try:
        return run(args.pid)
    except Unsupported as e:
        print(f"SKIP_UNSUPPORTED: {e}", file=sys.stderr)
        return 77
    except (Failure, OSError, ValueError) as e:
        print(f"GEOMETRY_FAIL: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
