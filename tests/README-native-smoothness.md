# Native titlebar quality and device checks

This follows the existing OLED Windows title strip, Google Sans text, native
P logo/menu, SDK terminal button, Server indicator, and system-owned minimize,
maximize/restore and close controls. Font, layout, native owner-draw buttons,
high-contrast textual statuses, window accessibility title, fixed native
terminal/menu handlers and DWM hit testing are preserved. No HTML injection,
new renderer, privileged remote bridge, animation/poll timer, shadow/region
change or OS-global setting.

## Changed behavior and evidence

- One caption geometry measurement per layout/paint. Right-side terminal hit
  targets and dragging are never inferred from an unmeasurable DWM boundary.
  Normal pointer traffic below the titlebar does not perform DWM measurement.
- Successful placement/visibility is cached on the two app-owned buttons,
  avoiding duplicate native writes during same-geometry WM_SIZE and
  WM_WINDOWPOSCHANGED. Failed writes remain uncached and restore the native
  frame; a synchronous paint during placement is deferred to the completing
  pass. Theme/DPI/visibility transitions still repaint, and hidden hover state
  is cleared.
- The server indicator only invalidates its own measured region on reachability
  changes; unknown native bounds trigger the existing measured fallback
  rather than silently suppressing a safety redraw. Buffered repaint is
  intersected with the actual physical damage and custom header, never the
  remote content or native caption buttons.
- Main child bounds are submitted immediately on actual requested size
  changes. A duplicate request only skips a write after exact, current
  physical Tauri readback. Failure or unknown logical bounds never suppresses
  an attempt.
- Normal caption text/indicator are still event-driven; high-contrast mode
  conveys status without color and the native window title includes status.
  Logo and SDK launch remain ordinary named Windows owner-draw buttons with
  keyboard focus treatment. Actual UI Automation/tab order is not proven by
  source checks.

The pure Rust tests exercise cache-state semantics, measured/visible terminal
gating, DPI/visibility-key changes and physical damage intersection. The
static Node checks validate the interaction wiring. To measure actual CPU or
frame smoothness, run the checklist below on physical hardware; no claimed
RAM/CPU/FPS improvement or pixel-perfect native visual has been measured.

## Physical Windows QA

- Windows 11 and Windows 10 native-caption fallback. Legacy region policy
  remains independent; see README-windows-corners.md for actual Win10
  shadows/Snap and resize constraints.
- Repeated continuous resize, maximize/restore, half/quarter Snap and Snap
  Layout hover, dragging from caption vs native controls, keyboard resize,
  Alt+Space, minimize to tray and restore, moving among monitors with
  100/125/150/200% scales. Inspect titlebar for overlaps, missing button,
  stale hover, paint seams or gaps into WebView.
- Switch theme/high contrast, observe readable statuses and focus indicators,
  navigate titlebar controls via keyboard/UIA, verify system button clicks
  and menu/terminal launch.
- Disconnect/reconnect server (without real secrets or fake run data) and
  verify status updates once per observed change, hidden windows don't paint
  needlessly, reveal updates, and tooltip/title/diagnostics remain coherent.
- Profile native host CPU during static foreground, hidden tray and repeated
  same-size focus transitions; sample process-tree RSS separately. Compare to
  prior exact build under identical workloads. No claim of timing improvement
  solely from source or CI tests.
