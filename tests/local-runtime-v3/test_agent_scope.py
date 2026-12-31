from __future__ import annotations
import concurrent.futures
import dataclasses
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

from pidailey_mcp.agent_scope import AgentGrant,ScopedAgentLifecycle,MAX_GRANT_SECONDS
from pidailey_mcp.local_runtime import DB,Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.store import StoreError
from pidailey_mcp import local_runtime

ENTRY=Path(local_runtime.__file__).resolve().parents[1]/"agent_runtime_entry.py"
AGENTS={"01-autoclip":"muse","02-upload":"claude"}
ACCOUNT="a"*22
DATA=b"synthetic media bytes; not real media"

@unittest.skipUnless(sys.platform.startswith("linux"),"verified Linux scoped runtime only")
class AgentScopeTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.parent=Path(self.temp.name).resolve()
        self.root=self.parent/"runtime"
        self.actor=Principal(ACCOUNT,1,1,int(time.time())+3600,"full")
        self.provider=lambda:self.actor
        initialize_runtime(self.root,self.provider)
        self.owner=LocalWorkspace(self.root,self.provider)
        self.run=self.owner.create("local-clip","clip-v9","Synthetic scope",AGENTS,
                                   run_type="reference",reference_url="https://youtu.be/abcDEF12345")
        self.grant=self.make_grant()
        self.service=ScopedAgentLifecycle(self.root,self.provider,self.grant)

    def tearDown(self):self.temp.cleanup()

    def make_grant(self,**changes):
        now=int(time.time())
        return dataclasses.replace(AgentGrant(secrets.token_hex(16),self.actor.account_id,self.actor.account_revision,
            self.actor.generation,"muse",self.run["run_id"],self.run["graph"],self.run["run_instance"],
            "01-autoclip",1,now,now+600),**changes)

    def status(self):return self.owner.status(self.run["run_id"])
    def gate(self):
        self.owner.approve_gate(self.run["run_id"],"01-autoclip","topic","Synthetic fixture review",expected_attempt=1)
        return self.status()["revision"]
    def write_files(self):
        folder=self.root/"workflow-runs/local-clip/01-autoclip/attempt-1"
        (folder/"01-autoclip.md").write_bytes(b"synthetic local review evidence")
        (folder/"result.mp4").write_bytes(DATA)
        return folder

    def test_agent_actions_only_full_human_owner_and_current_stages(self):
        from runtime_entry import _run
        row={"stage_id":"01-autoclip","agent_id":"muse","attempt":1}
        downstream={"stage_id":"02-upload","agent_id":"claude","attempt":1}
        self.assertEqual(self.status()["agent_actions"],[row,downstream])
        self.assertEqual(self.owner.list_runs()["runs"][0]["agent_actions"],[row,downstream])
        self.assertEqual(_run(self.status())["agentActions"],[{"stageId":"01-autoclip","agentId":"muse","attempt":1},{"stageId":"02-upload","agentId":"claude","attempt":1}])
        self.actor=dataclasses.replace(self.actor,access="read_only")
        readonly=LocalWorkspace(self.root,self.provider)
        self.assertEqual(readonly.status(self.run["run_id"])["agent_actions"],[])
        self.actor=dataclasses.replace(self.actor,access="full")
        rev=self.gate(); rev=self.service.claim(rev)["revision"]
        self.assertEqual(self.status()["agent_actions"],[row,downstream])
        self.write_files(); self.service.submit(rev,{"final_video":["result.mp4"]})
        self.assertEqual(self.status()["agent_actions"],[downstream])

    def test_exact_grant_status_claim_progress_submit_and_review(self):
        initial=self.service.status(1)
        self.assertEqual(initial["scope"],"local_only")
        self.assertEqual(initial["agent_id"],"muse")
        self.assertEqual(initial["stage_id"],"01-autoclip")
        self.assertFalse(initial["owner_gate_approved"])
        self.assertEqual(initial["required_roles"],["final_video"])
        self.assertEqual(initial["required_report"],"01-autoclip.md")
        self.assertEqual(initial["intake"]["run_type"],"reference")
        self.assertNotIn("relative_output_dir",initial)
        self.assertNotIn("input_manifest",initial)
        self.assertRaises(StoreError,self.service.claim,1)
        rev=self.gate()
        self.assertEqual(rev,2)
        self.assertRaises(StoreError,self.service.status,1)
        claim=self.service.claim(rev)
        self.assertEqual(claim["revision"],rev+1)
        self.assertEqual(claim["state"],"claimed")
        self.assertEqual(claim["input_manifest"],[])
        self.assertEqual(claim["relative_output_dir"],"workflow-runs/local-clip/01-autoclip/attempt-1")
        self.assertFalse(claim["canonical_owner_authorized"])
        idem=self.service.claim(claim["revision"])
        self.assertEqual(idem["revision"],claim["revision"])
        progress=self.service.progress(claim["revision"],40)
        self.assertEqual(progress["state"],"in_progress")
        self.assertEqual(progress["revision"],4)
        self.assertEqual(self.service.progress(4,40)["revision"],4)
        self.assertRaises(StoreError,self.service.progress,3,50)
        self.assertRaises(StoreError,self.service.progress,4,20)
        self.assertRaises(StoreError,self.service.progress,4,True)
        folder=self.write_files()
        # Malformed names/foreign role and actual hardlinked file reject before commit.
        self.assertRaises(StoreError,self.service.submit,4,{"final_video":["../result.mp4"]})
        self.assertRaises(StoreError,self.service.submit,4,{"arbitrary":["result.mp4"]})
        alias=folder/"alias.mp4";os.link(folder/"result.mp4",alias)
        try:self.assertRaises(StoreError,self.service.submit,4,{"final_video":["result.mp4"]})
        finally:alias.unlink()
        (folder/"result.mp4").chmod(0o666)
        try:self.assertRaises(StoreError,self.service.submit,4,{"final_video":["result.mp4"]})
        finally:(folder/"result.mp4").chmod(0o600)
        self.assertEqual(self.status()["revision"],4)
        with sqlite3.connect(self.root/DB) as c:
            self.assertEqual(c.execute("SELECT count(*) FROM artifacts").fetchone()[0],0)
        submitted=self.service.submit(4,{"final_video":["result.mp4"]})
        self.assertEqual(submitted["revision"],5)
        self.assertEqual(submitted["state"],"awaiting_review")
        self.assertEqual(submitted["artifact_count"],2)
        self.assertEqual(submitted["validation"],"manifest_only")
        self.assertFalse(submitted["publication_authorized"])
        self.assertNotIn("relative_output_dir",submitted)
        self.assertRaises(StoreError,self.service.submit,5,{"final_video":["result.mp4"]})
        self.owner.review(self.run["run_id"],"01-autoclip","approve",expected_attempt=1)
        self.assertRaises(StoreError,self.service.status,5)
        self.assertEqual(self.status()["revision"],6)

    def test_exact_downstream_inputs_rehashed_only_for_assignment(self):
        rev=self.gate(); rev=self.service.claim(rev)["revision"]
        folder=self.write_files()
        self.service.submit(rev,{"final_video":["result.mp4"]})
        self.owner.review(self.run["run_id"],"01-autoclip","approve",expected_attempt=1)
        self.owner.approve_gate(self.run["run_id"],"02-upload","final","Synthetic review only",expected_attempt=1)
        current=self.status()["revision"]
        other=ScopedAgentLifecycle(self.root,self.provider,self.make_grant(agent_id="claude",stage_id="02-upload"))
        bad=ScopedAgentLifecycle(self.root,self.provider,self.make_grant(agent_id="muse",stage_id="02-upload"))
        self.assertRaises(StoreError,bad.status,current)
        claim=other.claim(current)
        self.assertNotIn("intake",claim)
        import hashlib
        final=next(x for x in claim["input_manifest"] if x["artifact_name"]=="result.mp4")
        self.assertEqual(final["sha256"],hashlib.sha256(DATA).hexdigest())
        self.assertEqual(final["relative_path"],"workflow-runs/local-clip/01-autoclip/attempt-1/result.mp4")
        self.assertEqual(claim["required_draft_files"],{"review_metadata":"upload-metadata.json"})
        (folder/"result.mp4").write_bytes(b"changed fixture")
        self.assertRaises(StoreError,other.status,claim["revision"])
        (folder/"result.mp4").write_bytes(DATA)
        self.assertEqual(other.status(claim["revision"])["input_manifest"],claim["input_manifest"])

    def test_wrong_grant_identity_and_expiry(self):
        now=int(time.time())
        for fields in ({"account_id":"b"*22},{"generation":2},{"account_revision":2},{"grant_id":"not-a-grant"},
                       {"expires_at":now-1},{"issued_at":now+10},{"expires_at":now+MAX_GRANT_SECONDS+60},
                       {"agent_id":"unknown"}):
            with self.assertRaises(StoreError, msg=str(fields)):
                ScopedAgentLifecycle(self.root,self.provider,self.make_grant(**fields))
        for fields in ({"graph":"short-v7"},{"run_instance":"f"*32},{"attempt":2},{"stage_id":"02-upload"},{"run_id":"local-absent"},{"agent_id":"claude"}):
            service=ScopedAgentLifecycle(self.root,self.provider,self.make_grant(**fields))
            self.assertRaises(StoreError,service.status,1)
        ro=dataclasses.replace(self.actor,access="read_only")
        self.assertRaises(StoreError,ScopedAgentLifecycle,self.root,lambda:ro,self.grant)
        self.actor=dataclasses.replace(self.actor,generation=3)
        self.assertRaises(StoreError,self.service.status,1)

    def test_stale_concurrent_claim_and_hash_deadline_rollback(self):
        rev=self.gate()
        # Transaction rolls back if total operation budget is exceeded.
        with patch("pidailey_mcp.agent_scope.TOTAL_HASH_SECONDS",0):
            self.assertRaises(StoreError,self.service.claim,rev)
        self.assertEqual(self.status()["revision"],rev)
        self.assertEqual(self.status()["stages"][0]["state"],"assigned")
        s2=ScopedAgentLifecycle(self.root,self.provider,self.grant)
        barrier=threading.Barrier(2)
        def race(service):
            barrier.wait(timeout=5)
            try:
                value=service.claim(rev);return value["revision"]
            except StoreError:return None
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            f=pool.submit(race,self.service);g=pool.submit(race,s2)
            self.assertEqual(sorted([x for x in (f.result(),g.result()) if x is not None]),[rev+1])
        self.assertEqual(self.status()["revision"],rev+1)
        self.assertEqual(self.status()["stages"][0]["state"],"claimed")

    def test_revocation_during_transaction_rolls_back(self):
        stable=self.actor
        hit=0
        def provider():
            nonlocal hit
            hit+=1
            return stable if hit<=5 else dataclasses.replace(stable,generation=2)
        service=ScopedAgentLifecycle(self.root,provider,self.grant)
        rev=self.gate()
        self.assertRaises(StoreError,service.claim,rev)
        self.assertEqual(self.status()["revision"],rev)
        self.assertEqual(self.status()["stages"][0]["state"],"assigned")

