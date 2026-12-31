"""Actual account-scoped LocalWorkspace gate/review entrypoint. Synthetic files only."""
import concurrent.futures
import dataclasses
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

import runtime_entry
from pidailey_mcp import human_review
from pidailey_mcp.local_runtime import DB, LocalWorkspace, Principal, initialize_runtime
from pidailey_mcp.store import StoreError
from pidailey_mcp.workflow_engine import DRAFT_COMMON

ACCOUNT="A"*22
OTHER="B"*21+"A"
REF="https://youtu.be/abcDEF12345"
CLIP={"01-autoclip":"muse","02-upload":"claude"}
SHORT={"01-reference":"chatgpt","02-voiceover":"gemini","03-production":"chatgpt","04-upload":"claude"}

def principal(account=ACCOUNT,**changes):
    return dataclasses.replace(Principal(account,1,1,int(time.time())+3600,"full"),**changes)

@unittest.skipUnless(os.name=="posix","actual private POSIX workspace fixture")
class HumanReviewTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name).resolve()/"runtime"
        self.human=principal()
        initialize_runtime(self.root,lambda:self.human)
        self.e=LocalWorkspace(self.root,lambda:self.human)

    def tearDown(self):
        self.tmp.cleanup()

    def call(self,op,args=None,p=None):
        return runtime_entry.dispatch({"schema":1,"workspace":str(self.root),
            "principal":dataclasses.asdict(p or self.human),"operation":op,"args":args or {}})

    def create_clip(self):
        return self.call("create",{"run_id":"local-clip","graph":"clip-v9","title":"Synthetic",
            "agents":CLIP,"run_type":"reference","reference_url":REF})

    def create_short(self):
        return self.call("create",{"run_id":"local-short","graph":"short-v7","title":"Synthetic",
            "agents":SHORT,"run_type":"original","topic":"Synthetic narrative"})

    def identity(self,rid,sid):
        r=self.call("status",{"run_id":rid})
        s=next(x for x in r["stages"] if x["id"]==sid)
        return {"run_id":rid,"graph":r["graph"],"run_instance":r["runInstance"],
                "expected_revision":r["revision"],"stage_id":sid,"expected_attempt":s["attempt"]}

    def details(self,rid,sid,p=None):
        i=self.identity(rid,sid)
        return i,self.call("review_details",i,p=p)

    def approve_gate(self,rid,sid,gate):
        i,d=self.details(rid,sid)
        self.assertEqual(d["kind"],"preclaim")
        self.assertEqual(d["requiredGate"],gate)
        self.assertEqual(d["manifestIntegrity"],"verified")
        return self.call("approve_gate",{**i,"gate":gate,"review_sha":d["reviewSha"],"confirmed":True})

    def review(self,rid,sid,decision="approve",gates=()):
        i,d=self.details(rid,sid)
        self.assertEqual(d["kind"],"review")
        return self.call("review_stage",{**i,"decision":decision,"confirmed_gates":list(gates),
                   "review_sha":d["reviewSha"],"confirmed":True})

    def submit(self,rid,sid,agent_id,files,role_files):
        # Synthetic assigned principal only; exercises actual engine claim and
        # submit, never authorizes external agents or calls music/video models.
        agent=LocalWorkspace(self.root,lambda:principal(agent_id=agent_id)).agent()
        agent.claim(rid,sid)
        folder=agent.output_dir(rid,sid)
        for name in files:
            (folder/name).write_bytes(b"synthetic metadata only; not real media")
        agent.submit(rid,sid,role_files)
        return folder

    def test_complete_clip_local_review_cycle_and_nonpublication(self):
        r=self.create_clip()
        with patch.object(human_review.HumanReview,"_verify_scoped_file",side_effect=AssertionError("passive view must not hash")):
            listing=self.call("list_runs")["runs"][0]
            self.assertTrue(self.call("status",{"run_id":r["runId"]})["canReview"])
        self.assertTrue(listing["canReview"])
        self.assertEqual(listing["reviewActions"],[{"stageId":"01-autoclip","expectedAttempt":1,"kind":"preclaim"}])
        gate=self.approve_gate(r["runId"],"01-autoclip","topic")
        self.assertEqual(gate["revision"],2)
        self.assertTrue(gate["gateApproved"])
        self.assertFalse(gate["canonicalOwnerAuthorized"])
        self.assertEqual(self.call("list_runs")["runs"][0]["reviewActions"],[])
        self.submit(r["runId"],"01-autoclip","muse",["01-autoclip.md","result.mp4"],{"final_video":["result.mp4"]})
        i,d=self.details(r["runId"],"01-autoclip")
        self.assertEqual(d["runInstance"],i["run_instance"]);self.assertEqual(d["revision"],i["expected_revision"])
        self.assertEqual(d["attempt"],i["expected_attempt"]);self.assertEqual(d["manifestIntegrity"],"verified")
        self.assertEqual({x["artifactName"] for x in d["artifacts"]},{"01-autoclip.md","result.mp4"})
        self.assertTrue(d["canApprove"]);self.assertTrue(d["canReject"]);self.assertNotIn(str(self.root),json.dumps(d))
        approved=self.review(r["runId"],"01-autoclip")
        self.assertEqual(approved["state"],"approved_local")
        self.assertFalse(approved["publicationAuthorized"])
        self.assertEqual(self.call("list_runs")["runs"][0]["reviewActions"],[{"stageId":"02-upload","expectedAttempt":1,"kind":"preclaim"}])
        self.approve_gate(r["runId"],"02-upload","final")
        self.submit(r["runId"],"02-upload","claude",["02-upload.md","upload-metadata.json"],{})
        final=self.review(r["runId"],"02-upload")
        self.assertEqual(final["state"],"approved_local")
        status=self.call("status",{"run_id":r["runId"]})
        self.assertEqual(status["status"],"local_review_complete")
        self.assertFalse(status["cloudCompleted"]);self.assertFalse(status["publicationAuthorized"])
        self.assertFalse(status["canReview"])
        with sqlite3.connect(self.root/DB) as c:
            self.assertEqual(c.execute("SELECT count(*) FROM gates WHERE evidence_kind='local_operator_preclaim'").fetchone()[0],2)
            self.assertTrue(all(len(x[0])==64 for x in c.execute("SELECT manifest_sha FROM gates")))

    def test_exact_identity_principal_confirmation_and_digest_fence(self):
        self.create_clip();i,d=self.details("local-clip","01-autoclip")
        good={**i,"gate":"topic","review_sha":d["reviewSha"],"confirmed":True}
        for changes in ({"expected_revision":2},{"expected_attempt":2},{"graph":"short-v7"},{"run_instance":"f"*32},
                        {"review_sha":"0"*64},{"confirmed":False},{"confirmed":1},{"gate":"final"},{"evidence":"unreviewed"}):
            with self.assertRaises(StoreError):self.call("approve_gate",{**good,**changes})
        for p in (principal(OTHER),principal(access="read_only"),principal(agent_id="muse"),
                  principal(account_revision=2),principal(generation=2),principal(expires_at=int(time.time())-1)):
            with self.assertRaises(StoreError):self.call("approve_gate",good,p=p)
        readonly=self.call("review_details",i,p=principal(access="read_only"))
        self.assertFalse(readonly["canApprove"])
        self.assertFalse(self.call("list_runs",p=principal(access="read_only"))["runs"][0]["canReview"])
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["revision"],1)
        self.call("approve_gate",good)
        with self.assertRaises(StoreError):self.call("approve_gate",good)
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["revision"],2)

    def test_reviewed_exact_manifest_rehash_and_safe_explicit_rejection(self):
        self.create_clip();self.approve_gate("local-clip","01-autoclip","topic")
        folder=self.submit("local-clip","01-autoclip","muse",["01-autoclip.md","result.mp4"],{"final_video":["result.mp4"]})
        i,d=self.details("local-clip","01-autoclip")
        self.assertEqual(d["manifestIntegrity"],"verified")
        (folder/"result.mp4").write_bytes(b"changed after the review")
        args={**i,"decision":"approve","confirmed_gates":[],"review_sha":d["reviewSha"],"confirmed":True}
        with self.assertRaises(StoreError):self.call("review_stage",args)
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["revision"],i["expected_revision"])
        _,bad=self.details("local-clip","01-autoclip")
        self.assertEqual(bad["manifestIntegrity"],"invalid");self.assertFalse(bad["canApprove"]);self.assertTrue(bad["canReject"])
        rejected=self.call("review_stage",{**args,"decision":"reject","review_sha":bad["reviewSha"]})
        self.assertEqual(rejected["state"],"rejected_local")
        self.assertFalse(rejected["canonicalOwnerAuthorized"])

    def test_short_exact_review_gates_without_automatic_approval(self):
        self.create_short()
        files=["01-reference.md",*DRAFT_COMMON.values()]
        self.submit("local-short","01-reference","chatgpt",files,{})
        i,d=self.details("local-short","01-reference")
        self.assertEqual(d["requiredReviewGates"],["storyline","topic"])
        args={**i,"decision":"approve","confirmed_gates":[],"review_sha":d["reviewSha"],"confirmed":True}
        for gates in ([],["storyline"],["topic","storyline","storyline"],["topic","storyline","final"]):
            with self.assertRaises(StoreError):self.call("review_stage",{**args,"confirmed_gates":gates})
        self.assertEqual(self.call("status",{"run_id":"local-short"})["revision"],i["expected_revision"])
        result=self.call("review_stage",{**args,"confirmed_gates":["topic","storyline"]})
        self.assertEqual(result["state"],"approved_local")
        with sqlite3.connect(self.root/DB) as c:
            rows=c.execute("SELECT gate,evidence_kind,manifest_sha FROM gates WHERE stage_id='01-reference'").fetchall()
            self.assertEqual({x[0] for x in rows},{"topic","storyline"})
            self.assertTrue(all(x[1]=="local_operator_review" for x in rows))
            self.assertEqual(len({x[2] for x in rows}),1)
        self.assertEqual(self.call("list_runs")["runs"][0]["reviewActions"],[{"stageId":"02-voiceover","expectedAttempt":1,"kind":"preclaim"}])

    def test_parallel_gate_single_revision_and_total_deadline_no_mutation(self):
        self.create_clip();i,d=self.details("local-clip","01-autoclip")
        args={**i,"gate":"topic","review_sha":d["reviewSha"],"confirmed":True}
        with patch.object(human_review,"TOTAL_REVIEW_SECONDS",0):
            with self.assertRaises(StoreError):self.call("approve_gate",args)
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["revision"],1)
        barrier=threading.Barrier(2)
        def task():
            barrier.wait(timeout=5)
            try:self.call("approve_gate",args);return True
            except StoreError:return False
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            aa=pool.submit(task);bb=pool.submit(task)
            self.assertEqual([aa.result(),bb.result()].count(True),1)
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["revision"],2)

if __name__=="__main__":
    unittest.main()
