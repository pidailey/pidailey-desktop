"""Desktop-authorized local read-only SDK terminal.

No server credential, browser cookie, keyring, arbitrary dispatch, or cloud fallback.
This deliberately separate entry accepts direct native anonymous Unix IPC on
Linux or restricted inherited anonymous Win32 pipes on Windows. A same-UID/root
compromised host is outside the local OS isolation boundary.
"""
import json
import os
import re
import socket
import struct
import sys

FD = 10
MAX_RESPONSE = 64 * 1024
MAX_REQUEST = 2048
ACCESS = {"read_only", "full"}
RUN_ID = re.compile(r"[-a-zA-Z0-9_]{1,100}")
ACCOUNT_ID = re.compile(r"[A-Za-z0-9_-]{1,128}")


class HandoffError(Exception):
    """Do not include raw peer data, request content, or OS exception text."""


def _invalid():
    return HandoffError("Desktop session unavailable or expired. Reopen it from Pidailey.")


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise _invalid()
        result[key] = value
    return result


def _integer(value, lower, upper):
    return type(value) is int and lower <= value <= upper


def _field(value, limit=200):
    return (isinstance(value, str) and 0 < len(value) <= limit
            and value.isprintable() and not any(c in value for c in "\x1b\x7f"))


def _object(value, fields):
    return isinstance(value, dict) and set(value) == set(fields)


def _identity(value):
    if (not _object(value, ("account_id", "access", "revision", "generation", "status"))
            or not isinstance(value["account_id"], str)
            or not ACCOUNT_ID.fullmatch(value["account_id"])
            or value["status"] != "approved" or value["access"] not in ACCESS
            or not _integer(value["revision"], 1, 2**53 - 1)
            or not _integer(value["generation"], 1, 2**53 - 1)):
        raise _invalid()
    return value


def _run(value):
    if (not _object(value, ("run_id", "graph", "title", "state", "revision", "execution_mode"))
            or not isinstance(value["run_id"], str) or not RUN_ID.fullmatch(value["run_id"])
            or not all(_field(value[k]) for k in ("graph", "title", "state"))
            or not _integer(value["revision"], 1, 2**53 - 1)
            or value["execution_mode"] != "local"):
        raise _invalid()
    return value


def _data(op, value, run_id=None):
    if op in ("hello", "identity"):
        if not _object(value, ("identity", "scope", "expires_in")) or value["scope"] != "local_read":
            raise _invalid()
        _identity(value["identity"])
        if not _integer(value["expires_in"], 1, 900):
            raise _invalid()
    elif op == "list":
        if not isinstance(value, list) or len(value) > 100:
            raise _invalid()
        seen = set()
        for row in value:
            item = _run(row)
            if item["run_id"] in seen:
                raise _invalid()
            seen.add(item["run_id"])
    elif op == "status":
        if value is not None:
            if not _object(value, ("run", "stages")):
                raise _invalid()
            if _run(value["run"])["run_id"] != run_id or not isinstance(value["stages"], list) or len(value["stages"]) > 128:
                raise _invalid()
            seen = set()
            for stage in value["stages"]:
                if (not _object(stage, ("id", "agent", "state", "attempt"))
                        or not all(_field(stage[k], 100) for k in ("id", "agent", "state"))
                        or not _integer(stage["attempt"], 0, 2**31 - 1) or stage["id"] in seen):
                    raise _invalid()
                seen.add(stage["id"])
    elif op == "quit":
        if value is not None:
            raise _invalid()
    else:
        raise _invalid()
    return value


