# Pidailey Desktop

The bundled Pidailey workspace is the only desktop interface from 0.1.2. Version 0.1.3 uses server-authoritative session TTL and a monotonic deadline; no PC/server wall-clock synchronization is required. A local expiry projection is generation-fenced and verified server access is still rechecked. Launch Pidailey normally on Windows, macOS or Linux; no flags or menu selection are required. The legacy `--local-workspace-preview` flag is an inert compatibility alias. Old web deep links no longer select a window. Workflow and Console remain independent live websites, not embedded desktop pages.

## Workspace

The app opens the locally packaged OLED interface after its branded splash. The system-owned Windows title bar reserves its own space; only compatible compositor color preferences are applied, never custom client bounds. Local assets load offline. There is no remote page fallback, hidden web host, website polling, or webview session transfer. Ordinary launch and the legacy flag both use the same exact local navigation/IPC boundary.

Sign in explicitly through the existing Workflow account using the separate system browser and matching code. Native server calls must pass the backend's exact session and role checks; no browser credentials are exposed to the renderer. If the account service is unavailable, sign-in fails closed. Saved-session resume and secure OS-vault storage are explicit opt-ins; no authority is cached from a website session.

Local workspace supports account-bound SQLite, typed Video intake and review, scoped run operations, and native SDK handoff on supported systems. Server mode uses verified typed API projections, not the website. Generic Server lists do not imply detail or mutation authority; creation/deletion require exact creator confirmation and backend capability. Local MCP read/assigned-stage pairing and writable SDK capabilities remain subject to their existing OS and release safety gates. Windows external MCP remains disabled until target QA and release pins pass; Windows writable SDK is still not a granted external session. macOS local executor/SDK pairing remains unavailable. No automatic cloud fallback or destructive artifact deletion.

Use Settings inside the workspace (also available before sign-in), and standard system window controls to quit. Windows and Linux do not show a Pidailey/Edit menu bar; macOS keeps its system menu. The system browser is used only for explicit browser-assisted sign-in. The obsolete embedded-site menu, custom remote-child frame, website refresh/download controls and dashboard monitor are removed. The previously developed notification protocol is not activated in this release; no website polling or notification grant is silently started. The existing nonsecret settings and OS vault records are preserved. Hardware acceleration is system-managed.

The native binary does not update when the website is deployed. Native updater trust is still disabled; signing and independently verified artifacts are prerequisites. See [native workspace contract](README-workflow-local-runtime.md), [Windows runtime](README-windows-python-runtime.md), [MCP](local-mcp/README.md) and [native updates](native-updates/README.md).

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
