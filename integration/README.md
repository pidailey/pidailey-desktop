# Website revision integration (next normal website release)

This is an optional, **not automatically applied** companion patch for the Pidailey Workflow website repository. It is intentionally not a deployment or a GitHub workflow. The current desktop app opens the live site without requiring this patch.

The patch was reviewed against the public `pidailey/workflow` main commit `f807ab28235b03962339281937a0498634525c11`. It adds a deterministic UI revision response header and focused tests without changing the health response bodies, authentication, database, provider configuration, or deployment bindings. Existing locally run Console monitor ACL and Workflow Portal regression suites passed against the patched review baseline. This does not establish that the patch has been deployed.

## Integrate and verify in the next normal website release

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
