"""Actual disposable native Windows host fixture.

Run only on a disposable Windows CI runner or disposable Win10/11 VM after
explicit opt-in. This exercises real ctypes/Win32 handles and ACLs, fixed
parent pipes, bundled Python and SQLite. It does not prove production auth,
physical target GUI, agent execution, or artifact review.
"""
from __future__ import annotations
import dataclasses
from contextlib import closing
import json
import os
from pathlib import Path
import secrets
import shutil
import sqlite3
import subprocess
import sys
import time
import unittest

from pidailey_mcp.local_runtime import DB, Principal, LocalWorkspace
from pidailey_mcp.store import StoreError
from pidailey_mcp import local_runtime
from test_local_runtime import crash_fixture,runtime_fingerprints
from pidailey_mcp.windows_local import API,native_workspace_path,workspace_exists,guard_path,workspace_guard

RESOURCE=Path(local_runtime.__file__).resolve().parents[1]
ENTRY=RESOURCE/"runtime_entry.py"
AGENTS={"01-autoclip":"muse","02-upload":"claude"}
RUST_PARENT=r"""
use std::process::{Command, Stdio};
fn main() {
    let mut a=std::env::args_os().skip(1);
    let py=a.next().unwrap();
    let script=a.next().unwrap();
    if a.next().is_some(){std::process::exit(2)}
    let result=Command::new(py).arg("-I").arg("-B").arg(script)
        .stdin(Stdio::inherit()).stdout(Stdio::inherit()).stderr(Stdio::inherit())
        .status().unwrap();
    std::process::exit(result.code().unwrap_or(5));
}
"""

@unittest.skipUnless(sys.platform=="win32" and os.environ.get("PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST")=="1",
                     "actual Windows disposable fixture requires explicit opt-in")
