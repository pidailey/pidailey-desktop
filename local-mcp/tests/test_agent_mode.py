import socket
import threading
import unittest
from dataclasses import replace
from pidailey_local_mcp.agent_client import AgentBrokerClient
from pidailey_local_mcp.agent_wire import validate_args,validate_task
from pidailey_local_mcp.wire import Unavailable,recv,send
from agent_fixture import RealAssigned,serve

class Scoped(unittest.TestCase):
    def setUp(self):
        self.fixture=RealAssigned()
        a,b=socket.socketpair();self.thread=threading.Thread(target=serve,args=(a,self.fixture),daemon=True);self.thread.start()
        self.client=AgentBrokerClient(b);self.client.establish()
    def tearDown(self):
        self.client.close();self.thread.join(2);self.assertFalse(self.thread.is_alive());self.fixture.close()
    def test_real_worker_claim_progress_submit(self):
        initial=self.client.call('get_assigned_task',{});self.assertEqual(initial['state'],'assigned')
        self.assertEqual(initial['run_id'],'local-test');self.assertNotIn('PRIVATE',str(initial))
        self.assertEqual(initial['required_roles'],[])
        claim=self.client.call('claim_assigned_task',{});self.assertEqual(claim['state'],'claimed')
        self.assertEqual(claim['revision'],initial['revision']+1)
        progress=self.client.call('update_assigned_progress',{'progress':42});self.assertEqual(progress['progress'],42)
        submit=self.client.call('submit_assigned_manifest',{'role_files':{}})
        self.assertEqual(submit['state'],'awaiting_review');self.assertEqual(submit['artifact_count'],5);self.assertEqual(submit['validation'],'manifest_only')
        self.assertFalse(submit['cloud_completed']);self.assertFalse(submit['publication_authorized']);self.assertFalse(submit['canonical_owner_authorized'])
        state=self.fixture.workspace.status('local-test');self.assertEqual(state['stages'][0]['state'],'awaiting_review')
    def test_no_scope_override(self):
        for op,args in [('get_assigned_task',{'run_id':'foreign'}),('claim_assigned_task',{'actor':'claude'}),('update_assigned_progress',{'progress':True}),('submit_assigned_manifest',{'role_files':{'report':['../outside']}}),('submit_assigned_manifest',{'role_files':{'report':['CON.txt']}}),('submit_assigned_manifest',{'role_files':{'report':['same.MD','SAME.md']}}),('list_local_runs',{})]:
            with self.subTest(args=args):
                with self.assertRaises(Unavailable):self.client.call(op,args)
        self.assertEqual(self.client.call('get_assigned_task',{})['state'],'assigned')
    def test_stale_revision_terminates(self):
        self.fixture.revision+=1 # simulated native stale expectation; actual worker rejects
        with self.assertRaises(Unavailable):self.client.call('get_assigned_task',{})
        with self.assertRaises(Unavailable):self.client.call('claim_assigned_task',{})
    def test_generation_revocation_terminates(self):
        self.fixture.human=replace(self.fixture.human,generation=2)
        with self.assertRaises(Unavailable):self.client.call('claim_assigned_task',{})
        with self.assertRaises(Unavailable):self.client.call('get_assigned_task',{})
    def test_immutable_scope_and_manifest_validation(self):
        task=self.client.call('get_assigned_task',{});desc=self.fixture.descriptor()
        altered=dict(task,run_instance='b'*32)
        with self.assertRaises(Unavailable):validate_task(altered,desc,'get_assigned_task',desc['revision'])
        altered=dict(task,relative_output_dir='/tmp')
        with self.assertRaises(Unavailable):validate_task(altered,desc,'get_assigned_task',desc['revision'])
        altered=dict(task,cloud_completed=True)
        with self.assertRaises(Unavailable):validate_task(altered,desc,'get_assigned_task',desc['revision'])
        altered=dict(task,intake={'run_type':'reference','reference_url':'https://example.com/private'})
        with self.assertRaises(Unavailable):validate_task(altered,desc,'get_assigned_task',desc['revision'])
    def test_wrong_manifest_denial_no_retry(self):
        self.client.call('claim_assigned_task',{})
        with self.assertRaises(Unavailable):self.client.call('submit_assigned_manifest',{'role_files':{'final_video':['x.mp4']}})
        with self.assertRaises(Unavailable):self.client.call('submit_assigned_manifest',{'role_files':{}})
        self.assertEqual(self.fixture.workspace.status('local-test')['stages'][0]['state'],'claimed')

if __name__=='__main__':unittest.main()
