from __future__ import annotations
import concurrent.futures
import dataclasses
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest

from pidailey_mcp.local_runtime import DB, Principal, LocalWorkspace, LocalRecoveryRequired, initialize_runtime
from pidailey_mcp.store import StoreError
from pidailey_mcp.workflow_engine import initialize_engine

ACCOUNT_A = "a" * 22
ACCOUNT_B = "b" * 22
REF = "https://youtu.be/abcDEF12345?si=tracking"
REF_CANON = "https://www.youtube.com/watch?v=abcDEF12345"
AGENTS = {"01-autoclip": "muse", "02-upload": "claude"}
SHORT_AGENTS = {"01-reference":"chatgpt","02-voiceover":"gemini","03-production":"chatgpt","04-upload":"claude"}
ENTRY = (Path(__file__).resolve().parents[2] / "src-tauri/local-runtime/runtime_entry.py").resolve()

def principal(account=ACCOUNT_A, **changes):
    return dataclasses.replace(Principal(account, 1, 1, int(time.time())+3600, "full"), **changes)

def crash_fixture(root,rid,python=sys.executable):
    """Create an actual hot journal only in the caller's disposable fixture."""
    script="""import os,sqlite3,sys
d=sqlite3.connect(sys.argv[1],isolation_level=None)
d.execute('PRAGMA cache_size=1')
d.execute('PRAGMA cache_spill=1')
d.execute('BEGIN IMMEDIATE')
for i in range(200):
    d.execute("INSERT INTO events(run_id,stage_id,attempt,kind) VALUES(?,'01-autoclip',1,?)",(sys.argv[2],'crash-fixture-'+str(i)+'x'*1000))
d.execute("UPDATE runs SET revision=revision+1 WHERE id=?",(sys.argv[2],))
os._exit(43)
"""
    result=subprocess.run([str(python),"-I","-B","-c",script,str(root/DB),rid],timeout=30)
    if result.returncode!=43:
        raise AssertionError("synthetic crash helper failed")
    journal=root/(DB+"-journal")
    if not journal.is_file() or journal.stat().st_size<=512:
        raise AssertionError("actual hot journal absent")
    return journal


def runtime_fingerprints(root):
    return tuple(hashlib.sha256((root/name).read_bytes()).hexdigest() for name in (DB,DB+"-journal"))


def readonly_crash_expected(root):
    """Independently probe this synthetic journal using SQLite read-only.

    Python 3.10 does not expose sqlite_errorcode. A specific recovery
    indication is justified only by SQLite's exact extended error, never
    ambiguous text or the presence of a journal filename.
    """
    connection=sqlite3.connect((root/DB).as_uri()+"?mode=ro",uri=True,timeout=5,isolation_level=None)
    try:
        try:
            connection.execute("PRAGMA foreign_keys=ON")
            connection.execute("PRAGMA trusted_schema=OFF")
            connection.execute("PRAGMA busy_timeout=5000")
            connection.execute("PRAGMA user_version").fetchone()
            connection.execute("PRAGMA journal_mode").fetchone()
            connection.execute("BEGIN")
            connection.execute("SELECT account_id,workspace_id FROM workspace_binding WHERE singleton=1").fetchone()
        except sqlite3.Error as exc:
            return (LocalRecoveryRequired,"local_recovery_required") if getattr(
                exc,"sqlite_errorcode",None)==getattr(sqlite3,"SQLITE_READONLY_ROLLBACK",776) else (StoreError,"local_unavailable")
        raise AssertionError("synthetic hot journal did not block readonly SQLite")
    finally:
        if connection.in_transaction: connection.rollback()
        connection.close()