class WindowsNativeRuntime(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.account=secrets.token_urlsafe(16)
        assert len(cls.account)==22
        cls.root=Path(native_workspace_path(cls.account))
        cls.parent=cls.root.parent
        cls.parent_existed=cls.parent.exists()
        cls.host_parent=cls.parent.parent/("PidaileyNativeTest-"+secrets.token_hex(8))
        cls.initialized=False
        cls.api=API()
        cls.api.make_private_directory(str(cls.host_parent),cls.api.user_sid())
        cls.addClassCleanup(cls.cleanup)
        rustc=shutil.which("rustc")
        if not rustc:
            raise RuntimeError("disposable Windows native fixture requires installed rustc")
        raw=os.environ.get("PIDAILEY_TEST_EMBEDDED_PYTHON")
        if not raw:
            raise RuntimeError("set absolute verified embedded Python for the native fixture")
        cls.python=Path(raw).resolve()
        if not cls.python.is_file():
            raise RuntimeError("missing embedded Python fixture interpreter")
        source=cls.host_parent/"fixture.rs"
        source.write_text(RUST_PARENT,encoding="utf-8")
        cls.native=cls.host_parent/"pidailey-desktop.exe"
        subprocess.run([rustc,str(source),"-o",str(cls.native)],check=True,timeout=120)
        if workspace_exists(cls.root):
            raise RuntimeError("synthetic account workspace unexpectedly exists")

    @classmethod
    def cleanup(cls):
        # Only the random fixture root, never any real account or parent content.
        if cls.initialized:
            with guard_path(cls.root,directory=True,private=True,protected=True):
                pass
            shutil.rmtree(cls.root)
        if not cls.parent_existed and cls.parent.exists():
            try:cls.parent.rmdir() # empty only
            except OSError:pass
        if cls.host_parent.exists():
            shutil.rmtree(cls.host_parent)

    def principal(self,**kwargs):
        return dataclasses.replace(Principal(self.account,1,1,int(time.time())+1800,"full"),**kwargs)

    def call(self,operation,args,*,principal=None,workspace=None,direct=False):
        principal=self.principal() if principal is None else principal
        envelope={"schema":1,"workspace":str(workspace or self.root),"principal":dataclasses.asdict(principal),"operation":operation,"args":args}
        cmd=[str(self.python),"-I","-B",str(ENTRY)] if direct else [str(self.native),str(self.python),str(ENTRY)]
        p=subprocess.run(cmd,input=json.dumps(envelope).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=45)
        try:r=json.loads(p.stdout)
        except ValueError:raise AssertionError(f"native fixture failed without JSON, exit={p.returncode}") from None
        self.assertEqual(p.stderr,b"")
        self.assertEqual(r["schema"],1)
        self.assertEqual(p.returncode==0,r["ok"])
        return r

    def readonly_crash_expected(self):
        # Independently check exact existing-workspace and private sidecar
        # policy. A default ACL from the crash helper may be rejected before
        # SQLite is consulted; preserve that guard rather than repair ACLs.
        try:
            with workspace_guard(self.root,DB) as guard:
                for name in (DB+"-journal",DB+"-wal",DB+"-shm"):
                    sidecar=self.root/name
                    try:sidecar.lstat()
                    except FileNotFoundError:continue
                    with guard_path(sidecar,directory=False,private=True) as journal_guard:
                        journal_guard.recheck()
                guard.recheck()
        except (StoreError,OSError):
            print("Synthetic hot journal: private path guard denied")
            return "local_unavailable"

        # Independently probe the *same pinned embedded SQLite runtime* as
        # the native worker. Read-only, no recovery or file/ACL mutations.
        probe="""import json, pathlib, sqlite3, sys
c=sqlite3.connect(pathlib.Path(sys.argv[1]).as_uri()+"?mode=ro",uri=True,timeout=5,isolation_level=None)
try:
    try:
        c.execute("PRAGMA foreign_keys=ON")
        c.execute("PRAGMA trusted_schema=OFF")
        c.execute("PRAGMA busy_timeout=5000")
        c.execute("PRAGMA user_version").fetchone()
        c.execute("PRAGMA journal_mode").fetchone()
        c.execute("BEGIN")
        c.execute("SELECT account_id,workspace_id FROM workspace_binding WHERE singleton=1").fetchone()
    except sqlite3.Error as exc:
        print(json.dumps({"blocked":True,"code":getattr(exc,"sqlite_errorcode",None)}))
    else:
        print(json.dumps({"blocked":False,"code":None}))
finally:
    if c.in_transaction: c.rollback()
    c.close()
"""
        result=subprocess.run([str(self.python),"-I","-B","-c",probe,str(self.root/DB)],
                              capture_output=True,timeout=30,check=True)
        self.assertEqual(result.stderr,b"")
        observed=json.loads(result.stdout)
        self.assertEqual(set(observed),{"blocked","code"})
        self.assertIs(observed["blocked"],True,"synthetic hot journal did not block readonly SQLite")
        self.assertTrue(observed["code"] is None or type(observed["code"]) is int)
        print("Synthetic hot journal SQLite extended code:",observed["code"])
        return "local_recovery_required" if observed["code"]==776 else "local_unavailable"

    def test_real_native_acl_pipe_sqlite_lifecycle(self):
        self.assertFalse(self.call("initialize",{},direct=True)["ok"])
        self.assertFalse(self.root.exists())
        empty=self.call("list_runs",{})
        self.assertTrue(empty["ok"],empty)
        self.assertEqual(empty["result"],{"scope":"local_only","mode":"local","initialized":False,"runs":[]})
        self.assertFalse(self.root.exists())
        self.assertFalse(self.call("initialize",{},principal=self.principal(access="read_only"))["ok"])
        self.assertFalse(self.root.exists())
        initial=self.call("initialize",{})
        self.assertTrue(initial["ok"],initial)
        type(self).initialized=True
        self.assertTrue(workspace_exists(self.root))
        args={"run_id":"local-clip","graph":"clip-v9","title":"Windows native fixture","agents":AGENTS,
              "run_type":"reference","reference_url":"https://youtu.be/abcDEF12345"}
        create=self.call("create",args)
        self.assertTrue(create["ok"],create)
        run=create["result"]
        self.assertEqual(run["runId"],"local-clip")
        self.assertTrue(run["canDelete"])
        self.assertEqual(run["revision"],1)
        listed=self.call("list_runs",{})
        self.assertTrue(listed["result"]["initialized"])
        self.assertEqual(listed["result"]["runs"][0]["runInstance"],run["runInstance"])
        self.assertEqual(self.call("status",{"run_id":"local-clip"})["result"]["runInstance"],run["runInstance"])
        self.assertFalse(self.call("list_runs",{},principal=self.principal(account_id=secrets.token_urlsafe(16)))["ok"])
        self.assertFalse(self.call("list_runs",{},principal=self.principal(expires_at=int(time.time())-1))["ok"])
        self.assertFalse(self.call("list_runs",{},workspace=self.host_parent)["ok"])
        # Existing DB multiply-linked object must deny, never alias/adopt bytes.
        alias=self.root/"db-alias"
        os.link(self.root/DB,alias)
        try:self.assertFalse(self.call("list_runs",{})["ok"])
        finally:alias.unlink()
        # A broad grant on our synthetic private workspace must fail closed.
        icacls=shutil.which("icacls")
        self.assertIsNotNone(icacls)
        subprocess.run([icacls,str(self.root),"/grant","*S-1-5-32-545:(R)"],check=True,stdout=subprocess.DEVNULL)
        try:self.assertFalse(self.call("list_runs",{})["ok"])
        finally:
            subprocess.run([icacls,str(self.root),"/remove:g","*S-1-5-32-545"],check=True,stdout=subprocess.DEVNULL)
        # Windows metadata lifecycle only; synthetic stage state proves deletion
        # denies active rows without claiming a real agent/claim operation.
        with closing(sqlite3.connect(self.root/DB)) as c, c:
            c.execute("UPDATE stages SET state='claimed' WHERE run_id=? AND id=?",("local-clip","01-autoclip"))
        current=self.call("status",{"run_id":"local-clip"})["result"]
        self.assertFalse(current["canDelete"])
        delete_args={"run_id":"local-clip","graph":"clip-v9","run_instance":run["runInstance"],"expected_revision":1}
        self.assertFalse(self.call("delete",delete_args)["ok"])
        with closing(sqlite3.connect(self.root/DB)) as c, c:
            c.execute("UPDATE stages SET state='rejected_local' WHERE run_id=? AND id=?",("local-clip","01-autoclip"))
        self.assertFalse(self.call("delete",delete_args,principal=self.principal(access="read_only"))["ok"])
        self.assertFalse(self.call("delete",{**delete_args,"expected_revision":2})["ok"])
        # Durable tombstone preserves actual synthetic artifact bytes.
        artifact=self.root/"workflow-runs/local-clip/01-autoclip/attempt-1/keep.txt"
        artifact.write_text("retain the fixture",encoding="utf-8")
        deleted=self.call("delete",delete_args)
        self.assertTrue(deleted["ok"],deleted)
        self.assertTrue(deleted["result"]["artifactsRetained"])
        self.assertEqual(artifact.read_text(encoding="utf-8"),"retain the fixture")
        self.assertEqual(self.call("delete",delete_args)["result"],deleted["result"])
        self.assertEqual(self.call("list_runs",{})["result"]["runs"],[])
        self.assertFalse(self.call("create",args)["ok"])

        # Exact Windows native process + actual rollback journal, synthetic
        # account only. No application write or journal disposal permitted.
        crash_args={**args,"run_id":"local-crash"}
        self.assertTrue(self.call("create",crash_args)["ok"])
        crash_fixture(self.root,"local-crash",self.python)
        before=runtime_fingerprints(self.root)
        expected_error=self.readonly_crash_expected()
        self.assertEqual(runtime_fingerprints(self.root),before)
        expected={"schema":1,"ok":False,"error":expected_error}
        self.assertEqual(self.call("list_runs",{}),expected)
        self.assertEqual(self.call("status",{"run_id":"local-crash"}),expected)
        self.assertEqual(self.call("create",{**args,"run_id":"local-no-write"}),expected)
        self.assertEqual(self.call("list_runs",{},principal=self.principal(access="read_only")),expected)
        self.assertEqual(self.call("list_runs",{},principal=self.principal(expires_at=int(time.time())-1)),
                         {"schema":1,"ok":False,"error":"local_unavailable"})
        self.assertEqual(self.call("list_runs",{},direct=True),{"schema":1,"ok":False,"error":"local_unavailable"})
        self.assertEqual(runtime_fingerprints(self.root),before)

if __name__=="__main__":
    unittest.main()
