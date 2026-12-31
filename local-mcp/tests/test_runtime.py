import socket
import threading
import unittest
from pidailey_local_mcp import wire
from pidailey_local_mcp.broker import read_workspace, serve_workspace
from pidailey_local_mcp.client import BrokerClient

class FixtureWorkspace:
    def __init__(self):
        self.active = True
        self.calls = []
    def check(self):
        if not self.active:
            raise RuntimeError("private fixture exception that must never leak")
    def list_runs(self):
        self.check()
        self.calls.append("list")
        return {"scope":"local_only","runs":[{"run_id":"local-test","graph":"short-v7","execution_mode":"local","title":"PRIVATE TITLE","account":"PRIVATE ACCOUNT"}]}
    def status(self, run_id):
        self.check()
        self.calls.append("status")
        if run_id != "local-test":
            raise RuntimeError("private missing/foreign state")
        return {"scope":"local_only","run_id":run_id,"graph":"short-v7","execution_mode":"local","title":"PRIVATE TITLE","stages":[{"id":"01-reference","state":"assigned","attempt":1,"progress":0,"path":"PRIVATE PATH"}]}

class Runtime(unittest.TestCase):
    def setUp(self):
        self.workspace = FixtureWorkspace()
        a, b = socket.socketpair()
        self.thread = threading.Thread(target=serve_workspace, args=(a, self.workspace), daemon=True)
        self.thread.start()
        self.client = BrokerClient(b)
    def tearDown(self):
        self.client.close()
        self.thread.join(2)
        self.assertFalse(self.thread.is_alive())
    def test_projection(self):
        self.assertEqual(self.client.call("list_local_runs",{}),{"scope":"local_only","runs":[{"run_id":"local-test","graph":"short-v7","mode":"local"}]})
        result = self.client.call("get_local_run",{"run_id":"local-test"})
        self.assertEqual(result["stages"],[{"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0}])
        stage = self.client.call("get_local_stage",{"run_id":"local-test","stage_id":"01-reference"})
        self.assertEqual(stage["stage"],result["stages"][0])
        self.assertEqual(self.workspace.calls,["list","status","status"])
    def test_foreign_missing_revoked(self):
        self.assertIsNone(self.client.call("get_local_run",{"run_id":"local-foreign"}))
        self.assertIsNone(self.client.call("get_local_stage",{"run_id":"local-test","stage_id":"02-voiceover"}))
        self.workspace.active = False
        self.assertIsNone(self.client.call("list_local_runs",{}))
        self.assertIsNone(self.client.call("get_local_run",{"run_id":"local-test"}))
    def test_strict_args(self):
        for op,args in (("execute",{}),("list_local_runs",{"actor":"owner"}),("get_local_run",{"run_id":"server-r"}),("get_local_run",{"run_id":12}),("get_local_stage",{"run_id":"local-test","stage_id":"/tmp"}),("get_local_run",{"run_id":"local-test","workspace":"/tmp"})):
            with self.subTest(op=op,args=args):
                with self.assertRaises(wire.Unavailable): self.client.call(op,args)
        self.assertEqual(self.workspace.calls,[])
    def test_bad_response_dropped(self):
        a,b=socket.socketpair(); client=BrokerClient(b)
        def bad():
            try:
                req=wire.recv(a)
                wire.send(a,{"v":1,"seq":req["seq"],"ok":True,"data":{"scope":"local_only","runs":[],"private":"secret"}})
            finally: a.close()
        t=threading.Thread(target=bad); t.start()
        with self.assertRaises(wire.Unavailable): client.call("list_local_runs",{})
        with self.assertRaises(wire.Unavailable): client.call("list_local_runs",{})
        t.join()
    def test_duplicate_json_rejected(self):
        a,b=socket.socketpair()
        try:
            value=b'{"v":1,"v":1}'; a.sendall(len(value).to_bytes(4,"big")+value)
            with self.assertRaises(wire.Unavailable): wire.recv(b)
        finally: a.close(); b.close()
    def test_oversize_rejected(self):
        a,b=socket.socketpair()
        try:
            a.sendall((wire.LIMIT+1).to_bytes(4,"big"))
            with self.assertRaises(wire.Unavailable): wire.recv(b)
        finally: a.close(); b.close()

if __name__ == "__main__": unittest.main()
