"""Windows local-workspace and native pipe guards (candidate until native QA).

Same Windows user is the trust boundary. Native host must verify its authenticated
Pidailey principal and own trusted installed worker bytes. This module rejects
ambiguous OS objects; it is not protection against same-SID code or administrators.
Only local fixed NTFS directories with non-reparse held handles are supported.
"""
from __future__ import annotations

from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
from pathlib import PureWindowsPath
import os
import re
import sys

from .store import StoreError

SYSTEM = "S-1-5-18"
ADMINISTRATORS = "S-1-5-32-544"
TRUSTED_INSTALLER = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464"
SID = re.compile(r"S-1-(?:[0-9]+-)*[0-9]+\Z")
VOLUME = re.compile(r"\\\\\?\\Volume\{[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}\}\\\Z")
RESERVED = {"CON","PRN","AUX","NUL","CLOCK$","CONIN$","CONOUT$",
            *(f"COM{x}" for x in "123456789¹²³"), *(f"LPT{x}" for x in "123456789¹²³")}
FORBIDDEN_ATTRS = 0x400 | 0x40 | 0x1000 | 0x4000 | 0x40000 | 0x400000
DIRECTORY = 0x10
FILE_ALL_ACCESS = 0x001F01FF
GENERIC_ALL = 0x10000000
GENERIC_WRITE = 0x40000000
# Shared ancestor may permit adding new siblings. It must not permit
# untrusted identities to replace/delete the existing path or change security,
# attributes or reparse state. Ancestor handles also prevent rename/delete.
DANGEROUS_PARENT = 0x10000 | 0x40000 | 0x80000 | 0x40 | 0x10 | 0x100 | GENERIC_ALL | GENERIC_WRITE
DANGEROUS_FILE = DANGEROUS_PARENT | 0x2 | 0x4
INHERIT_ONLY = 0x8
ACL_FLAGS = 0x1F
DACL_PRESENT = 0x4
DACL_PROTECTED = 0x1000
ERROR = "private Windows local workspace unavailable"
NATIVE_IMAGES = {"pidailey.exe","pidailey-desktop.exe"}


def path_parts(value):
    """Reject UNC, device, ADS, aliases/reserved components and ambiguous paths."""
    if type(value) is not str or not 3 <= len(value) <= 1024 or not re.match(r"^[A-Za-z]:\\", value):
        raise StoreError(ERROR)
    drive, suffix = value[:3].upper(), value[3:]
    parts = [] if not suffix else suffix.split("\\")
    if len(parts) > 64:
        raise StoreError(ERROR)
    for part in parts:
        if (not 1 <= len(part) <= 128 or part in (".","..")
                or part.endswith((" ", ".")) or part.startswith(" ")
                or any(ord(c) < 32 or ord(c) == 127 or c in '<>:"/\\|?*' for c in part)
                or part.split(".",1)[0].rstrip(" ").upper() in RESERVED):
            raise StoreError(ERROR)
    return drive, parts


@dataclass(frozen=True)
class Ace:
    kind: int
    flags: int
    mask: int
    sid: str


@dataclass(frozen=True)
class ACL:
    owner: str
    control: int
    aces: tuple[Ace, ...]


@dataclass(frozen=True)
class ObjectInfo:
    volume: int
    file_id: int
    attrs: int
    links: int


