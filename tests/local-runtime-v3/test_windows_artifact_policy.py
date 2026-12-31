"""Host-independent verifier algorithm tests. Does not assert Win32 execution."""
import hashlib
from pathlib import Path, PureWindowsPath
import time
import tempfile
import unittest
from unittest.mock import patch

from pidailey_mcp.artifacts import ArtifactError, CHUNK_BYTES, MAX_ARTIFACT_BYTES
from pidailey_mcp import artifacts
from pidailey_mcp.store import StoreError
from pidailey_mcp.windows_local import ACL,Ace,ObjectInfo,FILE_ALL_ACCESS,DACL_PRESENT,DACL_PROTECTED
from pidailey_mcp.windows_local_artifacts import FileInfo,file_identity,_scope,_verify
from test_windows_local_policy import API,USER,OTHER,GUID,SERIAL,ROOT

PRIVATE=PureWindowsPath(ROOT)/"PidaileyLocal-v3"
ACCOUNT=PRIVATE/"account"
ATTEMPT=ACCOUNT/"workflow-runs"/"local-clip"/"01-autoclip"/"attempt-1"

class ArtifactFixture(API):
    def __init__(self,data=b"verified fixture"):
        super().__init__()
        self.data=data; self.pos=0; self.reads=[]; self.leaf=None
        self.identity_reads=0; self.acl_reads=0
        self.before=FileInfo(ObjectInfo(SERIAL,99,0x20,1),len(data),10,20)
        self.after=None; self.leaf_acl=None; self.leaf_acl_after=None
        self.mutate_ancestor=None; self.mutate_path=False
    def open_artifact(self,path):
        self.leaf=path
        return self.open_object(path,False)
    def artifact_info(self,handle):
        self.identity_reads+=1
        return self.before if self.identity_reads==1 or self.after is None else self.after
    def acl(self,h):
        if h==self.leaf:
            self.acl_reads+=1
            if self.acl_reads>1 and self.leaf_acl_after is not None:
                return self.leaf_acl_after
            if self.leaf_acl is not None:
                return self.leaf_acl
        return super().acl(h)
    def read_artifact(self,h,n):
        self.reads.append(n)
        if self.mutate_ancestor:
            self.bad[("acl",self.mutate_ancestor)]=ACL(OTHER,DACL_PRESENT,())
        if self.mutate_path:
            self.bad[("path",h)]=h+"-other"
        out=self.data[self.pos:self.pos+n];self.pos+=len(out)
        return out

