# Optional Windows-only native QA candidate

Source-only future manual workflow; not dispatched. Require exact approved
40-hex main SHA (workflow's GITHUB_SHA and actual checkout both match).
Windows 2022 hosted runner, existing pinned checkout Node action, Node 22,
Rust 1.101.0 and target, locked cargo, exact pinned CPython archive and
native runtime source closure. Full Node, scoped Windows runtime/ACL,
human-review/agent fixtures, all standard Rust tests, explicit actual
secure SDK child hello and both Windows MCP named-pipe companion modes.
A zero-match ignored test cannot count as success: require exact fixture
listed and one actual executed pass. The MCP pure fixture uses cleared
environment, fixed verified Python path, isolated mode, bounded timeout;
the native fixture checks interpreter again and synthetic same-user scope.
No installer build, artifact publication, Store, release, deployments,
credentials, production agents or account connection. If the actual
Windows MCP fixture has not been integrated the job intentionally fails
before setup. This tests hosted native transport only; not a physical
Win10/11 install, native GUI approval, real agent app pairing, or release
certification. Final all-four release and installed UI smoke still required.

Because this is a source-only targeted future workflow, integrate only
after the real Windows MCP source and fixture exist and exact candidate
is reviewed. Trigger only on explicit main candidate authorization.
