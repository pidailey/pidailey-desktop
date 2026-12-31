# Windows Local MCP: hosted evidence and release readiness

**Hosted native transport verified; production activation remains closed.** This note records a real completed hosted test, not an installer release, external AI host integration, or permission to enable the feature.

## Verified evidence

| Item | Observed result |
| --- | --- |
| Exact focused main revision | 3642ba95d29e16439f760078aa4e8eb61e72ff7c |
| Windows-only workflow | [Run 52953031392](https://github.com/pidailey/pidailey-desktop/actions/runs/52953031392), workflow_dispatch, attempt 1, completed success on 2026-12-31 at 11:08:26 UTC |
| Native Windows job | [Job 163947106690](https://github.com/pidailey/pidailey-desktop/actions/runs/52953031392/job/163947106690), success; exact candidate check and lockfile verification passed |
| Source and configuration | 138/138 Node tests; exact 14-file runtime source closure |
| Bundled interpreter | Isolated CPython 3.13.17, SQLite/ctypes verified against pinned distribution |
| Windows local runtime | 18 tests passed, including actual disposable native grant/ACL/SQLite and artifact lifecycle checks |
| Standard Rust tests | 141 passed, zero failed, 5 ignored; ignored fixture checks below executed separately |
| Companion protocol | 6 portable companion checks passed on bundled Windows Python |
| Actual secure Windows SDK child fixture | Exact ignored fixture executed, 1 passed, zero failed/ignored |
| Actual Windows native/Python MCP companion fixture | Exact ignored fixture executed, 1 passed, zero failed/ignored. Its disposable subprocess exercised read-only and assigned modes, denial, cancel, second instance refusal and exact native peer decision. |

The actual named-pipe test used a synthetic local grant and disposable host process, with a fixture-only exact known parent executable digest. It validates the native transport on hosted Windows, not a logged-in end user's actual desktop UI or a released executable pin. The exact test did not perform public deployment, call a third-party AI host, or publish content. The bundled Python companion protocol validators were used; production companion wheel official SDK stdio and an actual external client's configuration still require installed-target QA.

Do not extrapolate this success automatically to a different source tree. The broader candidate must pass its own focused Windows workflow and full relevant regression at its immutable revision before an activation decision.

## Current fail-closed source state

The broader candidate inspection confirms these gates remain closed:

- Native Windows reviewed-target constant is false. The non-default Cargo feature is not a release authorization.
- Companion immutable release executable allowlist is empty. No verified installed native binary is pinned; Windows companion pipe connect fails before opening Win32.
- Native updater trust manifest is disabled and signer/certificate pins are unenrolled. There is no verified signed distribution or production app activation from this hosted result.
- Same-logon identity and explicit native scope/peer approvals remain required independently of any executable digest. AppContainer, remote namespace or unverifiable process identity are denied. A digest is not process-memory attestation.

## Release-enabling checklist

1. **Exact source review:** [x] focused hosted transport passed; [ ] final broader immutable candidate target and full relevant regression passed; [ ] native QA changes reviewed. Record the exact commit, workflow run/job and executed fixture counts. Do not treat zero matching tests as a pass.
2. **Private feature-enabled candidate:** [ ] explicit release-stage authorization; [ ] separately reviewed change to the false reviewed-target gate and explicit Windows feature build. Keep the default build closed. Do not distribute the feature-enabled candidate while its matching companion release pin is missing.
3. **Publisher identity:** [ ] choose supported signing/distribution path; [ ] enroll publisher verification out-of-band. Verify Authenticode on the actual relevant signed EXE, or verify trusted MSIX/Store package identity/signature and exact contained installed executable. A signed outer installer does not establish that its inner EXE is independently Authenticode-signed. Current publisher trust is not enrolled.
4. **Immutable native executable digest:** [ ] hash the exact final signed/packaged **installed executable**, after all signing/packaging transformations. Record its SHA-256 under the approved signed release manifest. Do not pin an installer, source commit, test binary, or unsigned intermediate. No user path/hash, trust-on-first-use, environment, network-discovered pin or mutable remote pin.
5. **Matching companion:** [ ] build the reviewed companion wheel with a versioned immutable literal allowlist containing the exact approved native executable SHA-256. Verify wheel digest, internal RECORD, and exact native pin correspondence using the existing release-pin verifier against independently approved expected digests. It is a consistency check, not signer enrollment. The native binary does not embed its own hash; order is private final native executable -> digest -> companion wheel, so there is no self-hash cycle.
6. **Actual installed target QA:** [ ] on authorized interactive Windows 10/11, install those exact private candidate artifacts, check native signer/package identity and inner EXE digest, and confirm the official MCP SDK stdio connection via a compatible external host. Explicitly exercise both native scope/peer decisions, same-account role revocation, AppContainer/foreign-session denial, cancellation/expiry, stale revision, wrong native digest, one-client limit, scoped claim/progress/manifest submission, human review and no cloud publication. Confirm closed gates/unknown pin refuse. Test UI, tray and native app lifecycle without bypassing platform security. Hosted transport and fixture-only digest do not replace this gate.
7. **Authorize release:** [ ] exact installer and matching versioned companion wheel digests, signatures and target QA approved together; [ ] only then publish as authorized. Preserve prior matched native/wheel versions for rollback. A later executable change invalidates its prior exact pin; update the companion in the same verified release rather than weaken pin checks or reconnect silently.

**Current decision:** preserve the false native release gate, default feature-off build and empty companion allowlist until all above prerequisites are satisfied. No signing, credential enrollment, distribution or activation is performed by this evidence note.
