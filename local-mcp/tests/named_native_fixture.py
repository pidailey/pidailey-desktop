"""TEST ONLY native-name process analogue and real disposable v3 store."""
import os
from pathlib import Path
import socket
import struct
import tempfile
from real_workspace import RealWorkspace
from pidailey_local_mcp.broker import serve_workspace

def main():
    fixture=RealWorkspace()
    try:
        # Keep pathname under Linux sockaddr_un max; one-shot, 0700 directory.
        with tempfile.TemporaryDirectory(prefix="pmcp-") as base:
            directory=Path(base)/"dev.pidailey.desktop"/"mcp-session"
            directory.parent.mkdir(mode=0o700); directory.mkdir(mode=0o700)
            path=directory/"pidailey-mcp.sock"
            listener=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM)
            listener.bind(str(path));path.chmod(0o600);listener.listen(1);listener.settimeout(10)
            print(str(path),flush=True)
            try:
                conn,_=listener.accept()
                pid,uid,_=struct.unpack("3i",conn.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,struct.calcsize("3i")))
                assert uid==os.geteuid() and pid>1
            finally:
                listener.close();path.unlink()
            # Synthetic explicit peer approval for this disposable fixture only.
            serve_workspace(conn,fixture.workspace)
    finally:
        fixture.close()

if __name__=='__main__': main()
