// Static regression guards for the desktop trust and distribution boundary.
// Native Rust tests cover actual URL/state behavior; these checks deliberately
// do not claim to execute the WebView, authentication or OS installers.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { resolve, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const read = name => readFileSync(join(root, name), 'utf8');
const json = name => JSON.parse(read(name));
const config = json('src-tauri/tauri.conf.json');
const pkg = json('package.json');
const lock = json('package-lock.json');
const manifest = read('src-tauri/Cargo.toml');

function filesUnder(path) {
  if (!existsSync(path)) return [];
  return readdirSync(path, { withFileTypes: true }).flatMap(entry => {
    const child = join(path, entry.name);
    return entry.isDirectory() ? filesUnder(child) : [child];
  });
}

test('the packaged desktop window exposes no privileged remote capability', () => {
  assert.equal(config.app.withGlobalTauri, false);
  const commands = ['local_workspace_state','native_login','native_logout','local_create_run','local_delete_run','local_review_details','local_approve_gate','local_review_stage','local_retry_rejected','native_server_runs','native_server_framework_runs','native_server_lifecycle_prepare','native_server_lifecycle_confirm','native_server_lifecycle_cancel','native_cli','native_session_resume','native_session_remember','native_session_forget','native_cli_write_request','native_mcp_start','native_mcp_status','native_mcp_decide','native_mcp_cancel','native_agent_mcp_prepare','native_agent_mcp_confirm','native_agent_mcp_status','native_agent_mcp_decide','native_agent_mcp_cancel'];
  assert.deepEqual(config.app.security.capabilities, ['local-workspace']);
  assert.equal(filesUnder(join(root, 'src-tauri/capabilities')).length, 1);
  const local = json('src-tauri/capabilities/local-workspace.json');
  assert.equal(local.local,true);
  assert.deepEqual(local.webviews,['local-workspace']);
  assert.equal(local.windows,undefined);
  assert.equal(local.remote,undefined);
  assert.deepEqual(local.permissions,commands.map(x=>'allow-'+x.replaceAll('_','-')));
  const build = read('src-tauri/build.rs');
  assert.match(build,/AppManifest::new\(\)\.commands/);
  assert.deepEqual([...build.matchAll(/"([a-z_]+)"/g)].map(m=>m[1]),commands);
  assert.equal(config.app.security.assetProtocol?.enable ?? false, false);
  // Installer registration only. The runtime never loads the deep-link plugin.
  assert.deepEqual(config.plugins, {'deep-link': { desktop: { schemes: ['pidailey'] } }});
  assert.equal(config.app.security.dangerousDisableAssetCspModification ?? false, false);

  const sources = filesUnder(join(root, 'src-tauri/src'))
    .filter(path => path.endsWith('.rs'))
    .map(path => readFileSync(path, 'utf8'))
    .join('\n');
  assert.doesNotMatch(sources, /\.initialization_script\s*\(/);
  assert.equal((sources.match(/\.invoke_handler\s*\(/g)??[]).length,1);
  const main = read('src-tauri/src/main.rs');
  assert.equal((sources.match(/\.plugin\s*\(/g) ?? []).length, 1);
  assert.match(main, /\.plugin\(\s*tauri_plugin_single_instance::init\s*\(/);
  assert.doesNotMatch(sources, /tauri_plugin_deep_link|DeepLinkExt|deep-link:\/\/|\.emit\s*\(\s*["'](?:single-instance|deep-link)/);
  const bridge=read('src-tauri/src/local_workspace_bridge.rs')+'\n'+read('src-tauri/src/local_mcp_pair.rs')+'\n'+read('src-tauri/src/local_agent_pair.rs');
  assert.deepEqual([...bridge.matchAll(/#\[tauri::command\]\s*pub async fn (\w+)/g)].map(m=>m[1]),commands);
  assert.equal((sources.match(/#\[tauri::command\]/g)??[]).length,commands.length);
  // Native write consent rechecks visibility after the OS modal; every
  // command still has its independent exact local-visible gate.
  const commandBlocks=bridge.split(/#\[tauri::command\]\s*pub async fn /).slice(1);
  assert.equal(commandBlocks.length,commands.length);
  for(const block of commandBlocks){
    const name=block.match(/^\w+/)[0];
    const gates=(block.match(/local_workspace_window::require_visible\(&window\)/g)??[]).length;
    assert.equal(gates,name==='native_cli_write_request'?2:1,name);
  }
  assert.match(main,/\.invoke_handler\(tauri::generate_handler!/);
  assert.match(read('src-tauri/src/local_workspace_window.rs'),/url\.path\(\) == PAGE/);
  assert.match(read('src-tauri/src/local_workspace_window.rs'),/\.on_navigation\(exact_page\)/);
  assert.deepEqual([...manifest.matchAll(/^\s*(tauri-plugin-[\w-]+)\s*=/gm)].map(m => m[1]), ['tauri-plugin-single-instance']);
  assert.match(manifest, /^tauri-plugin-single-instance\s*=\s*\{\s*version\s*=\s*"=2\.5\.5",\s*default-features\s*=\s*false\s*\}$/m);
});

test('the native window opens the original fixed live origins and denies popups', () => {
  const main = read('src-tauri/src/main.rs');
  const policy = read('src-tauri/src/shell_policy.rs');
  const updater = read('src-tauri/src/updates.rs');
  for (const name of ['workflow', 'console']) {
    const domain = `${name}.pidailey.workers.dev`;
    assert.ok(policy.includes(`https://${domain}/`), `shell policy fixes ${domain}`);
    assert.ok(updater.includes(`https://${domain}`), `monitor fixes ${domain}`);
  }
  // Native navigation is routed through exact host/HTTPS checks, not a
  // substring match or open arbitrary URL input. Native popups are denied.
  assert.match(policy, /match\s+url\.host_str\(\)\?/);
  assert.match(policy, /url\.scheme\(\)\s*==\s*"https"/);
  assert.match(policy, /url\.port_or_known_default\(\)\s*==\s*Some\(443\)/);
  const idle = read('src-tauri/src/startup_idle.rs');
  assert.match(main, /launch_gate\.initial_url\(state\.selected\(\)\)/);
  assert.match(idle, /WebviewUrl::External\(service\.url\(\)\)/);
  assert.match(main, /\.on_navigation\(/);
  assert.match(main, /\.on_new_window\(/);
  assert.match(main, /NewWindowResponse::Deny/);
  assert.match(main, /\.devtools\(false\)/);
  assert.match(policy, /is_authorization_navigation/);
  assert.match(main, /browser_open\(&state\.selected\(\)\.url\(\)\)/);
});

test('local fallback is static and has no credential forms or remote script', () => {
  assert.equal(config.build.devUrl, undefined);
  assert.equal(config.app.security.csp.split(';').map(v => v.trim()).includes("default-src 'none'"), true);
  assert.doesNotMatch(config.app.security.csp.replace("http://ipc.localhost",""), /unsafe-eval|unsafe-inline|https?:\/\//i);
  assert.match(config.app.security.csp,/connect-src ipc: http:\/\/ipc\.localhost;/);
  const frontendDir = resolve(root, 'src-tauri', config.build.frontendDist);
  const page = readFileSync(join(frontendDir, 'index.html'), 'utf8');
  assert.doesNotMatch(page, /<(?:script|iframe|form|input)\b/i);
  assert.doesNotMatch(page, /\b(?:src|href)\s*=\s*["']https?:/i);
});

test('package, native manifest and lock are consistently pinned with desktop icons', () => {
  assert.equal(config.version, pkg.version);
  assert.equal(lock.version, pkg.version);
  assert.equal(lock.packages[''].version, pkg.version);
  assert.equal(manifest.match(/^version\s*=\s*"([^"]+)"$/m)?.[1], pkg.version);
  assert.equal(pkg.private, true);
  assert.match(manifest, /^publish\s*=\s*false$/m);
  const cli = pkg.devDependencies['@tauri-apps/cli'];
  assert.match(cli, /^\d+\.\d+\.\d+$/);
  assert.equal(lock.packages['node_modules/@tauri-apps/cli'].version, cli);
  assert.ok(lock.packages['node_modules/@tauri-apps/cli'].integrity);
  assert.match(manifest, /^tauri\s*=\s*(?:"=\d+\.\d+\.\d+"|\{\s*version\s*=\s*"=\d+\.\d+\.\d+"[^\n]*\})$/m);
  assert.equal(config.bundle.active, true);
  for (const icon of config.bundle.icon) {
    assert.ok(statSync(resolve(root, 'src-tauri', icon)).size > 0, icon);
  }
  assert.ok(config.bundle.icon.some(path => path.endsWith('.ico')));
  assert.ok(config.bundle.icon.some(path => path.endsWith('.icns')));
});

test('deployment checks use bounded, credential-free foreground transport', () => {
  const updater = read('src-tauri/src/updates.rs');
  const interval = Number(updater.match(/CHECK_INTERVAL:\s*Duration\s*=\s*Duration::from_secs\((\d+)\)/)?.[1]);
  assert.ok(interval >= 30 && interval < 120, 'foreground check has a bounded low-frequency interval');
  assert.match(updater, /\.begin_poll\(Instant::now\(\),\s*interval\)/);
  assert.match(updater, /\.redirect\(Policy::none\(\)\)/);
  assert.match(updater, /\.timeout\(REQUEST_TIMEOUT\)/);
  assert.match(updater, /\.head\(format!\("\{origin\}\/healthz"\)\)/);
  assert.match(updater, /x-pidailey-ui-revision/);
  assert.match(updater, /Reachability::Connected/);
  assert.match(updater, /Reachability::Unreachable/);
  assert.match(updater, /Reachability::Paused/);
  assert.match(updater, /record_probe\(&result,\s*Instant::now\(\),\s*still_active,\s*epoch\)/);
  assert.match(updater, /record_health\(result\.reachability,\s*active\)/);
  assert.match(updater, /Condvar/);
  assert.match(updater, /RESUME_MIN_INTERVAL/);
  assert.match(updater, /signal\.wait\(wake_generation/);
  const idleInterval = Number(updater.match(/IDLE_EVENT_RECHECK:\s*Duration\s*=\s*Duration::from_secs\((\d+)\)/)?.[1]);
  assert.ok(idleInterval >= 20 && idleInterval <= 60);
  assert.match(updater, /MAX_BACKOFF_SECS:\s*u64\s*=\s*300/);
  assert.match(updater, /fn set_resource_saving\(/);
  assert.match(updater, /fn diagnostics_text\(/);
  assert.match(updater, /signal\.wait\(wake_generation, IDLE_EVENT_RECHECK\)/);
  assert.match(updater, /\.take\(ROOT_LIMIT\s*\+\s*1\)/);
  assert.match(updater, /window\.is_visible\(\)/);
  assert.match(updater, /window\.is_focused\(\)/);
  assert.match(updater, /window\.is_minimized\(\)/);
  assert.match(updater, /still_foreground\(\)/);
  assert.match(updater, /allow_fallback\s*&&\s*still_foreground\(\)/);
  assert.doesNotMatch(updater, /\.reload\s*\(|\.navigate\s*\(|\.eval\s*\(/);
  assert.doesNotMatch(updater, /\.(?:basic_auth|bearer_auth|cookie_store)\s*\(/);
  const reqwest = manifest.match(/^reqwest\s*=\s*\{[^\n]+\}/m)?.[0];
  assert.ok(reqwest);
  assert.match(reqwest, /default-features\s*=\s*false/);
  assert.match(reqwest, /"blocking"/);
  assert.match(reqwest, /"rustls-tls"/);
  assert.doesNotMatch(reqwest, /"cookies"/);
});

test('CI only builds local desktop packages and uploads scoped artifacts', () => {
  const source = read('.github/workflows/desktop-build.yml');
  assert.match(source, /^permissions:\s*(?:\n[ \t]+contents:\s*read|\{\s*contents:\s*read\s*\})/m);
  assert.doesNotMatch(source, /^\s*\w[\w-]*:\s*(?:write-all|write)\s*(?:#.*)?$/m);
  assert.doesNotMatch(source, /\bwrangler\b|\bpypi\b|\bgh\s+release\s+create\b|\bactions\/deploy-pages\b|\bsoftprops\/action-gh-release\b/);
  assert.match(source, /\bworkflow_dispatch:/);
  assert.match(source, /\bnpm\s+ci\b/);
  assert.match(source, /\bcargo\s+test\b/);
  assert.match(source, /actions\/upload-artifact@/);
  assert.match(source, /ubuntu|linux/i);
  assert.match(source, /windows/i);
  assert.match(source, /macos/i);
  assert.match(source, /src-tauri\/target[^\n]*bundle/);
  assert.match(source, /^\s*path:\s*["']?desktop-installers\/?["']?\s*$/m);
  assert.match(source, /SHA256SUMS/);
  assert.match(source, /persist-credentials:\s*false/);
  assert.match(source, /if-no-files-found:\s*error/);
  assert.doesNotMatch(source, /\$\{\{\s*secrets\./);
  assert.doesNotMatch(source, /^\s*path:\s*["']?\.\/?["']?\s*$/m);
});



test('release is a distinct, manually authorized checksum-verified publishing lane', () => {
  const source = read('.github/workflows/desktop-release.yml');
  assert.match(source, /^on:\s*\n\s+workflow_dispatch:/m);
  assert.doesNotMatch(source, /^\s*(?:push|pull_request|schedule):/m);
  assert.match(source, /^permissions:\s*\{\s*\}\s*$/m);
  // The single release job may read Actions and write release contents.
  assert.match(source, /^\s+permissions:\s*\n\s+actions:\s*read\s*\n\s+contents:\s*write\s*$/m);
  assert.deepEqual(
    [...source.matchAll(/^\s*([\w-]+):\s*write\s*$/gm)].map(match => match[1]),
    ['contents'],
  );
  assert.doesNotMatch(source, /\bwrite-all\b|\bwrangler\b|\bpypi\b|\bactions\/deploy-pages\b/);
  assert.match(source, /\bgithub\.repository\s*==\s*'pidailey\/pidailey-desktop'/);
  assert.match(source, /\bgithub\.ref\s*==\s*'refs\/heads\/main'/);
  assert.match(source, /\bbuild_run_id:/);
  assert.match(source, /\bexpected_commit_sha:/);
  assert.ok(source.includes('[0-9a-f]{40}'), 'commit is a full lowercase SHA');
  assert.match(source, /desktop-build\.yml/);
  assert.match(source, /run\["head_sha"\]\s*==\s*sha/);
  assert.match(source, /run\["status"\]\s*==\s*"completed"/);
  assert.match(source, /run\["conclusion"\]\s*==\s*"success"/);
  assert.match(source, /run\["head_branch"\]\s*==\s*"main"/);
  assert.match(source, /run\["head_repository"\]\["id"\]\s*==\s*repo_id/);
  assert.match(source, /run\["workflow_id"\]\s*==\s*workflow\["id"\]/);
  assert.match(source, /artifact\["size_in_bytes"\]/);
  assert.match(source, /entry\.file_size/);
  assert.match(source, /SHA256SUMS/);
  assert.match(source, /digest\(installer\)\s*==\s*listed\[filename\]/);
  const draft = source.indexOf('"--draft"');
  const readback = source.indexOf('== local_hashes', draft);
  const publish = source.indexOf('"--draft=false"', readback);
  assert.ok(draft >= 0 && readback > draft && publish > readback,
    'draft creation precedes exact readback hashing and only then publication');
  assert.match(source, /"--verify-tag"/);
  assert.match(source, /git\/ref\/tags\/\{tag\}/);
  assert.match(source, /"--prerelease"/);
});

test('native notifications remain opt-in, scoped and independent of remote IPC', () => {
  const main = read('src-tauri/src/main.rs');
  const source = read('src-tauri/src/notifications.rs');
  assert.match(manifest, /^notify-rust\s*=\s*"=4\.19\.1"$/m);
  assert.match(source, /https:\/\/workflow\.pidailey\.workers\.dev\/api\/desktop-notifications/);
  assert.match(source, /\.redirect\(Policy::none\(\)\)/);
  assert.match(source, /RESPONSE_LIMIT: u64 = 16 \* 1024/);
  assert.match(source, /FEED_INTERVAL: Duration = Duration::from_secs\(120\)/);
  assert.match(source, /BACKOFF: Duration = Duration::from_secs\(300\)/);
  assert.match(source, /Zeroizing::new\(URL_SAFE_NO_PAD\.encode/);
  assert.match(source, /Sha256::digest\(bearer\.as_bytes\(\)\)/);
  assert.match(source, /wait_while\(s,\s*\|s\|\s*!s\.enabled\s*&&\s*!s\.forget_pending\s*&&\s*!s\.shutdown\)/);
  assert.match(source, /enabled:\s*false/);
  assert.match(source, /mode:\s*Mode::Memory/);
  assert.match(source, /pub fn start_remembered\(/);
  assert.match(source, /pub fn resume_saved\(/);
  assert.match(source, /\.bearer_auth\(bearer\)/);
  assert.doesNotMatch(source, /std::fs|File::create|cookie_store|println!|eprintln!/);
  assert.match(main, /notification_toggle/);
  assert.match(main, /Open Workflow for pairing/);
  assert.match(main, /notice_monitor\.stop\(\)/);
});

test('native launch screen is bundled, animated, local-only and bounded', () => {
  const main = read('src-tauri/src/main.rs');
  const policy = read('src-tauri/src/shell_policy.rs');
  const state = read('src-tauri/src/startup.rs');
  const splash = read('frontend/splash.html');
  const css = read('frontend/splash.css');
  assert.match(splash, /src="brand-mark\.png"/);
  assert.match(splash, /href="splash\.css"/);
  assert.match(splash, /role="progressbar"/);
  assert.doesNotMatch(splash, /<script|<iframe|<form|aria-valuenow|https?:\/\//i);
  assert.match(css, /background: #f7d941/);
  assert.match(css, /@keyframes arrive/);
  assert.match(css, /@keyframes scan/);
  assert.match(css, /prefers-reduced-motion: reduce/);
  assert.doesNotMatch(css, /url\(\s*['"]?https?:/i);
  assert.match(main, /WebviewUrl::App\("splash\.html"\.into\(\)\)/);
  assert.match(main, /\.disable_javascript\(\)/);
  assert.match(main, /\.on_navigation\(startup_url\)/);
  assert.match(main, /\.visible\(splash\.is_none\(\)\s*&&\s*!auto_launch\)/);
  assert.match(main, /PageLoadEvent::Finished/);
  assert.match(main, /request_startup\(window\.app_handle\(\)\)/);
  assert.match(main, /splash\.destroy\(\)/);
  assert.match(state, /STARTUP_LIMIT: Duration = Duration::from_secs\(12\)/);
  assert.match(state, /wait_timeout_while/);
  assert.doesNotMatch(state, /thread::sleep/);
  assert.match(policy, /url\.path\(\) == "\/splash\.html"/);
});

test('Store packaging is a deferred manual artifact, never a signing or publishing lane', () => {
  const workflow = read('.github/workflows/store-package.yml');
  const pack = read('scripts/package-store.ps1');
  const source = read('src-tauri/src/notifications.rs');
  assert.match(workflow, /workflow_dispatch:/);
  assert.doesNotMatch(workflow, /^\s*(?:push|pull_request|schedule):/m);
  assert.match(workflow, /^permissions:\s*\n\s+contents: read/m);
  assert.match(workflow, /MS_STORE_PACKAGE_FAMILY: \$\{\{ vars\.MS_STORE_PACKAGE_FAMILY \}\}/);
  assert.match(workflow, /store-manifest\.py --validate-only/);
  assert.match(workflow, /--no-bundle -- --locked/);
  assert.match(workflow, /actions\/upload-artifact@/);
  assert.doesNotMatch(workflow, /\$\{\{\s*secrets\.|sign-tool|signtool|gh release|publish-store/i);
  assert.match(pack, /\$makeappx pack/);
  assert.match(pack, /\$makeappx unpack/);
  assert.match(pack, /Get-FileHash/);
  assert.match(pack, /--verify/);
  assert.match(source, /option_env!\("PIDAILEY_STORE_AUMID"\)\.unwrap_or\("dev\.pidailey\.desktop"\)/);
});
