"""Owner-bound Windows local workflow artifact verifier (private candidate).

No generic Store activation. Only LocalWorkspace's verified account/graph/
attempt transaction may invoke this internal function after checking assignment.
External input is a single basename, never a full path. No execution, upload,
media decoding, or cloud authority. Win32 byte verification is manifest-only.
"""
from __future__ import annotations
from dataclasses import dataclass
from pathlib import Path
import sys
import time

from .artifacts import (ArtifactError, CHUNK_BYTES, MAX_ARTIFACT_BYTES,
                        MAX_VERIFY_SECONDS, _deadline_guard, _stream_digest,
                        valid_artifact_name)
from .store import RUN, IDENT, StoreError
from .windows_local import (API, PathGuard, ObjectInfo, object_identity,
                            path_parts, validate_acl, _same_path)

ERROR = "Local Windows artifact unavailable or changed."


@dataclass(frozen=True)
class FileInfo:
    object: ObjectInfo
    size: int
    created: int
    modified: int


def file_identity(info,serial):
    try:
        if type(info) is not FileInfo or type(info.size) is not int or not 0 < info.size <= MAX_ARTIFACT_BYTES:
            raise ArtifactError(ERROR)
        identity=object_identity(info.object,serial=serial,directory=False)
        if type(info.created) is not int or type(info.modified) is not int:
            raise ArtifactError(ERROR)
        return identity,info.object.attrs,info.object.links,info.size,info.created,info.modified
    except StoreError:
        raise ArtifactError(ERROR) from None


def _scope(root,rid,sid,attempt,name):
    if (not isinstance(root,Path) or not root.is_absolute()
            or type(rid) is not str or RUN.fullmatch(rid) is None
            or type(sid) is not str or IDENT.fullmatch(sid) is None
            or type(attempt) is not int or not 1<=attempt<=8
            or not valid_artifact_name(name)):
        raise ArtifactError(ERROR)
    return root/"workflow-runs"/rid/sid/f"attempt-{attempt}"


class ArtifactAPI(API):
    """Exact same guarded NTFS volume/path/ACL API plus locked artifact reading."""
    def __init__(self):
        super().__init__()
        c=self.c
        self._buffer=c.create_string_buffer(CHUNK_BYTES)
        fn=self.kernel.ReadFile
        fn.restype=self.B
        fn.argtypes=[self.H,c.c_void_p,self.D,c.POINTER(self.D),c.c_void_p]
        self._read=fn

    def open_artifact(self,path):
        # Generic read + READ_CONTROL. SHARE_READ only: existing writable or
        # delete handle conflicts, and no new writer/deleter can open while held.
        # No reparse follow. Never open for write, no backup privilege or copy.
        h=self.create(path,0x80000000|0x20000,0x1,None,3,
                      0x00200000|0x08000000,None)
        if h in (None,self.invalid):
            raise ArtifactError(ERROR)
        return h

    def artifact_info(self,handle):
        raw=self.INFO()
        if self.file_type(handle)!=1 or not self.file_info(handle,self.c.byref(raw)):
            raise ArtifactError(ERROR)
        combine=lambda low,high:(high<<32)|low
        obj=ObjectInfo(raw.volume,combine(raw.id_low,raw.id_high),raw.attrs,raw.links)
        return FileInfo(obj,combine(raw.size_low,raw.size_high),
                        combine(raw.created.lo,raw.created.hi),
                        combine(raw.modified.lo,raw.modified.hi))

    def read_artifact(self,handle,count):
        if type(count) is not int or not 0<count<=CHUNK_BYTES:
            raise ArtifactError(ERROR)
        received=self.D()
        if not self._read(handle,self._buffer,count,self.c.byref(received),None) or received.value>count:
            raise ArtifactError(ERROR)
        return self._buffer[:received.value]


def _verify(api,user,root,folder,name,deadline):
    """Testable exact handle algorithm; actual Win32 API only in public wrapper."""
    _deadline_guard(deadline)
    with PathGuard(api,user,str(root)) as guard:
        guard.open(str(root.parent),directory=True,private=True,protected=True)
        guard.open(str(root),directory=True,private=True,protected=True)
        guard.open(str(root/"workflow-runs"),directory=True,private=True,protected=True)
        # All generated run/stage/attempt directories have explicitly protected
        # private ACL. Revalidate each, not merely the final directory.
        run=folder.parent.parent
        stage=folder.parent
        for item in (run,stage,folder):
            guard.open(str(item),directory=True,private=True,protected=True)
        drive,parts=path_parts(str(folder))
        if drive!=guard.drive:
            raise ArtifactError(ERROR)
        leaf=guard.guid.rstrip("\\")+"\\"+"\\".join(parts+[name])
        _deadline_guard(deadline)
        handle=api.open_artifact(leaf)
        try:
            before=api.artifact_info(handle)
            first=file_identity(before,guard.serial)
            if not _same_path(api.final_path(handle),leaf):
                raise ArtifactError(ERROR)
            # Artifact applications may inherit owner/System-only ACL from the
            # protected attempt folder. Protected leaf DACL not mandatory.
            validate_acl(api.acl(handle),user,private=True,directory=False)
            digest=_stream_digest(lambda n:api.read_artifact(handle,n),before.size,deadline)
            if file_identity(api.artifact_info(handle),guard.serial)!=first or not _same_path(api.final_path(handle),leaf):
                raise ArtifactError(ERROR)
            validate_acl(api.acl(handle),user,private=True,directory=False)
            guard.recheck()
            _deadline_guard(deadline)
            return {"artifact_name":name,"sha256":digest,"size_bytes":before.size}
        finally:
            api.close(handle)


def verify_scoped_artifact(root,rid,sid,attempt,name):
    """Internal LocalWorkspace Windows operation after authenticated DB gates."""
    if sys.platform!="win32":
        raise ArtifactError(ERROR)
    try:
        folder=_scope(root,rid,sid,attempt,name)
        api=ArtifactAPI()
        return _verify(api,api.user_sid(),root,folder,name,time.monotonic()+MAX_VERIFY_SECONDS)
    except ArtifactError:
        raise
    except (StoreError,OSError,ValueError,TypeError,AttributeError,OverflowError):
        raise ArtifactError(ERROR) from None
