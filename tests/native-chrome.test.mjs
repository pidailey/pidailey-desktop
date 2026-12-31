// Cross-cutting guards for native chrome and the user-initiated SDK launcher.
// These static assertions complement native unit tests, not runtime GUI QA.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const read = name => readFileSync(join(root, name), 'utf8');
function filesUnder(path) {
  return readdirSync(path, { withFileTypes: true }).flatMap(entry => {
    const child = join(path, entry.name);
    return entry.isDirectory() ? filesUnder(child) : [child];
  });
}
const rust = filesUnder(join(root, 'src-tauri/src')).filter(p => p.endsWith('.rs'));
const terminal = resolve(root, 'src-tauri/src/terminal.rs');

test('native chrome and terminal cannot enlarge the remote WebView trust boundary', () => {
  const sources = rust.map(p => readFileSync(p, 'utf8')).join('\n');
  // All source modules still forbid browser privilege expansion. Only the
  // exact packaged settings window may evaluate its fixed native renderer.
  assert.doesNotMatch(sources, /\.(?:initialization_script(?:_for_all_frames)?|additional_browser_args|enable_clipboard_access|cookies(?:_for_url)?|set_cookie|delete_cookie|clear_all_browsing_data|data_directory|incognito)\s*\(/);
  const panel = resolve(root, 'src-tauri/src/desktop_panel.rs');
  assert.ok(rust.includes(panel));
  for (const other of rust.filter(p => p !== panel)) {
    assert.doesNotMatch(readFileSync(other, 'utf8'), /\.eval(?:_with_callback)?\s*\(/);
  }
  assert.ok(rust.includes(terminal));
  const launch = readFileSync(terminal, 'utf8');
  assert.match(launch, /\bpub(?:\(crate\))?\s+fn\s+open_sdk_terminal\s*\(\s*\)/);
  assert.match(launch, /\bCreateProcessW\b/);
  assert.match(launch, /\bCREATE_NEW_CONSOLE\b/);
  assert.doesNotMatch(launch, /["'](?:cmd(?:\.exe)?|powershell(?:\.exe)?|pwsh(?:\.exe)?)["']/i);
  assert.doesNotMatch(launch, /["']https?:\/\//i);
  // Explicit native SDK version check has a separate, tightly constrained
  // process launch. No other source (including panel/main) may spawn commands.
  const sdkManager = resolve(root, 'src-tauri/src/sdk_manager.rs');
  assert.ok(rust.includes(sdkManager));
  const sdkProbe = readFileSync(sdkManager, 'utf8');
  assert.equal((sdkProbe.match(/\bCommand\s*::\s*new\s*\(/g) ?? []).length, 1);
  assert.match(sdkProbe, /Command::new\(exe\)/);
  assert.match(sdkProbe, /cmd\.arg\("version"\)\.env_clear\(\)/);
  assert.match(sdkProbe, /crate::terminal::installed_sdk_path\(\)/);
  assert.match(sdkProbe, /and_then\(\|p\|probe\(p\)\.ok\(\)\)/);
  assert.match(sdkProbe, /PROBE_TIMEOUT/);
  assert.match(sdkProbe, /PROBE_LIMIT/);
  assert.doesNotMatch(sdkProbe, /[\x22\x27](?:cmd(?:\.exe)?|powershell(?:\.exe)?|pwsh(?:\.exe)?)[\x22\x27]/i);
  const runtime = resolve(root, "src-tauri/src/local_runtime_process.rs");
  const runtimeSrc = readFileSync(runtime,"utf8");
  assert.equal((runtimeSrc.match(/\bCommand::new\(/g)??[]).length,1);
  assert.match(runtimeSrc,/Path::new\("\/usr\/bin\/python3"\)/);
  assert.match(runtimeSrc,/\.arg\("-I"\)\.arg\("-B"\)/);
  assert.match(runtimeSrc,/\.env_clear\(\)/);
  assert.match(runtimeSrc,/DEADLINE/);
  assert.match(runtimeSrc,/MAX_OUTPUT/);
  const sdkHandoff = resolve(root,"src-tauri/src/sdk_handoff.rs");
  const handoffSrc = readFileSync(sdkHandoff,"utf8");
  assert.equal((handoffSrc.match(/\bCommand::new\(/g)??[]).length,3);
  assert.match(handoffSrc,/\.arg\(if matches!\(launch,Launch::BundledWrite\(_\)\)\{"--desktop-write-handoff-v2"\}else\{"--desktop-handoff"\}\)/);
  assert.match(handoffSrc,/UnixStream::pair\(\)/);
  assert.match(handoffSrc,/cmd\.env_clear\(\)/);
  const windowsRuntime=resolve(root,"src-tauri/src/local_runtime_windows.rs");
  const windowsSdk=resolve(root,"src-tauri/src/sdk_handoff_windows.rs");
  const mcpBroker=resolve(root,"src-tauri/src/desktop_mcp_broker.rs");
  assert.match(readFileSync(windowsRuntime,'utf8'),/\.arg\("-I"\)\.arg\("-B"\)/);
  assert.match(readFileSync(windowsRuntime,'utf8'),/PYTHON_PIN/);
  assert.match(readFileSync(windowsSdk,'utf8'),/CreateProcessW/);
  assert.match(readFileSync(mcpBroker,'utf8'),/UnixStream::pair/);
  const mcpExternal=resolve(root,"src-tauri/src/desktop_mcp_external.rs");
  const externalProduction=readFileSync(mcpExternal,'utf8').split('#[cfg(all(test,')[0];
  assert.doesNotMatch(externalProduction,/\b(?:Command\s*::\s*new|CreateProcessW|ShellExecute(?:W|ExW)?)\s*\(/);
  // The one disposable crash helper is compiled only under cfg(test).
  // Keep the production recovery module itself strictly subprocess-free.
  const recovery=resolve(root,"src-tauri/src/desktop_mcp_socket_recovery.rs");
  const recoverySource=readFileSync(recovery,"utf8");
  const recoveryParts=recoverySource.split('#[cfg(test)] mod tests {');
  assert.equal(recoveryParts.length,2);
  assert.doesNotMatch(recoveryParts[0],/\b(?:Command\s*::\s*new|CreateProcessW|ShellExecute(?:W|ExW)?)\s*\(/);
  assert.equal((recoveryParts[1].match(/\bCommand::new\(/g)??[]).length,1);
  assert.match(recoveryParts[1],/Command::new\(std::env::current_exe\(\)\.unwrap\(\)\)/);
  assert.match(recoveryParts[1],/"--ignored","--exact","desktop_mcp_socket_recovery::linux::tests::crash_child"/);
  // The reviewed Windows transport is compiled but release-gated off.
  // Its only subprocesses are test functions using exact fixture targets.
  const windowsMcpTest=resolve(root,"src-tauri/src/desktop_mcp_windows.rs");
  const windowsMcpSource=readFileSync(windowsMcpTest,"utf8").replace(/\r\n/g,"\n");
  assert.match(windowsMcpSource,/#!\[cfg\(windows\)\]/);
  assert.match(windowsMcpSource,/const REVIEWED_WINDOWS_TARGET_QA:bool=false/);
  const windowsMcpCut=windowsMcpSource.indexOf("#[cfg(test)]\nfn connect_fixture");
  assert.ok(windowsMcpCut>0);
  assert.doesNotMatch(windowsMcpSource.slice(0,windowsMcpCut),/\b(?:Command\s*::\s*new|CreateProcessW|ShellExecute(?:W|ExW)?)\s*\(/);
  assert.equal((windowsMcpSource.match(/\bCommand::new\(/g)??[]).length,3);
  assert.equal((windowsMcpSource.match(/Command::new\(&python\)/g)??[]).length,1);
  assert.match(windowsMcpSource,/crate::local_runtime_windows::verified_test_python\(&candidate\)/);
  assert.match(windowsMcpSource,/Command::new\(&python\)\s*\.arg\("-I"\)\.arg\("-B"\)/);
  assert.match(windowsMcpSource,/\.env_clear\(\)\.env\("SystemRoot",&windows\)\.env\("WINDIR",&windows\)/);
  assert.equal((windowsMcpSource.match(/Command::new\(std::env::current_exe\(\)\.unwrap\(\)\)/g)??[]).length,2);
  assert.match(readFileSync(resolve(root,"src-tauri/src/main.rs"),"utf8"),/#\[cfg\(target_os="windows"\)\]\s*mod desktop_mcp_windows;/);
  for (const other of rust.filter(p => ![terminal,sdkManager,runtime,sdkHandoff,windowsRuntime,windowsSdk,mcpBroker,mcpExternal,recovery,windowsMcpTest].includes(p))) {
    assert.doesNotMatch(readFileSync(other, 'utf8'), /\b(?:Command\s*::\s*new|CreateProcessW|ShellExecute(?:W|ExW)?)\s*\(/);
  }
  for (const page of filesUnder(join(root,'frontend')).filter(p => /\.(?:html|js|mjs|css)$/.test(p))) {
    assert.doesNotMatch(readFileSync(page, 'utf8'), /(?:__TAURI__|\bopen_sdk_terminal\b|\bCreateProcessW\b)/);
  }
});

test('one remote Windows child is bounded by native chrome and obeys the existing origin rules', () => {
  const manifest = read('src-tauri/Cargo.toml');
  const main = read('src-tauri/src/main.rs');
  const facade = read('src-tauri/src/main_window.rs');
  const chrome = read('src-tauri/src/windows_chrome.rs');
  assert.match(manifest, /^tauri\s*=\s*\{[^\n]*"unstable"/m);
  assert.match(main, /let initial_url\s*=\s*launch_gate\.initial_url\(state\.selected\(\)\)/);
  assert.match(main, /WebviewBuilder::new\(\s*"main"\s*,\s*initial_url\s*\)/);
  assert.match(main, /WebviewWindowBuilder::new\(\s*app\s*,\s*"main"\s*,\s*initial_url\s*\)/);
  const saved = read('src-tauri/src/window_state.rs');
  const policy = read('src-tauri/src/shell_policy.rs');
  assert.match(saved, /enum SavedService\s*\{\s*Workflow\s*,\s*Console\s*,?\s*\}/);
  assert.match(saved, /#\[serde\(deny_unknown_fields\)\]/);
  assert.match(saved, /service:\s*SavedService/);
  assert.match(saved, /SavedService::Workflow\s*=>\s*Self::Workflow/);
  assert.match(saved, /SavedService::Console\s*=>\s*Self::Console/);
  assert.match(policy, /Self::Workflow\s*=>\s*WORKFLOW/);
  assert.match(policy, /Self::Console\s*=>\s*CONSOLE/);
  assert.match(policy, /const WORKFLOW: &str = "https:\/\/workflow\.pidailey\.workers\.dev\/"/);
  assert.match(policy, /const CONSOLE: &str = "https:\/\/console\.pidailey\.workers\.dev\/"/);
  assert.equal((main.match(/\.add_child\s*\(/g) ?? []).length, 1);
  assert.match(main, /host\.add_child\s*\(/);
  assert.match(facade, /get_window\(\s*"main"\s*\)/);
  assert.match(facade, /get_webview\(\s*"main"\s*\)/);
  for (const method of ['url', 'navigate', 'reload']) {
    assert.match(facade, new RegExp('\\bself\\.webview\\.' + method + '\\s*\\('));
  }
  assert.match(facade, /self\.webview\.set_bounds\s*\(/);
  assert.doesNotMatch(main + facade, /\.auto_resize\s*\(\s*\)|\.set_auto_resize\s*\(\s*true\s*\)/);
  const remote = main.slice(main.indexOf('WebviewBuilder::new'), main.indexOf('host.add_child'));
  assert.ok(remote.length > 100, 'remote builder policy before host child creation');
  assert.match(remote, /\.disable_drag_drop_handler\s*\(/);
  assert.match(remote, /\.on_navigation\s*\(/);
  assert.match(remote, /Service::from_url\s*\(\s*url\s*\)/);
  assert.match(remote, /\.on_new_window\s*\(/);
  assert.match(remote, /NewWindowResponse::Deny/);
  assert.match(remote, /PageLoadEvent::Finished/);
  assert.match(remote, /Service::from_url\s*\(\s*payload\.url\(\)\s*\)/);
  assert.match(remote, /request_startup\s*\(/);
  assert.doesNotMatch(remote, /open_sdk_terminal\s*\(/);
  assert.match(main, /WindowEvent::ScaleFactorChanged/);
  assert.match(main, /event_window\.layout\s*\(/);
  // Native buttons are managed by Windows and preserve the DWM message chain.
  for (const api of ['SetWindowSubclass','RemoveWindowSubclass','DefSubclassProc','DwmDefWindowProc','WM_NCDESTROY']) {
    assert.match(chrome, new RegExp('\\b' + api + '\\b'));
  }
});

test('the SDK launch is reachable from fixed native menu and caption-button actions only', () => {
  const main = read('src-tauri/src/main.rs');
  const chrome = read('src-tauri/src/windows_chrome.rs');
  assert.match(main, /"terminal"\s*\|\s*"tray_terminal"\s*=>\s*\{/);
  assert.match(main, /terminal::open_sdk_terminal\s*\(\s*\)/);
  assert.match(chrome, /WM_COMMAND\s*=>\s*\{/);
  assert.match(chrome, /BN_CLICKED[\s\S]*?TERMINAL_ID[\s\S]*?s\.terminal[\s\S]*?terminal::open_sdk_terminal\s*\(\s*\)/);
  const dispatch = read('src-tauri/src/desktop_controls.rs');
  assert.match(dispatch, /fn launch_terminal\(&self, app:\s*&AppHandle\)/);
  assert.match(dispatch, /terminal::open_sdk_terminal\s*\(\s*\)/);
  assert.match(dispatch, /Terminal\s*=>\s*self\.launch_terminal\(app\)/);
  const allowed = ['main.rs','windows_chrome.rs','terminal.rs','desktop_controls.rs'].map(name => resolve(root, 'src-tauri/src', name));
  for (const other of rust.filter(p => !allowed.includes(p))) {
    assert.doesNotMatch(readFileSync(other,'utf8'), /\bopen_sdk_terminal\s*\(/);
  }
});

test('the sole local panel renderer and action navigation have a closed trust boundary', () => {
  const panel = read('src-tauri/src/desktop_panel.rs');
  const action = panel.slice(panel.indexOf('fn action_url('), panel.indexOf('pub struct PanelData'));
  const renderer = panel.slice(panel.indexOf('pub fn update('), panel.indexOf('pub fn is_open('));
  assert.match(panel, /(?:pub\s+)?const LABEL:\s*&str\s*=\s*"desktop-settings"/);
  assert.match(panel, /const PAGE:\s*&str\s*=\s*"\/desktop-settings\.html"/);
  assert.match(panel, /WebviewUrl::App\(profile\.page\(\)\.trim_start_matches\('\/'\)\.into\(\)\)/);
  assert.match(panel,/Self::Ordinary=>PAGE,Self::LocalPreview=>LOCAL_PAGE/);
  assert.match(panel,/LOCAL_PAGE:&str="\/local-preview-settings\.html"/);
  assert.match(panel, /url\.query\(\)\.is_none\(\)/);
  assert.match(panel, /url\.fragment\(\)\.is_none\(\)/);
  assert.match(panel, /url\.username\(\)\.is_empty\(\)/);
  assert.match(panel, /url\.password\(\)\.is_none\(\)/);
  assert.match(panel, /url\.port\(\)\.is_none\(\)/);
  assert.match(panel, /local_origin\(url\)\s*&&\s*url\.path\(\)\s*==\s*PAGE/);
  assert.match(action, /if !local_origin\(url\)\s*\{\s*return None/);
  assert.match(action, /match url\.path\(\)\.strip_prefix\(PREFIX\)\?/);
  assert.match(action, /_\s*=>\s*return None/);
  assert.doesNotMatch(action, /percent_decode|query_pairs|url\.query\(\)|\.join\(|\.parse\(/);
  assert.match(panel, /\.on_new_window\(\|_, _\| NewWindowResponse::Deny\)/);
  assert.match(panel, /\.devtools\(false\)/);
  assert.match(panel, /current\(instance\)/);
  assert.match(panel, /AtomicU64/);
  // Dispatch local actions off the WebView navigation callback, then recheck
  // the exact current panel instance before acting on the native main thread.
  const navigation = panel.slice(panel.indexOf('.on_navigation('), panel.indexOf('.on_new_window('));
  assert.match(navigation, /tauri::async_runtime::spawn\(async move\s*\{/);
  assert.match(navigation, /run_on_main_thread\(move\s*\|\|\s*\{/);
  assert.match(navigation, /!state\.current\(instance\)\s*\|\|\s*!is_open_for\(&dispatch,profile\)/);
  assert.match(navigation, /action\(what\)/);
  assert.equal((panel.match(/\.eval\s*\(/g) ?? []).length, 1);
  assert.match(renderer, /get_webview_window\(profile\.label\(\)\)/);
  assert.match(renderer, /window\.label\(\)\s*!=\s*profile\.label\(\)/);
  assert.match(renderer, /profile\.page_url\(&u\)/);
  assert.match(renderer, /serde_json::to_string\(/);
  assert.match(renderer, /\.textContent\s*=/);
  assert.doesNotMatch(renderer, /innerHTML|outerHTML|insertAdjacentHTML|document\.write|new Function|fetch\s*\(/);
  const html = read('frontend/desktop-settings.html');
  assert.doesNotMatch(html, /<script\b|<iframe\b|\bon\w+\s*=|(?:src|href)\s*=\s*["']https?:/i);
});

test('autostart is inert until a native action activates a fixed service', () => {
  const main = read('src-tauri/src/main.rs');
  const idle = read('src-tauri/src/startup_idle.rs');
  const page = read('frontend/startup-idle.html');
  assert.match(idle, /fn initial_url\(&self, service: Service\)\s*->\s*WebviewUrl/);
  assert.match(idle, /if self\.is_idle\(\)\s*\{\s*WebviewUrl::App\("startup-idle\.html"\.into\(\)\)\s*\}/);
  assert.match(idle, /else\s*\{\s*WebviewUrl::External\(service\.url\(\)\)\s*\}/);
  assert.match(idle, /url\.path\(\)\s*==\s*"\/startup-idle\.html"/);
  for (const literal of ['url.query().is_none()', 'url.fragment().is_none()', 'url.username().is_empty()', 'url.password().is_none()', 'url.port().is_none()']) {
    assert.ok(idle.includes(literal), literal);
  }
  assert.match(idle, /window\.navigate\(service\.url\(\)\)/);
  assert.match(idle, /fn activate\(window: &MainWindow, desired: Option<Service>\)/);
  assert.match(idle, /if !gate\.begin\(\)/);
  assert.match(main, /if navigation_idle\.is_idle\(\)\s*\{\s*return navigation_idle\.permits_idle\(url\);\s*\}/);
  assert.match(main, /if !popup_idle\.is_idle\(\)/);
  assert.match(main, /startup_idle::activate\(window, service\)/);
  assert.doesNotMatch(page, /<script\b|<iframe\b|<form\b|<input\b|\b(?:src|href)\s*=\s*["']https?:/i);
  assert.doesNotMatch(idle, /\.eval\s*\(|\.initialization_script\s*\(|\.reload\s*\(/);
});

test('website downloads require one explicit native, same-origin, foreground approval', () => {
  const main = read('src-tauri/src/main.rs');
  const download = read('src-tauri/src/downloads.rs');
  const callback = main.slice(main.indexOf('.on_download('), main.indexOf('.on_new_window(', main.indexOf('.on_download(')));
  assert.match(callback, /view\.label\(\)\s*!=\s*"main"/);
  assert.match(callback, /view\.url\(\)\.ok\(\)\.and_then\(\|url\| Service::from_url\(&url\)\)/);
  assert.match(callback, /\.handle\(event,\s*service,\s*foreground\)/);
  assert.match(callback, /unwrap_or\(false\)/);
  assert.match(download, /APPROVAL_TTL:\s*Duration\s*=\s*Duration::from_secs\(90\)/);
  assert.match(download, /let approval\s*=\s*self\.approval\.take\(\)/);
  assert.match(download, /!foreground/);
  assert.match(download, /current\s*==\s*grant\.service\s*&&\s*approved_url\(current, url\)/);
  assert.match(download, /"https"\s*=>\s*Service::from_url\(url\)\s*==\s*Some\(service\)/);
  assert.match(download, /"blob"\s*=>[\s\S]*?Service::from_url\(&inner\)\s*==\s*Some\(service\)/);
  assert.match(download, /DownloadEvent::Requested\s*\{\s*url,\s*destination:\s*_\s*\}/);
  assert.match(download, /DownloadEvent::Finished\s*\{\s*url,\s*path:\s*_,\s*success\s*\}/);
  assert.doesNotMatch(download, /std::fs|File::create|println!|eprintln!|\.cookie_store\s*\(/);
});

test('the OS deep link accepts only two native fixed destinations, not remote navigation', () => {
  const main = read('src-tauri/src/main.rs');
  const deeplink = read('src-tauri/src/deep_link.rs');
  const policy = read('src-tauri/src/shell_policy.rs');
  assert.match(main, /tauri_plugin_single_instance::init\(/);
  assert.match(main, /deep_link::argv\(/);
  assert.match(main, /deep_link::Inbox/);
  assert.match(main, /deep_link::opened\(/);
  assert.match(deeplink, /matches!\(raw,\s*"pidailey:\/\/workflow"\s*\|\s*"pidailey:\/\/console"\)/);
  assert.match(deeplink, /if args\.len\(\)\s*!=\s*2/);
  assert.match(deeplink, /fixed\(args\[1\]\.as_ref\(\)\.to_str\(\)\?\)/);
  assert.match(deeplink, /if urls\.len\(\)\s*!=\s*1/);
  assert.match(deeplink, /pending:\s*Option<Service>/);
  assert.doesNotMatch(deeplink, /\.emit\s*\(|\.eval\s*\(|\.navigate\s*\(|println!|eprintln!|std::fs/);
  const nav = main.slice(main.indexOf('.on_navigation(', main.indexOf('let initial_url')), main.indexOf('.on_download(', main.indexOf('let initial_url')));
  const popup = main.slice(main.indexOf('.on_new_window(', main.indexOf('let initial_url')), main.indexOf('.on_page_load(', main.indexOf('let initial_url')));
  assert.match(nav, /Service::from_url\(url\)/);
  assert.doesNotMatch(nav+popup, /deep_link::|parse_deep_link/);
  assert.match(popup, /NewWindowResponse::Deny/);
  assert.match(policy, /fn safe_https\(url:\s*&Url\)\s*->\s*bool\s*\{\s*url\.scheme\(\)\s*==\s*"https"/);
  assert.match(policy, /fn external_destination[\s\S]*?if !safe_https\(url\)\s*\{\s*return None/);
});


test('superseded local panel actions cannot reverse a newer native choice', () => {
  const panel = read('src-tauri/src/desktop_panel.rs');
  const main = read('src-tauri/src/main.rs');
  assert.match(panel, /intent: Arc<AtomicU64>/);
  assert.match(panel, /nav_state\.intent\.fetch_add\(1, Ordering::AcqRel\)/);
  assert.match(panel, /!state\.current\(instance\) \|\| !is_open_for\(&dispatch,profile\)/);
  assert.match(panel, /if !state\.latest\(intent\) \{ return \}/);
  assert.match(main, /desktop_panel::invalidate_pending\(handle\)/);
});

test('bundled Windows caption only adjusts compositor colors and preserves the native frame', () => {
  const chrome = read('src-tauri/src/windows_chrome.rs');
  const local = read('src-tauri/src/local_workspace_window.rs');
  const callback = chrome.slice(chrome.indexOf('unsafe extern "system" fn local_caption_proc'), chrome.indexOf('// Called on the native main thread, before showing'));
  assert.match(callback, /WM_NCDESTROY[\s\S]*RemoveWindowSubclass[\s\S]*DefSubclassProc/);
  assert.match(callback, /WM_SETTINGCHANGE\|WM_THEMECHANGED\|WM_SYSCOLORCHANGE\|WM_DWMCOMPOSITIONCHANGED/);
  assert.match(callback, /require_local\(window\)\.is_err\(\)/);
  assert.match(callback, /GetWindowSubclass[\s\S]*SetWindowSubclass/);
  assert.match(callback, /paint_colors\(hwnd\)/);
  assert.doesNotMatch(callback, /WM_NCCALCSIZE|WM_NCHITTEST|WM_PAINT|WM_COMMAND|SetWindowLongPtrW|DwmExtendFrameIntoClientArea|open_sdk_terminal|request_small_corners/);
  assert.match(local, /fn request_local_caption[\s\S]*run_on_main_thread[\s\S]*get_webview_window\(LABEL\)[\s\S]*install_local_caption\(&window\)/);
  assert.match(local, /PageLoadEvent::Finished && exact_page\(payload.url\(\)\)[\s\S]*request_local_caption\(window.app_handle\(\)\)/);
});
