# Windows Local Runtime v3 candidate

This overlay extends the tested Linux runtime. Source only; no actual Win32 calls have executed in the Linux Dot environment. Windows x64 GitHub CI uses Windows Server 2022, not a physical Windows 10/11 desktop. The included disposable native test must pass on Windows before activation; real installed device QA remains separate. No existing DB or production configuration changed.

## Exact integration and trust boundary

Bundle the ten exact runtime paths in RUNTIME-SHA256SUMS, plus manifest; do not include generated caches or old operator CLI. Parent verifies source manifest bytes/pinned hashes, complete regular-file closure and trusted interpreter bundle. Current parent runtime must use the pinned official x64 CPython embedded distribution in windows-python/ (manifest owned by packaging lane), not PATH/user-install discovery or automatic download; invoke fixed python.exe -I -B <resource>/runtime_entry.py, with bounded anonymous stdin/stdout pipes and no bearer/key/password in command-line/env. Only native code supplies the authenticated principal, generation, expiry, account revision and role from trusted session state. Hold native auth generation stable across mutation and invalidate old account responses, since one-shot child cannot independently observe native logout. Direct parent check validates same TokenUser SID/session, alive/creation time, ordinary local NTFS expected pidailey.exe/pidailey-desktop.exe image and pipe standard handles. This is same-Windows-user isolation, not resistance to malicious same-SID code or administrators.

Windows path is independently resolved from SHGetKnownFolderPath(FOLDERID_LocalAppData), never environment or UI: <LocalAppData>\PidaileyLocal-v3\<lowercase SHA256 of exact UTF-8 canonical 22-character account ID>. Hash solves case-insensitive NTFS collision risks. Root must send this exact native-derived path and no user-selected path. Fresh read-only list can return initialized:false only after existing trusted LocalAppData path and fixed parent (when present) identity/absence checks. Explicit user Create can call initialize first; create never initializes implicitly. Missing parent can create only that exact single native-selected directory under an existing parent; existing malformed/foreign/broad ACL paths fail closed. No ACL repair, legacy migration or data overwrite.

Win32 implementation requires local fixed NTFS with persistent ACLs: drive root resolved to volume GUID and volume serial, no UNC/device/SUBST/reparse, all existing ancestors opened without following reparse leaf points and held without delete sharing, checked final GUID path, file identity and ACL before/after transaction. Reject files with multiple hardlinks, mismatched owner, broad DACL including inherit-only grants, unsupported ACE forms, null DACL, unclear volume or identity. Protected root/parent and every new DB/directory use explicitly assigned TokenUser SID owner and protected DACL allowing only exact SID/System (owner full access, inheritable on dirs). Trusted system/admin/TrustedInstaller owners/rights are accepted only for nonprivate ancestors/executable because Windows administrator/system privilege is outside isolation boundary; untrusted dangerous mutation grants on effective ancestor ACEs rejected. Held ancestor handles prevent replace/delete while SQLite performs guarded transaction. Windows rollback-journal sidecars must be ordinary private files if present; unknown existing journals/ACL state fail closed. Windows failures leave uncertain partial dirs untouched; no recursive cleanup. SQLite v3 exact account binding, immutable instance/graph/type/revision, active-run deny, transactional durable tombstone, artifact bytes retained. No hard deletion or ID reuse.

Schema unchanged from Linux. Native list response now includes initialized:true for an existing workspace; Windows verified absence returns:
{"scope":"local_only","mode":"local","initialized":false,"runs":[]}
Create/status/delete results unchanged. Account role None/unapproved/expired/foreign rejected. Windows artifact manifest execution/review/claim remains explicitly unavailable; byte-validated target Windows media QA is separate from SQLite metadata lifecycle. Do not report Windows agent runtime as active. macOS worker remains fail closed.

## Actual Windows hosted verification

After Rust and pinned embedded Python materialization, copy test_windows_local_policy.py + test_windows_native_runtime.py into repo tests/local-runtime-v3. Run on disposable Windows CI only:
  $env:PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST='1'
  $env:PIDAILEY_TEST_EMBEDDED_PYTHON=(Resolve-Path 'src-tauri/windows-python/python.exe').Path
  $env:PYTHONPATH=(Resolve-Path 'src-tauri/local-runtime').Path
  python -m unittest discover -s tests/local-runtime-v3 -p 'test_windows*.py' -v

Pure policy tests run anywhere with standard Python. Actual native test compiles a minimal fixed Rust parent executable and launches isolated embedded Python over inherited anonymous pipes. It uses random synthetic account ID (no real account/credentials), checks fresh read-only absence, explicit init, real create/list/status, exact tombstone/idempotency, broad ACL/hardlink rejection, foreign/stale/active/read-only deletion, retained bytes, direct nonnative parent rejection. Fixture uses only unique synthetic directories and cleans only those. If Windows actual test fails, retain unsupported state and inspect exact output; do not bypass ACL checks. Physical Win10/11 test still required before describing device support as verified.

Linux current result: 30 passed (24 actual Linux v2/v3 regressions including native Linux subprocess + six host-independent Windows boundary tests); actual Windows test skipped because cloud environment Linux. No fabricated Win32 execution.

Official API references used:
- https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-getsecurityinfo
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew
- https://learn.microsoft.com/en-us/windows/win32/secbp/creating-a-dacl
- https://learn.microsoft.com/en-us/windows/desktop/SecAuthZ/security-descriptor-control
- https://learn.microsoft.com/en-us/windows/win32/api/securitybaseapi/nf-securitybaseapi-getaclinformation
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-queryfullprocessimagenamew
- https://learn.microsoft.com/en-us/windows/desktop/api/processthreadsapi/nf-processthreadsapi-getprocesstimes
- https://learn.microsoft.com/en-us/windows/desktop/api/FileAPI/nf-fileapi-getfiletype
- https://learn.microsoft.com/en-us/windows/win32/shell/knownfolderid
- https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath
- https://docs.python.org/3.12/using/windows.html