@unittest.skipUnless(sys.platform.startswith("linux") and shutil.which("cc"),"native Linux fixture compiler")
class AgentWorkerTests(unittest.TestCase):
    def test_actual_native_parent_worker_and_fixed_schema(self):
        with tempfile.TemporaryDirectory() as td:
            parent=Path(td).resolve()
            root=parent/"runtime"
            human=Principal(ACCOUNT,1,1,int(time.time())+3600,"full")
            initialize_runtime(root,lambda:human)
            owner=LocalWorkspace(root,lambda:human)
            run=owner.create("local-clip","clip-v9","Synthetic worker",AGENTS,run_type="reference",reference_url="https://youtu.be/abcDEF12345")
            now=int(time.time())
            grant=AgentGrant(secrets.token_hex(16),ACCOUNT,1,1,"muse",run["run_id"],run["graph"],run["run_instance"],
                             "01-autoclip",1,now,now+600)
            src=parent/"parent.c";src.write_text(r"""
#include <unistd.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <errno.h>
int main(int argc,char **argv) {
    if(argc!=3) return 2;
    pid_t child=fork(); if(child<0)return 3;
    if(child==0){execl(argv[1],argv[1],"-I","-B",argv[2],(char*)0);_exit(127);}
    int status=0;
    while(waitpid(child,&status,0)<0){if(errno!=EINTR)return 4;}
    return WIFEXITED(status)?WEXITSTATUS(status):5;
}
""")
            native=parent/"pidailey-desktop"
            subprocess.run([shutil.which("cc"),str(src),"-o",str(native)],check=True)
            def call(op,revision,args,*,direct=False,over=None):
                value={"schema":1,"workspace":str(root),"principal":dataclasses.asdict(human),"grant":dataclasses.asdict(grant),
                       "expected_revision":revision,"operation":op,"args":args}
                if over:value.update(over)
                cmd=[sys.executable,"-I","-B",str(ENTRY)] if direct else [str(native),sys.executable,str(ENTRY)]
                p=subprocess.run(cmd,input=json.dumps(value).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=35)
                self.assertEqual(p.stderr,b"")
                r=json.loads(p.stdout);self.assertEqual(p.returncode==0,r["ok"])
                if not r["ok"]:self.assertEqual(r,{"schema":1,"ok":False,"error":"local_agent_unavailable"})
                return r
            self.assertFalse(call("status",1,{},direct=True)["ok"])
            self.assertTrue(call("status",1,{})["ok"])
            self.assertFalse(call("claim",1,{"agent_id":"muse"})["ok"])
            self.assertFalse(call("status",1,{"run_id":"local-clip"})["ok"])
            self.assertFalse(call("create",1,{})["ok"])
            self.assertFalse(call("claim",1,{})["ok"])
            owner.approve_gate(run["run_id"],"01-autoclip","topic","Synthetic fixture approval",expected_attempt=1)
            self.assertFalse(call("claim",1,{})["ok"])
            claim=call("claim",2,{})["result"]
            self.assertEqual(claim["revision"],3)
            self.assertEqual(call("progress",3,{"progress":25})["result"]["revision"],4)
            folder=root/"workflow-runs/local-clip/01-autoclip/attempt-1"
            (folder/"01-autoclip.md").write_bytes(b"synthetic report")
            (folder/"result.mp4").write_bytes(DATA)
            self.assertFalse(call("submit",4,{"role_files":{"final_video":["../../other"]}})["ok"])
            submitted=call("submit",4,{"role_files":{"final_video":["result.mp4"]}})["result"]
            self.assertEqual(submitted["artifact_count"],2)
            self.assertEqual(submitted["revision"],5)
            self.assertEqual(submitted["state"],"awaiting_review")

if __name__=="__main__":unittest.main()
