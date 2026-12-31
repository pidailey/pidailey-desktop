"""Inactive future bundled Windows Local SDK write terminal v2.
Direct duplicated anonymous pipe child only. Never a Server SDK credential or shell.
"""
import json
import os
import re
import socket
import struct
import sys

RUN=re.compile(r"local-[a-z0-9][a-z0-9_-]{0,54}")
INSTANCE=re.compile(r"[a-f0-9]{32}")
ACCOUNT=re.compile(r"[A-Za-z0-9_-]{21}[AQgw]")
CHALLENGE=re.compile(r"[A-Za-z0-9_-]{32}")
REFERENCE=re.compile(r"https://www\.youtube\.com/watch\?v=[A-Za-z0-9_-]{11}")
STAGES={
    "short-v7":("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-reference":("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-topic":("01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"),
    "clip-v9":("01-autoclip","02-upload"),
}
TYPES={"short-v7":("original","reference"),"video-v8-reference":("reference",),"video-v8-topic":("original",),"clip-v9":("reference",)}
AGENTS={"chatgpt","gemini","claude","muse"}
MAX_REV=2**31-1
MAX_RESPONSE=65536
MAX_REQUEST=8192


class Denied(Exception):
    pass


def check(condition):
    if not condition:
        raise Denied()


def match(value,pattern):
    return type(value) is str and pattern.fullmatch(value) is not None


def integer(value,lo,hi):
    return type(value) is int and lo<=value<=hi


def exact(value,fields):
    check(type(value) is dict and set(value)==set(fields))


def unique(pairs):
    out={}
    for k,v in pairs:
        check(k not in out)
        out[k]=v
    return out


def safe(value,maximum):
    return type(value) is str and 0<len(value)<=maximum and value.isprintable() and value.strip()==value


def _invalid():
    return Denied()

HandoffError=Denied
_integer=integer
_unique=unique
def _object(value,fields):
    return type(value) is dict and set(value)==set(fields)

def accept():
    check(sys.platform=="win32" and sys.stdin.isatty() and sys.stdout.isatty())
    return _windows_accept(sys.argv[2:])


def run_row(value):
    exact(value,("run_id","graph","title","state","revision","execution_mode"))
    check(match(value["run_id"],RUN) and value["graph"] in STAGES and safe(value["title"],200)
          and safe(value["state"],200) and integer(value["revision"],1,MAX_REV)
          and value["execution_mode"]=="local")


def read_projection(op,value,kwargs):
    if op=="list":
        check(type(value) is list and len(value)<=100)
        ids=set()
        for row in value:
            run_row(row);check(row["run_id"] not in ids);ids.add(row["run_id"])
    elif op=="status" and value is not None:
        exact(value,("run","stages"))
        run_row(value["run"]);check(value["run"]["run_id"]==kwargs["run_id"])
        check(type(value["stages"]) is list and len(value["stages"])<=128)
        ids=set()
        for stage in value["stages"]:
            exact(stage,("id","agent","state","attempt"))
            check(safe(stage["id"],100) and safe(stage["agent"],100) and safe(stage["state"],100)
                  and integer(stage["attempt"],0,MAX_REV) and stage["id"] not in ids)
            ids.add(stage["id"])


class Channel:
    def __init__(self,sock):
        self.sock=sock;self.reader=sock.makefile("rb");self.seq=0;self.identity=None
    def close(self):
        self.reader.close();self.sock.close()
    def request(self,op,**kwargs):
        allowed={"hello":{"pid"},"identity":set(),"list":set(),"status":{"run_id"},"prepare_create":{"request"},
                 "prepare_delete":{"run_id"},"commit_intent":{"challenge","confirmation"},"cancel":set(),"quit":set()}
        check(op in allowed and set(kwargs)==allowed[op])
        check((self.seq==0)==(op=="hello"))
        body={"v":2,"seq":self.seq,"op":op,**kwargs}
        data=json.dumps(body,ensure_ascii=True,separators=(",",":")).encode("ascii")+b"\n"
        check(len(data)<=MAX_REQUEST)
        self.sock.sendall(data)
        line=self.reader.readline(MAX_RESPONSE+1)
        check(0<len(line)<=MAX_RESPONSE and line.endswith(b"\n"))
        response=json.loads(line.decode("utf-8"),object_pairs_hook=unique)
        exact(response,("v","seq","ok","data"))
        check(type(response["v"]) is int and response["v"]==2 and type(response["seq"]) is int
              and response["seq"]==self.seq and response["ok"] is True)
        value=response["data"]
        self.seq+=1
        if op in ("hello","identity"):
            exact(value,("identity","scope","expires_in"))
            exact(value["identity"],("account_id","revision","generation","access","status"))
            uid=value["identity"]
            check(value["scope"]=="local_write" and integer(value["expires_in"],1,900)
                  and match(uid["account_id"],ACCOUNT) and uid["access"]=="full" and uid["status"]=="approved"
                  and integer(uid["revision"],1,2**53-1) and integer(uid["generation"],1,2**53-1))
            if op=="hello":self.identity=dict(uid)
            else:check(uid==self.identity)
        elif op in ("list","status"):read_projection(op,value,kwargs)
        elif op=="quit":check(value is None)
        elif op=="cancel":check(value=={"cancelled":True})
        return value


def ask(label,limit=400):
    print(label,end="",flush=True)
    line=sys.stdin.readline(limit+2)
    if not line or len(line)>limit+1 or not line.endswith("\n"):
        raise Denied()
    value=line.rstrip("\r\n")
    check(value==value.strip() and len(value)<=limit)
    return value


def collect_create():
    run=ask("Run ID (local-…): ",61);check(match(run,RUN))
    graph=ask("Graph (short-v7 / video-v8-topic / video-v8-reference / clip-v9): ",40);check(graph in STAGES)
    kind=ask("Run type ("+" / ".join(TYPES[graph])+"): ",12);check(kind in TYPES[graph])
    title=ask("Title: ",120);check(safe(title,120))
    topic=reference=None
    if kind=="original":
        topic=ask("Topic: ",400);check(safe(topic,400))
    else:
        reference=ask("YouTube URL (https://www.youtube.com/watch?v=…): ",64);check(match(reference,REFERENCE))
    agents=[]
    for step in STAGES[graph]:
        agent=ask(step+" agent (chatgpt / gemini / claude / muse): ",8);check(agent in AGENTS)
        agents.append({"stage":step,"agent":agent})
    check(agents[-1]["agent"]!="muse" and agents[-1]["agent"]!=agents[-2]["agent"]
          and (graph!="clip-v9" or agents[0]["agent"]=="muse"))
    return {"run_id":run,"graph":graph,"title":title,"run_type":kind,"topic":topic,"reference_url":reference,"agents":agents}


def show_plan(plan,op,expected):
    exact(plan,("scope","intent","details","challenge","confirmation","expires_in"))
    check(plan["scope"]=="local_write" and plan["intent"]==op and match(plan["challenge"],CHALLENGE)
          and integer(plan["expires_in"],1,45))
    details=plan["details"]
    if op=="create":
        check(details=={**expected,"agents":{a["stage"]:a["agent"] for a in expected["agents"]}})
    else:
        exact(details,("run_id","graph","run_instance","expected_revision"))
        check(details["run_id"]==expected and details["graph"] in STAGES and match(details["run_instance"],INSTANCE)
              and integer(details["expected_revision"],1,MAX_REV-1))
    phrase=op.upper()+" "+details["run_id"]
    check(plan["confirmation"]==phrase)
    print("Local only. No Server fallback.")
    print(json.dumps(details,ensure_ascii=True,indent=2,sort_keys=True),flush=True)
    if op=="delete":print("This tombstones the run and retains artifact bytes.",flush=True)
    print("Type "+phrase+" to confirm, or anything else to cancel: ",end="",flush=True)
    line=sys.stdin.readline(82)
    return line in (phrase+"\n",phrase+"\r\n")


def receipt(value,plan):
    details=plan["details"];op=plan["intent"]
    field="publication_authorized" if op=="create" else "artifacts_retained"
    exact(value,("op","scope","run_id","graph","run_instance","revision",field))
    check(value["op"]==op and value["scope"]=="local_only" and value["run_id"]==details["run_id"]
          and value["graph"]==details["graph"] and match(value["run_instance"],INSTANCE)
          and integer(value["revision"],1,MAX_REV))
    if op=="create":check(value[field] is False and value["revision"]==1)
    else:check(value[field] is True and value["run_instance"]==details["run_instance"] and value["revision"]==details["expected_revision"]+1)
    return value


def run():
    channel=None;committing=False
    try:
        channel=Channel(accept())
        channel.request("hello",pid=os.getpid())
        print("Pidailey Local SDK | Temporary write access (no Server operations)",flush=True)
        print("Commands: whoami, list-runs, status RUN, create-run, delete-run RUN, quit.",flush=True)
        while True:
            cmd=ask("pidailey local write> ",128)
            words=cmd.split()
            if not words:continue
            if words in (["quit"],["exit"],["logout"]):
                channel.request("quit");return 0
            if words==["whoami"]:
                value=channel.request("identity")
            elif words==["list-runs"]:
                value=channel.request("list")
            elif len(words)==2 and words[0]=="status" and match(words[1],RUN):
                value=channel.request("status",run_id=words[1])
            elif words==["create-run"] or (len(words)==2 and words[0]=="delete-run" and match(words[1],RUN)):
                try:
                    if words[0]=="create-run":
                        op="create";expected=collect_create();plan=channel.request("prepare_create",request=expected)
                    else:
                        op="delete";expected=words[1];plan=channel.request("prepare_delete",run_id=expected)
                    if not show_plan(plan,op,expected):
                        channel.request("cancel");print("Cancelled.",flush=True);continue
                    committing=True
                    result=channel.request("commit_intent",challenge=plan["challenge"],confirmation=plan["confirmation"])
                    value=receipt(result,plan);committing=False
                except KeyboardInterrupt:
                    if committing:raise
                    channel.request("cancel");print("\nCancelled.",flush=True);continue
            else:
                print("Fixed local commands only.",flush=True);continue
            print(json.dumps(value,ensure_ascii=True,indent=2),flush=True)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,Denied,KeyboardInterrupt):
        if committing:
            print("Local action outcome not confirmed. Inspect the current run; do not retry automatically.",file=sys.stderr,flush=True)
        else:
            print("Local write session unavailable or expired. Reopen it from Pidailey.",file=sys.stderr,flush=True)
        return 1
    finally:
        if channel is not None:channel.close()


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



if __name__=="__main__":
    if (sys.platform!="win32" or not sys.flags.isolated or not sys.dont_write_bytecode
            or len(sys.argv)!=5 or sys.argv[:2]!=["-c","--desktop-handoff-windows-write-bootstrap-v2"]):
        raise SystemExit(1)
    raise SystemExit(run())
