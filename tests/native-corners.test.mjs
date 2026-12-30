import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');
const native = readFileSync(resolve(root, 'src-tauri/src/windows_chrome.rs'), 'utf8');
const legacy = readFileSync(resolve(root, 'src-tauri/src/windows_corners.rs'), 'utf8');

test('Windows 11 prefers the OS small-radius hint; only failure enters separately gated fallback', () => {
  const fn = native.match(/unsafe fn request_small_corners\(hwnd: HWND\) \{([\s\S]*?)\n\}/)?.[1];
  assert.ok(fn);
  assert.match(fn, /DWMWCP_ROUNDSMALL/);
  assert.match(fn, /DWMWA_WINDOW_CORNER_PREFERENCE as u32/);
  assert.match(fn, /\) < 0 \{ windows_corners::install\(hwnd\); \}/);
  assert.equal((native.match(/request_small_corners\(hwnd\);/g) || []).length, 1);
  const install = native.slice(native.indexOf('pub fn install('), native.indexOf('pub fn header_height('));
  assert.match(install, /DwmIsCompositionEnabled\(&mut composition\)<0\|\|composition==0\{return false\}\s*request_small_corners\(hwnd\);/);
});

test('Win10 fallback is limited to documented 1903+ workstation and actual arrangement API', () => {
  assert.match(legacy, /major == 10 && self.minor == 0 && \(18362\.\.22000\)\.contains\(&self.build\)/);
  assert.match(legacy, /self\.platform == 2 && self\.product_type == 1/);
  assert.match(legacy, /GetProcAddress\(ntdll, b"RtlGetVersion\\0"\.as_ptr\(\)\)\?/);
  assert.match(legacy, /GetProcAddress\(user32, b"IsWindowArranged\\0"\.as_ptr\(\)\)\?/);
  assert.match(legacy, /IsIconic\(hwnd\) != 0 \|\| IsZoomed\(hwnd\) != 0/);
  assert.match(legacy, /\(self.arranged\)\(hwnd\) != 0 \|\| super::contrast\(\) != Some\(false\)/);
  assert.match(legacy, /DPI_AWARENESS_PER_MONITOR_AWARE \{ return None; \}/);
  assert.match(legacy, /scale\(6, dpi\)\.checked_mul\(2\)/);
});

test('custom region lifecycle is independent of chrome fallback; no timer or shape on moving or unknown', () => {
  assert.match(legacy, /SetWindowSubclass\(hwnd, Some\(proc\), SUBCLASS, raw as usize\)/);
  assert.match(legacy, /WM_ENTERSIZEMOVE => \{ state.moving.set\(true\); state.square\(hwnd\); \}/);
  assert.match(legacy, /WM_EXITSIZEMOVE => \{ state.moving.set\(false\); state.schedule\(hwnd\); \}/);
  assert.match(legacy, /if state.applying.get\(\) \{ return DefSubclassProc/);
  assert.match(legacy, /if self.applying.get\(\) \|\| self.moving.get\(\) \|\| self.queued.replace\(true\)/);
  assert.match(legacy, /WM_NCDESTROY[\s\S]*?RemoveWindowSubclass\(hwnd, Some\(proc\), id\)[\s\S]*?drop\(Rc::from_raw\(raw\)\)/);
  assert.doesNotMatch(legacy, /SetTimer|KillTimer|WS_EX_LAYERED|SetLayeredWindowAttributes|SetWindowPos\s*\(/);
});

test('only owned regions are altered; temporary/failed regions deleted, transferred region never deleted', () => {
  assert.match(legacy, /self.owned_region_matches\(hwnd, previous\)/);
  assert.match(legacy, /GetWindowRgn\(hwnd, actual\)[\s\S]*?EqualRgn\(actual, expected\)/);
  assert.match(legacy, /if !actual.is_null\(\) \{ let _ = DeleteObject\(actual\); \}/);
  assert.match(legacy, /if !expected.is_null\(\) \{ let _ = DeleteObject\(expected\); \}/);
  assert.match(legacy, /else if SetWindowRgn\(hwnd, region, 1\) != 0 \{\s*self.applied.set\(Some\(shape\)\);\s*\} else \{\s*let _ = DeleteObject\(region\);/);
  assert.match(legacy, /if SetWindowRgn\(hwnd, null_mut\(\), 1\) != 0 \{\s*self.applied.set\(None\);\s*\} else \{\s*self.disabled.set\(true\);/);
});