def _accept_inherited():
    if sys.platform != "linux" or not hasattr(socket, "SO_PEERCRED") or os.getuid() != os.geteuid():
        raise _invalid()
    # Take ownership immediately, prohibit further inheritance. Named and
    # network sockets are explicitly NOT accepted, even same-UID.
    sock = None
    try:
        os.set_inheritable(FD, False)
        sock = socket.socket(fileno=FD)
        if (sock.family != socket.AF_UNIX or sock.getsockopt(socket.SOL_SOCKET, socket.SO_TYPE) != socket.SOCK_STREAM
                or sock.getsockname() not in ("", b"") or sock.getpeername() not in ("", b"")):
            raise _invalid()
        pid, uid, _ = struct.unpack("3i", sock.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i")))
        if pid <= 1 or pid != os.getppid() or uid != os.geteuid():
            raise _invalid()
        sock.settimeout(20)
        return sock
    except (OSError, ValueError, HandoffError, struct.error):
        if sock is not None:
            sock.close()
        raise _invalid() from None


class DesktopChannel:
    def __init__(self, sock):
        self._sock = sock
        self._reader = sock.makefile("rb")
        self._seq = 0
        self._identity = None

    def close(self):
        self._reader.close()
        self._sock.close()

    def request(self, op, *, run_id=None):
        if op not in ("hello", "identity", "list", "status", "quit") or (op == "hello") != (self._seq == 0):
            raise _invalid()
        if op == "status" and (not isinstance(run_id, str) or not RUN_ID.fullmatch(run_id)):
            raise _invalid()
        if op != "status" and run_id is not None:
            raise _invalid()
        req = {"v": 1, "seq": self._seq, "op": op}
        if op == "hello":
            req["pid"] = os.getpid()
        elif op == "status":
            req["run_id"] = run_id
        try:
            line = json.dumps(req, separators=(",", ":")).encode("ascii") + b"\n"
            if len(line) > MAX_REQUEST:
                raise _invalid()
            self._sock.sendall(line)
            reply = self._reader.readline(MAX_RESPONSE + 1)
            if not reply or len(reply) > MAX_RESPONSE or not reply.endswith(b"\n"):
                raise _invalid()
            response = json.loads(reply.decode("utf-8"), object_pairs_hook=_unique)
            if (not _object(response, ("v", "seq", "ok", "data"))
                    or type(response["v"]) is not int or response["v"] != 1
                    or type(response["seq"]) is not int or response["seq"] != self._seq
                    or response["ok"] is not True):
                raise _invalid()
            value = _data(op, response["data"], run_id)
            if op == "hello":
                self._identity = dict(value["identity"])
            elif op == "identity" and value["identity"] != self._identity:
                raise _invalid()
            self._seq += 1
            return value
        except (OSError, ValueError, UnicodeError, RecursionError, TypeError, HandoffError):
            raise _invalid() from None


def run():
    """Actual Linux CLI entry: direct inherited channel, never cloud login."""
    return _run_channel(None)


def _run_channel(windows_args):
    """Actual local CLI entry from the fixed authenticated native launcher."""
    channel = None
    try:
        try:
            transport = _accept_inherited() if windows_args is None else _windows_accept(windows_args)
        except (OSError,AttributeError,ImportError,ValueError,TypeError):
            raise _invalid() from None
        channel = DesktopChannel(transport)
        auth = channel.request("hello")
        # Only fixed projected role/account is printed; no raw native token.
        print(f"Pidailey Local SDK | {auth['identity']['account_id']} | {auth['identity']['access']}", flush=True)
        print("Temporary local read-only session. Commands: whoami, list-runs, status RUN, quit.", flush=True)
        while True:
            if sys.stdin.isatty():
                print("pidailey local> ", end="", flush=True)
            # Bounded command input; reject long lines without forwarding.
            line = sys.stdin.readline(1025)
            if not line:
                break
            if len(line) > 1024:
                print("Command too long. Reopen the terminal.", file=sys.stderr)
                return 1
            parts = line.strip().split()
            if not parts:
                continue
            if parts in (["quit"], ["exit"], ["logout"]):
                channel.request("quit")
                return 0
            if parts == ["whoami"]:
                value = channel.request("identity")["identity"]
            elif parts == ["list-runs"]:
                value = channel.request("list")
            elif len(parts) == 2 and parts[0] == "status" and RUN_ID.fullmatch(parts[1]):
                value = channel.request("status", run_id=parts[1])
            else:
                print("Local reads only. Commands: whoami, list-runs, status RUN, quit.", flush=True)
                continue
            print(json.dumps(value, ensure_ascii=True, indent=2), flush=True)
        channel.request("quit")
        return 0
    except HandoffError:
        print("Desktop session unavailable or expired. Reopen it from Pidailey.", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("\nLocal terminal session closed.", file=sys.stderr)
        return 130
    finally:
        if channel is not None:
            channel.close()




MAX_BOOTSTRAP = 256


def _windows_metadata(args):
    # Only a metadata-only inherited bootstrap handle, parent PID and parent
    # creation time. The actual data endpoints are not argv values or globally
    # inheritable handles. No paths, credentials, or operation input.
    if (len(args) != 3 or not all(isinstance(x, str) and re.fullmatch(r"[1-9][0-9]{0,19}", x) for x in args)):
        raise _invalid()
    boot, pid, created = map(int, args)
    if boot < 4 or boot >= 2**64-1 or pid > 2**32-1 or created >= 2**64:
        raise _invalid()
    return boot, pid, created


def _windows_bootstrap_metadata(payload, expected_pid, boot, max_handle):
    # Exactly one bounded EOF-terminated frame from verified parent. Numeric
    # handles are valid only in the process whose PID is named in this frame.
    if (not isinstance(payload, bytes) or not 0 < len(payload) <= MAX_BOOTSTRAP
            or not payload.endswith(b"\n") or payload.count(b"\n") != 1
            or not _integer(expected_pid, 1, 2**32-1)
            or not _integer(boot, 4, max_handle-1)):
        raise _invalid()
    try:
        value = json.loads(payload.decode("ascii"), object_pairs_hook=_unique)
    except (ValueError, UnicodeError, RecursionError, HandoffError):
        raise _invalid() from None
    if (not _object(value, ("v", "pid", "read", "write"))
            or type(value["v"]) is not int or value["v"] != 1
            or type(value["pid"]) is not int or value["pid"] != expected_pid
            or not _integer(value["read"], 4, max_handle-1)
            or not _integer(value["write"], 4, max_handle-1)
            or len({boot, value["read"], value["write"]}) != 3):
        raise _invalid()
    return value["read"], value["write"]


def _windows_accept(args):
    """Direct Windows child + metadata-only bootstrap and private data pipes.

    No public/named listening endpoint or token is opened. PID and creation
    time bind the live parent instance; token user SID and session must match.
    OS same-user compromise is outside this protection boundary.
    """
    if sys.platform != "win32":
        raise _invalid()
    boot_value, expected_pid, expected_created = _windows_metadata(args)
    if os.getppid() != expected_pid:
        raise _invalid()
    import ctypes
    from ctypes import wintypes as wt
    import time
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    a = ctypes.WinDLL("advapi32", use_last_error=True)
    def bind(dll, name, result, args):
        fn = getattr(dll, name)
        fn.restype, fn.argtypes = result, args
        return fn
    handle = wt.HANDLE
    dword = wt.DWORD
    ptr = ctypes.c_void_p
    pdword = ctypes.POINTER(dword)
    boolean = wt.BOOL
    open_process = bind(k, "OpenProcess", handle, [dword,boolean,dword])
    get_current = bind(k, "GetCurrentProcess",handle,[])
    close = bind(k, "CloseHandle",boolean,[handle])
    wait = bind(k,"WaitForSingleObject",dword,[handle,dword])
    get_type = bind(k,"GetFileType",dword,[handle])
    get_flags = bind(k,"GetHandleInformation",boolean,[handle,pdword])
    set_flags = bind(k,"SetHandleInformation",boolean,[handle,dword,dword])
    get_std = bind(k,"GetStdHandle",handle,[dword])
    get_times = bind(k,"GetProcessTimes",boolean,[handle,*[ctypes.POINTER(wt.FILETIME)]*4])
    open_token = bind(a,"OpenProcessToken",boolean,[handle,dword,ctypes.POINTER(handle)])
    token_info = bind(a,"GetTokenInformation",boolean,[handle,dword,ptr,dword,pdword])
    is_sid = bind(a,"IsValidSid",boolean,[ptr])
    equal_sid = bind(a,"EqualSid",boolean,[ptr,ptr])
    peek = bind(k,"PeekNamedPipe",boolean,[handle,ptr,dword,pdword,pdword,pdword])
    read_file = bind(k,"ReadFile",boolean,[handle,ptr,dword,pdword,ptr])
    write_file = bind(k,"WriteFile",boolean,[handle,ptr,dword,pdword,ptr])
    parent = None
    tokens = []
    accepted_handles = []
    max_handle = (1 << (ctypes.sizeof(ptr)*8))-1
    if boot_value >= max_handle:
        raise _invalid()
    boot_handle = handle(boot_value)
    try:
        # The single inherited handle carries no account metadata. It is
        # accepted only as a pipe, never as stdio or another object; clear
        # inheritance immediately. Data handles are duplicated directly into
        # this child with inherit=false and must ALREADY be non-inheritable.
        standard = {get_std(x & 0xffffffff) for x in (-10,-11,-12)}
        def accept_pipe(h, *, bootstrap):
            if h.value in standard or get_type(h) != 3:  # FILE_TYPE_PIPE
                raise _invalid()
            flags=dword()
            if not get_flags(h,ctypes.byref(flags)):
                raise _invalid()
            if bootstrap:
                if not set_flags(h,1,0) or not get_flags(h,ctypes.byref(flags)):
                    raise _invalid()
            if flags.value & 1:
                raise _invalid()
            accepted_handles.append(h)
        accept_pipe(boot_handle,bootstrap=True)
        # PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, no write rights.
        parent = open_process(0x00101000,False,expected_pid)
        if not parent or wait(parent,0) != 0x102: # WAIT_TIMEOUT = live process
            raise _invalid()
        created,exited,kernel,user=(wt.FILETIME() for _ in range(4))
        if (not get_times(parent,*map(ctypes.byref,(created,exited,kernel,user)))
                or (created.dwHighDateTime<<32 | created.dwLowDateTime) != expected_created):
            raise _invalid()
        class SidAttributes(ctypes.Structure):
            _fields_=[("Sid",ptr),("Attributes",dword)]
        class TokenUser(ctypes.Structure):
            _fields_=[("User",SidAttributes)]
        def token_for(process):
            token=handle()
            if not open_token(process,8,ctypes.byref(token)): # TOKEN_QUERY
                raise _invalid()
            tokens.append(token)
            needed=dword()
            if token_info(token,1,None,0,ctypes.byref(needed)) or not 0 < needed.value <= 64*1024:
                raise _invalid()
            size=needed.value
            buffer=ctypes.create_string_buffer(size)
            if not token_info(token,1,buffer,size,ctypes.byref(needed)) or not ctypes.sizeof(TokenUser) <= needed.value <= size:
                raise _invalid()
            sid=ctypes.cast(buffer,ctypes.POINTER(TokenUser)).contents.User.Sid
            if not sid or not is_sid(sid):
                raise _invalid()
            session=dword();length=dword()
            if not token_info(token,12,ctypes.byref(session),ctypes.sizeof(session),ctypes.byref(length)) or length.value != ctypes.sizeof(session):
                raise _invalid()
            return buffer,sid,session.value
        parent_buffer,parent_sid,parent_session=token_for(parent)
        own_buffer,own_sid,own_session=token_for(get_current())
        if not equal_sid(parent_sid,own_sid) or parent_session != own_session:
            raise _invalid()
        # Keep buffers alive until comparison completes; no SID is serialized.
        del parent_buffer,own_buffer
        for token in tokens:
            close(token)
        tokens.clear()

        # The verified live parent closes the bootstrap write end immediately
        # after one bounded frame. Require EOF before accepting data handles;
        # reject replay, a second frame, or a writer left open. An unrelated
        # process accidentally inheriting only the bootstrap read end could
        # consume these numbers, but cannot use the child-relative endpoints.
        deadline=time.monotonic()+20
        packet=bytearray()
        while True:
            if wait(parent,0) != 0x102 or time.monotonic()>=deadline:
                raise _invalid()
            available=dword()
            if not peek(boot_handle,None,0,None,ctypes.byref(available),None):
                if ctypes.get_last_error() == 109:  # ERROR_BROKEN_PIPE = EOF
                    break
                raise _invalid()
            if not available.value:
                time.sleep(.02);continue
            if len(packet)+available.value>MAX_BOOTSTRAP or b"\n" in packet:
                raise _invalid()
            count=available.value
            buffer=ctypes.create_string_buffer(count);got=dword()
            if not read_file(boot_handle,buffer,count,ctypes.byref(got),None) or not 0 < got.value <= count:
                raise _invalid()
            packet.extend(buffer.raw[:got.value])
        read_value,write_value=_windows_bootstrap_metadata(bytes(packet),os.getpid(),boot_value,max_handle)
        if not close(boot_handle):raise _invalid()
        accepted_handles.remove(boot_handle)
        read_handle,write_handle=handle(read_value),handle(write_value)
        accept_pipe(read_handle,bootstrap=False)
        accept_pipe(write_handle,bootstrap=False)

        class InheritedPipes:
            def __init__(self):
                self._read=read_handle;self._write=write_handle
                self._parent=parent;self._closed=False
                self._buffer=bytearray()
            def makefile(self, mode):
                if mode != "rb":raise _invalid()
                return self
            def close(self):
                if not self._closed:
                    self._closed=True
                    for h in (self._read,self._write,self._parent):close(h)
            def _live(self):
                if self._closed or wait(self._parent,0) != 0x102:
                    raise _invalid()
            def sendall(self, data):
                self._live()
                if not isinstance(data,bytes) or not 0 < len(data) <= MAX_REQUEST:
                    raise _invalid()
                # One bounded request at a time on parent-created private
                # pipe. Native watchdog owns the child process lifetime.
                b=ctypes.create_string_buffer(data);written=dword()
                if not write_file(self._write,b,len(data),ctypes.byref(written),None) or written.value != len(data):
                    raise _invalid()
            def readline(self, limit):
                deadline=time.monotonic()+20
                while True:
                    self._live()
                    at=self._buffer.find(b"\n")
                    if at>=0:
                        length=min(at+1,limit);value=bytes(self._buffer[:length]);del self._buffer[:length];return value
                    if len(self._buffer)>=limit:
                        value=bytes(self._buffer[:limit]);del self._buffer[:limit];return value
                    if time.monotonic()>=deadline:raise _invalid()
                    available=dword()
                    if not peek(self._read,None,0,None,ctypes.byref(available),None):raise _invalid()
                    if not available.value:
                        time.sleep(.02);continue
                    count=min(available.value,limit-len(self._buffer),4096)
                    b=ctypes.create_string_buffer(count);got=dword()
                    if not read_file(self._read,b,count,ctypes.byref(got),None) or not 0 < got.value <= count:
                        raise _invalid()
                    self._buffer.extend(b.raw[:got.value])
        return InheritedPipes()
    except (HandoffError,OSError,ValueError,TypeError,OverflowError):
        for token in tokens:close(token)
        if parent:close(parent)
        for h in accepted_handles:close(h)
        raise _invalid() from None


if __name__ == "__main__":
    # Bundled native receiver: the exact same source is passed through an
    # immutable sealed anonymous file descriptor to isolated system Python.
    # This entry does not accept an alternate path or CLI operation.
    if sys.platform == "win32" and len(sys.argv) == 5 and sys.argv[0] == "-c" and sys.argv[1] == "--desktop-handoff-windows-bootstrap":
        raise SystemExit(_run_channel(sys.argv[2:]))
    if sys.argv[1:] != ["--desktop-handoff"]:
        print("Desktop session unavailable or expired. Reopen it from Pidailey.", file=sys.stderr)
        raise SystemExit(1)
    if sys.argv[0] == "/proc/self/fd/12":
        try:
            os.close(12)
        except OSError:
            raise SystemExit(1) from None
    raise SystemExit(run())
