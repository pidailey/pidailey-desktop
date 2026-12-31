# Deployment monitor latency and legacy request reduction

Reviewed baseline: `pidailey/pidailey-desktop` commit
`e5b6ca7fc0257b34a2f9a701bb5abaa65235f36c`; exact `updates.rs` Git blob
`a4f73a22f8d71b335cac2a70f7b8dec7bb52208b`.
Only updates.rs and this new static regression test/documentation are changed.

## Source findings

- Existing single blocking reqwest Client on a background worker, TLS
  pooling, fixed owned HTTPS hosts, no redirects/cookies/auth, bounded 5s
  request timeout. Startup main WebView immediately begins loading behind
  static splash; startup tray starts local idle view, performs no remote
  page navigation until activated. Explicit show/hide retains the document,
  no refresh except explicit action. Focus/resize/navigation wake worker;
  existing per-service interval (30s healthy / 60s resource saving / 5s
  resume minimum, failure backoff) controls request cadence. No health
  polling when hidden or unfocused.
- A missing health release stamp currently causes a second sequential public
  GET of the root document on every poll. HEAD reachability is not published
  until that GET returns/fails (potentially another 5s, independent from HEAD
  timeout). Source inspection: `pidailey/workflow` commit f807ab28235b03962339281937a0498634525c11,
  Portal index.js e2a25cad... and Console index.js e78c1480... have static
  /healthz responses without explicit x-pidailey-ui-revision header as checked;
  Portal root GET invokes visitPage analytics. Actual live response headers
  may differ if deployment modifies them. Do not infer authenticated API,
  provider, database readiness or Create Run latency from public health.

## Narrow fix

After real bounded HEAD result, immediately record health plus any valid
stamp, and publish verified status outside the monitor state mutex while still
foreground and on same service. Only then consider optional legacy GET for
missing stamp, with independent per-origin 60s minimum between attempts, current
epoch and foreground recheck. Malformed or previously valid stamp does not
trigger fallback; valid stamp still observes revisions at existing HEAD cadence.
Explicit Retry continues to check health without bypassing fallback cadence.
Legacy GET result can update revision time/pending state only, never overwrite
reachability. Existing resource-saving, background pause, stale-result and
manual refresh acknowledgement semantics retained. The request Client is
unchanged and reused; no new network dependency or additional endpoints.

Illustrative steady state (healthy, visible, old server without stamp): in
10 minutes, 20 HEAD + 20 root GET becomes 20 HEAD + 10 root GET (25% fewer
requests in this monitor, 50% fewer root samples). This is derived cadence,
not production traffic measurement. Legacy-only revision detection may take
up to roughly one minute instead of 30s plus network time; a deterministically
content-bound release header on actual deployed backend health endpoint
eliminates GET entirely and preserves normal HEAD revision cadence. Separate
backend change requires reviewed deployment. User-initiated website/API action
latency is not measured by the monitor.

Cloud path timing reported by parent from actual same URL observations:
first TLS 1.775s / total 1.895s, immediately reused connection total 0.042s /
TTFB 0.036s and zero new connections. Specific cloud route only; no target
Windows/mobile device benchmark or app UI improvement percentage claimed.

## Validation

- 4/4 focused source-level Node tests including deterministic cadence arithmetic.
- Exact existing `tests/config.test.mjs` deployment checks test (1/1) passed
  against candidate and exact baseline Cargos/config/package metadata.
- Two pure Rust tests added for independent cooldown and stale/valid stamp
  fencing. Rust toolchain not available in the execution environment;
  actual Rust compilation/native timing and authenticated end-to-end device
  tests remain pending. No remote writes, release or deployment.
