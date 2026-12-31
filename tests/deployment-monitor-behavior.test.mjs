// Deterministic host-independent contract fixture for the staged Rust monitor.
// This is NOT a Rust build, a native GUI test, or real network timing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
const rs = readFileSync(new URL('../src-tauri/src/updates.rs', import.meta.url), 'utf8');
const seconds = name => Number(rs.match(new RegExp(`const ${name}: Duration = Duration::from_secs\\((\\d+)\\)`))?.[1]);
const HEAD = seconds('CHECK_INTERVAL');
const ROOT = seconds('LEGACY_ROOT_INTERVAL');
const RESUME = seconds('RESUME_MIN_INTERVAL');
const asStamp = value => /^[a-f0-9]{64}$/.test(value ?? '') ? ['stamp', value] : null;
const asRoot = value => ['root', value];
const equal = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const deferred = () => {
  let resolve;
  const promise = new Promise(r => { resolve = r; });
  return { promise, resolve };
};

class Clock {
  now = 0;
  at(t) {
    assert.ok(t >= this.now, 'monotonic fixture time');
    this.now = t;
  }
}

class Transport {
  calls = [];
  heads = [];
  roots = [];
  constructor(events = []) { this.events = events; }
  async head() {
    this.calls.push('HEAD');
    this.events.push('head-start');
    assert.ok(this.heads.length, 'fixture HEAD response supplied');
    return this.heads.shift();
  }
  async root() {
    this.calls.push('ROOT');
    this.events.push('root-start');
    assert.ok(this.roots.length, 'fixture root response supplied');
    return this.roots.shift();
  }
}

class MonitorContract {
  // Focused model of successful healthy cadence, stale epoch and publication.
  // It deliberately does not model the Rust threading/OS event machinery.
  active = true;
  health = 'Unknown';
  current = null;
  observed = null;
  sawStamp = false;
  fallbackPending = false;
  lastHead = null;
  lastRoot = null;
  lastRevisionSuccess = null;
  epoch = 0;
  retryRequested = false;
  resumePending = false;
  saving = false;
  lastPublished = null;
  publications = [];
  constructor(clock, transport, events = []) {
    this.clock = clock;
    this.transport = transport;
    this.events = events;
  }
  pending() {
    return this.fallbackPending || !!(this.current && this.observed && !equal(this.current, this.observed));
  }
  observe(revision) {
    if (revision[0] === 'root' && this.sawStamp) return;
    if (revision[0] === 'stamp' && !this.sawStamp) {
      this.fallbackPending = this.pending();
      this.sawStamp = true;
      this.current = revision;
    }
    if (this.current === null) this.current = revision;
    this.observed = revision;
  }
  markRefreshed() {
    this.current = this.observed;
    this.fallbackPending = false;
    this.epoch++;
  }
  status() {
    return { reachability: this.active ? this.health : 'Paused', update_available: this.pending() };
  }
  publish() {
    const status = this.status();
    if (!equal(status, this.lastPublished)) {
      this.lastPublished = status;
      this.publications.push(status);
      this.events.push(`status:${status.reachability}:${status.update_available}`);
    }
  }
  setActive(active) {
    if (this.active !== active) {
      this.active = active;
      this.health = 'Unknown';
      this.resumePending = active;
    }
    this.publish();
  }
  retry() { this.retryRequested = true; }
  beginRoot(epoch) {
    if (this.epoch !== epoch || this.sawStamp ||
        (this.lastRoot !== null && this.clock.now - this.lastRoot < ROOT)) return false;
    this.lastRoot = this.clock.now;
    return true;
  }
  finishRoot(epoch, revision) {
    if (this.epoch === epoch && !this.sawStamp && revision?.[0] === 'root') {
      this.observe(revision);
      this.lastRevisionSuccess = this.clock.now;
    }
  }
  async poll() {
    if (!this.active) return;
    const interval = this.retryRequested || this.resumePending ? RESUME :
      this.saving ? Math.max(HEAD, 60) : HEAD;
    if (this.lastHead !== null && this.clock.now - this.lastHead < interval) return;
    const epoch = this.epoch;
    const allowFallback = !this.sawStamp;
    this.lastHead = this.clock.now;
    this.retryRequested = false;
    this.resumePending = false;
    const response = await this.transport.head();
    const connected = response.ok === true;
    const missing = response.stamp === undefined;
    const revision = connected ? asStamp(response.stamp) : null;
    if (this.epoch === epoch) {
      this.health = this.active ? (connected ? 'Connected' : 'Unreachable') : 'Unknown';
      if (revision) {
        this.observe(revision);
        this.lastRevisionSuccess = this.clock.now;
      }
      if (this.active) this.publish(); // immediate HEAD evidence before optional GET
    }
    if (connected && missing && allowFallback && this.active && this.beginRoot(epoch)) {
      const result = await this.transport.root();
      if (result) this.finishRoot(epoch, result);
    }
    // Next Rust worker loop publishes any independently observed revision.
    this.publish();
  }
}

