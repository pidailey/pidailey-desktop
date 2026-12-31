"""Real disposable Windows scoped artifact lifecycle fixture.

Only run on an explicitly opted-in disposable Windows CI/VM. Opens actual
NTFS files, validates real DACL and sharing behavior, and uses synthetic bytes
only. No real account, actual media, upload or agent process execution.
"""
from __future__ import annotations
import dataclasses
from contextlib import closing
import hashlib
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

from pidailey_mcp.artifacts import ArtifactError,WINDOWS_DEVICE_VERIFIED
from pidailey_mcp.local_runtime import DB,Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.store import StoreError
from pidailey_mcp.windows_local import API,native_workspace_path,workspace_exists,guard_path,path_parts
from pidailey_mcp.windows_local_artifacts import ArtifactAPI,verify_scoped_artifact

@unittest.skipUnless(sys.platform=="win32" and os.environ.get("PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST")=="1",
                     "actual disposable Windows artifact fixture requires explicit opt-in")
class WindowsNativeArtifacts(unittest.TestCase):
    def setUp(self):
        self.account=secrets.token_urlsafe(16)
        self.root=Path(native_workspace_path(self.account))
        self.parent=self.root.parent
        self.parent_existed=self.parent.exists()
        self.api=API()
        self.created=False
        self.addCleanup(self.cleanup)
        if workspace_exists(self.root):
            raise RuntimeError("synthetic workspace unexpectedly exists")
        self.actor=Principal(self.account,1,1,int(time.time())+3600,"full")
        initialize_runtime(self.root,lambda:self.actor)
        self.created=True
        self.owner=LocalWorkspace(self.root,lambda:self.actor)
        self.run=self.owner.create("local-clip","clip-v9","Windows synthetic fixture",
                                   {"01-autoclip":"muse","02-upload":"claude"},
                                   run_type="reference",reference_url="https://youtu.be/abcDEF12345")
        self.owner.approve_gate(self.run["run_id"],"01-autoclip","topic","Synthetic owner-reviewed fixture",
                                expected_attempt=1)
        self.agent_principal=dataclasses.replace(self.actor,agent_id="muse")
        self.agent=LocalWorkspace(self.root,lambda:self.agent_principal).agent()
        claim=self.agent.claim(self.run["run_id"],"01-autoclip")
        self.assertEqual(claim["state"],"claimed")
        self.folder=self.agent.output_dir(self.run["run_id"],"01-autoclip")
        self.report=self.make("01-autoclip.md",b"synthetic evidence only")
        self.data=b"synthetic media manifest bytes only; not actual media"
        self.media=self.make("result.mp4",self.data)

    def cleanup(self):
        if self.created:
            with guard_path(self.root,directory=True,private=True,protected=True):
                pass
            shutil.rmtree(self.root)
        if not self.parent_existed and self.parent.exists():
            try:self.parent.rmdir()
            except OSError:pass

    def make(self,name,data):
        path=self.folder/name
        # Explicit current SID ACL even if disposable hosted runner token is
        # elevated and default file owner would be Administrators.
        self.api.make_private_file(str(path),self.api.user_sid())
        path.write_bytes(data)
        return path

    def submit(self,name="result.mp4",**change):
        args={"expected_attempt":1,"expected_graph":"clip-v9","expected_run_instance":self.run["run_instance"]}
        args.update(change)
        return self.agent.submit(self.run["run_id"],"01-autoclip",{"final_video":[name]},**args)

    def state(self):
        return self.owner.status(self.run["run_id"])["stages"][0]["state"]

    def artifacts_count(self):
        with closing(sqlite3.connect(self.root/DB)) as c, c:
            return c.execute("SELECT COUNT(*) FROM artifacts").fetchone()[0]

    def test_actual_positive_manifest_and_changed_review(self):
        self.assertFalse(WINDOWS_DEVICE_VERIFIED) # generic Store remains disabled
        self.assertRaises(StoreError,self.submit,expected_attempt=2)
        self.assertRaises(StoreError,self.submit,expected_graph="short-v7")
        self.assertRaises(StoreError,self.submit,expected_run_instance="0"*32)
        self.assertRaises(StoreError,self.agent.submit,self.run["run_id"],"01-autoclip",{"final_video":["result.mp4"]})
        stranger=LocalWorkspace(self.root,lambda:dataclasses.replace(self.actor,agent_id="claude")).agent()
        self.assertRaises(StoreError,stranger.submit,self.run["run_id"],"01-autoclip",{"final_video":["result.mp4"]},
                          expected_attempt=1,expected_graph="clip-v9",expected_run_instance=self.run["run_instance"])
        self.assertEqual(self.artifacts_count(),0)
        before=self.state()
        self.assertRaises(StoreError,self.submit,"01-AUTOCLIP.MD")
        self.assertEqual(self.artifacts_count(),0)
        self.assertEqual(self.state(),before)
        result=self.submit()
        self.assertEqual(result["validation"],"manifest_only")
        self.assertFalse(result["cloud_completed"])
        self.assertFalse(result["canonical_owner_authorized"])
        self.assertEqual(self.state(),"awaiting_review")
        self.assertEqual(self.artifacts_count(),2)
        # Review must reject exact previously submitted bytes changed afterward.
        self.media.write_bytes(b"changed synthetic bytes")
        self.assertRaises(StoreError,self.owner.review,self.run["run_id"],"01-autoclip","approve",expected_attempt=1)
        self.assertEqual(self.state(),"awaiting_review")
        self.media.write_bytes(self.data)
        self.owner.review(self.run["run_id"],"01-autoclip","approve",expected_attempt=1)
        self.assertEqual(self.state(),"approved_local")
        # Downstream verified stage sees exact approved dependencies and hashes.
        self.owner.approve_gate(self.run["run_id"],"02-upload","final","Synthetic review only",expected_attempt=1)
        final_actor=LocalWorkspace(self.root,lambda:dataclasses.replace(self.actor,agent_id="claude")).agent()
        final_actor.claim(self.run["run_id"],"02-upload")
        items=final_actor.list_inputs(self.run["run_id"],"02-upload")["inputs"]
        video=next(x for x in items if x["artifact_name"]=="result.mp4")
        self.assertEqual(video["sha256"],hashlib.sha256(self.data).hexdigest())
        self.assertEqual(video["size_bytes"],len(self.data))

    def test_actual_hardlink_broad_acl_size_and_writer_denial(self):
        alias=self.folder/"alias.mp4"
        os.link(self.media,alias)
        try:
            self.assertRaises(StoreError,self.submit)
            self.assertEqual(self.artifacts_count(),0)
        finally:
            alias.unlink()
        icacls=shutil.which("icacls")
        self.assertIsNotNone(icacls)
        subprocess.run([icacls,str(self.media),"/grant","*S-1-5-32-545:(R)"],check=True,stdout=subprocess.DEVNULL)
        try:
            self.assertRaises(StoreError,self.submit)
            self.assertEqual(self.artifacts_count(),0)
        finally:
            subprocess.run([icacls,str(self.media),"/remove:g","*S-1-5-32-545"],check=True,stdout=subprocess.DEVNULL)
        # Real NTFS size metadata path bounded with a deliberately tiny test cap,
        # not a multi-gigabyte synthetic resource allocation.
        with patch("pidailey_mcp.windows_local_artifacts.MAX_ARTIFACT_BYTES",8):
            self.assertRaises(ArtifactError,verify_scoped_artifact,self.root,"local-clip","01-autoclip",1,"result.mp4")
        # Exact read-only leaf handle has FILE_SHARE_READ only; simultaneous
        # writer and deleter are rejected while the verifier holds it.
        api=ArtifactAPI()
        drive,parts=path_parts(str(self.media))
        guid,_=api.resolve_fixed_ntfs(drive)
        win_path=guid.rstrip("\\")+"\\"+"\\".join(parts)
        handle=api.open_artifact(win_path)
        try:
            with self.assertRaises(OSError):
                self.media.write_bytes(b"must not change")
            with self.assertRaises(OSError):
                self.media.unlink()
            self.assertEqual(self.media.read_bytes(),self.data)
        finally:
            api.close(handle)
        self.assertEqual(self.submit()["state"],"awaiting_review")

    def test_actual_reparse_leaf(self):
        alias=self.folder/"reparse.mp4"
        try:
            alias.symlink_to(self.media,target_is_directory=False)
        except OSError:
            self.skipTest("Windows fixture token could not create a real file symlink; reparse native negative remains unverified")
        try:
            self.assertTrue(alias.is_symlink())
            self.assertRaises(StoreError,self.submit,"reparse.mp4")
            self.assertEqual(self.artifacts_count(),0)
            self.assertEqual(self.state(),"claimed")
            self.assertEqual(self.media.read_bytes(),self.data)
        finally:
            alias.unlink()

if __name__=="__main__":unittest.main()
