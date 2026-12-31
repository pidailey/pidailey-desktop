// Source integration regression for the explicit cold native launch profile.
// Actual Rust/WebView runtime behavior requires built native OS validation.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read = path=>readFileSync(new URL('../'+path, import.meta.url),'utf8');
const main=read('src-tauri/src/main.rs'), startup=read('src-tauri/src/startup.rs'), local=read('src-tauri/src/local_workspace_window.rs');
test('single exact preview flag selects bundled-only branch before any ordinary network state',()=>{
 assert.match(startup,/argv\.len\(\)==2 && argv\[1\]\.as_ref\(\)==std::ffi::OsStr::new\("--local-workspace-preview"\)/);
 assert.match(main,/let local_preview=startup::local_workspace_preview\(&argv\);/);
 const setup=main.slice(main.indexOf('.setup(move |app|'),main.indexOf('let window_state = window_state::Store::open'));
 assert.match(setup,/if local_preview \{return local_workspace_window::setup_preview\(app\)/);
 assert.doesNotMatch(setup,/WebviewUrl::External|Monitor::start|build_tray|Service::Workflow/);
 const ordinary=main.slice(main.indexOf('let window_state = window_state::Store::open'));
 assert.match(ordinary,/let initial_url = launch_gate\.initial_url\(state\.selected\(\)\)/);
});
test('only bundled splash and scoped local workspace launch, with finite reveal and explicit quit/error',()=>{
 const preview=local.slice(local.indexOf('pub fn setup_preview'),local.indexOf('#[cfg(test)]'));
 assert.match(preview,/WebviewUrl::App\("splash.html"\.into\(\)\)/);
 assert.match(preview,/disable_javascript\(\)/);
 assert.match(preview,/on_navigation\(crate::shell_policy::startup_url\)/);
 assert.match(preview,/build\(app.handle\(\),splash.is_none\(\),Some\(gate.clone\(\)\)\)/);
 assert.match(local,/WebviewUrl::App\("workflow-local.html"\.into\(\)\)/);
 assert.match(local,/\.on_navigation\(exact_page\)/);
 assert.match(local,/PageLoadEvent::Finished && exact_page\(payload.url\(\)\)/);
 assert.match(preview,/watchdog.wait_for_deadline\(\)/);
 assert.match(preview,/local_preview_quit/);
 assert.match(preview,/handle.exit\(0\)/);
 assert.match(preview,/app.exit\(1\)/);
 assert.doesNotMatch(preview,/WebviewUrl::External|Monitor::start|build_tray|open_fixed_service|browser_open|https:\/\//);
});
test('preview lifetime cannot route to ordinary remote deep links or window restoration',()=>{
 const plugin=main.slice(main.indexOf('.plugin(tauri_plugin_single_instance'),main.indexOf('.invoke_handler'));
 assert.match(plugin,/if local_preview \{[\s\S]*?show_preview\(&dispatch\)[\s\S]*?return;\s*\}/);
 assert.match(plugin,/if startup::local_workspace_preview\(&args\)\{return;\}/);
 const run=main.slice(main.indexOf('app.run(move'));
 assert.match(run,/if local_preview \{[\s\S]*?show_preview\(_handle\)[\s\S]*?return;\s*\}/);
 assert.match(local,/if preview \{handle.exit\(0\);\}/);
});
