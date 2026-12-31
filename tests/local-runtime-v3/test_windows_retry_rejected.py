"""Future disposable Windows retry fixture: actual ACL/NTFS/native pipes."""
from __future__ import annotations
import dataclasses
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import time
import unittest
from unittest.mock import patch

from pidailey_mcp import local_runtime
from pidailey_mcp.agent_scope import AgentGrant,ScopedAgentLifecycle
from pidailey_mcp.local_runtime import Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.store import StoreError
from pidailey_mcp.windows_local import API,native_workspace_path,workspace_exists,guard_path

RUST_PARENT = """
use std::process::{Command, Stdio};
fn main(){
 let mut a=std::env::args_os().skip(1);
 let py=a.next().unwrap();let script=a.next().unwrap();
 if a.next().is_some(){std::process::exit(2)}
 let status=Command::new(py).arg("-I").arg("-B").arg(script)
  .stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit())
  .status().unwrap();
 std::process::exit(status.code().unwrap_or(5));
}
"""
RESOURCE=Path(local_runtime.__file__).resolve().parents[1]
ENTRY=RESOURCE/"runtime_entry.py"

@unittest.skipUnless(sys.platform=="win32" and os.environ.get("PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST")=="1",
                     "actual Windows retry requires explicit disposable opt-in")
