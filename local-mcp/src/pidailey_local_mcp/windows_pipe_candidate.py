"""Windows local MCP transport candidate; deliberately not wired to CLI.

No endpoint discovery, external network, caller-supplied executable, arbitrary
file reads, credentials or server commands. Production release binary pin is
empty until trusted signed release + actual Windows target verification.
"""
from __future__ import annotations
import ctypes as c
import hashlib
import ntpath
import re
import sys
import threading
import time
from dataclasses import dataclass

from .wire import LIMIT, Unavailable

PIPE_PREFIX = "\\\\.\\pipe\\Pidailey.MCP."
PIPE_RE = re.compile(re.escape(PIPE_PREFIX) + r"[0-9a-f]{32}\Z")
# Never populate from env, renderer/user argument, web request or mutable
# trust-on-first-use cache. Only a future reviewed packaging step may embed
# hashes from exact verified release executables in the companion wheel.
_TRUSTED_RELEASE_HASHES: frozenset[str] = frozenset()
_NATIVE_NAMES = frozenset(("pidailey.exe", "pidailey-desktop.exe"))
_MAX_EXE = 512 * 1024 * 1024
_MAX_SESSION = 900
_MAX_IO = LIMIT + 4
_POISONED: list[object] = []  # one bounded unresolved OS-owned IO; deny future connect

def valid_displayed_pipe(value: object) -> bool:
    return type(value) is str and PIPE_RE.fullmatch(value) is not None

H = c.c_void_p
D = c.c_uint32
B = c.c_int32
P = c.POINTER(D)
W = c.c_wchar_p
INVALID = c.c_void_p(-1).value
WAIT_OBJECT = 0
WAIT_TIMEOUT = 0x102
ERROR_PENDING = 997
ERROR_INCOMPLETE = 996
ERROR_BROKEN = 109
ERROR_NO_DATA = 232
QUERY = 0x00101000
TOKEN_IS_APP_CONTAINER = 29
PIPE_ACCESS = 0x00100083  # data read/write, read attributes, synchronize only
FLAGS_OVERLAPPED_IDENTIFY = 0x40000000 | 0x00100000 | 0x00010000

class _FileTime(c.Structure):
    _fields_ = (("low",D),("high",D))
class _SidAttributes(c.Structure):
    _fields_ = (("sid",H),("attributes",D))
class _TokenUser(c.Structure):
    _fields_ = (("user",_SidAttributes),)
class _TokenGroups(c.Structure):
    _fields_ = (("count",D),("first",_SidAttributes))
class _Overlapped(c.Structure):
    _fields_ = (("internal",c.c_size_t),("high",c.c_size_t),("offset",D),
                ("offset_high",D),("event",H))
class _FileInfo(c.Structure):
    _fields_ = (("attrs",D),("created",_FileTime),("accessed",_FileTime),
                ("written",_FileTime),("volume",D),("size_hi",D),("size_lo",D),
                ("links",D),("index_hi",D),("index_lo",D))

@dataclass(frozen=True)
class _Identity:
    user: str
    logon: str
    session: int

