import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const read = path => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const native = read('src-tauri/src/desk_actions/native_update.rs');
const actions = read('src-tauri/src/desk_actions.rs');
const controls = read('src-tauri/src/local_workspace_window.rs');
const panel = read('src-tauri/src/desktop_panel.rs');
const html = read('frontend/local-preview-settings.html');

test('native trust is embedded, disabled, and strict at this source revision', () => {
  assert.deepEqual(JSON.parse(read('native-updates/trust.json')), {
    schema: 1, enabled: false, manifest_public_key_sha256: null, authenticode_certificate_sha256: null
  });
  assert.match(native, /include_str!\(concat!\(env!\("CARGO_MANIFEST_DIR"\), "\/\.\.\/native-updates\/trust\.json"\)\)/);
  assert.match(native, /deny_unknown_fields/);
  assert.match(native, /Trust::PinsDeclared/);
  assert.match(native, /OnceLock<String>/);
  assert.doesNotMatch(native, /std::(?:fs|process|net)|reqwest|open::|tauri::command|tauri_plugin_updater/);
});

test('real native settings and About summaries use one updater status', () => {
  assert.match(actions, /mod native_update;/);
  assert.match(actions, /update_status_text\(\) -> String \{ native_update::summary\(\) \}/);
  assert.match(actions, /pub\(crate\) fn about_text\(\) -> String \{[\s\S]*update_status_text\(\)/);
  assert.match(controls, /about:format!\([\s\S]*desk_actions::update_status_text\(\)/);
  assert.match(panel, /target\.textContent=data\[key\]\|\|''/);
  assert.match(html, /Application and update trust/);
  assert.doesNotMatch(html, /href="\/desktop-panel-action\/(update-install|update-download|rollback|repair)"/);
});
