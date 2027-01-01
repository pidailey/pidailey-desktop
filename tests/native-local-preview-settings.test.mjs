// Exact isolated settings profile source and markup. Native device QA remains separate.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8');
const html=read('frontend/local-preview-settings.html'), panel=read('src-tauri/src/desktop_panel.rs');
const local=read('src-tauri/src/local_workspace_window.rs'),prefs=read('src-tauri/src/desktop_preferences.rs');
test('bundled preview settings use no IPC capability, script, external navigation or ordinary workflow action',()=>{
 const hrefs=[...html.matchAll(/href="([^"]+)"/g)].map(x=>x[1]);
 assert.deepEqual(hrefs,['desktop-settings.css','/desktop-panel-action/settings','/desktop-panel-action/notifications','/desktop-panel-action/about','/desktop-panel-action/appearance-oled','/desktop-panel-action/appearance-contrast']);
 assert.match(html,/src="brand-mark.png"/);
 assert.doesNotMatch(html,/<script\b|<iframe\b|<form\b|<base\b|on(?:click|load)=|https?:\/\//i);
 assert.match(html,/script-src 'none'; connect-src 'none'/);
 assert.doesNotMatch(read('src-tauri/capabilities/local-workspace.json'),/local-preview-settings/);
 assert.match(panel,/LOCAL_LABEL:&str="local-preview-settings"/);
 assert.match(panel,/LOCAL_PAGE:&str="\/local-preview-settings\.html"/);
 assert.match(panel,/local_origin\(url\)&&url.path\(\)==self.page\(\)/);
 assert.match(panel,/!profile.permits\(what\)/);
 assert.match(panel,/Self::Ordinary \|\| matches!\(action,PanelAction::Section\(Section::Settings\|Section::Notifications\|Section::About\)\|PanelAction::AppearanceOled\|PanelAction::AppearanceContrast\)/);
 assert.match(panel,/on_download\(\|_, _\| false\)/);
});
test('native menu opens on demand with exact local preference callbacks; no notification or website monitor',()=>{
 const section=local.slice(local.indexOf('static SETTINGS_OPENING'),local.indexOf('fn request_preview_reveal'));
 assert.match(section,/local_preview_settings","Settings"/);
 assert.match(section,/local_preview_about","About Pidailey"/);
 assert.match(section,/require_visible\(&workspace\)/);
 assert.match(section,/spawn_blocking/);
 assert.match(section,/show_local_preview\(/);
 assert.match(section,/AppearanceOled=>\{let _=prefs.set_high_contrast\(false\)/);
 assert.match(section,/AppearanceContrast=>\{let _=prefs.set_high_contrast\(true\)/);
 assert.match(section,/desktop_autostart::status\(\)/);
 assert.match(section,/desk_actions::update_status_text\(\)/);
 assert.doesNotMatch(section,/set_registered|Monitor::start|build_tray|browser_open|open_fixed_service|native_login|\.navigate\(|reqwest/);
 assert.match(local,/Startup changes are unavailable in the bundled workspace/);
 assert.match(local,/No pairing, resumption or background monitor is started here/);
 assert.match(prefs,/Background website monitoring: not started in this profile/);
 assert.match(prefs,/Actual GPU activity not measured/);
});
test('static profile markup uses unique section IDs and valid aria bindings',()=>{
 const ids=[...html.matchAll(/\bid="([^"]+)"/g)].map(x=>x[1]);
 assert.equal(ids.length,new Set(ids).size);
 for(const m of html.matchAll(/(?:aria-labelledby|aria-describedby|for)="([^"]+)"/g))assert(ids.includes(m[1]),m[1]);
 assert.match(html,/id="section-settings" aria-labelledby/);
 assert.match(html,/id="section-notifications" hidden/);
 assert.match(html,/id="section-about" hidden/);
 assert.match(html,/Hardware acceleration/);
 assert.match(html,/actual GPU activity is not measured/);
});

test('Windows and Linux hide the native menu; both UI states open exact nonsecret settings only',()=>{
 const main=read('src-tauri/src/local_workspace_window.rs'),bridge=read('src-tauri/src/local_workspace_bridge.rs'),page=read('frontend/workflow-local.html');
 assert.match(main,/#\[cfg\(not\(target_os="macos"\)\)\]\s*let _=window.hide_menu\(\);/);
 assert.match(main,/#\[cfg\(target_os="macos"\)\][\s\S]*app.set_menu/);
 assert.match(bridge,/pub async fn native_settings\(window:WebviewWindow\)[\s\S]*require_visible\(&window\)/);
 assert.match(bridge,/preview_settings\(app,prefs.inner\(\).clone\(\),crate::desktop_panel::Section::Settings\)/);
 assert.match(page,/id="auth-settings"/);assert.match(page,/id="workspace-settings"/);
});
