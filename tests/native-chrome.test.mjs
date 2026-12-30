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
  assert.doesNotMatch(sources, /\.(?:eval(?:_with_callback)?|initialization_script(?:_for_all_frames)?|additional_browser_args|enable_clipboard_access|cookies(?:_for_url)?|set_cookie|delete_cookie|clear_all_browsing_data|data_directory|incognito)\s*\(/);
  assert.ok(rust.includes(terminal));
  const launch = readFileSync(terminal, 'utf8');
  assert.match(launch, /\bpub(?:\(crate\))?\s+fn\s+open_sdk_terminal\s*\(\s*\)/);
  assert.match(launch, /\bCreateProcessW\b/);
  assert.match(launch, /\bCREATE_NEW_CONSOLE\b/);
  assert.doesNotMatch(launch, /["'](?:cmd(?:\.exe)?|powershell(?:\.exe)?|pwsh(?:\.exe)?)["']/i);
  assert.doesNotMatch(launch, /["']https?:\/\//i);
  for (const other of rust.filter(p => p !== terminal)) {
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
  assert.match(main, /WebviewBuilder::new\(\s*"main"\s*,\s*WebviewUrl::External\(\s*Service::Workflow\.url\(\)\s*\)\s*\)/);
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
  const allowed = ['main.rs','windows_chrome.rs','terminal.rs'].map(name => resolve(root, 'src-tauri/src', name));
  for (const other of rust.filter(p => !allowed.includes(p))) {
    assert.doesNotMatch(readFileSync(other,'utf8'), /\bopen_sdk_terminal\s*\(/);
  }
});
