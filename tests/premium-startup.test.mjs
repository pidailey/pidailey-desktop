import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=path=>readFileSync(new URL('../'+path, import.meta.url), 'utf8');
const splash=read('frontend/splash.html'), style=read('frontend/splash.css');
const fallback=read('frontend/index.html'), fallbackStyle=read('frontend/fallback.css');
const local=read('src-tauri/src/local_workspace_window.rs');

test('launch uses actual locally bundled Google Sans and an indeterminate finite accent',()=>{
    assert.match(style,/src:\s*url\('fonts\/google-sans-latin\.woff2'\)/);
    assert.match(style,/animation:\s*scan\s+1\.2s\s+cubic-bezier\([^)]*\)\s+2\s+both/);
    assert.match(style,/@media \(prefers-reduced-motion: reduce\)[\s\S]*?animation: none/);
    assert.match(style,/@media \(forced-colors: active\)/);
    assert.doesNotMatch(style,/\binfinite\b|will-change\s*:|url\(\s*['"]?https?:/i);
    assert.match(splash,/role="progressbar" aria-label="Starting Pidailey"/);
    assert.doesNotMatch(splash,/Opening workspace|<p role="status"/);
    assert.doesNotMatch(splash,/aria-valuenow|<script|<form|<iframe|https?:\/\//i);
    assert.match(splash,/font-src 'self'/);
    assert.match(local,/background_color\(tauri::webview::Color\(0,0,0,255\)\)/);
    assert.match(local,/disable_javascript\(\)/);
    assert.match(local,/on_navigation\(crate::shell_policy::startup_url\)/);
});
