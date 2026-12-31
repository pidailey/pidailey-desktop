# Windows installed official MCP QA candidate (not activation)

The separate manual GitHub workflow is QA-only. Its reviewed inputs are:
- `.github/workflows/windows-official-mcp-qa.yml`
- `scripts/windows-official-mcp-qa.py`
- `local-mcp/tests/windows_installed_mcp_smoke.py`
- `qa/windows-mcp-wheelhouse-lock.json`

The 35-wheel CPython 3.13.17 x64 Windows lock is hash-pinned in the runner. It
uses exact official PyPI wheels and no source distributions/dependency
resolution. The SDK 1.29.0 artifact has an independent exact SHA pin.
Cross-platform wheel bytes and wheel metadata were verified; the six
Windows-specific/new packages were fetched from their exact official
version-specific PyPI releases and verified. Dependency closure includes
Windows platform markers, pywin32 and colorama. A complete official full
CPython installation is required; the production embedded interpreter is
not modified. Supplied offline wheelhouse is optional. The isolated venv
loads no user home, provider credentials or existing workspace data.

The QA client invokes both real installed console scripts without a native
grant: four default-deny process tests. Positive protocol tests exercise
the installed official SDK and the exact production FastMCP schemas through
a synthetic, in-memory broker: three metadata calls, four assigned-state
fixture calls, ten refusals. All assigned fixture responses remain
non-authoritative, non-cloud and non-publishing. This is not an interactive
native paired host test and does not operate on real workflow data.

The exact current package was rebuilt offline and verified on Linux using
the previously locked official CPython 3.13.5 wheelhouse; SHA256
4d5a54ec7fce6d9a1ed2957c27b64591762151a73b62449b088bc61c63c0b9c9.
Both synthetic installed stdio modes passed on Linux. The current 14-file
runtime manifest SHA256 3b0d17bf1d764a95de4d25125b939dd9d3f7d18d6e90461d6f3be473e9237448
was independently verified, and both pre-existing official installed
anonymous-stream tests over real disposable SQLite passed on Linux. The
Windows artifact lock/member verification also passed on Linux; the new
Windows workflow has not run. No release/feature flags, official signing
trust, native peer allowlists, transport, or user configuration are changed.
Actual external Windows pairing requires independently signed installed
native executable, exact release pin, matching companion, and interactive
target QA with explicit native scope/peer approval.
