"""Domestic disposable MCP scope regression: actual trusted synthetic v3 store.

No provider, external host, network, production identity, filesystem tool,
automatic execution or release activation. The trusted in-process fixture
chooses the grant; MCP callers cannot choose account/run/stage/attempt.
"""
from dataclasses import replace
import socket
import threading
import unittest

from agent_fixture import RealAssigned,serve
from real_workspace import RealWorkspace
from pidailey_local_mcp.agent_client import AgentBrokerClient
from pidailey_local_mcp.broker import serve_workspace
from pidailey_local_mcp.client import BrokerClient
from pidailey_local_mcp.wire import Unavailable
from pidailey_mcp.local_runtime import LocalWorkspace

ASSIGNMENTS={"01-reference":"chatgpt","02-voiceover":"gemini",
             "03-production":"chatgpt","04-upload":"claude"}

def create_other(workspace):
    workspace.create("local-other","short-v7","OTHER PRIVATE TITLE",ASSIGNMENTS,
                     run_type="original",topic="OTHER PRIVATE TOPIC")
    return workspace.status("local-other")

class ReadOnlySelected(unittest.TestCase):
    def test_selected_run_projection_does_not_mix_other_owned_run(self):
        real=RealWorkspace()
        client=None;thread=None
        try:
            other=create_other(real.workspace)
            a,b=socket.socketpair()
            thread=threading.Thread(target=serve_workspace,args=(a,real.workspace),daemon=True);thread.start()
            client=BrokerClient(b)
            # Existing owner-only list is intentionally account-wide metadata;
            # this test does not claim it is selected-run-only authorization.
            listing=client.call("list_local_runs",{})
            self.assertEqual({r["run_id"] for r in listing["runs"]},{"local-test","local-other"})
            selected=client.call("get_local_run",{"run_id":"local-test"})
            self.assertEqual(selected["run_id"],"local-test")
            self.assertNotIn("local-other",str(selected))
            self.assertNotIn("PRIVATE",str(selected))
            self.assertNotIn("youtube",str(selected))
            stage=client.call("get_local_stage",{"run_id":"local-test","stage_id":"01-reference"})
            self.assertEqual(stage["stage"],{"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0})
            self.assertIsNone(client.call("get_local_run",{"run_id":"local-foreign"}))
            with self.assertRaises(Unavailable):client.call("get_local_run",{"run_id":"local-test","actor":"owner"})
            self.assertEqual(real.workspace.status("local-other"),other)
            # Trusted fixture changes generation; it is not a protocol argument.
            real.principal=replace(real.principal,generation=2)
            self.assertIsNone(client.call("get_local_run",{"run_id":"local-test"}))
            self.assertIsNone(client.call("list_local_runs",{}))
        finally:
            if client:client.close()
            if thread:
                thread.join(2);self.assertFalse(thread.is_alive())
            real.close()

class AssignedSelected(unittest.TestCase):
    def setUp(self):
        self.fixture=RealAssigned()
        self.other=create_other(self.fixture.workspace)
        a,b=socket.socketpair()
        self.thread=threading.Thread(target=serve,args=(a,self.fixture),daemon=True);self.thread.start()
        self.client=AgentBrokerClient(b);self.client.establish()
    def tearDown(self):
        self.client.close();self.thread.join(2)
        self.assertFalse(self.thread.is_alive())
        self.fixture.close()
    def test_one_selected_run_attempt_and_review_only_manifest(self):
        initial=self.client.call("get_assigned_task",{})
        self.assertEqual((initial["run_id"],initial["stage_id"],initial["attempt"]),("local-test","01-reference",1))
        self.assertNotIn("local-other",str(initial))
        self.assertNotIn("OTHER PRIVATE",str(initial))
        for op,args in [
            ("get_assigned_task",{"run_id":"local-other"}),
            ("claim_assigned_task",{"stage_id":"02-voiceover"}),
            ("update_assigned_progress",{"progress":42,"attempt":2}),
            ("submit_assigned_manifest",{"role_files":{},"run_id":"local-other"}),
            ("list_local_runs",{}),
            ("approve_local_task",{})]:
            with self.subTest(op=op):
                with self.assertRaises(Unavailable):self.client.call(op,args)
        claimed=self.client.call("claim_assigned_task",{})
        self.assertEqual((claimed["state"],claimed["revision"]),("claimed",initial["revision"]+1))
        progress=self.client.call("update_assigned_progress",{"progress":42})
        self.assertEqual((progress["state"],progress["progress"]),("in_progress",42))
        self.assertEqual(progress["revision"],claimed["revision"]+1)
        submitted=self.client.call("submit_assigned_manifest",{"role_files":{}})
        self.assertEqual((submitted["state"],submitted["validation"],submitted["artifact_count"]),("awaiting_review","manifest_only",5))
        self.assertEqual(submitted["revision"],progress["revision"]+1)
        self.assertFalse(submitted["owner_gate_approved"])
        for key in ("cloud_completed","publication_authorized","canonical_owner_authorized"):
            self.assertIs(submitted[key],False)
        state=self.fixture.workspace.status("local-test")
        self.assertEqual(state["stages"][0]["state"],"awaiting_review")
        self.assertNotEqual(state["stages"][1]["state"],"claimed")
        self.assertNotEqual(state["stages"][1]["state"],"in_progress")
        self.assertEqual(self.fixture.workspace.status("local-other"),self.other)
        # Terminal human review cannot be initiated from this agent surface.
        with self.assertRaises(Unavailable):self.client.call("approve_local_task",{})
        self.assertEqual(self.fixture.workspace.status("local-test"),state)
    def test_generation_revocation_after_write_prevents_manifest_submission(self):
        self.client.call("claim_assigned_task",{})
        self.client.call("update_assigned_progress",{"progress":42})
        before=self.fixture.workspace.status("local-test")
        self.fixture.human=replace(self.fixture.human,generation=2)
        with self.assertRaises(Unavailable):self.client.call("submit_assigned_manifest",{"role_files":{}})
        with self.assertRaises(Unavailable):self.client.call("get_assigned_task",{})
        # A fresh trusted human principal/handle is allowed to inspect the
        # store; the revoked broker remains closed and cannot submit/retry.
        fresh=LocalWorkspace(self.fixture.root,lambda:self.fixture.human)
        self.assertEqual(fresh.status("local-test"),before)
        self.assertEqual(fresh.status("local-other"),self.other)
        self.assertEqual(fresh.status("local-test")["stages"][0]["state"],"in_progress")

if __name__=="__main__":unittest.main()
