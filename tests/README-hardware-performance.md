# Desktop rendering and device performance QA

Hardware acceleration remains automatic by default on supported Windows
devices. The app leaves WebView2's normal rendering policy unchanged. On
macOS and Linux the platform WebView manages rendering. The Settings summary
reports this policy, not a sensor reading or proof of GPU use. Hardware may
be unsupported, blocked by the driver or OS policy, or unnecessary when idle.

There is no fake GPU toggle. The app does not override browser arguments,
driver workarounds, registry policies, system settings, caches or webview
data directories. Microsoft advises retaining WebView2 GPU acceleration
and cautions against production reliance on diagnostic browser flags.
Tauri's extra browser argument API replaces Wry's default behavior and
requires compatible settings for webviews sharing their data directory.

Primary references (review against dependency updates):
- [Microsoft WebView2 performance guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance)
- [Microsoft WebView2 browser flags](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/webview-features-flags)
- [Tauri 2.13 WebviewBuilder docs](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewBuilder.html#method.additional_browser_args)
- [Wry 0.58 Windows builder docs](https://docs.rs/wry/latest/x86_64-pc-windows-msvc/wry/trait.WebViewBuilderExtWindows.html#tymethod.with_additional_browser_args)

## Repeatable device test (manual, opt-in)

Use an actual supported device, not a source-level preview. Record only
OS version/build, display scale, GPU model, driver and WebView runtime
version, app commit and broad test scenario. No usernames, sessions,
tokens, provider payloads, process command lines or private screenshots.

1. Compare the previous verified native build and the candidate on the same
   machine, display scale and platform runtime. Use the same sanitized
   workspace/view and equivalent login state, not an artificial empty page
   versus a real populated workspace. Close unrelated resource-intensive
   apps and keep power mode and network conditions constant. Record any
   cold/warm cache and thermal differences instead of silently clearing data.
2. Repeat each run at least three times. Once the app opens, wait 30 seconds
   for settling. From a separate terminal use its actual observed process ID
   (numeric PID, not a command or a name search):
   - `python scripts/measure-desktop.py --pid PID --state visible-idle --seconds 120 --interval 3`
   - minimize to tray, allow another 30 seconds to settle, then run
     `python scripts/measure-desktop.py --pid PID --state tray-idle --seconds 120 --interval 3`.
   Compare CPU percent of **one** logical core and summed RSS MiB medians
   and peaks, retaining sample count and observed duration. Do not report
   a claimed RAM/CPU reduction before collecting a matched baseline.
3. For startup, record cold and warm click-to-visible, click-to-interactive
   and reconnect observations separately using a local stopwatch or local
   non-private recording. The script's `startup` state measures only after
   a PID has been observed, not first frame or meaningful paint.
4. With the same representative scrolling workload, inspect the OS's
   process/GPU tools where available. On Windows, Task Manager can show GPU
   and GPU-engine activity for the app and its identifiable WebView2 child
   process(es). Observe a short scroll and then idle; zero instantaneous
   GPU use while idle **does not establish** disabled acceleration.
   macOS/Linux rendering is likewise system-managed; observe only what the
   local OS tools actually report. Leave device/driver policy unchanged.
5. Repeat real Windows restored/maximized/Snap/mixed-DPI and high-contrast
   checks, keyboard focus/reduced-motion, native settings rendering, return
   from tray and offline/reconnect. Verify that the local summary remains
   accurate without live sampling or newly launched GPU diagnostic processes.

## Limits of the existing helper

`measure-desktop.py` samples fixed process fields and includes the supplied
PID and current visible descendant tree. RSS may count shared memory more
than once; separately hosted/reparented WebView processes are excluded;
newly spawned or exited child CPU is omitted, and PID reuse is not expressly
tracked. CPU in the separate sampler is not part of this tree. It does not
measure GPU utilization, composited frame timing, device power, browser
memory allocations or startup paint. Treat observed resource changes as
paired device measurements with these limits, not general claims across OSes.

## Frame pacing and motion QA

Controller stress tests prove only deterministic event and state bounds.
They do not measure actual frame timing. On a real device, use the same
resolution, refresh rate, scale, power mode, runtime version and sanitized
local workload for both builds. Run at least three matched 10-second
samples of continuous scroll, rapid route changes, and opening/closing
menus. Test keyboard focus and reduced motion separately; exercise
auth/logout and idle restoration without exposing credentials.

If the local OS offers per-application presentation timings (for example,
Windows ETW tooling described in the Microsoft WebView2 performance
guidance), inspect them locally for the actual app/WebView processes.
Record median and p95 frame interval and the share exceeding the real
display budget (about 16.7 ms at 60 Hz, 8.3 ms at 120 Hz). Keep trace
sessions private: return only sanitized aggregate numbers, never raw ETW
files, unrelated process data or account content. Report if process-level
presentation timing is unavailable rather than equating CPU usage with
FPS. A local non-private recording is useful for end-to-end visual
latency and obvious discontinuities, but limited by its capture rate; do
not treat its intervals as instrumented compositor timings.

Run CPU/RSS sampling separately to avoid compounding profiler overhead.
No remote debugging, WebView launch flags, broad process scanning beyond
the fixed measurement fields, or continuous app telemetry is needed.
The expected policy is a bounded startup mark, one short transition on
explicit navigation, no transition from routine polling, and no persistent
animation on a static screen. Confirm this visually on supported Windows
10/11, macOS, and Linux; skipped device cases remain explicitly unverified.