class _Api:
    def __init__(self):
        if sys.platform != "win32" or _POISONED:
            raise Unavailable()
        self.k=c.WinDLL("kernel32", use_last_error=True)
        self.a=c.WinDLL("advapi32", use_last_error=True)
        def api(dll,name,ret,args):
            f=getattr(dll,name);f.restype=ret;f.argtypes=args;return f
        def k(name,ret,args):return api(self.k,name,ret,args)
        def a(name,ret,args):return api(self.a,name,ret,args)
        self.create_file=k("CreateFileW",H,[W,D,D,H,D,D,H])
        self.close=k("CloseHandle",B,[H])
        self.current=k("GetCurrentProcess",H,[])
        self.current_pid=k("GetCurrentProcessId",D,[])
        self.open_process=k("OpenProcess",H,[D,B,D])
        self.pid=k("GetProcessId",D,[H])
        self.server_pid=k("GetNamedPipeServerProcessId",B,[H,P])
        self.query_image=k("QueryFullProcessImageNameW",B,[H,D,W,P])
        self.times=k("GetProcessTimes",B,[H,*([c.POINTER(_FileTime)]*4)])
        self.wait=k("WaitForSingleObject",D,[H,D])
        self.local_free=k("LocalFree",H,[H])
        self.token=a("OpenProcessToken",B,[H,D,c.POINTER(H)])
        self.token_info=a("GetTokenInformation",B,[H,D,H,D,P])
        self.valid_sid=a("IsValidSid",B,[H])
        self.sid_string=a("ConvertSidToStringSidW",B,[H,c.POINTER(H)])
        self.final_path=k("GetFinalPathNameByHandleW",D,[H,W,D,D])
        self.file_info=k("GetFileInformationByHandle",B,[H,c.POINTER(_FileInfo)])
        self.file_type=k("GetFileType",D,[H])
        self.event=k("CreateEventW",H,[H,B,B,W])
        self.read=k("ReadFile",B,[H,H,D,P,c.POINTER(_Overlapped)])
        self.write=k("WriteFile",B,[H,H,D,P,c.POINTER(_Overlapped)])
        self.result=k("GetOverlappedResult",B,[H,c.POINTER(_Overlapped),P,B])
        self.cancel=k("CancelIoEx",B,[H,c.POINTER(_Overlapped)])
    @staticmethod
    def checked(h):
        if h in (None,0,INVALID):raise Unavailable()
        return h
    def _info(self,token,kind,minimum):
        size=D()
        if self.token_info(token,kind,None,0,c.byref(size)) or not minimum<=size.value<=65536:raise Unavailable()
        capacity=size.value
        # Aligned backing allocation for pointer-containing token structures.
        buf=(c.c_size_t*((capacity+c.sizeof(c.c_size_t)-1)//c.sizeof(c.c_size_t)))()
        if not self.token_info(token,kind,buf,capacity,c.byref(size)) or not minimum<=size.value<=capacity:raise Unavailable()
        return buf,size.value
    def _sid(self,ptr,buf,size):
        # Kernel SID pointer must refer to the bounded token info buffer.
        start=c.addressof(buf);end=start+size
        if not ptr or not start<=ptr<=end-8:raise Unavailable()
        count=c.c_ubyte.from_address(ptr+1).value
        if count>15 or ptr+8+4*count>end or not self.valid_sid(ptr):raise Unavailable()
        text=H()
        if not self.sid_string(ptr,c.byref(text)) or not text.value:raise Unavailable()
        try:
            value=c.wstring_at(text.value)
            if len(value)>184 or re.fullmatch(r"S-1-(?:[0-9]+-)*[0-9]+",value) is None:raise Unavailable()
            return value
        finally:self.local_free(text)
    def identity(self,process):
        token=H()
        if not self.token(process,8,c.byref(token)):raise Unavailable()
        try:
            self.checked(token.value)
            container=D();used=D()
            if not self.token_info(token,TOKEN_IS_APP_CONTAINER,c.byref(container),4,c.byref(used)) or used.value!=4 or container.value!=0:raise Unavailable()
            buf,n=self._info(token,1,c.sizeof(_TokenUser));ptr=_TokenUser.from_buffer(buf).user.sid
            user=self._sid(ptr,buf,n)
            buf,n=self._info(token,28,c.sizeof(_TokenGroups));group=_TokenGroups.from_buffer(buf)
            if group.count!=1 or group.first.attributes&0xc0000000!=0xc0000000:raise Unavailable()
            logon=self._sid(group.first.sid,buf,n)
            if not logon.startswith("S-1-5-5-"):raise Unavailable()
            session=D();size=D()
            if not self.token_info(token,12,c.byref(session),4,c.byref(size)) or size.value!=4 or session.value==0:raise Unavailable()
            return _Identity(user,logon,session.value)
        finally:
            if token.value:self.close(token)
    def inspect(self,process,pid,expected):
        if self.pid(process)!=pid or self.wait(process,0)!=WAIT_TIMEOUT or self.identity(process)!=expected:raise Unavailable()
        creation,exit,kernel,user=(_FileTime() for _ in range(4))
        if not self.times(process,*(c.byref(v) for v in (creation,exit,kernel,user))):raise Unavailable()
        timestamp=(creation.high<<32)|creation.low
        n=D(32768);path=c.create_unicode_buffer(n.value)
        if not self.query_image(process,0,path,c.byref(n)) or not 3<=n.value<=1024 or timestamp==0:raise Unavailable()
        value=path[:n.value]
        if not _absolute_image(value):raise Unavailable()
        return timestamp,value

def _absolute_image(value):
    if type(value) is not str or re.match(r"^[A-Za-z]:\\",value) is None or len(value)>1024:return False
    parts=value[3:].split("\\")
    return bool(parts) and all(part and part not in {".",".."} and not part.endswith((" ",".")) and not part.startswith(" ")
        and not any(ord(ch)<32 or ord(ch)==127 or ch in '<>:"/|?*' for ch in part) for part in parts)

@dataclass(frozen=True)
class _FilePin:
    volume:int
    index:int
    size:int
    modified:int

def _file_pin(a,handle,path):
    info=_FileInfo()
    if a.file_type(handle)!=1 or not a.file_info(handle,c.byref(info)):raise Unavailable()
    size=(info.size_hi<<32)|info.size_lo;index=(info.index_hi<<32)|info.index_lo
    if not index or not 0<size<=_MAX_EXE or info.links!=1 or info.attrs&(0x10|0x400|0x1000|0x40000|0x400000):raise Unavailable()
    final=c.create_unicode_buffer(32768)
    n=a.final_path(handle,final,len(final),0)
    if not 0<n<len(final) or not final.value.startswith("\\\\?\\") or ntpath.normcase(final.value[4:])!=ntpath.normcase(path):raise Unavailable()
    return _FilePin(info.volume,index,size,(info.written.high<<32)|info.written.low)

def _pin_image(a,path,hashes):
    # Only OS-observed executable. Share-read only: hold against replacement
    # or concurrent writes for the lifetime of this connection.
    handle=a.checked(a.create_file(path,0x00100081,1,None,3,0x00200000|0x08000000,None))
    try:
        pin=_file_pin(a,handle,path);hasher=hashlib.sha256();received=0
        deadline=time.monotonic()+10.0;buf=c.create_string_buffer(65536)
        while received<pin.size:
            if time.monotonic()>=deadline:raise Unavailable()
            count=D();need=min(len(buf),pin.size-received)
            if not a.read(handle,buf,need,c.byref(count),None) or not 0<count.value<=need:raise Unavailable()
            hasher.update(buf.raw[:count.value]);received+=count.value
        if hasher.hexdigest() not in hashes or _file_pin(a,handle,path)!=pin or time.monotonic()>=deadline:raise Unavailable()
        return handle,pin
    except BaseException:a.close(handle);raise

class WindowsPipe:
    """Socket-shaped fixed protocol transport; no production CLI call site."""
    def __init__(self,a,handle,process,pid,identity,image,created,path,pin):
        self._a=a;self._h=handle;self._process=process;self._pid=pid;self._identity=identity
        self._image=image;self._created=created;self._path=path;self._pin=pin
        self._timeout=35.;self._deadline=time.monotonic()+_MAX_SESSION;self._read_deadline=None
        self._lock=threading.RLock();self._closing=threading.Event()
    def settimeout(self,seconds):
        with self._lock:
            if self._closing.is_set() or type(seconds) not in (int,float) or not 1<=seconds<=75:raise Unavailable()
            self._timeout=float(seconds)
    def _alive(self):
        if _POISONED or self._closing.is_set() or self._h is None or time.monotonic()>=self._deadline:raise Unavailable()
        if self._a.inspect(self._process,self._pid,self._identity)!=(self._created,self._path) or _file_pin(self._a,self._image,self._path)!=self._pin:raise Unavailable()
    def _abort(self,event,over,buffer):
        try:
            self._a.cancel(self._h,c.byref(over))
            if self._a.wait(event,2000)==WAIT_OBJECT:return True
        except BaseException:
            # Ctrl+C or another asynchronous exception during cancellation
            # cannot be treated as completed native I/O.
            pass
        _POISONED.append((event,over,buffer))
        return False
    def _io(self,buffer,size,writing,deadline):
        if _POISONED or self._closing.is_set() or self._h is None or time.monotonic()>=deadline or not 0<size<=_MAX_IO:raise Unavailable()
        a=self._a;event=a.checked(a.event(None,1,0,None));over=_Overlapped(event=event);release=True;pending_active=True
        try:
            started=(a.write if writing else a.read)(self._h,buffer,size,None,c.byref(over))
            if started:pending_active=False
            else:
                error=c.get_last_error()
                if error!=ERROR_PENDING:pending_active=False
                if error in (ERROR_BROKEN,ERROR_NO_DATA):raise EOFError()
                if error!=ERROR_PENDING:raise Unavailable()
                while True:
                    remaining=deadline-time.monotonic()
                    if remaining<=0 or self._closing.is_set() or a.wait(self._process,0)!=WAIT_TIMEOUT:
                        release=self._abort(event,over,buffer);pending_active=False;raise Unavailable()
                    status=a.wait(event,max(1,min(50,int(remaining*1000))))
                    if status==WAIT_OBJECT:pending_active=False;break
                    if status!=WAIT_TIMEOUT:
                        release=self._abort(event,over,buffer);pending_active=False;raise Unavailable()
            count=D()
            if not a.result(self._h,c.byref(over),c.byref(count),0):
                error=c.get_last_error()
                if error in (ERROR_PENDING,ERROR_INCOMPLETE):release=self._abort(event,over,buffer);pending_active=False
                if error in (ERROR_BROKEN,ERROR_NO_DATA):raise EOFError()
                raise Unavailable()
            if not 0<count.value<=size or self._closing.is_set() or time.monotonic()>=deadline:raise Unavailable()
            return count.value
        finally:
            if pending_active and release:
                release=self._abort(event,over,buffer)
            if release:a.close(event)
    def sendall(self,data):
        with self._lock:
            try:
                self._alive()
                if type(data) is not bytes or not 4<len(data)<=_MAX_IO or int.from_bytes(data[:4],"big")!=len(data)-4:raise Unavailable()
                deadline=min(self._deadline,time.monotonic()+5.);used=0
                while used<len(data):
                    part=data[used:];buf=c.create_string_buffer(part,len(part))
                    used+=self._io(buf,len(part),True,deadline)
                self._read_deadline=min(self._deadline,time.monotonic()+self._timeout)
            except BaseException:self.close();raise
    def recv(self,size):
        with self._lock:
            try:
                if self._read_deadline is None or type(size) is not int or not 0<size<=_MAX_IO:raise Unavailable()
                self._alive();buf=c.create_string_buffer(size)
                count=self._io(buf,size,False,self._read_deadline)
                return buf.raw[:count]
            except BaseException:self.close();raise
    def close(self):
        # Signal a queued/active operation before acquiring its lock. No
        # concurrent CloseHandle can race a live OVERLAPPED buffer.
        self._closing.set()
        with self._lock:
            # Retained poisoned allocations remain process-lifetime safe.
            for key in ("_h","_image","_process"):
                handle=getattr(self,key,None);setattr(self,key,None)
                if handle is not None:self._a.close(handle)

def _connect(path,hashes,*,fixture_pid=None):
    if not valid_displayed_pipe(path) or not hashes or any(re.fullmatch("[0-9a-f]{64}",h) is None for h in hashes):raise Unavailable()
    if fixture_pid is not None and (type(fixture_pid) is not int or fixture_pid<=4):raise Unavailable()
    try:a=_Api()
    except (AttributeError,OSError,Unavailable):raise Unavailable() from None
    pipe=process=image=None
    try:
        expected=a.identity(a.current())
        # One local CreateFile; no WaitNamedPipe, retries, discovery or remote.
        pipe=a.checked(a.create_file(path,PIPE_ACCESS,0,None,3,FLAGS_OVERLAPPED_IDENTIFY,None))
        if a.file_type(pipe)!=3:raise Unavailable()
        pid=D()
        if not a.server_pid(pipe,c.byref(pid)) or pid.value<=4 or pid.value==a.current_pid() or fixture_pid is not None and pid.value!=fixture_pid:raise Unavailable()
        process=a.checked(a.open_process(QUERY,0,pid.value))
        timestamp,observed=a.inspect(process,pid.value,expected)
        if fixture_pid is None and ntpath.basename(observed).lower() not in _NATIVE_NAMES:raise Unavailable()
        image,pin=_pin_image(a,observed,hashes)
        again=D()
        if not a.server_pid(pipe,c.byref(again)) or again.value!=pid.value or a.inspect(process,pid.value,expected)!=(timestamp,observed):raise Unavailable()
        result=WindowsPipe(a,pipe,process,pid.value,expected,image,timestamp,observed,pin)
        pipe=process=image=None
        return result
    except (OSError,ValueError,TypeError,Unavailable):raise Unavailable() from None
    finally:
        for handle in (pipe,image,process):
            if handle is not None:a.close(handle)

def connect_approved_pipe(displayed_path):
    """Future production activation only after verified immutable release pins.

    Native server must separately approve exact client; opening this stream
    alone never authenticates a Pidailey account or authorizes any operation.
    """
    if not _TRUSTED_RELEASE_HASHES:raise Unavailable()
    return _connect(displayed_path,_TRUSTED_RELEASE_HASHES)