class WindowsRetryTests(unittest.TestCase):
    def setUp(self):
        account=secrets.token_urlsafe(16)
        self.root=Path(native_workspace_path(account));parent=self.root.parent
        self.parent_existed=parent.exists()
        self.assertFalse(workspace_exists(self.root))
        self.api=API()
        self.human=Principal(account,1,1,int(time.time())+3600,"full")
        initialize_runtime(self.root,lambda:self.human)
        def cleanup():
            with guard_path(self.root,directory=True,private=True,protected=True):pass
            shutil.rmtree(self.root)
            if not self.parent_existed:
                try:parent.rmdir()
                except OSError:pass
        self.addCleanup(cleanup)
        self.owner=LocalWorkspace(self.root,lambda:self.human)
        self.run=self.owner.create("local-clip","clip-v9","Synthetic retry",
            {"01-autoclip":"muse","02-upload":"claude"},run_type="reference",reference_url="https://youtu.be/abcDEF12345")
        now=int(time.time())
        grant=AgentGrant(secrets.token_hex(16),account,1,1,"muse",self.run["run_id"],self.run["graph"],
                         self.run["run_instance"],"01-autoclip",1,now,now+600)
        self.service=ScopedAgentLifecycle(self.root,lambda:self.human,grant)
        self.owner.approve_gate(self.run["run_id"],"01-autoclip","topic","Synthetic review",expected_attempt=1)
        revision=self.owner.status(self.run["run_id"])["revision"]
        revision=self.service.claim(revision)["revision"]
        self.old=self.root/"workflow-runs/local-clip/01-autoclip/attempt-1"
        self.new=self.old.parent/"attempt-2";self.preparing=self.old.parent/"attempt-2.prepare"
        for name in ("01-autoclip.md","result.mp4"):
            path=self.old/name
            self.api.make_private_file(str(path),self.api.user_sid());path.write_bytes(b"synthetic retry bytes")
        revision=self.service.submit(revision,{"final_video":["result.mp4"]})["revision"]
        self.owner.review(self.run["run_id"],"01-autoclip","reject",expected_attempt=1)
        self.before=self.owner.status(self.run["run_id"])
        self.args=dict(run_id=self.run["run_id"],graph=self.run["graph"],run_instance=self.run["run_instance"],
             stage_id="01-autoclip",expected_attempt=1,expected_revision=self.before["revision"],confirmed=True)

    def test_real_ntfs_owner_retry_fixed_worker(self):
        host=self.root.parent.parent/("PidaileyRetryTest-"+secrets.token_hex(8))
        self.api.make_private_directory(str(host),self.api.user_sid())
        self.addCleanup(shutil.rmtree,host)
        rustc=shutil.which("rustc");self.assertIsNotNone(rustc)
        raw=os.environ.get("PIDAILEY_TEST_EMBEDDED_PYTHON");self.assertTrue(raw)
        py=Path(raw).resolve();self.assertTrue(py.is_file())
        source=host/"fixture.rs";source.write_text(RUST_PARENT,encoding="utf-8")
        native=host/"pidailey-desktop.exe"
        subprocess.run([rustc,str(source),"-o",str(native)],check=True,timeout=120)
        def call(op,args,identity=None,direct=False):
            request={"schema":1,"workspace":str(self.root),"principal":dataclasses.asdict(identity or self.human),
                     "operation":op,"args":args}
            command=[str(py),"-I","-B",str(ENTRY)] if direct else [str(native),str(py),str(ENTRY)]
            proc=subprocess.run(command,input=json.dumps(request).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=45)
            self.assertEqual(proc.stderr,b"")
            reply=json.loads(proc.stdout)
            self.assertEqual(proc.returncode==0,reply["ok"])
            return reply
        status=call("status",{"run_id":"local-clip"})["result"]
        self.assertEqual(status["retryActions"],[{"stageId":"01-autoclip","expectedAttempt":1}])
        self.assertFalse(call("retry_rejected",self.args,direct=True)["ok"])
        self.assertFalse(call("retry_rejected",self.args,dataclasses.replace(self.human,access="read_only"))["ok"])
        self.assertFalse(call("retry_rejected",self.args|{"confirmed":False})["ok"])
        self.assertFalse(call("retry_rejected",self.args|{"expected_revision":self.before["revision"]-1})["ok"])
        reply=call("retry_rejected",self.args)
        self.assertTrue(reply["ok"],"Windows NTFS write-through retry unavailable")
        receipt=reply["result"]
        self.assertEqual(receipt["attempt"],2)
        self.assertEqual(receipt["revision"],self.before["revision"]+1)
        self.assertTrue(receipt["artifactsRetained"])
        self.assertFalse(self.preparing.exists())
        with guard_path(self.new,directory=True,private=True,protected=True) as guard:
            guard.recheck()
            self.assertEqual(list(self.new.iterdir()),[])
        self.assertEqual((self.old/"result.mp4").read_bytes(),b"synthetic retry bytes")
        status=call("status",{"run_id":"local-clip"})["result"]
        self.assertEqual(status["retryActions"],[])
        self.assertEqual(status["stages"][1:],self.before["stages"][1:])
        self.assertEqual(status["stages"][0]["attempt"],2)
        self.assertEqual(status["stages"][0]["state"],"assigned")
        self.assertRaises(StoreError,self.service.status,receipt["revision"])
        self.assertFalse(call("retry_rejected",self.args)["ok"])

    def test_existing_prepare_directory_fails_closed_and_preserves(self):
        self.api.make_private_directory(str(self.preparing),self.api.user_sid())
        marker=self.preparing/"keep"
        self.api.make_private_file(str(marker),self.api.user_sid());marker.write_text("unknown")
        self.assertRaises(StoreError,self.owner.retry_rejected,**self.args)
        self.assertEqual(marker.read_text(),"unknown")
        self.assertFalse(self.new.exists())
        self.assertEqual(self.owner.status("local-clip")["revision"],self.before["revision"])

    def test_db_error_preserves_unreferenced_next_directory(self):
        with patch.object(self.owner,"_event",side_effect=StoreError("synthetic transaction failure")):
            self.assertRaises(StoreError,self.owner.retry_rejected,**self.args)
        self.assertTrue(self.new.is_dir(),"positive Windows directory prepare failed")
        self.assertEqual(self.owner.status("local-clip")["revision"],self.before["revision"])
        self.assertRaises(StoreError,self.owner.retry_rejected,**self.args)

if __name__=="__main__":unittest.main()