def validate_acl(acl, user_sid, *, private=False, protected=False, directory=True):
    if (type(acl) is not ACL or not isinstance(user_sid,str) or not SID.fullmatch(user_sid)
            or not isinstance(acl.owner,str) or not SID.fullmatch(acl.owner)
            or not acl.control & DACL_PRESENT
            or protected and not acl.control & DACL_PROTECTED
            or not 1 <= len(acl.aces) <= 128):
        raise StoreError(ERROR)
    trusted = {user_sid, SYSTEM} if private else {user_sid, SYSTEM, ADMINISTRATORS, TRUSTED_INSTALLER}
    if acl.owner not in trusted or private and acl.owner != user_sid:
        raise StoreError(ERROR)
    owner_allow = 0
    owner_inherits = 0
    for ace in acl.aces:
        if (type(ace) is not Ace or ace.kind not in (0,1) or ace.flags & ~ACL_FLAGS
                or not isinstance(ace.sid,str) or not SID.fullmatch(ace.sid)
                or type(ace.mask) is not int or not 0 <= ace.mask <= 0xFFFFFFFF):
            raise StoreError(ERROR)
        if private:
            # No unknown ACE, including inherit-only entries. Never adopt or
            # repair a preexisting broader ACL; only exact owner/System grants.
            if ace.kind != 0 or ace.sid not in trusted:
                raise StoreError(ERROR)
            if ace.sid == user_sid and not ace.flags & INHERIT_ONLY:
                owner_allow |= ace.mask
            if ace.sid == user_sid and ace.flags & 0x03 == 0x03 and not ace.flags & 0x04:
                owner_inherits |= ace.mask
        elif ace.kind == 0 and not ace.flags & INHERIT_ONLY and ace.sid not in trusted:
            if ace.mask & (DANGEROUS_PARENT if directory else DANGEROUS_FILE):
                raise StoreError(ERROR)
    if private:
        full = lambda mask: bool(mask & GENERIC_ALL or mask & FILE_ALL_ACCESS == FILE_ALL_ACCESS)
        if not full(owner_allow) or directory and not full(owner_inherits):
            raise StoreError(ERROR)


def object_identity(info, *, serial, directory):
    if (type(info) is not ObjectInfo or info.volume != serial or not info.file_id
            or info.attrs & FORBIDDEN_ATTRS or bool(info.attrs & DIRECTORY) != directory
            or not directory and info.links != 1):
        raise StoreError(ERROR)
    return info.volume, info.file_id


def _path_fold(value):
    # ASCII-insensitive only; require exact Unicode character spelling rather
    # than Python Unicode casefold (which can equate distinct NTFS names).
    return value.rstrip("\\").translate(str.maketrans("ABCDEFGHIJKLMNOPQRSTUVWXYZ","abcdefghijklmnopqrstuvwxyz"))


def _same_path(value, expected):
    return type(value) is str and type(expected) is str and _path_fold(value) == _path_fold(expected)


class PathGuard:
    """Held non-delete-shared handles for every existing path component."""
    def __init__(self, api, user_sid, root):
        self.api = api
        self.user_sid = user_sid
        self.drive, self.parts = path_parts(root)
        self.guid,self.serial = api.resolve_fixed_ntfs(self.drive)
        if not VOLUME.fullmatch(self.guid) or not self.serial:
            raise StoreError(ERROR)
        self._stack = ExitStack()
        self._held = []
    def __enter__(self):
        self._stack.__enter__()
        return self
    def __exit__(self,*exc):
        return self._stack.__exit__(*exc)
    def open(self,path,*,directory,private=False,protected=False,ancestors=True):
        drive,parts=path_parts(path)
        if drive!=self.drive:
            raise StoreError(ERROR)
        chain=[(self.guid.rstrip("\\")+"\\",True,False,False)]
        joined=self.guid.rstrip("\\")
        for i,part in enumerate(parts):
            joined+="\\"+part
            last=i==len(parts)-1
            chain.append((joined,directory if last else True,private if last else False,protected if last else False))
        if not parts:
            chain=[(chain[0][0],directory,private,protected)]
        if not ancestors:
            chain=chain[-1:]
        for expected,is_dir,is_private,is_protected in chain:
            previous=next((x for x in self._held if _same_path(x[1],expected)),None)
            if previous:
                handle=previous[0]
            else:
                handle=self.api.open_object(expected,is_dir)
                self._stack.callback(self.api.close,handle)
            identity=object_identity(self.api.info(handle),serial=self.serial,directory=is_dir)
            if not _same_path(self.api.final_path(handle),expected):
                raise StoreError(ERROR)
            validate_acl(self.api.acl(handle),self.user_sid,private=is_private,protected=is_protected,directory=is_dir)
            if previous:
                if previous[2]!=identity or previous[3]!=is_dir:
                    raise StoreError(ERROR)
                # Retain the stricter validation when a previously-held ancestor
                # is later designated as the private runtime parent/root.
                self._held.remove(previous)
                is_private=is_private or previous[4]
                is_protected=is_protected or previous[5]
                validate_acl(self.api.acl(handle),self.user_sid,private=is_private,protected=is_protected,directory=is_dir)
            self._held.append((handle,expected,identity,is_dir,is_private,is_protected))
        return self._held[-1][0]
    def recheck(self):
        if self.api.resolve_fixed_ntfs(self.drive)!=(self.guid,self.serial):
            raise StoreError(ERROR)
        for handle,expected,identity,directory,private,protected in self._held:
            if object_identity(self.api.info(handle),serial=self.serial,directory=directory)!=identity or not _same_path(self.api.final_path(handle),expected):
                raise StoreError(ERROR)
            validate_acl(self.api.acl(handle),self.user_sid,private=private,protected=protected,directory=directory)


