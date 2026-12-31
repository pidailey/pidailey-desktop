# Pidailey Windows MCP feasibility candidate (historical, not activated)

See [current production-capable gated source and release-pin workflow](README-windows-mcp.md). This older note documents the original test-only transport.

This isolated overlay is test-only and does not change the current Linux-only production pairing, native app auth or embedded workspace. The proposed transport uses a fresh random exact local named-pipe name, protected logon-SID DACL, first-instance only and one maximum instance, rejects remote clients, verifies kernel-observed client PID and terminal session, then independently validates client and parent process user/logon SIDs, live handles, creation times and executable paths. Native owner must separately approve exact displayed peer; no frames dispatch before approval. The client-side fixture identifies its exact known parent using kernel server PID and actual parent process token. A production external MCP client would need pinned installed app identity verification and bounded named-pipe adapter, not just this fixture.

The exact read-only and assigned agent broker parsers/projectors are unchanged; new test-only adapters reuse them with cancellable overlapped pipe IO. Pipe path is not authentication, process names are not signature attestation, and same-logon malware is outside this OS trust boundary. No TCP/remote route, inherited credentials, shell, generic execution, cloud publication or broader authority. Native callbacks in actual integrated version must enforce existing fresh exact principal/grant and cancellation lock before each operation. The candidate strictly rejects session 0, unverifiable identity and unsupported target, and permanently closes pairing on an unsafe overlapped cancellation-completion condition rather than freeing OS-owned memory.

Current status: source checks only; requires actual Windows native compilation, child fixture tests for both modes/denial/cancel, cancellation I/O and second-instance checks, and independent confirmation against a real signed-in interactive desktop before activating any pairing. Linux cloud cannot run Windows native tests. Hosted runners with no interactive logon SID must fail closed, not use an artificial permission bypass. Use actual Windows cargo test desktop_mcp_windows:: only on authorized test target; no user credentials/production dependencies. External MCP Python package/host integration, UI and actual signed packaged app activation are not included in this stage.

Microsoft primary documentation:
- [CreateNamedPipeW](https://learn.microsoft.com/windows/win32/api/namedpipeapi/nf-namedpipeapi-createnamedpipew)
- [Named pipe access rights](https://learn.microsoft.com/en-us/windows/desktop/ipc/named-pipe-security-and-access-rights)
- [Client PID](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getnamedpipeclientprocessid)
- [Client session](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getnamedpipeclientsessionid)
- [Token information](https://learn.microsoft.com/en-us/windows/win32/api/winnt/ne-winnt-token_information_class)
- [Process snapshot entry](https://learn.microsoft.com/en-us/windows/win32/api/tlhelp32/ns-tlhelp32-processentry32w)
- [Overlapped completion](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-getoverlappedresult)
- [CancelIoEx](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-cancelioex)