const make = () => {
  const events = [];
  const clock = new Clock();
  const transport = new Transport(events);
  const monitor = new MonitorContract(clock, transport, events);
  return { events, clock, transport, monitor };
};
const stampA = 'a'.repeat(64);
const stampB = 'b'.repeat(64);
const tick = () => new Promise(resolve => queueMicrotask(resolve));

test('contract constants and source gates match the exact staged monitor', () => {
  assert.equal(HEAD, 30);
  assert.equal(ROOT, 60);
  assert.equal(RESUME, 5);
  assert.match(rs, /if site\.epoch != epoch \{ return None; \}/);
  assert.match(rs, /if missing_stamp && allow_fallback && still_foreground\(\)/);
  assert.match(rs, /on_health\(ProbeResult[\s\S]*?root_revision\(client, service\)/);
  assert.match(rs, /if self\.epoch == epoch && !self\.saw_stamp && matches!\(&revision, Revision::Root\(_\)\)/);
  assert.match(rs, /last_root_poll\.is_some_and\(\|last\| now\.saturating_duration_since\(last\) < LEGACY_ROOT_INTERVAL\)/);
});

test('confirmed HEAD publishes Connected before a delayed legacy root finishes', async () => {
  const { events, transport, monitor } = make();
  const head = deferred(), root = deferred();
  transport.heads.push(head.promise);
  transport.roots.push(root.promise);
  let completed = false;
  const pending = monitor.poll().then(() => { completed = true; });
  await tick();
  assert.equal(monitor.publications.length, 0);
  head.resolve({ ok: true });
  await tick();
  await tick();
  assert.equal(completed, false);
  assert.deepEqual(events, ['head-start', 'status:Connected:false', 'root-start']);
  // A failed or indefinitely delayed fallback is not a loss of HEAD health.
  root.resolve(null);
  await pending;
  assert.equal(monitor.status().reachability, 'Connected');
  assert.equal(monitor.lastRevisionSuccess, null);
});

test('unreachable HEAD reports Offline evidence only, no root fallback', async () => {
  const { transport, monitor } = make();
  transport.heads.push({ ok: false });
  await monitor.poll();
  assert.deepEqual(transport.calls, ['HEAD']);
  assert.equal(monitor.status().reachability, 'Unreachable');
  assert.equal(monitor.lastRevisionSuccess, null);
});

test('legacy revision cadence independent from health Retry and resume', async () => {
  const { clock, transport, monitor } = make();
  transport.heads.push({ ok: true }, { ok: true }, { ok: true }, { ok: true });
  transport.roots.push(asRoot('first'), asRoot('second'));
  await monitor.poll(); // t=0 HEAD + ROOT
  clock.at(5); monitor.retry(); await monitor.poll(); // HEAD only
  clock.at(35); await monitor.poll(); // HEAD only
  clock.at(65); await monitor.poll(); // HEAD + ROOT
  assert.deepEqual(transport.calls, ['HEAD','ROOT','HEAD','HEAD','HEAD','ROOT']);
  assert.deepEqual(monitor.observed, asRoot('second'));
  assert.equal(monitor.pending(), true);
  assert.equal(monitor.lastRevisionSuccess, 65);
});

test('brief hide/resume cannot bypass the five-second HEAD floor or legacy cooldown', async () => {
  const { clock, transport, monitor } = make();
  transport.heads.push({ok:true}, {ok:true});
  transport.roots.push(asRoot('baseline'));
  await monitor.poll();
  clock.at(1); monitor.setActive(false); await monitor.poll();
  monitor.setActive(true); await monitor.poll();
  assert.deepEqual(transport.calls, ['HEAD', 'ROOT']);
  clock.at(5); await monitor.poll();
  assert.deepEqual(transport.calls, ['HEAD', 'ROOT', 'HEAD']);
  assert.equal(monitor.status().reachability, 'Connected');
});

test('valid or malformed health stamp does not trigger legacy root GET', async () => {
  const { clock, transport, monitor } = make();
  transport.heads.push({ ok: true, stamp: 'invalid' }, { ok: true, stamp: stampA },
    { ok: true }, { ok: true, stamp: stampB });
  await monitor.poll();
  assert.equal(monitor.lastRevisionSuccess, null);
  clock.at(30); await monitor.poll();
  clock.at(60); await monitor.poll(); // previously valid stamp -> no fallback when absent
  clock.at(90); await monitor.poll();
  assert.deepEqual(transport.calls, ['HEAD','HEAD','HEAD','HEAD']);
  assert.equal(monitor.pending(), true);
  assert.deepEqual(monitor.observed, ['stamp', stampB]);
});

test('refresh while HEAD is in flight fences stale health and root attempt', async () => {
  const { transport, monitor } = make();
  const head = deferred();
  transport.heads.push(head.promise);
  const p = monitor.poll();
  monitor.markRefreshed();
  head.resolve({ ok: true });
  await p;
  assert.deepEqual(transport.calls, ['HEAD']);
  assert.equal(monitor.status().reachability, 'Unknown');
  assert.equal(monitor.lastRevisionSuccess, null);
});

test('refresh while legacy GET is in flight rejects stale revision, not verified HEAD', async () => {
  const { clock, transport, monitor } = make();
  const root = deferred();
  transport.heads.push({ ok:true }, {ok:true});
  transport.roots.push(asRoot('old-root'), root.promise);
  await monitor.poll();
  clock.at(60);
  const p = monitor.poll();
  await tick();
  await tick();
  assert.equal(transport.calls.at(-1), 'ROOT');
  monitor.markRefreshed();
  root.resolve(asRoot('stale-root'));
  await p;
  assert.deepEqual(monitor.observed, asRoot('old-root'));
  assert.equal(monitor.pending(), false);
  assert.equal(monitor.lastRevisionSuccess, 0);
  assert.equal(monitor.status().reachability, 'Connected');
});

test('hide during HEAD suppresses fresh connected publication and fallback', async () => {
  const { transport, monitor } = make();
  const head = deferred();
  transport.heads.push(head.promise);
  const p = monitor.poll();
  monitor.setActive(false);
  head.resolve({ok:true});
  await p;
  assert.deepEqual(transport.calls, ['HEAD']);
  assert.equal(monitor.status().reachability, 'Paused');
  assert.equal(monitor.publications.some(p => p.reachability === 'Connected'), false);
  await monitor.poll();
  assert.equal(transport.calls.length, 1);
});

test('hide during root preserves independently observed revision, not current health', async () => {
  const { transport, monitor } = make();
  const root = deferred();
  transport.heads.push({ok:true});
  transport.roots.push(root.promise);
  const p = monitor.poll();
  await tick(); await tick();
  assert.equal(transport.calls.at(-1), 'ROOT');
  monitor.setActive(false);
  root.resolve(asRoot('observed'));
  await p;
  assert.equal(monitor.status().reachability, 'Paused');
  assert.deepEqual(monitor.observed, asRoot('observed'));
  assert.equal(monitor.health, 'Unknown');
});

test('first authoritative stamp keeps preexisting pending root change but not a fake update', async () => {
  const { clock, transport, monitor } = make();
  transport.heads.push({ok:true}, {ok:true}, {ok:true,stamp:stampA});
  transport.roots.push(asRoot('old'), asRoot('new'));
  await monitor.poll();
  clock.at(60); await monitor.poll();
  assert.equal(monitor.pending(), true);
  clock.at(90); await monitor.poll();
  assert.equal(monitor.sawStamp, true);
  assert.equal(monitor.fallbackPending, true);
  assert.deepEqual(monitor.current, ['stamp', stampA]);
  assert.equal(monitor.pending(), true);
  monitor.markRefreshed();
  assert.equal(monitor.pending(), false);

  const second = make();
  second.transport.heads.push({ok:true}, {ok:true,stamp:stampA});
  second.transport.roots.push(asRoot('old'));
  await second.monitor.poll();
  second.clock.at(30); await second.monitor.poll();
  assert.equal(second.monitor.pending(), false);
});