class API:
    """Lazy Win32 API bindings; actual calls only on Windows."""
    def __init__(self):
        if sys.platform!="win32":
            raise StoreError(ERROR)
        import ctypes as c
        self.c=c
        self.kernel=c.WinDLL("kernel32",use_last_error=True)
        self.advapi=c.WinDLL("advapi32",use_last_error=True)
        D=c.c_uint32; H=c.c_void_p; B=c.c_int32; W=c.c_wchar_p
        P=c.POINTER(D)
        self.D,self.H,self.B,self.W=D,H,B,W
        class FT(c.Structure):
            _fields_=[("lo",D),("hi",D)]
        class INFO(c.Structure):
            _fields_=[("attrs",D),("created",FT),("accessed",FT),("modified",FT),("volume",D),
                      ("size_high",D),("size_low",D),("links",D),("id_high",D),("id_low",D)]
        class ACL_SIZE(c.Structure):
            _fields_=[("count",D),("in_use",D),("free",D)]
        class SA(c.Structure):
            _fields_=[("nLength",D),("lpSecurityDescriptor",H),("bInheritHandle",B)]
        self.FT,self.INFO,self.ACL_SIZE,self.SA=FT,INFO,ACL_SIZE,SA
        if c.sizeof(INFO)!=52:
            raise StoreError(ERROR)
        self.invalid=c.c_void_p(-1).value
        def bind(lib,name,result,args):
            fn=getattr(lib,name); fn.restype=result; fn.argtypes=args; return fn
        k=lambda name,result,args:bind(self.kernel,name,result,args)
        a=lambda name,result,args:bind(self.advapi,name,result,args)
        self.drive_type=k("GetDriveTypeW",D,[W])
        self.dos_device=k("QueryDosDeviceW",D,[W,W,D])
        self.volume_guid=k("GetVolumeNameForVolumeMountPointW",B,[W,W,D])
        self.volume_info=k("GetVolumeInformationW",B,[W,W,D,P,P,P,W,D])
        self.create=k("CreateFileW",H,[W,D,D,H,D,D,H])
        self.file_info=k("GetFileInformationByHandle",B,[H,c.POINTER(INFO)])
        self.file_type=k("GetFileType",D,[H])
        self.final_name=k("GetFinalPathNameByHandleW",D,[H,W,D,D])
        self.close_handle=k("CloseHandle",B,[H])
        self.local_free=k("LocalFree",H,[H])
        self.create_directory=k("CreateDirectoryW",B,[W,c.POINTER(SA)])
        self.get_current_process=k("GetCurrentProcess",H,[])
        self.open_process=k("OpenProcess",H,[D,B,D])
        self.query_image=k("QueryFullProcessImageNameW",B,[H,D,W,P])
        self.process_times=k("GetProcessTimes",B,[H,c.POINTER(FT),c.POINTER(FT),c.POINTER(FT),c.POINTER(FT)])
        self.process_exit=k("GetExitCodeProcess",B,[H,P])
        self.process_session=k("ProcessIdToSessionId",B,[D,P])
        self.open_process_token=a("OpenProcessToken",B,[H,D,c.POINTER(H)])
        self.token_info=a("GetTokenInformation",B,[H,D,H,D,P])
        self.sid_string=a("ConvertSidToStringSidW",B,[H,c.POINTER(H)])
        self.sid_valid=a("IsValidSid",B,[H])
        self.sid_length=a("GetLengthSid",D,[H])
        self.get_security=a("GetSecurityInfo",D,[H,D,D,c.POINTER(H),c.POINTER(H),c.POINTER(H),c.POINTER(H),c.POINTER(H)])
        self.sd_control=a("GetSecurityDescriptorControl",B,[H,c.POINTER(c.c_uint16),P])
        self.acl_valid=a("IsValidAcl",B,[H])
        self.acl_size=a("GetAclInformation",B,[H,H,D,D])
        self.get_ace=a("GetAce",B,[H,D,c.POINTER(H)])
        self.parse_sd=a("ConvertStringSecurityDescriptorToSecurityDescriptorW",B,[W,D,c.POINTER(H),P])

    def close(self,handle):
        if handle and not self.close_handle(handle):
            raise StoreError(ERROR)

    def _sid(self,ptr,*,low=None,high=None):
        c=self.c
        if not ptr or low is not None and (ptr<low or ptr+8>high) or not self.sid_valid(ptr):
            raise StoreError(ERROR)
        n=self.sid_length(ptr)
        if not 8<=n<=68 or high is not None and ptr+n>high:
            raise StoreError(ERROR)
        value=self.H()
        if not self.sid_string(ptr,c.byref(value)) or not value.value:
            raise StoreError(ERROR)
        try:
            sid=c.wstring_at(value.value)
            if not SID.fullmatch(sid):
                raise StoreError(ERROR)
            return sid
        finally:
            self.local_free(value)

    def user_sid(self,process=None):
        c=self.c
        token=self.H()
        if not self.open_process_token(self.get_current_process() if process is None else process,0x0008,c.byref(token)):
            raise StoreError(ERROR)
        try:
            size=self.D()
            self.token_info(token,1,None,0,c.byref(size)) # TokenUser
            if not 8<=size.value<=65536:
                raise StoreError(ERROR)
            buf=c.create_string_buffer(size.value)
            if not self.token_info(token,1,buf,len(buf),c.byref(size)):
                raise StoreError(ERROR)
            start=c.addressof(buf)
            ptr=c.c_void_p.from_address(start).value
            return self._sid(ptr,low=start,high=start+len(buf))
        finally:
            self.close(token)

    def resolve_fixed_ntfs(self,drive):
        c=self.c
        if self.drive_type(drive)!=3:
            raise StoreError(ERROR)
        device=c.create_unicode_buffer(1024)
        if not self.dos_device(drive[:2],device,len(device)) or not re.fullmatch(r"\\Device\\HarddiskVolume[0-9]+",device.value):
            raise StoreError(ERROR)
        guid=c.create_unicode_buffer(128)
        if not self.volume_guid(drive,guid,len(guid)) or not VOLUME.fullmatch(guid.value) or self.drive_type(guid.value)!=3:
            raise StoreError(ERROR)
        fs=c.create_unicode_buffer(32); serial=self.D(); flags=self.D()
        if not self.volume_info(guid.value,None,0,c.byref(serial),None,c.byref(flags),fs,len(fs)) or fs.value!="NTFS" or not serial.value or not flags.value & 0x8:
            raise StoreError(ERROR)
        return guid.value,serial.value

    def open_object(self,path,directory):
        # READ_CONTROL + FILE_READ_ATTRIBUTES; read/write sharing allows ordinary
        # SQLite access; deliberately omit FILE_SHARE_DELETE. Never follow reparse leaf.
        flags=0x00200000 | (0x02000000 if directory else 0)
        handle=self.create(path,0x00020000|0x80,0x1|0x2,None,3,flags,None)
        if handle in (None,self.invalid):
            raise StoreError(ERROR)
        return handle

    def info(self,handle):
        c=self.c; info=self.INFO()
        if self.file_type(handle)!=1 or not self.file_info(handle,c.byref(info)):
            raise StoreError(ERROR)
        return ObjectInfo(info.volume,(info.id_high<<32)|info.id_low,info.attrs,info.links)

    def final_path(self,handle):
        value=self.c.create_unicode_buffer(2048)
        n=self.final_name(handle,value,len(value),1)
        if not 0<n<len(value):
            raise StoreError(ERROR)
        return value.value

    def acl(self,handle):
        c=self.c; owner=self.H(); dacl=self.H(); sd=self.H()
        # SE_FILE_OBJECT; OWNER_SECURITY_INFORMATION|DACL_SECURITY_INFORMATION.
        if self.get_security(handle,1,0x1|0x4,c.byref(owner),None,c.byref(dacl),None,c.byref(sd))!=0 or not sd.value:
            raise StoreError(ERROR)
        try:
            control=c.c_uint16(); revision=self.D()
            if not owner.value or not dacl.value or not self.sd_control(sd,c.byref(control),c.byref(revision)) or not self.acl_valid(dacl):
                raise StoreError(ERROR)
            size=self.ACL_SIZE()
            if not self.acl_size(dacl,c.byref(size),c.sizeof(size),2) or not 1<=size.count<=128 or not 8<=size.in_use<=65535:
                raise StoreError(ERROR)
            low=dacl.value; high=low+size.in_use
            entries=[]
            for i in range(size.count):
                ptr=self.H()
                if not self.get_ace(dacl,i,c.byref(ptr)) or not ptr.value or ptr.value<low+8 or ptr.value+8>high:
                    raise StoreError(ERROR)
                header=c.string_at(ptr.value,8)
                kind,flags=header[0],header[1]; length=int.from_bytes(header[2:4],"little")
                if kind not in (0,1) or not 16<=length<=size.in_use or ptr.value+length>high:
                    raise StoreError(ERROR)
                mask=int.from_bytes(header[4:8],"little")
                sid=self._sid(ptr.value+8,low=ptr.value+8,high=ptr.value+length)
                entries.append(Ace(kind,flags,mask,sid))
            return ACL(self._sid(owner.value),control.value,tuple(entries))
        finally:
            self.local_free(sd)

    @contextmanager
    def private_attrs(self,user_sid,directory):
        # Explicit owner and protected DACL, even for elevated tokens whose
        # default owner might be Administrators. Never inherit an arbitrary ACL.
        if not SID.fullmatch(user_sid):
            raise StoreError(ERROR)
        c=self.c; sd=self.H(); size=self.D()
        flags="OICI" if directory else ""
        sddl=f"O:{user_sid}D:P(A;{flags};FA;;;SY)(A;{flags};FA;;;{user_sid})"
        if not self.parse_sd(sddl,1,c.byref(sd),c.byref(size)) or not sd.value:
            raise StoreError(ERROR)
        try:
            yield self.SA(c.sizeof(self.SA),sd,0)
        finally:
            self.local_free(sd)

    def make_private_directory(self,path,user_sid):
        with self.private_attrs(user_sid,True) as attrs:
            if not self.create_directory(path,self.c.byref(attrs)):
                raise StoreError(ERROR)

    def make_private_file(self,path,user_sid):
        with self.private_attrs(user_sid,False) as attrs:
            handle=self.create(path,0x40000000,0,self.c.byref(attrs),1,0x80,None) # CREATE_NEW
            if handle in (None,self.invalid):
                raise StoreError(ERROR)
            self.close(handle)

    def parent_valid(self):
        import msvcrt
        c=self.c
        parent=os.getppid()
        if parent<=1 or parent==os.getpid() or any(self.file_type(msvcrt.get_osfhandle(i))!=3 for i in (0,1)):
            return False
        proc=self.open_process(0x1000,False,parent)
        if not proc:
            return False
        try:
            user=self.user_sid()
            if self.user_sid(proc)!=user:
                return False
            parent_session=self.D(); child_session=self.D()
            if not self.process_session(parent,c.byref(parent_session)) or not self.process_session(os.getpid(),c.byref(child_session)) or parent_session.value!=child_session.value:
                return False
            exit_code=self.D()
            if not self.process_exit(proc,c.byref(exit_code)) or exit_code.value!=259:
                return False
            def born(process):
                values=[self.FT() for _ in range(4)]
                if not self.process_times(process,*(c.byref(x) for x in values)):
                    raise StoreError(ERROR)
                return (values[0].hi<<32)|values[0].lo
            if born(proc)>born(self.get_current_process()):
                return False
            name=c.create_unicode_buffer(2048); n=self.D(len(name))
            if not self.query_image(proc,0,name,c.byref(n)) or not 0<n.value<len(name):
                return False
            image=name.value
            if PureWindowsPath(image).name.casefold() not in NATIVE_IMAGES:
                return False
            with PathGuard(self,user,image) as guard:
                guard.open(image,directory=False)
                guard.recheck()
            return os.getppid()==parent and self.process_exit(proc,c.byref(exit_code)) and exit_code.value==259
        finally:
            self.close(proc)


