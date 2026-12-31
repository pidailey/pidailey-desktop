from __future__ import annotations
import concurrent.futures
import dataclasses
import os
import sqlite3
import sys
import unittest
from unittest.mock import patch
import test_agent_scope as fixture_module
from pidailey_mcp.agent_scope import ScopedAgentLifecycle
from pidailey_mcp.local_runtime import DB,LocalWorkspace
from pidailey_mcp.store import StoreError

@unittest.skipUnless(sys.platform.startswith('linux'),'Linux directory durability contract')
class RetryTests(unittest.TestCase):
    def setUp(self):
        self.fixture=fixture_module.AgentScopeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.tearDown)
        f=self.fixture
        rev=f.gate()
        rev=f.service.claim(rev)['revision']
        self.old=f.write_files()
        rev=f.service.submit(rev,{'final_video':['result.mp4']})['revision']
        self.pre_reject_revision=rev
        f.owner.review(f.run['run_id'],'01-autoclip','reject',expected_attempt=1)
        status=f.status()
        self.args=dict(run_id=status['run_id'],graph=status['graph'],run_instance=status['run_instance'],
            expected_revision=status['revision'],stage_id='01-autoclip',expected_attempt=1,confirmed=True)
        self.new=self.old.parent/'attempt-2'
        self.assertEqual(status["retry_actions"],[{"stage_id":"01-autoclip","expected_attempt":1}])

    def retry(self,**changes):
        return self.fixture.owner.retry_rejected(**(self.args|changes))

    def counts(self):
        with sqlite3.connect(self.fixture.root/DB) as c:
            return tuple(c.execute('SELECT COUNT(*) FROM '+table).fetchone()[0] for table in ('artifacts','gates','events'))

    def test_exact_attempt_retains_evidence_and_invalidates_old_grant(self):
        counts=self.counts(); f=self.fixture
        before=f.status()
        result=self.retry()
        self.assertEqual(result['revision'],self.args['expected_revision']+1)
        self.assertEqual(result['attempt'],2)
        self.assertTrue(result['artifacts_retained'])
        self.assertEqual(list(self.new.iterdir()),[])
        self.assertEqual(self.new.stat().st_mode & 0o777,0o700)
        self.assertTrue((self.old/'result.mp4').is_file())
        after=f.status()
        self.assertEqual(before['stages'][1:],after['stages'][1:])
        self.assertEqual(after['stages'][0]['state'],'assigned')
        self.assertEqual(after['stages'][0]['progress'],0)
        self.assertEqual(after["retry_actions"],[])
        self.assertEqual(self.counts(),(counts[0],counts[1],counts[2]+1))
        self.assertRaises(StoreError,f.service.status,result['revision'])
        self.assertRaises(StoreError,self.retry)
        # Old preclaim gate must not apply to the new attempt.
        fresh=ScopedAgentLifecycle(f.root,f.provider,f.make_grant(attempt=2))
        self.assertRaises(StoreError,fresh.claim,result["revision"])
        f.owner.approve_gate(f.run["run_id"],"01-autoclip","topic","Retry requires new confirmation",expected_attempt=2)
        self.assertEqual(fresh.claim(f.status()["revision"])["state"],"claimed")

    def test_exact_stale_and_malformed_identity(self):
        for change in ({'confirmed':False},{'confirmed':1},{'expected_revision':self.pre_reject_revision},
                       {'expected_attempt':2},{'expected_attempt':True},{'graph':'short-v7'},
                       {'run_instance':'b'*32},{'stage_id':'02-upload'}):
            with self.subTest(change=change):
                self.assertRaises(StoreError,self.retry,**change)
        self.assertFalse(self.new.exists())
        f=self.fixture
        old=f.actor
        f.actor=dataclasses.replace(old,access='read_only')
        try:
            readonly=LocalWorkspace(f.root,f.provider)
            self.assertRaises(StoreError,readonly.retry_rejected,**self.args)
            self.assertEqual(readonly.status(self.args["run_id"])["retry_actions"],[])
        finally:f.actor=old

    def test_existing_future_folder_never_adopted(self):
        self.new.mkdir(mode=0o700)
        marker=self.new/'retained';marker.write_text('unknown private data')
        self.assertRaises(StoreError,self.retry)
        self.assertEqual(marker.read_text(),'unknown private data')
        self.assertEqual(self.fixture.status()['revision'],self.args['expected_revision'])

    def test_foreign_account_and_symlink_future_folder_denied(self):
        f=self.fixture
        foreign=dataclasses.replace(f.actor,account_id="b"*22)
        self.assertRaises(StoreError,LocalWorkspace,f.root,lambda:foreign)
        target=self.old.parent/"foreign";target.mkdir(mode=0o700)
        self.new.symlink_to(target,target_is_directory=True)
        self.assertRaises(StoreError,self.retry)
        self.assertTrue(self.new.is_symlink())
        self.assertEqual(list(target.iterdir()),[])

    def test_exact_worker_dispatch_projection(self):
        from runtime_entry import dispatch
        f=self.fixture
        request={"schema":1,"workspace":str(f.root),"principal":dataclasses.asdict(f.actor),
                 "operation":"retry_rejected","args":self.args}
        self.assertRaises(StoreError,dispatch,request|{"args":self.args|{"actor_id":"forged"}})
        result=dispatch(request)
        self.assertEqual(result,{
            "scope":"local_only","mode":"local","runId":self.args["run_id"],
            "graph":self.args["graph"],"runInstance":self.args["run_instance"],
            "stageId":self.args["stage_id"],"attempt":2,
            "revision":self.args["expected_revision"]+1,"status":"assigned","artifactsRetained":True})

    def test_fsync_failure_rolls_back_database_and_retains_orphan(self):
        before=self.counts()
        with patch('pidailey_mcp.local_runtime.os.fsync',side_effect=OSError('synthetic failure')):
            self.assertRaises(StoreError,self.retry)
        self.assertEqual(self.fixture.status()['revision'],self.args['expected_revision'])
        self.assertEqual(self.counts(),before)
        self.assertTrue(self.new.is_dir())
        self.assertRaises(StoreError,self.retry)

    def test_revocation_after_directory_creation_rolls_back(self):
        f=self.fixture; old=f.actor; sync=os.fsync
        def revoke(fd):
            sync(fd)
            f.actor=dataclasses.replace(old,generation=old.generation+1)
        with patch('pidailey_mcp.local_runtime.os.fsync',side_effect=revoke):
            self.assertRaises(StoreError,self.retry)
        f.actor=old
        self.assertEqual(f.status()['revision'],self.args['expected_revision'])
        self.assertTrue(self.new.is_dir())

    def test_concurrent_exact_retry_only_one_commit(self):
        f=self.fixture
        def go():
            try:return LocalWorkspace(f.root,f.provider).retry_rejected(**self.args)
            except StoreError:return None
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            replies=list(pool.map(lambda _:go(),range(2)))
        self.assertEqual(sum(r is not None for r in replies),1)
        self.assertEqual(f.status()['revision'],self.args['expected_revision']+1)

if __name__=='__main__':unittest.main()
