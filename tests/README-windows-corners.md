# Windows corner policy: device QA

The desktop main window requests the documented, compositor-owned **small**
radius on Windows 11. The operating system exclusively decides when to round
(e.g. not maximized or snapped).

If that request fails and the actual OS is a Windows 10 workstation
build 18362–21999 with the documented `IsWindowArranged` API, the app may
use a minimal 6-DIP **outer window** radius on a fully interior, visible,
ordinary restored window. No system settings, custom shadows, hit-test
overrides, layered surfaces or timers are added. The existing Windows 10
native-caption fallback remains intact when Windows 11-only caption color
attributes cannot be applied. On older versions, high contrast, unknown
geometry/DPI/OS state, minimized/maximized/snapped states, monitor boundaries
and during interactive move/resize, it does not request or retain an
app-owned region under normal API operation. It avoids overwriting a region
owned by another component. Window manager owns successful region transfers.
On ownership uncertainty/failure the custom path disables; if clearing fails,
only clearing is retried on a later event, not more rounding.

A shape clips very small corner pixels, and the visible radius can be less
than 6 DIP because outer bounds include invisible resize borders. DWM shadow
appearance and interactive resize/Snap behavior have not been verified on
a real Windows 10 device by the cloud build. Do not claim pixel-exact Win11
corner styling or unchanged shadow appearance on Win10.

## Actual device checklist

- Windows 10 1903+ and 22H2, Windows 11, ordinary restored center.
- Mouse and keyboard resize/move, corner grip, maximized and restored.
- Snap left/right/up/down via mouse and Win+Arrow, restore from snapped/min,
  taskbar auto-hide and work-area changes, cross-monitor/DPI changes
  (100%, 125%, 150%, 200%), edge-of-monitor and spanning windows.
- Minimize to tray, restore, repeated close/reopen, autostart hidden,
  high contrast toggles and theme/display changes.
- Main caption P menu and native title buttons, keyboard focus/accessibility,
  terminal, Server status as applicable; no app logic changes to these.
- Observe DWM shadow, tiny clipped corner pixels, and redraw artifacts.
- Confirm macOS/Linux remain unchanged.

Static Node tests and the Windows-run Rust geometry/version/GDI region tests
are necessary checks, but they do not establish actual interactive GUI
behavior. If corner rendering/resize is unacceptable on a target device,
disable the legacy shaping path rather than changing system settings.
