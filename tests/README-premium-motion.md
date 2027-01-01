# Premium desktop quality acceptance

Pidailey's desktop application embeds the live Workflow/Console web UI, so
shared visual and motion polish ships through the reviewed normal website
release integration and applies to signed-in ordinary web and desktop views.
The ordinary website header stays in place; the compact Workflow toolbar and
native-only scroll restoration are limited to the desktop marker. Cosmetic
markers grant no authentication or access. The native settings and splash
remain bundled/offline.

## Quality coverage and verification

| Enhancement | Implementation and boundary |
|---|---|
| Unified motion | Short, consistent easing/timing tokens; no global perpetual animation. |
| Page transitions | Shared browser/desktop explicit navigation transitions only; repeated polling renders do not trigger them. |
| Control feedback | Short hover, active and focus states; never publish real controls with decorative fake toggles. |
| Startup handoff | OLED native splash and finite indeterminate accent; readiness/watchdog still determine handoff. |
| Visual consistency | Same Google Sans bundled Latin face; OLED palette, compact rows, borders, radii and restrained typography. |
| Sidebar / workflow selector | Existing drawers retain their authoritative disclosure, keyboard focus and scroll lock; motion refined. |
| Popup positioning | Existing popovers anchor to the floating desktop controls and preserve open/keyboard visibility. |
| Loading | Existing real ARIA-busy assignment review gets a stable decorative two-bar skeleton; keep status text, no shimmer, fabricated progress or invented data. Other loading screens retain their real status. |
| DPI/resize | Native controls remain OS-owned; small-radius hint or guarded restored-only Win10 region, plus event-driven geometry checks. |
| Scroll restoration | Desktop-only bounded memory-only offsets for known fixed views; clear on session/scope changes; no private run IDs or new persistence. |
| Progress/status | Interpolate real status/progress updates on surviving elements; avoid fabricated metrics. |
| Dialog transitions | Existing modality, focus and admission logic remain authoritative; restrained motion and reduced-motion behavior. |
| Icon consistency | Original P icon and consistent line-weight treatment for app-owned controls. |
| Floating controls | Signed-in desktop Workflow header removes its layout bump; direction/hysteresis and focus keep icon actions available. |
| Empty/offline/error | Existing actual status/text and diagnostics are preserved; neutral fallback does not claim an unverified outage. |
| Tray/notifications | Direct native notification center and meaningful action grouping; generic memory-only center and existing opt-in gates. |
| Responsive cards/tables | Wrapping, minimum sizes and overflow treatment without hiding or changing real columns. |
| Keyboard/focus | Visible focus, access to hidden floating controls, existing native shortcuts and no new arbitrary command routes. |
| Accessibility | Prefers-reduced-motion and forced/high contrast rules; native system controls preserved. |
| Performance | Event-driven behavior, no extra polling/timers/remote font requests; real GPU/CPU/frame-time measurements require the installed target. |

Native Hardware acceleration uses the platform's normal accelerated renderer
by default wherever supported. This is a rendering policy, not a device GPU
measurement or a cross-platform forced-toggle. See
[hardware/performance acceptance](README-hardware-performance.md) for real
device profiling.

## Release and physical test gates

- Run exact native build and all unit/interface tests on Windows, Intel and
  Apple Silicon macOS, Linux. Verify actual installer archive and payload
  checksums. No unsigned native updates or Store submission.
- During the normal website release, reconcile the exact integrated patch
  against current main and run the website's focused/full tests; verify the
  deployed endpoints and visual UI on an authorized account. No separate
  website deploy, no fabricated run/notification events.
- On physical devices (and both standard and high contrast/reduced motion),
  check navigation in both directions, rapid switching, keyboard focus and
  scroll restoration after resize/zoom; check narrow window layout, progress
  updates, popovers/drawers/modal focus, startup and offline recovery.
- For Windows corners, use [native desktop acceptance checklist](README-desktop-enhancements.md).
- Profile startup, active scrolling, visible idle and tray idle before and
  after with the same device, OS/runtime, content and power mode; record
  frame-time distributions and dropped frames, actual GPU activity, CPU and
  memory. Synthetic tests do not establish native rendering smoothness.
  Never label a build as physically verified from source checks alone.
