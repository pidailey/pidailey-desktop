"""Synthetic account + actual disposable runtime; not a native auth test."""
import dataclasses
import os
from pathlib import Path
import tempfile
import sys
import threading
import time
import unittest

from sdk_write_contract_fixture import Identity, WritableIntentFixture, Denied, Unconfirmed, confirm_interactive
from pidailey_mcp.local_runtime import Principal, LocalWorkspace, initialize_runtime
import runtime_entry

ACCOUNT="A"*22
ASSIGN={"01-reference":"chatgpt","02-voiceover":"gemini","03-production":"chatgpt","04-upload":"claude"}


@unittest.skipUnless(sys.platform=="linux","disposable Linux actual Local workspace fixture")
class Fixture(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name).resolve()/"workspace"
        self.human=Principal(ACCOUNT,1,1,int(time.time())+1800,"full")
        self.identity=Identity(ACCOUNT,1,1,"full","approved")
        self.clock=100.0
        self.writes=[]
        initialize_runtime(self.root,lambda:self.human)
        self.broker=self.session()

    def tearDown(self):
        self.tmp.cleanup()

    def dispatch(self,op,args):
        return runtime_entry.dispatch({"schema":1,"workspace":str(self.root),"principal":dataclasses.asdict(self.human),"operation":op,"args":args})

    def mutation(self, op, expected, args):
        # Simulate exact native provider check; actual native production
        # lock/HTTPS verification is specifically outside fixture scope.
        if expected!=self.identity or not self.identity.eligible() or self.human.account_id!=expected.account_id or self.human.generation!=expected.generation:
            raise Denied("fixture authority changed")
        self.writes.append((op,args))
        return self.dispatch(op,args)

    def session(self,**changes):
        options=dict(scope="local_write",native_confirmed=True,initial=self.identity,fresh=lambda:self.identity,
                     status=lambda rid:self.dispatch("status",{"run_id":rid}),
                     create=lambda expected,args:self.mutation("create",expected,args),
                     delete=lambda expected,args:self.mutation("delete",expected,args),clock=lambda:self.clock)
        options.update(changes)
        return WritableIntentFixture(**options)

    def values(self, rid="local-test"):
        return dict(run_id=rid,graph="short-v7",title="Reviewed local run",agents=dict(ASSIGN),
                    run_type="original",topic="Synthetic fixture topic",reference_url=None)

    def prepare(self,rid="local-test"):
        return self.broker.request("prepare_create",self.values(rid))

    def commit(self,plan,**changes):
        args=dict(challenge=plan["challenge"],confirmation=plan["confirmation"])
        args.update(changes)
        return self.broker.request("commit_intent",args)

    def create_run(self):
        return self.commit(self.prepare())

    def listing(self):
        return self.dispatch("list_runs",{})["runs"]

    def test_readonly_default_or_without_native_confirmation_never_activates(self):
        for changes in ({"scope":"local_read"},{"native_confirmed":False},{"native_confirmed":"yes"},
                        {"initial":dataclasses.replace(self.identity,access="read_only")},
                        {"initial":dataclasses.replace(self.identity,status="pending")}):
            with self.subTest(changes=changes),self.assertRaises(Denied):
                self.session(**changes)
        self.assertEqual(self.writes,[])
        self.assertEqual(self.listing(),[])

    def test_create_then_owner_exact_delete_retains_artifact_tree(self):
        value=self.values()
        plan=self.broker.request("prepare_create",value)
        self.assertEqual(self.writes,[])
        self.assertEqual(plan["details"],value)
        value["title"]="changed by caller"
        value["agents"]["04-upload"]="muse"
        created=self.commit(plan)
        self.assertEqual(created["revision"],1)
        self.assertFalse(created["publication_authorized"])
        row=self.dispatch("status",{"run_id":"local-test"})
        self.assertEqual(row["title"],"Reviewed local run")
        folder=self.root/"workflow-runs/local-test/01-reference/attempt-1"
        self.assertTrue(folder.is_dir())
        artifact=folder/"retained.txt";artifact.write_text("synthetic retain")
        deletion=self.broker.request("prepare_delete",{"run_id":"local-test"})
        self.assertEqual(deletion["details"],dict(run_id="local-test",graph=row["graph"],run_instance=row["runInstance"],expected_revision=row["revision"]))
        deleted=self.commit(deletion)
        self.assertEqual(deleted["revision"],2)
        self.assertTrue(deleted["artifacts_retained"])
        self.assertEqual(self.listing(),[])
        self.assertEqual(artifact.read_text(),"synthetic retain")
        with self.assertRaises(Denied):
            self.commit(deletion)
        self.assertEqual([op for op,_ in self.writes],["create","delete"])

    def test_exact_confirmation_cancel_replay_and_expiry(self):
        for bad in ("", "yes", "DELETE local-test", "CREATE local-other", "CREATE local-test "):
            plan=self.prepare()
            with self.assertRaises(Denied):self.commit(plan,confirmation=bad)
            with self.assertRaises(Denied):self.commit(plan)
        first=self.prepare(); second=self.prepare()
        with self.assertRaises(Denied):self.commit(first)
        with self.assertRaises(Denied):self.commit(second)
        plan=self.prepare();self.broker.request("cancel",{})
        with self.assertRaises(Denied):self.commit(plan)
        plan=self.prepare();self.clock+=46
        with self.assertRaises(Denied):self.commit(plan)
        self.assertEqual(self.writes,[])
        self.assertEqual(self.listing(),[])

    def test_input_override_and_noncanonical_reference_rejected(self):
        for changes in ({"account_id":"B"*22},{"actor":"owner"},{"workspace":"/tmp"},{"operation":"server"},
                        {"run_id":"server-run"},{"title":"x\x1b"},{"graph":"generic"},{"run_type":"reference"},
                        {"agents":{**ASSIGN,"04-upload":"chatgpt"}},
                        {"topic":None,"run_type":"reference","reference_url":"https://evil.test"},
                        {"topic":None,"run_type":"reference","reference_url":"https://youtu.be/abcDEF12345"}):
            with self.subTest(changes=changes),self.assertRaises(Denied):
                self.broker.request("prepare_create",{**self.values(),**changes})
        for op,args in (("server_delete",{}),("execute",{}),("prepare_delete",{"run_id":"local-test","expected_revision":1}),("prepare_delete",{"run_id":"local-foreign"})):
            with self.assertRaises(Denied):self.broker.request(op,args)
        self.assertEqual(self.writes,[])

    def test_no_cross_account_or_relogin_generation(self):
        for field,value in (("generation",2),("account_id","B"*21+"A"),("access","read_only"),("revision",2)):
            self.identity=Identity(ACCOUNT,1,1,"full","approved")
            self.broker=self.session()
            plan=self.prepare()
            self.identity=dataclasses.replace(self.identity,**{field:value})
            with self.assertRaises(Denied):self.commit(plan)
            with self.assertRaises(Denied):self.prepare()
        self.assertEqual(self.writes,[])

    def test_actual_worker_active_or_changed_revision_blocks_prepared_delete(self):
        self.create_run()
        plan=self.broker.request("prepare_delete",{"run_id":"local-test"})
        agent=LocalWorkspace(self.root,lambda:dataclasses.replace(self.human,agent_id="chatgpt")).agent()
        agent.claim("local-test","01-reference")
        with self.assertRaises(Unconfirmed):self.commit(plan)
        row=self.dispatch("status",{"run_id":"local-test"})
        self.assertFalse(row["canDelete"])
        self.assertEqual(row["stages"][0]["state"],"claimed")
        self.assertGreater(row["revision"],plan["details"]["expected_revision"])
        with self.assertRaises(Denied):self.commit(plan)

    def test_worker_commit_unconfirmed_no_automatic_replay(self):
        calls=[]
        def broken(expected,args):
            result=self.mutation("create",expected,args)
            calls.append(result)
            return {**result,"runId":"unconfirmed"}
        self.broker=self.session(create=broken)
        plan=self.prepare()
        with self.assertRaises(Unconfirmed):self.commit(plan)
        self.assertEqual(len(calls),1)
        self.assertEqual(len(self.listing()),1)
        with self.assertRaises(Denied):self.commit(plan)
        self.assertEqual(len(self.writes),1)

    @unittest.skipUnless(os.name=="posix","real local PTY fixture requires Unix")
    def test_actual_pty_prompt_exact_confirmation_no_challenge_leak(self):
        import pty
        import select
        plan=self.prepare()
        master,slave=pty.openpty();result=[];failure=[]
        def console():
            try:
                with os.fdopen(os.dup(slave),"r",encoding="utf-8") as inp,os.fdopen(os.dup(slave),"w",encoding="utf-8",buffering=1) as out:
                    result.append(confirm_interactive(plan,stdin=inp,stdout=out,ask=self.broker.request))
            except Exception as e:failure.append(e)
        worker=threading.Thread(target=console,daemon=True);worker.start()
        try:
            captured=b"";deadline=time.monotonic()+4
            while b"to confirm" not in captured and time.monotonic()<deadline:
                ready,_,_=select.select([master],[],[],0.1)
                if ready:captured+=os.read(master,4096)
            self.assertIn(b"CREATE local-test",captured)
            self.assertNotIn(plan["challenge"].encode(),captured)
            self.assertEqual(self.writes,[])
            os.write(master,b"CREATE local-test\n")
            worker.join(4)
            self.assertFalse(worker.is_alive())
            self.assertEqual(failure,[])
            self.assertEqual(result[0]["run_id"],"local-test")
        finally:
            os.close(master);os.close(slave)

    def test_non_tty_cannot_commit(self):
        from io import StringIO
        plan=self.prepare()
        with self.assertRaises(Denied):
            confirm_interactive(plan,stdin=StringIO(plan["confirmation"]+"\n"),stdout=StringIO(),ask=self.broker.request)
        self.assertEqual(self.writes,[])

if __name__=="__main__":unittest.main()
