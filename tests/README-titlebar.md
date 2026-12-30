# Manual Windows 11 native titlebar QA

This optional read-only probe is **not** an ordinary CI job. Run on a disposable, unlocked Windows 11 client x64 user session with WebView2 installed, a clean app profile, and the exact candidate executable. Do not use a production account or capture authenticated content. Hosted Windows Server or headless compilation isn't Windows 11 interactive QA.

Open the app, wait for the workspace window, restore it to at least 900 logical pixels wide, focus it, and run from an independent test controller without stealing foreground focus:

```powershell
python tests/titlebar_geometry.py --pid <exact-candidate-process-id>
```

Exit 0 = geometry only passed; exit 1 = fail; exit 2 = invalid input; exit 77 = unsupported/skipped with reason, **never a pass**. The probe does not send input, click, launch SDK, authenticate, or modify the app.

Record exact app commit/build, Windows build, monitor DPI, WebView2 version and pass/fail/not tested for each:
- Compare header screenshot of a clean unauthenticated window with desired OLED layout. No painted title, no extra browser toolbar; actual OS min/max/close cluster, menu left, terminal and status right, single content WebView starts below the header. Check black paint, active/inactive controls, and focus ring without capturing sensitive content.
- Actual pointer tests: move and resize all edges/corners; maximize/restore including taskbar work area; minimize/taskbar restore, close to tray, reopen and quit via tray. Hover maximize for actual Windows Snap flyout, choose a zone, and independently test Win+Z. Native hit codes alone do not prove flyout behavior.
- Repeat at actual 100%, 150%, and 200% display scale, moving between available monitors; check no overlap, content clipping, resize margins, narrow width, or alignment regressions. Confirm Terminal hides first if constrained, with native controls still usable. In an isolated VM use actual high contrast and verify system colors.
- Windows Accessibility Insights/Inspect: both native buttons expose Button role, names, keyboard-focusable and expected accessibility actions. Test Tab/Shift+Tab or documented native shortcuts from WebView and visible focus. Activate menu by keyboard, dismiss with Escape. Do not activate terminal until separately built nonshipping fixture substitutes a no-op launch counter and validates one activation. No real SDK launch in this QA.
- Native fallback must remain usable but does not count as a pass for custom geometry on supported Windows. If any check cannot run, report it as pending/unverified.

Windows references: [DWM custom frame](https://learn.microsoft.com/windows/win32/dwm/customframe), [Snap layouts](https://learn.microsoft.com/windows/apps/desktop/modernize/ui/apply-snap-layout-menu), [DWM caption button bounds](https://learn.microsoft.com/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute).

## Windows corner treatment

See [Windows corner policy and device QA](README-windows-corners.md) for the native Windows 11 hint and guarded Windows 10 restored-window fallback.
