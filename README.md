# Pidailey Desktop

A native, installable Tauri desktop window for [Pidailey Workflow](https://workflow.pidailey.workers.dev/) and [Pidailey Console](https://console.pidailey.workers.dev/), created by Subhajit Maji.

Ordinary launch displays the existing Workflow and Console websites through the platform's own WebView (WebView2 on Windows, WKWebView on macOS and WebKitGTK on Linux). Website authentication and permissions remain server-controlled. The separate bundled Local workspace opens from Desktop tools or with the exact `--local-workspace-preview` switch. Its signed-out interface loads offline; real account verification and Server actions require the live backend. This app does not deploy either website or activate an app-only cutover.

## Native launch screen

A local, branded startup window shows the transparent Pidailey brand mark on OLED black and a smoothly animated yellow loading bar. It is bundled with the installer and opens without needing a network request. The last selected canonical Workflow or Console root loads concurrently; no private run URL is persisted. The launch screen retires as soon as the first allowed page finishes loading and native setup is ready, with a 12-second maximum wait before revealing the main window if the connection is slow. No fixed minimum duration, fake percentage, WebView bridge, or extra status requests are added. Reduced-motion settings suppress the animations. Website sections retain their own live styling and navigation.

## Live website updates

Opening or manually refreshing a workspace loads the live website; website data continues to update according to its own normal UI logic. The desktop app checks actual live deployment evidence while the workspace is visible and focused, and stops unnecessary background checks while hidden or minimized. It never treats a GitHub push alone as proof of deployment. When a new web UI revision is detected, it offers a refresh instead of interrupting an active workflow. A missed or failed check never replaces the current loaded page with an error.

The preferred check reads only the public `/healthz` response header `X-Pidailey-UI-Revision`, when supplied by the website. Until that header is deployed, root-page fingerprints are a best-effort fallback: Workflow has versioned frontend assets, but Console's unauthenticated root fingerprint cannot reliably detect all changes inside the authenticated desktop view. The refresh menu always works independently. Fully deployed header support is an additive website change, not an installer prerequisite.

The native binary is not silently replaced by a website deployment. An offline verification tool supports pinned trust, signed metadata and exact artifact bytes. Current embedded trust is disabled, both pins are unset, and the app has no executable updater backend; signing, verified stable artifacts and native installation QA are prerequisites. See [native update trust](native-updates/README.md). The current unsigned preview is never automatically executed.

## Tray and resource use

The native system tray, where supported by the operating system, provides quick actions to reopen a workspace, refresh the visible website and explicitly quit the app. The small green, red, or gray dot represents the last checked public site reachability (green: reachable; red: unreachable; gray: not checked or stale). It is not evidence of authentication, database health, workflow activity, provider permissions or completed production work.

Supported tray mode allows hiding the window instead of closing the process. Hidden/minimized windows do not perform desktop background revision/status polling, and the result is marked unknown until the visible workspace is checked again. Native show and focus events wake checks immediately; the hidden fallback verifies only local window state every 60 seconds to reduce unnecessary idle wakeups. The embedded website's own resource behavior remains under the website's control. Keeping the application resident in the tray may still occupy memory; choose **Quit Pidailey** to exit the process. Some Linux desktops do not provide a usable system tray, so normal window closing remains available there.

## Native notifications (v0.1.1)

The desktop preview can receive private, generic OS notifications for verified workflow stage completion, run completion, agent handoff, approval and blocked work once the matching notification API is deployed on Workflow. This is an opt-in feature, not automatic permission escalation. The native build by itself cannot provide notifications from an older website deployment.

1. Open the Pidailey window or tray menu and select **Enable notifications…**.
2. Read the temporary pairing code from the native menu. Select **Open Workflow for pairing** to open Workflow, sign in normally, and choose **Link Pidailey Desktop** in the Notifications panel. Approve only a code shown by your own desktop app.
3. When the desktop menu says **Notifications — On**, keep Pidailey running (including in the tray). Choose **Disable notifications** to disconnect.

The separate notification-only grant never grants access to run data, operating actions or provider credentials. It is tied to the authorized account and current web session; expiration, logout or access changes require pairing again. It is memory-only by default. **Pair and remember securely** is an explicit opt-in to the operating system credential vault; only the scoped device bearer, cursor, and expiry are stored in the vault, not browser authentication, passwords or event history. **Resume saved pairing** is a separate explicit native action; no silent resume on startup. **Forget saved device** revokes and removes the saved checkpoint best-effort, and local resume is denied before deletion where durable storage is available. A locked/unavailable vault fails closed. Native banners contain generic descriptions, not run names, email addresses or private artifact links. Windows supports a fixed Open Workflow toast action while the current grant is valid; other desktop platforms use the local center/tray action. The app cannot resolve a generic event to an exact private run with the current website protocol. Your operating system may suppress banners; native dispatch is not proof they were seen.

A paired client performs one small notification-only check every two minutes after activity, backing off to five minutes while idle or on errors. It does not fetch dashboards, provider metrics or resources when hidden. Pairing is a brief five-second check only while explicitly requested, and disabling notifications stops background checks. A final best-effort revoke is sent on explicit disable; exiting removes the in-memory credential. A remembered device may be explicitly resumed only while its original authorized grant remains valid. Disabling the active memory-only session does not erase a separately saved device; use Forget saved device. Process exit can interrupt asynchronous revocation, and server expiration remains authoritative. Actual Windows, macOS and Linux notification display remains subject to installed-app and OS notification settings.

## Desktop tools and local settings

The new Windows 11 custom OLED title bar uses native drawing for its P icon, SDK terminal button and circular public-server status next to system caption controls. Other platforms keep native window-manager decorations. The Windows shell has a safe native-frame fallback; visual, Snap, accessibility, mixed-DPI and actual OS behavior require interactive verification.

Open **Desktop tools** in the native menu or tray for one local settings panel, SDK manager, generic notification center, connection diagnostics, command palette, Downloads and About. The panel exists only on demand, not as a second resident workspace. Settings never give either remote website native commands. Window restoration stores only bounded geometry and a canonical site enum. Resource-saving mode reduces foreground health-check cadence; when the server is unreachable, diagnostics offer a health retry without replacing an existing remote page. A one-time local diagnostic panel can appear when the initial canonical document never finishes and the public server check fails.

Startup registration is off until an explicit local action, uses only the current user's recognized native registration, and takes effect on a future login subject to the OS startup policy. With a recoverable tray the hidden launch loads an inert packaged page until the user activates the workspace; unsupported tray environments fall back to a visible root. Native OS IPC normally reuses the existing process, but degraded Linux D-Bus/macOS local socket or Windows forwarding conditions can prevent that. The fixed native routes are `pidailey://workflow` and `pidailey://console`; installer association and native delivery must be tested, not inferred from a compile.

The SDK manager detects an installed local executable and only checks the installed version or public PyPI metadata when explicitly requested. Nothing automatically installs the SDK. Native file inputs retain the WebView's operating-system picker. Downloads require a one-time native approval valid for 90 seconds for the currently open trusted site; the app tracks requested/completed/blocked states without storing URLs or paths. The underlying WebView does not expose reliable byte progress or cancel-after-start to this shell. Use the regular browser when a transfer cannot be confirmed.

Feedback opens a public issue draft without submitting or attaching private diagnostics.

Run the optional [desktop enhancement acceptance matrix](tests/README-desktop-enhancements.md) for device, signing, installer and backend checks. The optional process-tree benchmark `python scripts/measure-desktop.py --pid <PID> --state visible-idle --seconds 30` must be run on an installed target app to measure resource use; do not infer device performance from source or CI.

## Authentication and privacy

Workflow and Console retain their separate existing web sessions. The app does not read or store provider credentials, share authentication between sites, inject a privileged native bridge into either site, or give the remote page native system privileges. Optional desktop pairing uses a dedicated scoped grant on the existing Workflow service, not the web session itself. Opening an external link in the system browser does not transfer the desktop session automatically.

Some providers (including Google) reject OAuth inside embedded browsers. Start provider account linking from the regular system browser, and use the site's normal authentication there. Do not transfer an OAuth callback URL, authorization code, or token from the desktop window into the browser. The desktop app is not a new OAuth client.

## Installers

Use versioned, checksum-verified prerelease installers from [Pidailey Desktop releases](https://github.com/pidailey/pidailey-desktop/releases) when available. Temporary build artifacts also remain available in the matching **Build Pidailey desktop installers** run in GitHub Actions:

| Platform | Installer |
|---|---|
| Windows x64 | NSIS `-setup.exe` |
| macOS Apple silicon | `.dmg` ARM64 |
| macOS Intel | `.dmg` x64 |
| Linux x64 | `.deb` or `.AppImage` |

Each output includes `SHA256SUMS.txt`. Verify the downloaded installer against that file before use. The initial Windows installer is unsigned; Windows may display reputation/smart-screen warnings. The macOS builds are ad-hoc signed, not Apple-notarized; normal macOS security policy may prevent installation. Do not disable platform security to install an unverified binary. Production signing and notarization are deliberately separate from this no-paid-signing build.

## Microsoft Store
The separate [Store packaging preparation](store/README.md) describes a manual
unsigned MSIX candidate workflow. Store submission is deferred. Nothing in this
repository provides a signing certificate or submits an app to Microsoft.
The existing GitHub installers remain unsigned previews.

## Build on a supported computer

Prerequisites: [Tauri 2 platform dependencies](https://v2.tauri.app/start/prerequisites/), Node 22, Rust 1.101.0 (toolchain pinned in CI). From this directory:

```sh
npm ci
npm test
cargo test --locked --manifest-path src-tauri/Cargo.toml
npm run build
```

For a specific host-native package use:

```sh
# Linux
npm run build -- --bundles deb,appimage -- --locked
# Windows
npm run build -- --bundles nsis -- --locked
# macOS
npm run build -- --bundles dmg -- --locked
```

Do not use the website repository's deployment workflows for this app. The dedicated build workflow runs only by manual dispatch, uses read-only repository permissions, pins actions and dependencies, uploads temporary installer artifacts, and never creates a release, pushes code, publishes to an app store, modifies Cloudflare or needs provider secrets. Private repository CI minutes and artifact retention remain subject to the account's existing plan; check them before dispatching.

To publish a permanent public prerelease, first create the immutable lightweight version tag at the exact successful build commit using an authorized repository account. Then manually run **Publish Pidailey desktop prerelease** on the desktop project with the exact successful build run ID, full commit SHA and both successful installed-smoke run IDs for that exact build. Each smoke run emits an artifact-bound proof only after its hosted signed-out workspace installation and graceful exit pass. Both proofs must match the exact installer ZIP and checksum before publication. AppImage and macOS variants are not install-tested by these two proofs. It validates all four platform artifacts, installer checksums and the pre-existing tag target, then verifies all five installers and the checksum file after uploading them to a draft release. Only then is the prerelease made public. Existing version tags are never replaced; an interrupted draft remains unpublished for explicit review. No website deployment is triggered.

The icon is derived from the existing Pidailey brand PNG asset in the Workflow repository, with its original mark retained.


## Native workspace preview

The native **Desktop tools → Local workspace** menu opens the bundled OLED workspace, independent of the existing remote browser preview. For a completely bundled-only cold preview, quit Pidailey first and launch the installed binary with `--local-workspace-preview`; see [bundled startup preview](README-local-preview-startup.md). Ordinary launch remains unchanged. Browser-assisted sign-in uses the existing Workflow account and an explicit matching-code confirmation. The proposed native-auth Worker routes and additive migration are separate, disabled-by-default source; they must be reviewed and activated before live account sign-in is available.

This bundled preview contains the private account-bound SQLite lifecycle, typed Local and Video Server views, separately gated selected-framework Server run lists, scoped CLI handoff, optional OS-vault-backed session persistence, and explicit local human review and Linux MCP read-only or separately approved assigned-stage pairing. Generic Server lists do not provide run detail or mutation authority. The standalone preview has a native Settings/About menu. The hosted Windows native MCP transport fixtures passed, but the experimental external transport remains test-only and cannot be activated by an installed app. Linux scoped write mode requires separate native consent and typed confirmation. Windows writable SDK v2 has only a child handshake fixture, not a granted external session. The bundled Local workspace can give its verified account a read-only scoped SDK session on Linux or Windows; the ordinary remote title-bar and desktop-tools terminal launches do not transfer authentication, and standalone SDK sign-in remains independent. Saved-session resume is explicit; storing a session is opt-in and uses the platform credential vault, never plaintext app storage. The native account and grant must still be verified before restoring workspace access. Linux requires a verified system Python; Windows builds include pinned official x64 embeddable Python. Hosted native ACL, direct-child and offline installed signed-out tests passed on the prior exact build `d7059bed603ca625c7a4872a3651d4c1ed5ae364`; real account and physical device tests remain separate. macOS local executor/SDK pairing remains unavailable until its equivalent verified OS integration exists. No automatic cloud fallback or destructive artifact deletion. The existing Workflow browser and Console remain usable.

See [local workspace architecture](README-workflow-local-runtime.md), [Windows runtime packaging](README-windows-python-runtime.md), [Windows account isolation](README-windows-local-workspace.md), and [local MCP package](local-mcp/README.md). Native release signing, actual user login, installed target-device tests, updater trust, and app-only website cutover are not asserted by compilation alone.
