# Windows x64 bundled Python runtime

Windows x64 desktop preview builds stage the official CPython 3.13.17
embeddable package at build time only. The runtime is not fetched by the
installed application and does not depend on the user's PATH, global Python,
pip or site packages. The original python313._pth and all files are preserved.

- Source: https://www.python.org/downloads/release/python-31317/
- Archive: https://www.python.org/ftp/python/3.13.17/python-3.13.17-embed-amd64.zip
- Official published archive SHA-256: `9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38`
- Closed archive: 34 files, 22,640,861 unpacked bytes; includes original LICENSE.txt,
  Python's interpreter, standard library and dependency DLLs, _sqlite3 and
  _ctypes native extensions, and Microsoft's runtime DLLs included by upstream.
- Source-pinned per-file SHA-256 and sizes in
  `scripts/windows-python-3.13.17.sha256` and `scripts/windows-python-3.13.17.sizes`.
- Runtime resource manifest must match the immutable source pin; an installed
  resource manifest alone is not a trust source.
- Bundler target overlay applies only to Windows and keeps the existing
  Local Workflow resources; other platforms do not acquire a Windows runtime.
- The original official archive was downloaded and SHA-256 verified in the
  private build environment; all member digests were derived from that archive.
  Sigstore/GPG signature files are published upstream; this candidate relies on
  the official pinned SHA-256 and does not claim separate signature verification.

CI performs a real Windows execution smoke for Python version, isolation, no
site import, SQLite query, and 64-bit ctypes. The integrated native process and
installed Windows package were verified using the prior exact hosted build and offline installed smoke (bundled resource closure and Python SQLite/ctypes). Physical device and real authentication checks remain separate. Store MSIX
submission remains deferred; the existing independent Store workflow must
explicitly package and verify all required Tauri resources before activation.

For a future supported CPython patch update, verify the new archive digest from
the official Python release page and fully regenerate and review both source
pins from that verified archive. Do not silently update the runtime or relax
resource verification.
