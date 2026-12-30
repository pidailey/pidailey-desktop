# Microsoft Store preparation — submission deferred

Pidailey Desktop can have a separate Microsoft Store MSIX distribution. The
ordinary GitHub installers are independent previews and are not Microsoft signed.
The user chose the free Store route, but registration, name reservation,
certification and publication are explicitly deferred. The manual workflow
prepares a candidate only; it has no Store credentials and submits nothing.

## Later: verified product identity

After creating and personally verifying a Microsoft Store developer account and
reserving the actual app name, open Partner Center's Product identity page. Copy
its exact public identity fields to these GitHub repository variables:

- `MS_STORE_PACKAGE_NAME` — Identity/Name
- `MS_STORE_PUBLISHER` — Identity/Publisher (complete exact distinguished name)
- `MS_STORE_DISPLAY_NAME` — Properties/PublisherDisplayName
- `MS_STORE_PACKAGE_FAMILY` — Package Family Name

The manual Store workflow also requires a valid monotonically increasing Store
package version, e.g. `1.0.0.0` for an initial release when confirmed by Partner
Center. This is distinct from the native preview version (currently 0.1.1).
Do not invent publisher identity or use a self-signed certificate. The app's
Store build uses the confirmed Package Family Name + `!Pidailey` for installed
native Windows notifications. Ordinary GitHub builds keep their original app ID.

Run **Prepare Pidailey Microsoft Store MSIX** only when the actual identity is
known. The workflow checks identity structure and manifest fixtures before any
build, uses the pinned source and toolchain to build an x64 standalone executable,
creates proportional PNG logos from the existing brand icon, runs Windows SDK
MakeAppx, unpacks the resulting unsigned MSIX to verify executable, manifest,
and icon integrity, and retains it with a SHA256 checksum. It cannot submit,
sign, or publish. The Windows 11 minimum is deliberate for initial Store testing
with the system WebView2 runtime.

## Before actual submission

- Verify the isolated test workflow on a Windows 11 device with installed
  package identity and runtime; test launch, native window/tray restore, quit,
  sleep/resume, notification pairing and native notification display, read-only
  install directory, network failures, uninstall and reinstall. Run current
  Store qualification/certification checks. The packaging lane is unexecuted
  until there is real identity and a suitable Windows build; synthetic manifest
  tests are not certification or runtime testing.
- Use an actual public app privacy policy URL reflecting the real web platform's
  data collection, authentication/cookie storage, provider-linked records,
  opt-in device notices, retention/deletion and user contact. Do not reuse an
  unrelated or Discord-only policy as if it covers the whole app.
- Prepare truthful listing text, screenshots from the actual installed app,
  age ratings, and any reviewer authentication instructions using an isolated,
  least-privilege synthetic test account, not an owner or provider credential.
  Explain why the standard Win32/WebView2 application requires runFullTrust.
- Submit only on separate user approval and after exact identity and package
  verification. Microsoft signs the MSIX for approved Store distribution.
  Store signing does not sign the independently distributed GitHub EXE and
  does not bypass Defender malware scanning or enterprise policies.

Official guidance:
[Microsoft Store developer onboarding](https://learn.microsoft.com/windows/apps/publish/prepare-developer-account) ·
[MSIX identity details](https://learn.microsoft.com/windows/apps/publish/view-app-identity-details) ·
[MSIX package requirements](https://learn.microsoft.com/windows/apps/publish/publish-your-app/msix/app-package-requirements) ·
[Windows signing options](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options).
