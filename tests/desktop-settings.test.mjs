import test from "node:test";
import assert from "node:assert/strict";
import {readFileSync} from "node:fs";
const read=p=>readFileSync(new URL("../"+p,import.meta.url),"utf8");
const panel=read("src-tauri/src/desktop_panel.rs");
const html=read("frontend/desktop-settings.html");
const css=read("frontend/desktop-settings.css");
const sdk=read("src-tauri/src/sdk_manager.rs");
const terminal=read("src-tauri/src/terminal.rs");
const prefs=read("src-tauri/src/desktop_preferences.rs");
const startup=read("src-tauri/src/desktop_autostart.rs");

test("settings is bundled and each anchor maps one exact fixed native action",()=>{
  assert(!/<script\b|<iframe\b|<form\b|<base\b|on(?:click|load)=/i.test(html));
  const hrefs=[...html.matchAll(/href="([^"]+)"/g)].map(m=>m[1]);
  assert(hrefs.length>30);
  for(const href of hrefs){
    if(href==="desktop-settings.css")continue;
    assert.match(href,/^\/desktop-panel-action\/[a-z_-]+$/);
    const action=href.split("/").at(-1);
    assert(panel.includes('"'+action+'" =>'),action);
  }
  assert.match(css,/prefers-reduced-motion/);
  assert.match(panel,/NewWindowResponse::Deny/);
  assert.match(panel,/url\.query\(\)\.is_none\(\).*url\.fragment\(\)\.is_none\(\)/s);
  assert.match(panel,/current\(instance\)/);
  assert(!panel.includes("innerHTML"));
});
test("SDK manager is fixed executable action and bounded safe output protocol",()=>{
  assert.match(terminal,/installed_sdk_path\(\).*find_program\(SDK\)/);
  assert.match(sdk,/cmd\.arg\("version"\)\.env_clear\(\)/);
  assert.match(sdk,/PROBE_LIMIT:usize=512/);
  assert.match(sdk,/PROBE_TIMEOUT:Duration=Duration::from_secs\(4\)/);
  assert.match(sdk,/child\.kill\(\)/);
  assert.match(sdk,/https:\/\/pypi\.org\/pypi\/pidailey\/json/);
  assert.match(sdk,/redirect\(reqwest::redirect::Policy::none\(\)\)/);
  assert.match(sdk,/PYPI_LIMIT:u64=1024\*1024/);
  assert(!/\bpip\s+install\b|invoke_handler|#\[tauri::command\]/.test(sdk));
  assert.match(sdk,/fn check_latest/);
});
test("startup registration is opt-in current-user exact-owned and package-aware",()=>{
  assert.match(startup,/ARG: &str = "--autostart"/);
  assert.match(startup,/GetCurrentPackageFullName/);
  assert.match(startup,/HKCU/);
  assert.match(startup,/true,Registration::NotRegistered/);
  assert.match(startup,/false,Registration::Registered/);
  assert.match(startup,/fs::hard_link\(&tmp,path\)/);
  assert.match(startup,/NOFOLLOW/);
  assert.match(startup,/trusted_parent/);
  assert(!/RegCreateKey|HKEY_LOCAL_MACHINE|RunOnce|LaunchDaemon|KeepAlive/.test(startup));
});
test("preferences are two nonsecret booleans, default off, bounded local persistence",()=>{
  assert.match(prefs,/resource_saving:false,high_contrast:false/);
  assert.match(prefs,/deny_unknown_fields/);
  assert.match(prefs,/meta\.len\(\)>1024/);
  assert.match(prefs,/desktop-preferences\.v1\.json/);
  assert(!/token|credential|password|cookie/.test(prefs));
});
