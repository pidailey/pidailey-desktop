import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=path=>readFileSync(new URL('../'+path,import.meta.url),'utf8');
const main=read('src-tauri/src/main.rs'), startup=read('src-tauri/src/startup.rs'), local=read('src-tauri/src/local_workspace_window.rs');
test('normal startup always creates native Local workspace, never remote profile',()=>{
 const setup=main.slice(main.indexOf('.setup(|app|'),main.indexOf('.build(tauri::generate_context!'));
 assert.match(setup,/app.manage\(local_workspace_bridge::Bridge::new/);
 assert.match(setup,/local_workspace_window::setup_preview\(app\).map_err/);
 assert.doesNotMatch(setup,/\bif\b|WebviewUrl::External/);
 assert.doesNotMatch(main,/WebviewUrl::External|MainWindow|open_fixed_service|build_tray|deep_link::/);
});
test('only bundled splash and workspace launch with finite reveal and exit',()=>{
 assert.match(local,/WebviewUrl::App\("splash.html"\.into\(\)\)/);
 assert.match(local,/disable_javascript\(\)/);
 assert.match(local,/on_navigation\(crate::shell_policy::startup_url\)/);
 assert.match(local,/build\(app.handle\(\),splash.is_none\(\),gate.clone\(\)\)/);
 assert.match(local,/WebviewUrl::App\("workflow-local.html"\.into\(\)\)/);
 assert.match(local,/on_navigation\(exact_page\)/);
 assert.match(local,/PageLoadEvent::Finished && exact_page\(payload.url\(\)\)/);
 assert.match(local,/watchdog.wait_for_deadline\(\)/);
 assert.match(local,/handle.exit\(0\)/);
 assert.match(local,/app.exit\(1\)/);
 assert.doesNotMatch(main+local,/WebviewUrl::External|\.navigate\(/);
});
test('duplicate launch is local-only, old preview flag remains a harmless alias',()=>{
 assert.match(startup,/argv\.len\(\)==2 && argv\[1\]\.as_ref\(\)==std::ffi::OsStr::new\("--local-workspace-preview"\)/);
 const plugin=main.slice(main.indexOf('.plugin(tauri_plugin_single_instance'),main.indexOf('.invoke_handler'));
 assert.match(plugin,/args.len\(\) == 1 \|\| startup::local_workspace_preview\(&args\)/);
 assert.match(plugin,/show_preview\(&dispatch\)/);
 assert.doesNotMatch(plugin,/navigate|Url::parse|open_fixed_service/);
});