@unittest.skipUnless(os.name == "posix", "private POSIX runtime only")
class LocalLifecycle(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.parent = Path(self.temp.name).resolve()
        self.root = self.parent / "runtime"
        self.actor = principal()
        self.provider = lambda: self.actor
        initialize_runtime(self.root, self.provider)
        self.e = LocalWorkspace(self.root, self.provider)

    def tearDown(self):
        self.temp.cleanup()

    def create(self, engine=None, rid="local-clip"):
        e = self.e if engine is None else engine
        return e.create(rid,"clip-v9","Clip",AGENTS,run_type="reference",reference_url=REF)

    def delete(self, run, engine=None):
        e = self.e if engine is None else engine
        return e.delete(run["run_id"],run["graph"],run["run_instance"],run["revision"])

    def test_hot_journal_readonly_indication_preserves_interrupted_database(self):
        self.create(rid="local-crash")
        crash_fixture(self.root,"local-crash")
        before=runtime_fingerprints(self.root)
        expected,_=readonly_crash_expected(self.root)
        self.assertEqual(runtime_fingerprints(self.root),before)
        with self.assertRaises(expected) as opened:
            LocalWorkspace(self.root,self.provider)
        self.assertIs(type(opened.exception),expected)
        with self.assertRaises(expected) as status:
            self.e.status("local-crash")
        self.assertIs(type(status.exception),expected)
        self.assertEqual(runtime_fingerprints(self.root),before)
        # Fixture alone performs standard SQLite recovery to verify the
        # interrupted revision was never committed. No app recovery route.
        c=sqlite3.connect((self.root/DB).as_uri()+"?mode=rw",uri=True)
        try:self.assertEqual(c.execute("SELECT revision FROM runs WHERE id='local-crash'").fetchone()[0],1)
        finally:c.close()
        self.assertEqual(LocalWorkspace(self.root,self.provider).status("local-crash")["revision"],1)

    def test_real_create_list_status_delete_receipt(self):
        run = self.create()
        self.assertEqual(run["revision"], 1)
        self.assertEqual(run["execution_mode"], "local")
        self.assertTrue(run["can_delete"])
        self.assertEqual(run["reference_url"], REF_CANON)
        self.assertEqual(self.e.get_run("local-clip"),run)
        self.assertEqual(self.e.list_runs()["runs"][0]["run_instance"],run["run_instance"])
        retained = self.root / "workflow-runs/local-clip/01-autoclip/attempt-1/retained.txt"
        retained.write_text("do not delete this")
        receipt = self.delete(run)
        self.assertEqual(receipt["revision"], 2)
        self.assertTrue(receipt["artifacts_retained"])
        self.assertEqual(retained.read_text(),"do not delete this")
        self.assertEqual(self.e.list_runs()["runs"], [])
        self.assertRaises(StoreError,self.e.status,"local-clip")
        self.assertEqual(self.delete(run),receipt) # exact idempotent replay
        self.assertRaises(StoreError,self.create) # no resurrection/reuse
        with sqlite3.connect(self.root / DB) as c:
            self.assertEqual(c.execute("SELECT count(*) FROM deletion_receipts").fetchone()[0],1)
            self.assertEqual(c.execute("SELECT count(*) FROM events").fetchone()[0],2)

    def test_stale_wrong_instance_graph_revision_rejected(self):
        run=self.create()
        for graph,instance,revision in [("short-v7",run["run_instance"],1),("clip-v9","f"*32,1),("clip-v9",run["run_instance"],2),("clip-v9",run["run_instance"],0)]:
            with self.assertRaises(StoreError):
                self.e.delete(run["run_id"],graph,instance,revision)
        self.assertEqual(self.e.status(run["run_id"])["revision"],1)

    def test_foreign_and_readonly_accounts(self):
        run=self.create()
        with self.assertRaises(StoreError):
            LocalWorkspace(self.root,lambda p=principal(ACCOUNT_B):p)
        reader=LocalWorkspace(self.root,lambda p=principal(access="read_only"):p)
        self.assertFalse(reader.status(run["run_id"])["can_delete"])
        self.assertRaises(StoreError,self.delete,run,reader)
        self.assertRaises(StoreError,self.create,reader)
        self.assertEqual(self.e.status(run["run_id"])["revision"],1)

    def test_account_generation_role_expiry_fail_closed(self):
        self.create()
        for changed in (None,principal(ACCOUNT_B),dataclasses.replace(self.actor, generation=2),
                        dataclasses.replace(self.actor, account_revision=2),dataclasses.replace(self.actor,access="read_only"),
                        dataclasses.replace(self.actor,expires_at=int(time.time())-1)):
            self.actor=changed
            self.assertRaises(StoreError,self.e.list_runs)
            self.actor=self.e._principal

    def test_before_commit_session_change_rolls_back(self):
        # Provider rotates after transaction has started and before commit.
        stable=principal()
        hit=0
        def provider():
            nonlocal hit
            hit += 1
            return stable if hit<=5 else dataclasses.replace(stable,generation=2)
        e=LocalWorkspace(self.root,provider)
        # constructor calls provider 3 times; operation start/call uses 4/5,
        # post-transaction current raises on 6.
        self.assertRaises(StoreError,self.create,e,"local-interrupted")
        self.assertEqual(self.e.list_runs()["runs"],[])
        self.assertFalse((self.root/"workflow-runs/local-interrupted").exists())

    def test_active_claim_delete_and_review_gate_attempt(self):
        run=self.create()
        self.assertRaises(StoreError,self.e.approve_gate,run["run_id"],"01-autoclip","topic","reviewed")
        self.e.approve_gate(run["run_id"],"01-autoclip","topic","local authorized source",expected_attempt=1)
        self.assertEqual(self.e.status(run["run_id"])["revision"],2)
        agent=LocalWorkspace(self.root,lambda p=principal(agent_id="muse"):p).agent()
        self.assertEqual(agent.claim(run["run_id"],"01-autoclip")["state"],"claimed")
        current=self.e.status(run["run_id"])
        self.assertFalse(current["can_delete"])
        self.assertRaises(StoreError,self.delete,current)
        self.assertRaises(StoreError,self.delete,run)
        self.assertRaises(StoreError,self.e.agent,"muse")
        folder=agent.output_dir(run["run_id"],"01-autoclip")
        (folder/"01-autoclip.md").write_text("synthetic evidence")
        (folder/"result.mp4").write_bytes(b"synthetic bytes; not verified media")
        agent.submit(run["run_id"],"01-autoclip",{"final_video":["result.mp4"]})
        current=self.e.status(run["run_id"])
        self.assertFalse(current["can_delete"])
        self.assertRaises(StoreError,self.delete,current)
        self.e.review(run["run_id"],"01-autoclip","reject",expected_attempt=1)
        current=self.e.status(run["run_id"])
        self.assertTrue(current["can_delete"])
        self.assertTrue(self.delete(current)["artifacts_retained"])
        self.assertEqual(agent.list_runs()["runs"],[])
        self.assertRaises(StoreError,agent.get_stage,run["run_id"],"01-autoclip")

    def test_exact_scoped_submission_guard(self):
        # Execute the actual new exact-identity branch using the existing
        # verified POSIX file reader; Win32 reader itself exercises separate tests.
        run=self.create()
        self.e.approve_gate(run["run_id"],"01-autoclip","topic","synthetic fixture",expected_attempt=1)
        a=LocalWorkspace(self.root,lambda p=principal(agent_id="muse"):p).agent()
        projection=a.claim(run["run_id"],"01-autoclip")
        self.assertEqual(projection["run_instance"],run["run_instance"])
        folder=a.output_dir(run["run_id"],"01-autoclip")
        (folder/"01-autoclip.md").write_bytes(b"synthetic evidence")
        (folder/"result.mp4").write_bytes(b"synthetic artifact")
        args={"expected_attempt":1,"expected_graph":"clip-v9","expected_run_instance":run["run_instance"]}
        for invalid in ({"expected_attempt":2},{"expected_graph":"short-v7"},{"expected_run_instance":"f"*32}):
            with self.assertRaises(StoreError):
                a.submit(run["run_id"],"01-autoclip",{"final_video":["result.mp4"]},**{**args,**invalid})
        self.assertEqual(self.e.status(run["run_id"])["stages"][0]["state"],"claimed")
        result=a.submit(run["run_id"],"01-autoclip",{"final_video":["result.mp4"]},**args)
        self.assertEqual(result["validation"],"manifest_only")
        self.assertFalse(result["cloud_completed"])
        self.assertEqual(self.e.status(run["run_id"])["stages"][0]["state"],"awaiting_review")

    def test_delete_claim_race(self):
        # Gate exists, both claim and stale exact-revision delete race in SQLite.
        run=self.create()
        self.e.approve_gate(run["run_id"],"01-autoclip","topic","local authorized source",expected_attempt=1)
        run=self.e.status(run["run_id"])
        user=LocalWorkspace(self.root,self.provider)
        agent=LocalWorkspace(self.root,lambda p=principal(agent_id="muse"):p).agent()
        gate=threading.Barrier(2)
        def task(fn):
            gate.wait(timeout=5)
            try:
                fn()
                return True
            except StoreError:
                return False
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as x:
            a=x.submit(task,lambda:self.delete(run,user))
            b=x.submit(task,lambda:agent.claim(run["run_id"],"01-autoclip"))
            results=(a.result(),b.result())
        self.assertEqual(results.count(True),1)
        if results[0]:
            self.assertEqual(self.e.list_runs()["runs"],[])
        else:
            self.assertEqual(self.e.status(run["run_id"])["stages"][0]["state"],"claimed")

    def test_original_and_reference_routes(self):
        a=self.e.create("local-short-original","short-v7","Original",SHORT_AGENTS,run_type="original",topic="Original topic")
        self.assertEqual(a["topic"],"Original topic")
        b=self.e.create("local-short-ref","short-v7","Reference",SHORT_AGENTS,run_type="reference",reference_url=REF)
        self.assertEqual(b["reference_url"],REF_CANON)
        first=LocalWorkspace(self.root,lambda p=principal(agent_id="chatgpt"):p).agent()
        later=LocalWorkspace(self.root,lambda p=principal(agent_id="gemini"):p).agent()
        self.assertEqual(first.get_stage(a["run_id"],"01-reference")["intake"],{"run_type":"original","topic":"Original topic"})
        self.assertEqual(first.get_stage(b["run_id"],"01-reference")["intake"],{"run_type":"reference","reference_url":REF_CANON})
        self.assertNotIn("intake",later.get_stage(b["run_id"],"02-voiceover"))
        self.assertNotEqual(a["run_instance"],b["run_instance"])
        for url in ("http://youtu.be/abcDEF12345","https://evil.example/abcDEF12345","https://user@youtu.be/abcDEF12345",
                    "https://www.youtube.com:443/watch?v=abcDEF12345","https://www.youtube.com/watch?v=abcDEF12345&v=12345678901"):
            with self.assertRaises(StoreError):
                self.e.create("local-bad","short-v7","Reference",SHORT_AGENTS,run_type="reference",reference_url=url)
        self.assertRaises(StoreError,self.e.create,"local-bad","clip-v9","Bad",AGENTS,run_type="original",topic="Invalid")
        self.assertEqual({g["id"] for g in self.e.list_definitions()["native"]},{"short-v7","video-v8-topic","video-v8-reference","clip-v9"})
        self.assertTrue(all(not g["local_available"] for g in self.e.list_definitions()["other_frameworks"]))

    def test_existing_legacy_no_migration_and_private_paths(self):
        legacy=self.parent/"legacy"
        legacy.mkdir(mode=0o700)
        initialize_engine(legacy)
        self.assertRaises(StoreError,LocalWorkspace,legacy,self.provider)
        self.assertRaises(StoreError,initialize_runtime,legacy,self.provider)
        symlink=self.parent/"link"
        symlink.symlink_to(self.root,target_is_directory=True)
        self.assertRaises(StoreError,LocalWorkspace,symlink,self.provider)
        (self.root/DB).chmod(0o644)
        self.assertRaises(StoreError,self.e.list_runs)
        (self.root/DB).chmod(0o600)

    def test_db_identity_and_receipt_immutable(self):
        run=self.create()
        with sqlite3.connect(self.root/DB) as c:
            for sql in ("UPDATE runs SET owner_id='other'","UPDATE runs SET graph='short-v7'", "DELETE FROM runs","UPDATE runs SET revision=99"):
                with self.assertRaises(sqlite3.IntegrityError):
                    c.execute(sql)
        self.delete(run)
        with sqlite3.connect(self.root/DB) as c:
            for sql in ("UPDATE runs SET deleted_at=NULL", "UPDATE deletion_receipts SET revision=9", "DELETE FROM deletion_receipts"):
                with self.assertRaises(sqlite3.IntegrityError):
                    c.execute(sql)

@unittest.skipUnless(sys.platform.startswith("linux") and shutil.which("cc"),"native Linux fixture compiler")
class RuntimeEntry(unittest.TestCase):
    def test_real_native_parent_pipes_and_closed_non_native(self):
        with tempfile.TemporaryDirectory() as td:
            parent=Path(td).resolve()
            # Compile a minimal executable representing Pidailey's native fixed
            # child launcher. Parent stays alive while anonymous pipes connect
            # native test harness -> Python worker -> harness. No shell.
            src=parent/"parent.c"
            src.write_text(r"""
#include <unistd.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <errno.h>
int main(int argc,char **argv) {
    if(argc!=3) return 2;
    pid_t child=fork();
    if(child<0)return 3;
    if(child==0){execl(argv[1],argv[1],"-I",argv[2],(char*)0);_exit(127);}
    int status=0;
    while(waitpid(child,&status,0)<0){if(errno!=EINTR)return 4;}
    return WIFEXITED(status)?WEXITSTATUS(status):5;
}
""")
            native=parent/"pidailey-desktop"
            subprocess.run([shutil.which("cc"),str(src),"-o",str(native)],check=True)
            root=parent/"runtime"
            def call(operation,args,actor=None,command=None,raw=None):
                req={"schema":1,"workspace":str(root),"principal":dataclasses.asdict(principal() if actor is None else actor),"operation":operation,"args":args}
                data=json.dumps(req).encode() if raw is None else raw
                result=subprocess.run(command or [str(native),sys.executable,str(ENTRY)],input=data,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=20)
                self.assertEqual(result.stderr,b"")
                return result.returncode,json.loads(result.stdout)
            # Direct Python with pipes but not native parent denies; no root created.
            rc,denied=call("initialize",{},command=[sys.executable,"-I",str(ENTRY)])
            self.assertNotEqual(rc,0)
            self.assertFalse(denied["ok"])
            self.assertFalse(root.exists())
            self.assertTrue(call("initialize",{})[1]["ok"])
            args={"run_id":"local-one","graph":"clip-v9","title":"Fixture","agents":AGENTS,"run_type":"reference","reference_url":REF}
            rc,created=call("create",args)
            self.assertEqual(rc,0)
            run=created["result"]
            self.assertEqual(run["runId"],"local-one")
            self.assertEqual(run["mode"],"local")
            self.assertEqual(run["revision"],1)
            self.assertTrue(run["canDelete"])
            self.assertEqual(call("list_runs",{})[1]["result"]["runs"][0]["runInstance"],run["runInstance"])
            self.assertEqual(call("status",{"run_id":"local-one"})[1]["result"]["runInstance"],run["runInstance"])
            self.assertFalse(call("list_runs",{},actor=principal(ACCOUNT_B))[1]["ok"])
            self.assertFalse(call("delete",{"run_id":"local-one","graph":"clip-v9","run_instance":run["runInstance"],"expected_revision":2})[1]["ok"])
            self.assertTrue(call("delete",{"run_id":"local-one","graph":"clip-v9","run_instance":run["runInstance"],"expected_revision":1})[1]["result"]["artifactsRetained"])
            self.assertEqual(call("list_runs",{})[1]["result"]["runs"],[])
            self.assertFalse(call("foo",{})[1]["ok"])
            self.assertFalse(call("status",{"run_id":"local-one","account_id":ACCOUNT_A})[1]["ok"])
            self.assertFalse(call("list_runs",{},raw=b"x" * 65537)[1]["ok"])
            self.assertFalse(call("list_runs",{},raw=b'{"schema":1,"schema":1}')[1]["ok"])
            self.assertFalse(call("initialize",{},actor=principal(ACCOUNT_B))[1]["ok"])

            # Real process crash after SQLite spills pages; native worker
            # returns only the fixed indication, retaining DB+journal bytes.
            crash_args={**args,"run_id":"local-crash"}
            self.assertTrue(call("create",crash_args)[1]["ok"])
            crash_fixture(root,"local-crash")
            before=runtime_fingerprints(root)
            _,expected_error=readonly_crash_expected(root)
            self.assertEqual(runtime_fingerprints(root),before)
            expected={"schema":1,"ok":False,"error":expected_error}
            self.assertEqual(call("list_runs",{}),(1,expected))
            self.assertEqual(call("status",{"run_id":"local-crash"}),(1,expected))
            self.assertEqual(call("create",{**args,"run_id":"local-no-write"}),(1,expected))
            self.assertEqual(call("list_runs",{},actor=principal(access="read_only")),(1,expected))
            self.assertEqual(call("list_runs",{},actor=principal(expires_at=int(time.time())-1)),
                             (1,{"schema":1,"ok":False,"error":"local_unavailable"}))
            self.assertEqual(call("list_runs",{},command=[sys.executable,"-I",str(ENTRY)]),
                             (1,{"schema":1,"ok":False,"error":"local_unavailable"}))
            self.assertEqual(runtime_fingerprints(root),before)

if __name__=="__main__":
    unittest.main()
