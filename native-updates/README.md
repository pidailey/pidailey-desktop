# Native app updates (not website content refresh)

**Status: standalone native update verification is deliberately disabled.** The public preview's Windows EXE is unsigned. Its checksum manifest proves bytes, not trusted publisher identity. No current release is an automatic update candidate. This tooling never downloads, launches, installs, signs, publishes, allows a security bypass, or modifies the website. No signing enrollment or purchase was made.

## Recommended free route: Microsoft Store MSIX

The existing `store/` scaffold is for a future Microsoft Store submission. After the verified app is accepted, Microsoft signs the MSIX and the Store's normal package update mechanism manages its updates according to Windows user/admin settings. No independent GitHub updater is needed for Store installation. Keep the same assigned package identity/publisher, monotonically increase four-part Store version (see Store README), and use approved certification/submission. Store signing does not sign the public preview EXE. Store and preview are separate distribution channels.

## Standalone signed release gate (optional later)

1. Obtain explicit owner approval for an OS-trusted code-signing route and enroll the release operator's independently verified public Ed25519 key and SHA-256 DER leaf Authenticode certificate pin in a reviewed trusted release. Pin the exact public key PEM bytes in `native-updates/trust.json` and include only public PEM as `native-updates/release-public.pem`. Enable the policy only after approval; private signing key remains outside repository, CI logs and chat. Certificate or manifest-key rotation requires separately reviewed trust transition; no trust-on-first-use.
2. Verify exact built version/tag/commit, expected architecture/payload and OS signature on a clean Windows machine, use a trusted timestamp and verify the real installer. A GitHub prerelease is never a stable update; verify the tagged stable release is public, not a draft or prerelease, and its immutable asset bytes are identical to what was signed.
3. Prepare UTF-8 `manifest.json` following the schema below and detached 64-byte raw Ed25519 signature over **exact bytes**. Sign with an approved offline key-management flow; never share private key. Use a trusted local OpenSSL 3 installation to validate the signature.
4. Run the offline verifier from exact trusted source checkout on Windows x64:

```powershell
python scripts/verify-native-update.py --manifest manifest.json --signature manifest.sig --artifact Pidailey-windows-x64-1.2.3.exe --installed-version 1.2.2
```

Current committed trust policy rejects this immediately; do not change it merely to make tests pass. With real pinned trust it rejects unexpected/duplicate fields, invalid stable version, downgrade/same version, stale/future metadata, incorrect repo/channel/tag/commit/target/size/hash, key mismatch, invalid detached signature, wrong filename, untrusted Authenticode signature, missing timestamp or wrong pinned leaf certificate. The supplied executable is copied and verified in a private temporary directory, deleted afterwards; verification is **not installation**.

Example schema (illustrative placeholders, not a valid signed release):

```json
{
  "schema": 1,
  "repository": "pidailey/pidailey-desktop",
  "channel": "stable",
  "version": "1.2.3",
  "tag": "v1.2.3",
  "commit": "<40 lowercase hex>",
  "issued_at": "2027-01-01T00:00:00Z",
  "expires_at": "2027-01-07T00:00:00Z",
  "artifact": {
    "target": "windows-x64",
    "name": "Pidailey-windows-x64-1.2.3.exe",
    "sha256": "<64 lowercase hex>",
    "bytes": 1
  }
}
```

A future trusted native updater must derive only the fixed HTTPS GitHub repository/tag/asset URL; no metadata-provided arbitrary URL. Verify actual stable release/channel, restrict TLS and redirects to exact approved GitHub asset hosts, bound response sizes and timeouts, perform verification on the same privately staged artifact at install time, preserve local user opt-in and user/admin OS installation policy, and validate new installed binary before announcing success. Prefer Tauri's separately pinned official updater plugin with signed version binding plus independently authenticated metadata and OS signing; never grant update IPC privileges to the remote WebView. Avoid polling when inactive, skip the updater entirely for Store/MSIX installs, and keep unknown/untrusted channels disabled. The app does not yet include this runtime or installer path.

## Validation

Run `python -m unittest discover -s tests -p test_native_update.py` (OpenSSL 3 required). Tests use only ephemeral synthetic keys/artifacts and delete them after verification. The optional manual verifier workflow does not publish anything. Windows OS signature positive test, actual native auto-update, Store update and certificate enrollment remain unverified pending real trusted release and user approval.

References: [Tauri updater security](https://v2.tauri.app/plugin/updater/), [Microsoft Store and code signing](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), [Microsoft Store MSIX signing](https://learn.microsoft.com/en-us/windows/apps/publish/faq/get-started-with-the-microsoft-store).

## In-app status and recovery

The desktop Settings and About panels now read a compile-time copy of the exact
trust policy. The strict parser requires all four fields, rejects duplicate or
unknown fields, malformed pins, and unsupported schemas. A Windows process
also checks whether it has package identity using the documented
`GetCurrentPackageFullName` API; only the result category is displayed, not
the package identity. Windows package identity is not proof of Microsoft
Store provenance. Missing trust, invalid policy, unknown distribution, and
even valid declared pins do not enable installation: this build has no native
installer backend. The UI distinguishes the binary update channel from live
website refresh, offers only the existing fixed public release information
link, and gives recovery guidance without deleting, downgrading or installing
anything. Neither opening the panel nor evaluating its status contacts a
server, reads environment credentials, starts commands or accesses the user
workspace.

The actual Tauri signed updater integration remains a future release gate:
provision independently verified trusted public signing material, choose
the official updater/distribution mapping, review platform installer signing,
then test on actual target devices. Do not add a fabricated key or enable an
unsigned or unverified installer merely to make the panel say enabled.
