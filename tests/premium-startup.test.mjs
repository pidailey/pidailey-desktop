import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=path=>readFileSync(new URL('../'+path, import.meta.url), 'utf8');
const splash=read('frontend/splash.html'), style=read('frontend/splash.css');
const fallback=read('frontend/index.html'), fallbackStyle=read('frontend/fallback.css');
const idle=read('frontend/startup-idle.html'), idleStyle=read('frontend/startup-idle.css');
const main=read('src-tauri/src/main.rs'), startup=read('src-tauri/src/startup.rs');
const gate=read('src-tauri/src/startup_idle.rs'), controls=read('src-tauri/src/desktop_controls.rs');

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
    const splashBuilder=main.slice(main.indexOf('let splash = if auto_launch'),main.indexOf('if let Some(splash) = &splash'));
    assert.match(splashBuilder,/background_color\(tauri::webview::Color\(0, 0, 0, 255\)\)/);
    assert.match(splashBuilder,/disable_javascript\(\)/);
    assert.match(splashBuilder,/on_navigation\(startup_url\)/);
});

test('actual setup+load/watchdog policy remains authoritative and hidden launch inert',()=>{
    assert.match(startup,/s\.pending && s\.ready && s\.requested/);
    assert.match(startup,/STARTUP_LIMIT: Duration = Duration::from_secs\(12\)/);
    assert.match(startup,/wait_timeout_while/);
    assert.doesNotMatch(startup,/thread::sleep/);
    assert.match(main,/let splash = if auto_launch \{ None \}/);
    assert.match(main,/if startup\.should_reveal\(\) \{\s*reveal_startup\(app\.handle\(\)\)/);
    assert.match(main,/if watchdog\.wait_for_deadline\(\) \{ request_startup\(&handle\); \}/);
    assert.match(main,/if payload\.event\(\) != PageLoadEvent::Finished \{ return \}/);
    assert.match(main,/splash\.destroy\(\)/);
    assert.match(gate,/if self\.is_idle\(\) \{ WebviewUrl::App\("startup-idle.html"\.into\(\)\) \}/);
    assert.doesNotMatch(idle+idleStyle,/<script|<img|<iframe|<form|url\(|animation|transition|https?:\/\//i);
});

test('inert fallback offers only accurate native-menu guidance, no unobserved health claim',()=>{
    assert.match(fallback,/Open a workspace/);
    assert.match(fallback,/If connection fails, open Connection diagnostics/);
    assert.match(fallback,/font-src 'self'/);
    assert.doesNotMatch(fallback,/<script|<form|<iframe|<input|onclick|https?:\/\/|server is offline|server unavailable/i);
    assert.match(fallbackStyle,/fonts\/google-sans-latin\.woff2/);
    assert.doesNotMatch(fallbackStyle,/animation|transition|url\(\s*['"]?https?:/i);
    assert.match(main,/status\.reachability == Reachability::Unreachable && !offline_loaded\.load\(Ordering::Acquire\)/);
    assert.match(main,/controls\.show_panel\(&dispatch, desktop_panel::Section::Diagnostics\)/);
});

test('notification center is immediately accessible from native notification group; IDs/actions unchanged',()=>{
    assert.equal((main.match(/MenuItemBuilder::with_id\("tray_desktop_notifications"/g)||[]).length,1);
    assert.equal((main.match(/MenuItemBuilder::with_id\("desktop_notifications"/g)||[]).length,1);
    assert.match(main,/\.item\(&notification_status\)\s*\.item\(&notification_center\)\s*\.item\(&notification_toggle\)\s*\.item\(&notification_pair\)/);
    assert.match(main,/"Open Workflow for pairing"/);
    assert.match(main,/let pairing = Url::parse\("https:\/\/workflow\.pidailey\.workers\.dev\/"\)/);
    assert.match(controls,/"desktop_notifications" \| "tray_desktop_notifications" => Section::Notifications/);
});

test('repeated native notification menu state is deduplicated without storing pairing code or swallowing failed UI update',()=>{
    const ui=main.slice(main.indexOf('struct NotificationUi'),main.indexOf('struct Indicator'));
    assert.match(ui,/Discriminant<notifications::Display>/);
    assert.match(ui,/!matches!\(&display, notifications::Display::PairCode\(_\)\)/);
    assert.match(ui,/key\.is_some\(\).*\*rendered == key/);
    assert.match(ui,/rendered &= toggle\.set_text\(action\)\.is_ok\(\)/);
    assert.match(ui,/\*previous = if rendered \{ key \} else \{ None \}/);
    assert.doesNotMatch(ui,/clone\(\).*PairCode|persist|std::fs|File/);
});
