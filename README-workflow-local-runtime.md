# Bundled desktop Workflow entry

This entry is separate from the existing browser site and the earlier inert pinned website-resource preview. It uses the exact already bundled transparent Pidailey mark and Google Sans Latin font. The renderer has no remote requests, credential inputs, storage of sessions, dynamic command names, or browser navigation. It is **not** authentication authority.

Native integration must load exactly `frontend/workflow-local.html` in the dedicated `local-workspace` WebView label and restrict the twenty-nine commands to the exact installed application origin/route and label. Do not grant these capabilities to the remote Workflow/Console preview. The app CSP must allow self script modules and the exact documented Tauri-local IPC transport origin only. The page's meta CSP additionally denies remote asset/network/form/frame/object access. No embedded website resources are shipped.

## Native contract

All operations use the fixed `window.__TAURI_INTERNALS__.invoke(command, args)` interface. No authority supplied by renderer; native state is rechecked at every command. Client UI validation is for usability only.

- `local_workspace_state({})` returns a JSON object:
  - `authenticated: boolean`, `workspaceAccess: boolean` for verified account, `authPending?: boolean`.
  - pending: `pairingCode?: string`, `expiresIn?: integer` 1–600 seconds. These are non-secret display-only pairing metadata, not a session token.
  - authenticated: `account: {displayName, role, status}` (status pending/approved; role exact Full access, Read only, No access), `sessionGeneration` non-secret positive safe integer, `freshForSeconds` integer 1–60, `localAvailable: boolean`, `canCreate: boolean`, `cliAvailable: boolean`, `mcpAvailable: boolean`, `serverStatus?: "online"|"offline"|"unknown"`, `runs: []` when local available. A new session generation must be supplied on verified account/session replacement.
  - run: `{scope:"local_only",mode:"local",runId, graph, runType, title, status, runInstance, revision, canDelete}`; `runType` is original/reference; `runInstance` opaque stable run instance and `revision` safe integer. UI withholds delete unless both exact identity and explicit `canDelete:true` are supplied. Any inconsistent local rows disable the local list without granting authority. Verified pending/none accounts are shown an access-gated account screen with sign-out and refresh; Read only cannot create/delete, Full access still requires native explicit authorization.
