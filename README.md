# Pidailey Desktop

A native, installable Tauri desktop window for [Pidailey Workflow](https://workflow.pidailey.workers.dev/) and [Pidailey Console](https://console.pidailey.workers.dev/), created by Subhajit Maji.

This separate application does not bundle, alter or deploy either website. It uses the platform's own WebView (WebView2 on Windows, WKWebView on macOS and WebKitGTK on Linux). The interface and backend continue to be served by your existing live HTTPS websites. Website authentication, permissions, storage and publishing safeguards remain server-controlled. Internet access is required.

## Native launch screen

A local, branded startup window shows the existing rounded Pidailey app icon and a smoothly animated yellow loading bar. It is bundled with the installer and opens without needing a network request. The real Workflow window loads concurrently. The launch screen retires as soon as the first allowed page finishes loading and native setup is ready, with a 12-second maximum wait before revealing the main window if the connection is slow. No fixed minimum duration, fake percentage, WebView bridge, or extra status requests are added. Reduced-motion settings suppress the animations. Website sections retain their own live styling and navigation.

## Live website updates

Opening or manually refreshing a workspace loads the live website; website data continues to update according to its own normal UI logic. The desktop app checks actual live deployment evidence while the workspace is visible and focused, and stops unnecessary background checks while hidden or minimized. It never treats a GitHub push alone as proof of deployment. When a new web UI revision is detected, it offers a refresh instead of interrupting an active workflow. A missed or failed check never replaces the current loaded page with an error.

The preferred check reads only the public `/healthz` response header `X-Pidailey-UI-Revision`, when supplied by the website. Until that header is deployed, root-page fingerprints are a best-effort fallback: Workflow has versioned frontend assets, but Console's unauthenticated root fingerprint cannot reliably detect all changes inside the authenticated desktop view. The refresh menu always works independently. Fully deployed header support is an additive website change, not an installer prerequisite.

The native binary is not silently replaced by a website deployment. A future change to the desktop shell itself requires installing a new desktop build; no unsigned automatic native-code updater is configured.

## Tray and resource use

The native system tray, where supported by the operating system, provides quick actions to reopen a workspace, refresh the visible website and explicitly quit the app. The small green, red, or gray dot represents the last checked public site reachability (green: reachable; red: unreachable; gray: not checked or stale). It is not evidence of authentication, database health, workflow activity, provider permissions or completed production work.

Supported tray mode allows hiding the window instead of closing the process. Hidden/minimized windows do not perform desktop background revision/status polling, and the result is marked unknown until the visible workspace is checked again. Native show and focus events wake checks immediately; the hidden fallback verifies only local window state every 20 seconds to reduce unnecessary idle wakeups. The embedded website's own resource behavior remains under the website's control. Keeping the application resident in the tray may still occupy memory; choose **Quit Pidailey** to exit the process. Some Linux desktops do not provide a usable system tray, so normal window closing remains available there.

## Native notifications (v0.1.1)

The desktop preview can receive private, generic OS notifications for verified workflow stage completion, run completion, agent handoff, approval and blocked work once the matching notification API is deployed on Workflow. This is an opt-in feature, not automatic permission escalation. The native build by itself cannot provide notifications from an older website deployment.

1. Open the Pidailey window or tray menu and select **Enable notifications**.
2. Read the temporary pairing code from the native menu. Select **Open pairing settings** to open Workflow, sign in normally, and choose **Link Pidailey Desktop** in the Notifications panel. Approve only a code shown by your own desktop app.
3. When the desktop menu says **Notifications — On**, keep Pidailey running (including in the tray). Choose **Disable notifications** to disconnect.

The separate notification-only grant never grants access to run data, operating actions or provider credentials. It is tied to the authorized account and current web session; expiration, logout or access changes require pairing again. It is not stored on disk. Native banners contain generic descriptions, not run names, email addresses or private artifact links. Your operating system may suppress banners; native dispatch is not proof they were seen.

A paired client performs one small notification-only check every two minutes after activity, backing off to five minutes while idle or on errors. It does not fetch dashboards, provider metrics or resources when hidden. Pairing is a brief five-second check only while explicitly requested, and disabling notifications stops background checks. A final best-effort revoke is sent on explicit disable; exiting removes the in-memory credential and any server-side grant expires. Re-pair after restart. Actual Windows, macOS and Linux notification display remains subject to installed-app and OS notification settings.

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

To publish a permanent public prerelease, first create the immutable lightweight version tag at the exact successful build commit using an authorized repository account. Then manually run **Publish Pidailey desktop prerelease** on the desktop project with the exact successful build run ID and its full commit SHA. It validates all four platform artifacts, installer checksums and the pre-existing tag target, then verifies all five installers and the checksum file after uploading them to a draft release. Only then is the prerelease made public. Existing version tags are never replaced; an interrupted draft remains unpublished for explicit review. No website deployment is triggered.

The icon is derived from the existing Pidailey brand PNG asset in the Workflow repository, with its original mark retained.
