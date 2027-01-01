# Website integration (next normal website release)

The original revision-only patch is an optional, **not automatically applied** companion patch for the Pidailey Workflow website repository. It is intentionally not a deployment or a GitHub workflow. The current desktop app opens the live site without requiring this patch.

The patch was reviewed against the public `pidailey/workflow` main commit `f807ab28235b03962339281937a0498634525c11`. It adds a deterministic UI revision response header and focused tests without changing the health response bodies, authentication, database, provider configuration, or deployment bindings. Existing locally run Console monitor ACL and Workflow Portal regression suites passed against the patched review baseline. This does not establish that the patch has been deployed.

## Combined desktop integration for the next normal website release

Use [website-desktop-integration.patch](website-desktop-integration.patch) when
shipping the current desktop integration together: revision header, native
notification pairing/feed, browser-only OS-specific download button, and the
compact desktop-only signed-in Workflow header, and shared premium
visual and motion polish in both the browser and desktop. It
**supersedes** the standalone `website-ui-revision.patch` for this combined
release; do not apply both to the same checkout.

- Pinned review base: `pidailey/workflow` commit
  `f807ab28235b03962339281937a0498634525c11`.
- SHA-256 of the combined patch:
  `74afae0af8af9e25ca9a2351883cf84d598ff276247c498d8f4ff623710af81f`
  (28 paths; original backend, migrations, notification and browser CTA
  sections preserved. Exact Portal, Console motion and package source
  readback reviewed; the normal scheduled deployment must reconcile any drift).
- The six focused suites passed on the exact source, including existing Portal
  authentication/permissions, Console monitor and both UIs, 49 notification
  route/SQL checks and 11 browser-platform/desktop-marker checks. Notification
  route tests use a synthetic local session/grant fixture, not production users.
  The combined compact and premium motion change passed 51 focused
  controller, CSS, motion-stress and Console tests against exact applied
  source. No browser compact marker or native scroll restoration in ordinary
  browsers. Actual browser/WebView/device rendering and full website release
  CI remain required.

Re-read the latest website main and live versions before integrating. If any
source or migration numbering has changed, reconcile the patch against actual
current code, rerun the focused suites and full website release CI, and never
force old source into production. Review the included website
`docs/desktop-notifications.md` for protocol, permission and migration details.
The two additive migrations are Portal `0030_desktop_notifications.sql` and
Console `0035_desktop_notifications.sql` on the pinned baseline; verify their
current numbering and schema before applying during the approved normal
release. The plain `DESKTOP_NOTIFICATIONS_ENABLED` variable defaults off; only
enable after both migrations and both exact matching Worker versions are
verified, without changing other credentials, bindings or provider settings.
Full Access users pair through their existing authenticated Workflow
Notifications panel; role/session changes revoke access, no provider recovery
is performed by tray polling, and alerts contain no private run data.

The desktop-only Workflow workspace removes the redundant website branding
bar, retaining the existing workflow selector, bell and account controls as a
floating group. Directional viewport scrolling hides downward and reveals
upward with hysteresis; focus/open popovers stay visible, reduced motion is
respected, and the narrow drawer menu remains available. Markers are purely
cosmetic; the ordinary browser header, authentication, Console header and
permissions remain in place. Shared motion, focus, and visual refinement
are applied to both browser and desktop; optional scroll restoration remains
desktop-only. No new provider fetch, timer, polling animation, or access gate.

The download button is hidden by default and appears only on a supported
desktop web browser, not within Tauri (a purely cosmetic marker). It links to
the official public installer release page without polling the GitHub API.
The Windows Microsoft Store submission is deferred; replace/add a Store link
only after the actual listing is published and verified.

After the agreed normal release verify both public health stamps, unauthenticated
notification denial, website CTA rendering and actual authorization/device
pairing with an approved least-privilege test identity. Do not send fabricated
workflow notifications or alter live run records. Actual user OS banners need
installed-device testing.

## Standalone revision-only integration (historical alternative)

1. Check out the **then-current** website main source in a clean review workspace. Inspect any source drift; rebase and refresh the patch if needed. The historical review baseline is not a deployment target. Do not revert or deploy pending/unrelated source simply to introduce the header.
2. From the website repository root, set `PATCH` to the path of this supplied patch and check applicability:

   ```sh
   git apply --check "$PATCH"
   ```

   If the patch does not apply cleanly, reconcile it against the latest source rather than forcing it through. Re-run this check on the refreshed patch, then apply only as part of the reviewed website release:

   ```sh
   git apply "$PATCH"
   git diff --check
   node --import ./console/scripts/test-workers-runtime.mjs console/scripts/test-monitor-acl.mjs
   node --import ./console/scripts/test-workers-runtime.mjs portal/tests/test-portal.mjs
   ```

3. Run the website repository's normal release CI and deployment review. Retain all actual active provider credentials, bindings, authorization, storage, migration state, and runtime configuration. The patch contains no new runtime binding requirements or migrations. Only introduce it as part of the next normally approved website deployment. Do not schedule or upload a separate website version for it.
4. **After both website deployments are complete**, verify the canonical live public HEAD endpoints directly:

   ```sh
   curl -fsSI https://workflow.pidailey.workers.dev/healthz
   curl -fsSI https://console.pidailey.workers.dev/healthz
   ```

   Each must report HTTP 200, a cache policy containing `no-store`, and exactly one `X-Pidailey-UI-Revision` header consisting of 64 lowercase hexadecimal characters. HEAD has no response body. Repeating the check against an unchanged UI deployment must return the same value. GET responses must retain their original health bodies. This check requires no sign-in, database read, provider access, secrets, or GitHub API. Do not treat a commit or successful CI as proof of deployment.

## Desktop behavior and scope

The header represents a SHA-256 digest of the site's immutable shipped UI assets, not a current GitHub commit hash, release number, private account state, or an unshipped change. Workflow and Console have separate revisions. Backend-only changes that preserve static UI bytes do not trigger a reload; their deployed APIs are already live.

Until the header is deployed, the app can use a bounded fingerprint of the unauthenticated public entry page. This fallback is best-effort: it may not detect changes to separately loaded assets or authenticated-workspace-only changes in Console. A live valid revision header is the authoritative update detector once installed. A website UI change can be detected without replacing the desktop application binary. Keep refresh safety for in-progress user work and avoid unnecessary checking when the app is hidden or inactive.

## Desktop approval form referrer fix (2027-01-01)

The deployed Workflow Worker native auth module had a form-specific browser interoperability bug: `no-referrer` makes a non-CORS navigation POST carry `Origin: null` under the Fetch Standard. The exact same-origin guard correctly rejected it. `native-auth-approval-referrer.patch` switches only the signed-in approval form response to `strict-origin`; no attempt URL is sent in Referer, and the same-origin, cookie, pairing-code and exchange checks remain unchanged. Apply only to matching native-auth source (pre-fix module SHA-256 `adcd2bfb139f7ee48888979c011ea0768b90cf159cd188c4129cc8bcbb8c1aac`, fixed `0aa2630ca99aa32ff6c0003853443b500c418f500da07d6038d22ac6e055f726`). Workflow main may not yet contain the deployed native auth module: reconcile the actual deployed source, never overwrite production from a stale checkout. Documented patch is not itself deployment evidence.
