"""Disposable actual Windows assigned-agent worker fixture using pinned Python.

Run only on authorized disposable Windows CI/VM. No real user/agent/channel,
production data, media QA, network or external write activation.
"""
from __future__ import annotations
import dataclasses
import hashlib
import json
import os
from pathlib import Path
import secrets
import shutil
import subprocess
import sys
import time
import unittest

from pidailey_mcp import local_runtime
from pidailey_mcp.agent_scope import AgentGrant
from pidailey_mcp.local_runtime import Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.windows_local import API,native_workspace_path,workspace_exists,guard_path

RESOURCE=Path(local_runtime.__file__).resolve().parents[1]
ENTRY=RESOURCE/"agent_runtime_entry.py"
RUST_PARENT=r"""
use std::process::{Command, Stdio};
fn main() {
    let mut a=std::env::args_os().skip(1);
    let py=a.next().unwrap();let script=a.next().unwrap();
    if a.next().is_some(){std::process::exit(2)}
    let status=Command::new(py).arg("-I").arg("-B").arg(script)
      .stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit())
      .status().unwrap();
    std::process::exit(status.code().unwrap_or(5));
}
"""

@unittest.skipUnless(sys.platform=="win32" and os.environ.get("PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST")=="1",
                     "actual disposable Windows assigned-agent worker fixture requires explicit opt-in")
