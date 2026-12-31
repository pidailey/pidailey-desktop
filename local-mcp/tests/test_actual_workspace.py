"""Actual LocalWorkspace SQLite v3 + installed broker, synthetic identity only."""
import socket
import threading
import unittest
from dataclasses import replace
from real_workspace import RealWorkspace
from pidailey_local_mcp.broker import serve_workspace
from pidailey_local_mcp.client import BrokerClient

class ActualWorkspace(unittest.TestCase):
    def setUp(self):
        self.real = RealWorkspace()
        a,b = socket.socketpair()
        self.thread = threading.Thread(target=serve_workspace,args=(a,self.real.workspace),daemon=True)
        self.thread.start()
        self.client = BrokerClient(b)
    def tearDown(self):
        self.client.close()
        self.thread.join(2)
        self.assertFalse(self.thread.is_alive())
        self.real.close()
    def test_actual_owner_projection(self):
        runs = self.client.call("list_local_runs",{})
        self.assertEqual(runs,{"scope":"local_only","runs":[{"run_id":"local-test","graph":"short-v7","mode":"local"}]})
        state=self.client.call("get_local_run",{"run_id":"local-test"})
        self.assertEqual(len(state["stages"]),4)
        self.assertEqual(state["stages"][0],{"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0})
        self.assertIsNone(self.client.call("get_local_run",{"run_id":"local-foreign"}))
        self.assertIsNone(self.client.call("get_local_stage",{"run_id":"local-test","stage_id":"01-autoclip"}))
        self.assertNotIn("PRIVATE",str(state))
        self.assertNotIn("youtube",str(state))
    def test_revocation_generation_switch(self):
        self.assertIsNotNone(self.client.call("list_local_runs",{}))
        self.real.principal = replace(self.real.principal,generation=2)
        self.assertIsNone(self.client.call("get_local_run",{"run_id":"local-test"}))
        self.assertIsNone(self.client.call("list_local_runs",{}))
    def test_account_switch(self):
        self.real.principal=replace(self.real.principal,account_id="B"*22)
        self.assertIsNone(self.client.call("list_local_runs",{}))
    def test_logout(self):
        self.real.principal=None
        self.assertIsNone(self.client.call("list_local_runs",{}))

if __name__=="__main__":unittest.main()