- `native_server_runs({})` returns: {schema:1,mode:"server",pipeline:"video",runs:[{run_id,graph,revision,steps:[{id,state,agent}]}],freshness:{observed_at,stale}}`. Exact projected native graph/stage order, nullable positive revision and nullable canonical agent; nullable fields are labelled unavailable/unassigned rather than synthesized. RFC3339 offset timestamps accepted as native supplies. No raw server records or user-supplied authority. Displayed read-only with freshness, no local actions and no silent fallback. Invoked only when authenticated user opens/selects Server Video or explicitly refreshes that view while visible; not on Local/default state reads. Snapshot discarded on mode/framework/session switch; active server command failure scrubs prior auth/local disclosure and exposes refresh/revoke only.
- `native_login({})` initiates approved browser authentication via native code. Returns pending `{pairingCode,expiresIn}`. Visible app displays compare-and-approve code only, polls state at most every five seconds and at most 120 times while pending and visible; no background polling. Native must validate/expire actual pairing independent of JS timer.
- `native_logout({})` revokes the verified native session using the native flow; app scrubs DOM, pending code and cached projections and refreshes state, never retaining the prior account projection.
- `local_create_run({request:{runId,graph,runType,title,agents,topic,referenceUrl}})`: explicit immutable local graph, type, lowercase agent per actual stage ID, nullable topic/reference. Short V7 allows Original or Reference; Video V8 distinct topic/reference routes; Clip V9 Reference only, Muse first, independent final reviewer. Local ID must be local-prefix and meet native constraints. No automatic dispatch, no remote submission or publishing. App confirms creation only after authoritative readback for same session, exact graph/run ID and run type.
- `local_delete_run({request:{runId,graph,runInstance,expectedRevision}})`: explicit confirmation, exact current revision and instance. Native must verify creator identity and active state in an atomic operation. App refuses stale local state and re-reads after native completion, no blind retry.

- `native_settings({})` opens the nonsecret bundled Settings panel from the exact visible native window. No identity, command or privileged action is accepted.
- `native_cli({})`: starts the fixed local SDK terminal only via a native, authorized OS-local launch. Renderer sends no argument, shell, path, environment, token or credential; button hidden unless verified authenticated local workspace and native `cliAvailable:true`.

## Optional Local MCP pairing

Visible approved Local workspace only, when native `mcpAvailable:true`. Linux read-only metadata; no external agent execution, file reads, uploads or remote/server actions. While the one-shot listener is waiting (not once a peer connects), the UI exposes a fixed copyable command for a safe POSIX socket path, or JSON client configuration when shell quoting would otherwise be needed; never executes the command or sends socket path, token, executable or arbitrary shell data to any native operation.

- `native_mcp_status({})`: explicit dialog open or Refresh; bounded 4s visible polling only while dialog open and state waiting/approve; no active/background polling.
- `native_mcp_start({})`: only explicit Start pairing click. Returns validated `{phase,attemptId,socketPath?,peer?,expiresIn?,decisionPending?}`. Waiting ≤90 seconds, approve ≤30 seconds, active ≤900 seconds; ended allows absent/null attempt ID. Native expiry is authoritative.
- `native_mcp_decide({request:{attemptId,approve}})`: exact attempt ID and boolean, explicit button only after both kernel-observed peer and parent executable/PID values displayed. UI suppresses duplicate decisions while native verification is pending; native must independently enforce single-use and exact peer identity. Never auto-approved.
- `native_mcp_cancel({})`: explicit Stop pairing/Disconnect.

Authentication invalidation, session generation change, local-mode exit and availability loss scrub pairing command/path/peer presentation. Native independently cancels the broker on revocation/logout or identity change, regardless of renderer visibility or lifecycle. Closing the UI alone does not claim to disconnect; native bounded expiry or explicit stop governs broker lifetime.

## Coverage / limitations

The model metadata is projected from verified source hashes workflow.json SHA256 `12ef31b75d5d58410d82b4f56102d4a9f6b19e650e35bf00917fef4960d95d09` and catalog.json SHA256 `a5e62a0d5e77e1e24613d34bf82693050478af23d6293d6d828abd11dca158a3`. Video remains default. All 15 exact additional catalog frameworks remain discoverable; those without native execution are explicitly marked unavailable by selected view, not fabricated. Server read-only metadata exists only for Video coverage. No actual upload, agent execution or server mutation is activated here. Verified account display expires locally after the native freshness budget; foreground return triggers at most one throttled visible revalidation (no periodic auth network polling). Hidden windows make no renderer requests. Server status is a drawn non-emoji indicator only inside verified approved workspace. If runtime/auth or platform support is unavailable, local run operations are disabled. No Linux/Windows/macOS support claim follows from these JS tests.

Run `node --test tests/workflow-local-*.test.mjs`. Tests exercise model and shipped entrypoint using an isolated DOM/IPC fixture (including real JS event handling, explicit stale delete rejection, auth pairing, server-mode no-fallback and authoritative readback). They do **not** establish physical native WebView display, real accounts or production sign-in. Actual Chromium was unavailable in the development environment (installed launcher lacked executable); native target visual/device QA remains required.

### Optional saved session

The bundled view offers **Resume saved session** only when the verified native
state reports a durable saved session on a supported OS. No session is restored
automatically. Authenticated account views can opt in with **Remember this
device** or remove saved persistence using **Forget saved session**; unapproved
accounts do not acquire access by opting in. Controls are omitted when native
storage support is not confirmed. Sign out remains independently available.
The renderer never receives or stores credentials, chooses an account for a
saved session, or instructs native storage where to write. The three fixed
no-argument commands (`native_session_resume`, `native_session_remember`,
`native_session_forget`) are invoked only on explicit visible user action and
followed by a native workspace-state readback. Native vault and server account
verification remain authoritative. No hidden or background vault polling.

### Local human review and assigned agent pairing

Full-access owner run rows expose review and agent-pair controls only
from exact native action projections. A review selects immutable run
instance/revision/stage/attempt, then reads the native bounded artifact
manifest. The renderer checks the exact echo, local-only scope, metadata
integrity, approval flags, and decision-specific gates. Each approval or
rejection requires explicit confirmation, including separate required gate
checkboxes for approval. The result must return the exact next-revision
receipt and appear in the subsequent native state readback before the UI
says it was confirmed. This is local metadata review, not content inspection
or authorization to publish. No file paths/content, owner credentials or
server authority are revealed. Hidden/session changes scrub the dialog and
any late results cannot reopen it.

Assigned agent MCP is separate from read-only MCP. It requires explicit
Full-access native owner action projection and Linux capability. Preparing
an assigned stage displays the exact run/stage/attempt/agent and scope;
a separate affirmative scope confirmation is required before native starts a
listener. The external client's peer and parent process identity then require
another explicit approval. Only a fixed copyable companion configuration is
displayed; the renderer never executes commands or receives grant secrets.
Pending pairing status is bounded and visible-dialog-only. Active status
requires explicit refresh; returning to the view never approves anything.
Closing/hiding scrubs display; native owns cancellation and revocation.

### Generic Server framework lists (future native capability)

The 15 pinned generic catalog frameworks stay separate from local execution
and the established Video Server view. Only a verified approved native
workspace reporting the exact `serverFrameworkListAvailable: true` capability
can request a generic list. Selecting a generic framework in Server mode or
explicitly refreshing it invokes the fixed typed
`native_server_framework_runs({pipeline})` operation, never a general HTTP
route. The bounded response must match the selected exact framework, fresh
server observation and explicit `detail_available: false`; only unique run
IDs are displayed. No stage counts, statuses, creators, action controls or
run detail are invented. Local mode, hidden state, disabled capability,
stale/mismatched replies and account changes never yield a cloud fallback
or background generic polling. Backend activation is separately gated and
must remain off until the paired endpoint is deployed and verified.

### Explicit rejected-stage retry (future native capability)

A local retry is displayed only when the verified native Full-access workspace
reports `retryAvailable: true` and the exact owner run row supplies a
bounded `retryActions` projection for the rejected stage. The renderer
selects the immutable run instance, graph, revision, stage and attempt; the
confirmation view clearly names the new attempt and retained prior evidence.
An explicit checked confirmation is required before invoking the one fixed
`local_retry_rejected` command. A next-revision/next-attempt receipt asserting
retained artifacts and a matching authoritative native readback with the old
retry action removed are both required before reporting success. If a stage
projection is present, the new assigned attempt must also match. Rejected
or uncertain native replies are never automatically retried; stale scope,
hidden view, permission change or account generation changes close and scrub
the dialog. The new attempt has no automatic agent dispatch, approval or
publication; Server and generic Server lists never show this local action.

### Temporary Local SDK write mode (future native consent capability)

The normal terminal icon always invokes the existing read-only Local SDK.
A separate **Write SDK…** action is displayed only for a verified Full-access
Local Video workspace reporting the exact native `cliWriteAvailable: true`
capability (Linux implementation requires fresh verified Full authority, separate native GTK consent, bundled receiver and typed confirmation; Windows/macOS writable mode remains unavailable).
A click invokes only the fixed no-argument
`native_cli_write_request({})` command. It passes no renderer-supplied
approval, credentials, account, permission, path or command text. The native
OS consent modal and authenticated child handshake are authoritative; declining
opens no write session. The UI distinguishes exact native opened/declined
responses, refreshes authoritative workspace state before reporting success,
and suppresses duplicate pending requests. Hidden or changed accounts never
display late results or initiate hidden readback. Server and unsupported
framework views do not offer write mode. No automatic launch, retry, Server
fallback, privilege escalation or native release activation is performed.

### Explicit reviewed Server create/delete (future capability)

A verified Full account must receive exact native
`serverLifecycleAvailable: true` and a fresh selected Server list before any
lifecycle review is offered. Local creation remains a separate action and
cannot fall back to Server. The supported creation intake uses five pinned
Video format/type variants and the exact 15 generic catalog definitions
(public-safe objective and input fields, default Builder definition). The
user explicitly checks public-safe draft inputs before the fixed native
prepare command. Saved styles and arbitrary custom definitions are not
offered in this initial typed contract.

A listed run for which Full access and lifecycle capability are present has
only a **Review deletion** eligibility lookup at first. It is not a claim
of ownership or deletion authority. The final Delete control appears only
after native verifies exact creator/account receipt, immutable instance,
revision and source head and returns the bounded, matching review.
Both create and delete render the exact sanitized intent, full reviewed
source head, revision and instance, show the consequences, require explicit
confirmation and exact typed canonical quote (`Create pipeline/run` or
`Delete pipeline/run`). The renderer receives only a short-lived opaque
local review ID, never authority, HMAC, token, account ID, provider path,
or general HTTP capability. Native is authoritative.

Confirmation is one use; the UI never resends it automatically. Exact
sanitized committed receipt and visible selected list readback are both
required to announce creation/deletion. Managed-storage pending results
are reported separately, never as completed setup/cleanup, and no agent is
dispatched. An uncertain outcome blocks further lifecycle review until
a fresh user request. Visible explicit Close/Cancel discards the native
local review; hidden or session/selection changes scrub all intent and
quote fields without hidden requests. Review expiry only updates the local
countdown. No background lifecycle polling, mutation fallback, automatic
confirmation, publication or production activation is added by this overlay.

### Windows Local MCP transport (future, release-gated)

Both read-only Local MCP and assigned-agent Local MCP can display the
future Windows transport only if native verified workspace state explicitly
reports `mcpTransport: "windows_pipe"` and the respective capability
boolean. A Windows device, an installed companion, or Local runtime alone
does not enable it. Waiting/peer/active native snapshots must match the
same exact Windows platform and named-pipe transport. The only accepted
pipe spelling is the fixed local `\\.\pipe\Pidailey.MCP.` namespace plus
32 lowercase hexadecimal characters. Remote UNC paths, other namespaces,
additional arguments, malformed suffixes and mixed Unix socket fields are
rejected. The renderer displays only JSON configuration for the fixed
companion `pidailey-local-mcp` or `pidailey-local-agent-mcp` with
`["--pipe", pipeName]`; it never searches, executes or opens a pipe.
Once a peer is present, the copyable connection configuration is removed.
Windows executable and parent paths must be actual local absolute display
identities, and all existing explicit scope/peer approvals remain required.
A mismatched transport or verified account/capability change scrubs the
dialog. Pending visible-only status checks remain bounded; active status
is not polled and a known Windows expiry only changes local presentation.
Linux Unix-socket configuration remains unchanged, including compatibility
with the legacy native Linux capability projection. Production Windows MCP
availability must remain disabled until the native target test and signed
release companion binary pin are verified; these UI tests do not activate it.

### Interrupted local database

A local database interrupted while SQLite is writing may retain its rollback
journal. If the guarded read-only open reports SQLite's recovery-required
condition, Pidailey displays that the selected local database needs recovery.
Local actions remain unavailable; the database and journal are preserved.
There is no automatic recovery, writable retry, journal disposal, or change to
server mode. A previously verified account binding must be established before
any future repair workflow can write the selected database. The current
release does not claim to recover or migrate an interrupted database.

## Session lifetime (0.1.3)

TLS exchange and session responses must retain their strict schemas, canonical bearer/account, exact server epoch expiry and bounded TTL. A successful reply establishes a monotonic deadline measured from before the request; rechecks can only shorten it. The server-clock estimate from that deadline drives native Server review and metadata validation; physical device time is never compared to server time for authentication or resumption. A local child receives a device-relative expiry projected from the remaining verified monotonic lifetime; a material projection change bumps session generation before handing new authority to a child. Existing grants still require live native verification and exact generation. A saved vault record is structurally read only for explicit live server verification; expired or invalid server grants still fail closed. Safe fixed authentication errors are shown instead of silently returning to generic sign-in.