class WindowsAgentWorker(unittest.TestCase):
    def test_real_native_grant_worker_exact_scope_and_artifacts(self):
        account=secrets.token_urlsafe(16)
        root=Path(native_workspace_path(account))
        parent=root.parent
        parent_existed=parent.exists()
        api=API()
        host=parent.parent/("PidaileyAgentTest-"+secrets.token_hex(8))
        api.make_private_directory(str(host),api.user_sid())
        self.addCleanup(shutil.rmtree,host)
        self.assertFalse(workspace_exists(root))
        human=Principal(account,1,1,int(time.time())+3600,"full")
        initialize_runtime(root,lambda:human)
        def cleanup():
            with guard_path(root,directory=True,private=True,protected=True):pass
            shutil.rmtree(root)
            if not parent_existed:
                try:parent.rmdir()
                except OSError:pass
        self.addCleanup(cleanup)
        owner=LocalWorkspace(root,lambda:human)
        run=owner.create("local-clip","clip-v9","Synthetic Windows assigned worker",{"01-autoclip":"muse","02-upload":"claude"},
                         run_type="reference",reference_url="https://youtu.be/abcDEF12345")
        created_actions=[{"stage_id":"01-autoclip","agent_id":"muse","attempt":1},
                         {"stage_id":"02-upload","agent_id":"claude","attempt":1}]
        self.assertEqual(run["agent_actions"],created_actions)
        self.assertEqual(owner.status(run["run_id"])["agent_actions"],created_actions)
        readonly=LocalWorkspace(root,lambda:dataclasses.replace(human,access="read_only"))
        self.assertEqual(readonly.status(run["run_id"])["agent_actions"],[])
        now=int(time.time())
        grant=AgentGrant(secrets.token_hex(16),account,1,1,"muse",run["run_id"],run["graph"],run["run_instance"],
                         "01-autoclip",1,now,now+600)
        rustc=shutil.which("rustc")
        self.assertIsNotNone(rustc,"disposable Windows fixture requires installed rustc")
        raw=os.environ.get("PIDAILEY_TEST_EMBEDDED_PYTHON")
        self.assertTrue(raw,"set verified embedded Python path")
        py=Path(raw).resolve()
        self.assertTrue(py.is_file())
        source=host/"fixture.rs";source.write_text(RUST_PARENT,encoding="utf-8")
        native=host/"pidailey-desktop.exe"
        subprocess.run([rustc,str(source),"-o",str(native)],check=True,timeout=120)
        # Real fixed human worker read-only probe used by native Windows
        # runtime availability: exact current account, existing workspace,
        # no initializer/grant/authority or other route.
        def human_probe(identity,workspace=root):
            envelope={"schema":1,"workspace":str(workspace),"principal":dataclasses.asdict(identity),
                      "operation":"list_runs","args":{}}
            proc=subprocess.run([str(native),str(py),str(RESOURCE/"runtime_entry.py")],
                input=json.dumps(envelope).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=45)
            self.assertEqual(proc.stderr,b"")
            result=json.loads(proc.stdout);self.assertEqual(proc.returncode==0,result["ok"])
            return result
        probe=human_probe(human)
        self.assertTrue(probe["ok"])
        view=probe["result"]
        self.assertEqual(set(view),{"scope","mode","initialized","runs"})
        self.assertTrue(view["initialized"])
        self.assertEqual(view["scope"],"local_only");self.assertEqual(view["mode"],"local")
        self.assertEqual(view["runs"][0]["agentActions"],
            [{"stageId":item["stage_id"],"agentId":item["agent_id"],"attempt":item["attempt"]} for item in created_actions])
        foreign=dataclasses.replace(human,account_id=secrets.token_urlsafe(16))
        self.assertFalse(human_probe(foreign)["ok"])
        fresh_path=Path(native_workspace_path(foreign.account_id))
        self.assertFalse(fresh_path.exists())
        fresh=human_probe(foreign,fresh_path)
        self.assertTrue(fresh["ok"])
        self.assertEqual(fresh["result"],{"scope":"local_only","mode":"local","initialized":False,"runs":[]})
        self.assertFalse(fresh_path.exists())
        def call(op,revision,args,*,selected=grant,direct=False,identity=human):
            envelope={"schema":1,"workspace":str(root),"principal":dataclasses.asdict(identity),"grant":dataclasses.asdict(selected),
                      "expected_revision":revision,"operation":op,"args":args}
            command=[str(py),"-I","-B",str(ENTRY)] if direct else [str(native),str(py),str(ENTRY)]
            p=subprocess.run(command,input=json.dumps(envelope).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=45)
            self.assertEqual(p.stderr,b"")
            r=json.loads(p.stdout)
            self.assertEqual(p.returncode==0,r["ok"])
            if not r["ok"]:self.assertEqual(r,{"schema":1,"ok":False,"error":"local_agent_unavailable"})
            return r
        self.assertFalse(call("status",1,{},direct=True)["ok"])
        self.assertTrue(call("status",1,{})["ok"])
        self.assertFalse(call("claim",1,{"run_id":"local-clip"})["ok"])
        self.assertFalse(call("claim",1,{})["ok"])
        owner.approve_gate(run["run_id"],"01-autoclip","topic","Synthetic owner review",expected_attempt=1)
        self.assertFalse(call("claim",1,{})["ok"])
        self.assertFalse(call("claim",2,{},selected=dataclasses.replace(grant,agent_id="claude"))["ok"])
        claim=call("claim",2,{})["result"]
        self.assertEqual(claim["revision"],3)
        self.assertEqual(call("progress",3,{"progress":35})["result"]["revision"],4)
        folder=root/"workflow-runs/local-clip/01-autoclip/attempt-1"
        report=folder/"01-autoclip.md";media=folder/"result.mp4";data=b"synthetic artifact bytes only"
        for path,bytes_ in ((report,b"synthetic report"),(media,data)):
            api.make_private_file(str(path),api.user_sid());path.write_bytes(bytes_)
        alias=folder/"alias.mp4";os.link(media,alias)
        try:self.assertFalse(call("submit",4,{"role_files":{"final_video":["result.mp4"]}})["ok"])
        finally:alias.unlink()
        self.assertFalse(call("submit",4,{"role_files":{"final_video":["../result.mp4"]}})["ok"])
        # A case alias of the mandatory report is the same actual NTFS
        # file, not an independent submitted artifact role.
        self.assertFalse(call("submit",4,{"role_files":{"final_video":["01-AUTOCLIP.MD"]}})["ok"])
        self.assertEqual(owner.status(run["run_id"])["revision"],4)
        submit=call("submit",4,{"role_files":{"final_video":["result.mp4"]}})["result"]
        self.assertEqual((submit["revision"],submit["artifact_count"],submit["validation"]),(5,2,"manifest_only"))
        self.assertFalse(submit["cloud_completed"])
        self.assertEqual(owner.status(run["run_id"])["agent_actions"],[created_actions[1]])
        owner.review(run["run_id"],"01-autoclip","approve",expected_attempt=1)
        owner.approve_gate(run["run_id"],"02-upload","final","Synthetic final review",expected_attempt=1)
        final=dataclasses.replace(grant,grant_id=secrets.token_hex(16),agent_id="claude",stage_id="02-upload")
        rev=owner.status(run["run_id"])["revision"]
        result=call("claim",rev,{},selected=final)["result"]
        manifest=next(x for x in result["input_manifest"] if x["artifact_name"]=="result.mp4")
        self.assertEqual(manifest["sha256"],hashlib.sha256(data).hexdigest())
        media.write_bytes(b"tampered")
        self.assertFalse(call("status",result["revision"],{},selected=final)["ok"])

if __name__=="__main__":unittest.main()
