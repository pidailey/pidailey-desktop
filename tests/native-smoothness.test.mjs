import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8');
const chrome=read('src-tauri/src/windows_chrome.rs');
const pure=read('src-tauri/src/titlebar_layout.rs');
const window=read('src-tauri/src/main_window.rs');

test('deduplicate successful native child placements and restore OS frame on failure',()=>{
  assert.match(chrome,/cache.get\(\)==ButtonPlacement::desired\(r\)/);
  assert.match(chrome,/SetWindowPos\(hwnd,null_mut\(\),r.left,r.top,r.width\(\),r.height\(\),SWP_NOZORDER\|SWP_NOACTIVATE\|SWP_SHOWWINDOW\)!=0/);
  assert.match(chrome,/cache.set\(ButtonPlacement::after\(r,ok\)\)/);
  assert.match(chrome,/if !placed \{ fallback\(hwnd,s\);return; \}/);
  assert.match(pure,/if succeeded \{ Self::desired\(rect\) \} else \{ Self::Unknown \}/);
  assert.match(chrome,/s.last_geometry.replace\(Some\(g\)\)/);
  assert.match(chrome,/s.placing.replace\(true\)/);
  assert.match(chrome,/s.placing.set\(false\)/);
});

test('one measured geometry per paint; no guessed right-hand control on reveal',()=>{
  const paint=chrome.slice(chrome.indexOf('WM_PAINT=>{'),chrome.indexOf('WM_DRAWITEM if'));
  assert.equal((paint.match(/let g=geometry\(hwnd\)/g)||[]).length,1);
  assert.match(paint,/g.renderable&&!g.measured/);
  assert.match(paint,/set_button\(s.terminal,&s.terminal_placement,None\)/);
  assert.match(paint,/apply_geometry\(hwnd,&s,g\)/);
  assert.match(paint,/paint_header\(hwnd,&s,g\)/);
  assert.match(pure,/if self.measured && self.renderable \{ self.layout.terminal \} else \{ None \}/);
  const hit=chrome.slice(chrome.indexOf('WM_NCHITTEST=>{'),chrome.indexOf('WM_PAINT=>{'));
  assert.match(hit,/pt.y<height[\s\S]*?geometry_for\(hwnd,d,height\)/);
  assert.match(hit,/g.terminal\(\).is_some_and\(hit\)/);
  assert.match(hit,/if g.measured && pt.x<g.layout.caption_left/);
  assert.match(chrome,/WM_SIZE\|WM_WINDOWPOSCHANGED\|WM_SHOWWINDOW/);
});

test('only the dirty custom caption area is buffered, and ordinary status changes invalidate only measured status',()=>{
  const paint=chrome.slice(chrome.indexOf('unsafe fn paint_header'),chrome.indexOf('unsafe fn draw_button'));
  assert.match(paint,/g.damage\(layout_rect\(ps.rcPaint\)\)/);
  assert.match(paint,/BeginBufferedPaint\(dc,&rect/);
  assert.match(paint,/r.intersection\(damage\).is_some\(\)/);
  assert.match(pure,/header.right = header.right.min\(self.layout.caption_left\)/);
  assert.match(pure,/header.intersection\(damage\)/);
  const status=chrome.slice(chrome.indexOf('pub fn set_status'),chrome.indexOf('pub fn show_terminal_error'));
  assert.match(status,/s.status.replace\(reachability\)!=reachability/);
  assert.match(status,/if g.renderable/);
  assert.match(status,/if g.measured \{g.layout.server\} else \{Some\(g.layout.header\)\}/);
});

test('WebView duplicate request skipped only with actual exact physical readback',()=>{
  assert.match(window,/bounds_hint: Arc<Mutex<Option<\(u32, u32, u32\)>>/,);
  assert.match(window,/repeat && self.webview.bounds\(\).ok\(\).is_some_and/);
  assert.match(window,/tauri::Position::Physical\(p\) if p.x==0 && p.y==top as i32/);
  assert.match(window,/tauri::Size::Physical\(s\) if s.width==desired.1 && s.height==desired.2/);
  assert.match(window,/let result = self.webview.set_bounds\(/);
  assert.match(window,/\*last=result.ok\(\).map\(\|_\| desired\)/);
});

test('native focus/hover, DWM controls and no timers remain intact',()=>{
  assert.match(chrome,/WS_CHILD\|WS_TABSTOP\|BS_OWNERDRAW/);
  assert.match(chrome,/ODS_FOCUS!=0 \{DrawFocusRect/);
  assert.match(chrome,/DwmDefWindowProc/);
  assert.match(chrome,/if !RemovePropW\(hwnd,BUTTON_HOVER_PROP.as_ptr\(\)\).is_null\(\)\{InvalidateRect/);
  assert.doesNotMatch(chrome,/SetTimer\s*\(|KillTimer\s*\(|WS_EX_LAYERED/);
});