class WindowsArtifactPolicy(unittest.TestCase):
    def verify(self,api,name="result.mp4"):
        return _verify(api,USER,ACCOUNT,ATTEMPT,name,time.monotonic()+10)

    def test_positive_stream_digest_and_complete_cleanup(self):
        data=b"x"*(CHUNK_BYTES+17)
        api=ArtifactFixture(data)
        self.assertEqual(self.verify(api),{"artifact_name":"result.mp4","sha256":hashlib.sha256(data).hexdigest(),"size_bytes":len(data)})
        self.assertEqual(api.reads,[CHUNK_BYTES,17,1])
        self.assertEqual(len(api.closed),len(set(api.closed)))
        self.assertEqual(set(api.closed),set(api.handles))
        self.assertEqual(api.identity_reads,2)
        self.assertEqual(api.acl_reads,2)

    def test_invalid_scope_and_generic_store_still_disabled(self):
        self.assertFalse(artifacts.WINDOWS_DEVICE_VERIFIED)
        # The pure scope checker requires a fully absolute platform-native
        # root; a drive-relative Windows Path("/private") must remain invalid.
        private = Path(tempfile.gettempdir()).resolve() / "pidailey-policy-fixture"
        self.assertTrue(private.is_absolute())
        self.assertEqual(_scope(private,"local-clip","01-autoclip",1,"result.mp4"),private/"workflow-runs"/"local-clip"/"01-autoclip"/"attempt-1")
        for rid,sid,attempt,name in [("server-id","01-autoclip",1,"a"),("local-clip","../x",1,"a"),
               ("local-clip","01-autoclip",0,"a"),("local-clip","01-autoclip",1,"C:\\file"),
               ("local-clip","01-autoclip",1,"../file"),("local-clip","01-autoclip",1,"file:ads"),
               ("local-clip","01-autoclip",1,"CON.mp4")]:
            with self.assertRaises(ArtifactError):_scope(private,rid,sid,attempt,name)

    def test_windows_manifest_identity_includes_mandatory_roles(self):
        from pidailey_mcp import local_runtime as local
        from pidailey_mcp.human_review import _manifest
        with patch.object(local.sys,"platform","win32"):
            self.assertFalse(local._distinct_artifact_names(["01-autoclip.md","01-AUTOCLIP.MD"]))
            self.assertTrue(local._distinct_artifact_names(["01-autoclip.md","result.mp4"]))
            rows=[dict(run_id="local-clip",stage_id="01-autoclip",attempt=1,role=role,name=name,sha="a"*64,size=1)
                  for role,name in (("report","01-autoclip.md"),("final_video","01-AUTOCLIP.MD"))]
            with self.assertRaises(StoreError):_manifest(rows,"local-clip","submitted")
        with patch.object(local.sys,"platform","linux"):
            self.assertTrue(local._distinct_artifact_names(["01-autoclip.md","01-AUTOCLIP.MD"]))

    def test_reparse_hardlink_wrong_volume_empty_or_oversize_before_read(self):
        bad=[FileInfo(ObjectInfo(SERIAL,99,0x400,1),5,10,20),
             FileInfo(ObjectInfo(SERIAL,99,0x20,2),5,10,20),
             FileInfo(ObjectInfo(SERIAL+1,99,0x20,1),5,10,20),
             FileInfo(ObjectInfo(SERIAL,99,0x20,1),0,10,20),
             FileInfo(ObjectInfo(SERIAL,99,0x20,1),MAX_ARTIFACT_BYTES+1,10,20)]
        for info in bad:
            api=ArtifactFixture();api.before=info
            with self.assertRaises(ArtifactError):self.verify(api)
            self.assertEqual(api.reads,[])
            self.assertIn(api.leaf,api.closed)

    def test_foreign_acl_changed_after_read_or_ancestor_mutation(self):
        foreign=ACL(OTHER,DACL_PRESENT|DACL_PROTECTED,(Ace(0,0,FILE_ALL_ACCESS,OTHER),))
        api=ArtifactFixture();api.leaf_acl=foreign
        with self.assertRaises((ArtifactError,StoreError)):self.verify(api)
        self.assertEqual(api.reads,[])
        api=ArtifactFixture();api.leaf_acl_after=foreign
        with self.assertRaises((ArtifactError,StoreError)):self.verify(api)
        self.assertTrue(api.reads)
        api=ArtifactFixture();api.mutate_ancestor=GUID.rstrip("\\")+"\\Users\\Example\\AppData\\Local\\PidaileyLocal-v3"
        with self.assertRaises((ArtifactError,StoreError)):self.verify(api)
        self.assertTrue(api.reads)

    def test_changed_size_mtime_path_and_truncated_or_extra_bytes(self):
        for after in [FileInfo(ObjectInfo(SERIAL,99,0x20,1),16,10,21),FileInfo(ObjectInfo(SERIAL,100,0x20,1),16,10,20)]:
            api=ArtifactFixture(data=b"x"*16);api.after=after
            with self.assertRaises(ArtifactError):self.verify(api)
        api=ArtifactFixture();api.mutate_path=True
        with self.assertRaises(ArtifactError):self.verify(api)
        for declared in (1,30):
            api=ArtifactFixture();api.before=FileInfo(ObjectInfo(SERIAL,99,0x20,1),declared,10,20)
            with self.assertRaises(ArtifactError):self.verify(api)

if __name__=="__main__":unittest.main()