def native_parent_pipe():
    if sys.platform!="win32":
        return False
    try:
        return bool(API().parent_valid())
    except (StoreError,OSError,ValueError,TypeError,AttributeError,OverflowError):
        return False


@contextmanager
def guard_path(path,*,directory=True,private=True,protected=False):
    api=API();user=api.user_sid()
    with PathGuard(api,user,str(path)) as guard:
        guard.open(str(path),directory=directory,private=private,protected=protected)
        yield guard


@contextmanager
def workspace_guard(path,db_name=None):
    """Hold existing trusted account parent, root, run directory and optional DB."""
    api=API();user=api.user_sid()
    with PathGuard(api,user,str(path)) as guard:
        guard.open(str(path.parent),directory=True,private=True,protected=True)
        guard.open(str(path),directory=True,private=True,protected=True)
        guard.open(str(path/"workflow-runs"),directory=True,private=True,protected=True)
        if db_name:
            guard.open(str(path/db_name),directory=False,private=True,protected=True)
        yield guard


@contextmanager
def new_workspace_guard(path):
    """Create only new native-derived parent (if absent) and account root."""
    api=API();user=api.user_sid()
    parent=path.parent
    with PathGuard(api,user,str(path)) as guard:
        # Existing upstream LocalAppData ancestors must be nonreparse and safe.
        guard.open(str(parent.parent),directory=True)
        try:
            parent.lstat()
        except FileNotFoundError:
            # Caller chooses fixed native root. No recursive creation or ACL
            # repair on existing paths, and no adoption of an existing account.
            api.make_private_directory(str(parent),user)
        guard.open(str(parent),directory=True,private=True,protected=True)
        api.make_private_directory(str(path),user)
        guard.open(str(path),directory=True,private=True,protected=True)
        yield guard

