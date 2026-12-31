"""TEST ONLY native parent analogue; never included in distributable wheel."""
import os
import socket
import subprocess
import sys
import threading
from real_workspace import RealWorkspace
from pidailey_local_mcp.broker import serve_workspace

# The MCP stdio client starts this fixed script; it starts the real installed
# entrypoint on a separate inherited anonymous socket. No shell, path inputs,
# actor/configuration from protocol, or production data.
def main():
    if len(sys.argv) != 2:
        return 2
    executable = sys.argv[1] # selected by test runner, not by an MCP caller
    a,b=socket.socketpair()
    if a.fileno()==3:
        replacement=os.dup(a.fileno()); a.close(); a=socket.socket(fileno=replacement)
    os.dup2(b.fileno(),3,inheritable=True)
    b.close()
    if not os.get_inheritable(3):
        return 2
    # Inherit stdin/stdout untouched; broker never writes to them.
    proc=subprocess.Popen([executable],pass_fds=(3,))
    os.close(3)
    fixture=RealWorkspace()
    t=threading.Thread(target=serve_workspace,args=(a,fixture.workspace),daemon=True)
    t.start()
    try:
        return proc.wait(timeout=20)
    finally:
        if proc.poll() is None: proc.kill(); proc.wait()
        a.close()
        t.join(2)
        fixture.close()

if __name__=='__main__': raise SystemExit(main())
