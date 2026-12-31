"""Read-only command client of a native-owned inherited channel."""
from __future__ import annotations
import os
import socket
import stat
import struct
import sys
from pathlib import Path
import threading
from .wire import FD, VERSION, Unavailable, recv, send, validate_args, validate_result

class BrokerClient:
    def __init__(self, sock):
        self._sock = sock
        self._lock = threading.Lock()
        self._seq = 0
        self._closed = False
        sock.settimeout(35)

    @classmethod
    def from_inherited(cls):
        # POSIX connected anonymous stream only. No path discovery, TCP or env.
        if os.name != "posix" or not hasattr(socket, "AF_UNIX"):
            raise Unavailable()
        s = None
        try:
            s = socket.socket(fileno=FD)
            os.set_inheritable(FD, False)
            if s.family != socket.AF_UNIX or s.getsockopt(socket.SOL_SOCKET, socket.SO_TYPE) != socket.SOCK_STREAM:
                raise Unavailable()
            # An unnamed socketpair has empty addresses on both ends.
            if s.getsockname() not in ("", b"") or s.getpeername() not in ("", b""):
                raise Unavailable()
            return cls(s)
        except (OSError, ValueError, Unavailable):
            if s is not None:
                s.close()
            raise Unavailable() from None

    @classmethod
    def from_approved_path(cls, raw_path):
        """Linux external-client path selected by native approval, not a token.

        No discovery or fallback. The native app creates a one-shot listener,
        inspects SO_PEERCRED and explicitly approves the accepted client before
        servicing any request. Same-UID processes are within the OS trust
        boundary; this check is not native signature attestation.
        """
        if not sys.platform.startswith("linux") or type(raw_path) is not str:
            raise Unavailable()
        s = None
        try:
            path = Path(raw_path)
            if (not path.is_absolute() or path.name != "pidailey-mcp.sock"
                or path.parent.name != "mcp-session" or path.parent.parent.name != "dev.pidailey.desktop"
                or len(os.fsencode(path)) > 107 or any(ord(c)<32 or ord(c)==127 for c in raw_path)
                or path.resolve(strict=True) != path):
                raise Unavailable()
            uid = os.geteuid()
            directory = path.parent.stat()
            app = path.parent.parent.stat()
            node = path.lstat()
            if (not stat.S_ISDIR(directory.st_mode) or directory.st_uid != uid or stat.S_IMODE(directory.st_mode) != 0o700
                or not stat.S_ISDIR(app.st_mode) or app.st_uid != uid or app.st_mode & 0o022
                or not stat.S_ISSOCK(node.st_mode) or node.st_uid != uid or stat.S_IMODE(node.st_mode) != 0o600):
                raise Unavailable()
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.settimeout(3)
            s.connect(str(path))
            # Authenticate the local kernel peer, not an IPC field.
            pid, peer_uid, _ = struct.unpack("3i", s.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i")))
            if pid <= 1 or peer_uid != uid:
                raise Unavailable()
            proc = Path("/proc")/str(pid)
            executable = Path(os.readlink(proc/"exe"))
            meta = (proc/"exe").stat()
            if (proc.stat().st_uid != uid or executable.name not in {"pidailey", "pidailey-desktop"}
                or not stat.S_ISREG(meta.st_mode) or meta.st_mode & 0o022):
                raise Unavailable()
            return cls(s)
        except (OSError, RuntimeError, TypeError, ValueError, Unavailable):
            if s is not None: s.close()
            raise Unavailable() from None

    def close(self):
        if not self._closed:
            self._closed = True
            self._sock.close()

    def call(self, op, args):
        validate_args(op, args)
        with self._lock:
            if self._closed:
                raise Unavailable()
            self._seq += 1
            seq = self._seq
            try:
                send(self._sock, {"v": VERSION, "seq": seq, "op": op, "args": args})
                result = recv(self._sock)
                if (type(result.get("seq")) is not int or result["seq"] != seq
                    or type(result.get("v")) is not int or result["v"] != VERSION):
                    raise Unavailable()
                if result.keys() == {"v", "seq", "ok"} and result["ok"] is False:
                    # Valid uniform denial, including foreign/missing/revoked.
                    return None
                if result.keys() != {"v", "seq", "ok", "data"} or result["ok"] is not True:
                    raise Unavailable()
                return validate_result(op, args, result["data"])
            except (OSError, EOFError, ValueError, RecursionError, Unavailable):
                # A broken/incompatible channel cannot be silently reconnected.
                self.close()
                raise Unavailable() from None