def native_workspace_path(account_id):
    """Windows caller's exact account path, independently derived without env."""
    import hashlib
    if sys.platform!="win32" or type(account_id) is not str or not re.fullmatch(r"[A-Za-z0-9_-]{22}",account_id):
        raise StoreError(ERROR)
    import ctypes as c
    import uuid
    ole=c.WinDLL("ole32",use_last_error=True); shell=c.WinDLL("shell32",use_last_error=True)
    H=c.c_void_p; D=c.c_uint32; L=c.c_int32
    ole.CoInitializeEx.restype=L; ole.CoInitializeEx.argtypes=[H,D]
    ole.CoUninitialize.restype=None; ole.CoUninitialize.argtypes=[]
    ole.CoTaskMemFree.restype=None; ole.CoTaskMemFree.argtypes=[H]
    shell.SHGetKnownFolderPath.restype=L; shell.SHGetKnownFolderPath.argtypes=[H,D,H,c.POINTER(H)]
    guid=(c.c_ubyte*16).from_buffer_copy(uuid.UUID("F1B32785-6FBA-4FCF-9D55-7B8E7F157091").bytes_le)
    status=ole.CoInitializeEx(None,2)
    if status not in (0,1):
        raise StoreError(ERROR)
    result=H()
    try:
        if shell.SHGetKnownFolderPath(c.byref(guid),0,None,c.byref(result))!=0 or not result.value:
            raise StoreError(ERROR)
        local=c.wstring_at(result.value)
        path_parts(local)
        expected=PureWindowsPath(local)/"PidaileyLocal-v3"/hashlib.sha256(account_id.encode("ascii")).hexdigest()
        path_parts(str(expected))
        return str(expected)
    finally:
        if result.value:
            ole.CoTaskMemFree(result)
        ole.CoUninitialize()

