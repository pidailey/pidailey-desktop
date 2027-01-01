import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const root = process.argv[2] ? resolve(process.argv[2]) : fileURLToPath(new URL('..',import.meta.url));
const baseline = existsSync(resolve(root,'src-tauri/src/main.rs')) ? root : resolve(root,'../../../integrated');
const read=(file)=>readFileSync(existsSync(resolve(root,file)) ? resolve(root,file) : resolve(baseline,file),'utf8');
const prefs=read('src-tauri/src/desktop_preferences.rs');
const main=read('src-tauri/src/main.rs');
const panel=read('src-tauri/src/desktop_panel.rs');
const controls=read('src-tauri/src/local_workspace_window.rs');

test('hardware acceleration is read-only, transparent, and present in the existing Settings summary',()=>{
  assert.match(prefs,/fn hardware_acceleration_summary\(\) -> &'static str/);
  assert.match(prefs,/cfg!\(target_os = "windows"\)[\s\S]*?Hardware acceleration: Automatic \(default; uses GPU where supported\) · Actual GPU activity not measured/);
  assert.match(prefs,/Hardware acceleration: System-managed \(platform default\) · Actual GPU activity not measured/);
  assert.match(prefs,/format!\("Activity: \{activity\}\\nAppearance: \{appearance\}\\n\{\}\\n\{\}",hardware_acceleration_summary\(\),s\.notice\)/);
  assert.match(controls,/prefs\.local_preview_summary\(\)/);
  assert.match(prefs,/fn hardware_acceleration_reports_policy_without_writing_or_detecting/);
});

test('hardware policy adds no preferences fields, new commands, unsafe GPU forcing, or environment overrides',()=>{
  const record=/struct Record\s*\{([^}]+)\}/.exec(prefs)?.[1];
  assert(record);
  assert.deepEqual(record.split(',').map(s=>s.trim()),['version:u8','resource_saving:bool','high_contrast:bool']);
  const runtime=[main,panel,prefs,controls].join('\n');
  assert.doesNotMatch(runtime,/additional_browser_args|WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS|--disable-gpu|--enable-gpu|--ignore-gpu-blocklist|HardwareAccelerationModeEnabled/i);
  assert.doesNotMatch(runtime,/fn set_(?:hardware_acceleration|gpu|gpu_mode)\b|["'](?:gpu-enable|gpu-disable|hardware-enable|hardware-disable|gpu-software|gpu-default)["']/i);
  const helper=prefs.slice(prefs.indexOf('fn hardware_acceleration_summary'),prefs.indexOf('struct State'));
  assert.doesNotMatch(helper,/fs::|std::env|Command::|fetch|set_var|write\(|registry/i);
});
