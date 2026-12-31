// Source-level regression checks: actual native behavior needs Rust and OS CI.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const rs = readFileSync(new URL('../src-tauri/src/updates.rs', import.meta.url), 'utf8');
const section = (start, end) => rs.slice(rs.indexOf(start), rs.indexOf(end));

test('HEAD health evidence is delivered before optional legacy document work', () => {
  const probe = section('fn poll_deployed(', 'fn root_revision(');
  assert.match(probe, /if response\.status\(\) != StatusCode::OK\s*\{\s*on_health\(unreachable\)/);
  assert.match(probe, /\.head\(format!\("\{origin\}\/healthz"\)\)/);
  assert.ok(probe.indexOf('on_health(ProbeResult') < probe.indexOf('root_revision(client, service)'));
  assert.match(probe, /if missing_stamp && allow_fallback && still_foreground\(\)/);
  assert.match(probe, /drop\(response\);/);
  assert.match(probe, /stamp\.to_str\(\)\.ok\(\)\)\.and_then\(parse_stamp\)/);
});

test('legacy root GET cannot force reachability or bypass separate cadence and epoch', () => {
  assert.match(rs, /LEGACY_ROOT_INTERVAL:\s*Duration\s*=\s*Duration::from_secs\(60\)/);
  const gate = section('fn begin_root_poll(', 'fn finish_root_poll(');
  assert.match(gate, /self\.epoch != epoch \|\| self\.saw_stamp/);
  assert.match(gate, /last_root_poll[\s\S]*< LEGACY_ROOT_INTERVAL/);
  const finish = section('fn finish_root_poll(', 'fn finish_poll(');
  assert.match(finish, /self\.epoch == epoch && !self\.saw_stamp/);
  assert.match(finish, /last_revision_success = Some\(now\)/);
  assert.doesNotMatch(finish, /record_health|record_probe|self\.health\s*=/);
});

test('foreground-only worker emits HEAD status outside state lock and reuses a single client', () => {
  const worker = section('pub fn start(', '#[cfg(test)]\nmod tests');
  assert.equal((worker.match(/public_client\(\)/g) ?? []).length, 1);
  assert.match(worker, /if !is_foreground\(&window\) \|\| active_service\(&window\) != Some\(service\)/);
  assert.match(worker, /begin_root_poll\(Instant::now\(\), epoch\)/);
  assert.match(worker, /due && is_foreground\(&window\) && active_service\(&window\) == Some\(service\)/);
  assert.match(worker, /if site\.epoch != epoch \{ return None; \}/);
  assert.match(worker, /let immediate = worker_state\.lock\(\)[\s\S]*?still_active\.then\([\s\S]*?\}\);[\s\S]*?if let Some\(status\) = immediate/);
  assert.match(worker, /on_status\(status\);[\s\S]*?finish_root_poll\(epoch, revision, Instant::now\(\)\)/);
  assert.match(rs, /\.redirect\(Policy::none\(\)\)/);
  assert.doesNotMatch(rs, /\.(?:cookie_store|bearer_auth|basic_auth)\s*\(/);
});

test('legacy fallback cadence reduces steady-state request count without reducing HEAD frequency', () => {
  const headSeconds = Number(rs.match(/CHECK_INTERVAL: Duration = Duration::from_secs\((\d+)\)/)[1]);
  const rootSeconds = Number(rs.match(/LEGACY_ROOT_INTERVAL: Duration = Duration::from_secs\((\d+)\)/)[1]);
  // Deterministic schedule illustration, not wall-clock or native benchmark.
  const times = Array.from({length: 600 / headSeconds}, (_, i) => i * headSeconds);
  let last = -Infinity;
  const permitted = times.filter(now => {
    if (now - last < rootSeconds) return false;
    last = now;
    return true;
  });
  assert.equal(times.length, 20);
  assert.equal(permitted.length, 10);
  assert.equal(times.length + permitted.length, 30);
  assert.equal(times.length * 2, 40);
});