def create_private_child(path):
    api=API();user=api.user_sid()
    with PathGuard(api,user,str(path)) as guard:
        guard.open(str(path.parent),directory=True,private=True,protected=True)
        api.make_private_directory(str(path),user)
        guard.open(str(path),directory=True,private=True,protected=True)
        guard.recheck()

@contextmanager
def prepare_retry_directory(old, next_attempt):
    """Hold private same-volume parent, old and newly installed attempt handles.

    Never replace/adopt a name. The intermediate name is deterministic so a
    failed or uncertain preparation cannot be retried by ignoring its orphan.
    MOVEFILE_WRITE_THROUGH requests a disk-completed rename; no copy across
    volumes or delayed reboot behavior is allowed. This is not a distributed
    atomic commit with SQLite or a power-loss guarantee on storage hardware.
    """
    if (sys.platform!="win32" or type(next_attempt) is not int or not 2<=next_attempt<=8
            or old.name!=f"attempt-{next_attempt-1}"):
        raise StoreError(ERROR)
    parent=old.parent
    final=parent/f"attempt-{next_attempt}"
    preparing=parent/f"attempt-{next_attempt}.prepare"
    api=API(); user=api.user_sid()
    with PathGuard(api,user,str(final)) as guard:
        for directory in (parent.parent,parent,old):
            guard.open(str(directory),directory=True,private=True,protected=True)
        def absent(path):
            try:path.lstat()
            except FileNotFoundError:return
            raise StoreError(ERROR)
        absent(final); absent(preparing)
        api.make_private_directory(str(preparing),user)
        # Hold and inspect preparing directory, then release only that leaf
        # for the same-volume rename. The original and ancestor guards stay
        # held. Hostile same-SID mutation is outside the threat boundary.
        with PathGuard(api,user,str(preparing)) as source:
            handle=source.open(str(preparing),directory=True,private=True,protected=True)
            before=object_identity(api.info(handle),serial=source.serial,directory=True)
            source.recheck()
            if any(preparing.iterdir()):raise StoreError(ERROR)
        guard.recheck()
        move=api.kernel.MoveFileExW
        move.restype=api.B;move.argtypes=[api.W,api.W,api.D]
        if not move(str(preparing),str(final),0x8): # MOVEFILE_WRITE_THROUGH only
            raise StoreError(ERROR)
        new=guard.open(str(final),directory=True,private=True,protected=True)
        if object_identity(api.info(new),serial=guard.serial,directory=True)!=before:
            raise StoreError(ERROR)
        absent(preparing)
        if any(final.iterdir()):raise StoreError(ERROR)
        guard.recheck()
        yield guard
        guard.recheck()

def workspace_exists(path):
    """Read-only positive/absent check for exact native-selected path.

    Only FileNotFound under held, checked ancestors is absence. Existing
    malformed roots or broad/reparse parents are errors, never fresh workspaces.
    """
    api=API();user=api.user_sid()
    parent=path.parent
    with PathGuard(api,user,str(path)) as guard:
        guard.open(str(parent.parent),directory=True)
        try:
            parent.lstat()
        except FileNotFoundError:
            guard.recheck()
            # Do not race initialization into a guessed empty result.
            try:
                parent.lstat()
            except FileNotFoundError:
                return False
            raise StoreError(ERROR)
        guard.open(str(parent),directory=True,private=True,protected=True)
        try:
            path.lstat()
        except FileNotFoundError:
            guard.recheck()
            try:
                path.lstat()
            except FileNotFoundError:
                return False
            raise StoreError(ERROR)
        guard.open(str(path),directory=True,private=True,protected=True)
        guard.recheck()
        return True
