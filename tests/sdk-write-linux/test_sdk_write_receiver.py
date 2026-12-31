"""Actual isolated Linux Python receiver + PTY/socketpair/memfd.
Broker fixture uses real disposable LocalWorkspace, not Rust auth or real account.
"""
import contextlib
import dataclasses
import json
import os
from pathlib import Path
import select
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest

if sys.platform=="linux":
    import fcntl
    import pty
from sdk_write_contract_fixture import WritableIntentFixture,Identity
from pidailey_mcp.local_runtime import Principal,initialize_runtime
import runtime_entry

SOURCE=Path(__file__).resolve().parents[2]/"src-tauri/src/sdk_handoff_write_receiver.py"
ACCOUNT="A"*22
CREATE=b"create-run\nlocal-a\nshort-v7\noriginal\nFixture title\nFixture topic\nchatgpt\ngemini\nchatgpt\nclaude\n"
CONFIRM=b"CREATE local-a\n"

@contextlib.contextmanager
def mapped(source,target):
    backup=None
    try:backup=os.dup(target)
    except OSError:pass
    os.dup2(source,target,inheritable=True)
    try:yield
    finally:
        if backup is None:os.close(target)
        else:os.dup2(backup,target,inheritable=False);os.close(backup)

@unittest.skipUnless(sys.platform=="linux" and hasattr(os,"memfd_create") and Path("/usr/bin/python3").is_file(),"Linux sealed receiver")
class RealReceiver(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory();self.root=Path(self.tmp.name).resolve()/"workspace"
        self.human=Principal(ACCOUNT,1,1,int(time.time())+1800,"full")
        self.identity=Identity(ACCOUNT,1,1,"full","approved");self.writes=[]
        initialize_runtime(self.root,lambda:self.human)
        self.broker=WritableIntentFixture(scope="local_write",native_confirmed=True,initial=self.identity,
            fresh=lambda:self.identity,status=lambda rid:self.call("status",{"run_id":rid}),
            create=lambda p,a:self.mutation("create",p,a),delete=lambda p,a:self.mutation("delete",p,a))
    def tearDown(self):self.tmp.cleanup()
    def call(self,op,args):return runtime_entry.dispatch({"schema":1,"workspace":str(self.root),"principal":dataclasses.asdict(self.human),"operation":op,"args":args})
    def mutation(self,op,p,args):
        self.assertEqual(p,self.identity);self.writes.append((op,args));return self.call(op,args)
    def session(self,commands,*,scope="local_write",tty=True,corrupt=None):
        parent,child=socket.socketpair();parent.settimeout(7)
        fd=os.memfd_create("pidailey-write-fixture",os.MFD_CLOEXEC|os.MFD_ALLOW_SEALING)
        fdhigh=childhigh=None
        master=slave=None
        try:
            os.write(fd,SOURCE.read_bytes());os.lseek(fd,0,os.SEEK_SET)
            fcntl.fcntl(fd,1033,15);self.assertEqual(fcntl.fcntl(fd,1034),15)
            with self.assertRaises(OSError):os.write(fd,b"x")
            fdhigh=fcntl.fcntl(fd,1030,32);childhigh=fcntl.fcntl(child.fileno(),1030,32)
            if tty:master,slave=pty.openpty();stdio=dict(stdin=slave,stdout=slave,stderr=slave)
            else:stdio=dict(stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
            with mapped(fdhigh,12),mapped(childhigh,10):
                proc=subprocess.Popen(["/usr/bin/python3","-I","-B","/proc/self/fd/12","--desktop-write-handoff-v2"],pass_fds=(10,12),**stdio)
        finally:
            child.close();os.close(fd)
            if fdhigh is not None:os.close(fdhigh)
            if childhigh is not None:os.close(childhigh)
            if slave is not None:os.close(slave)
        seen=[];errors=[];plans=[]
        def serve():
            try:
                with parent,parent.makefile("rb") as reader:
                    seq=0
                    while True:
                        line=reader.readline(8193)
                        if not line:return
                        req=json.loads(line);seen.append(req)
                        self.assertEqual(req["v"],2);self.assertEqual(req["seq"],seq)
                        op=req["op"]
                        if op=="hello":
                            self.assertEqual(req,{"v":2,"seq":0,"op":"hello","pid":proc.pid})
                            value={"identity":dataclasses.asdict(self.identity),"scope":scope,"expires_in":899}
                        elif op=="prepare_create":
                            args=req["request"];agents=args["agents"]
                            mapped_agents={a["stage"]:a["agent"] for a in agents}
                            self.assertEqual(len(mapped_agents),len(agents))
                            value=self.broker.request(op,{**args,"agents":mapped_agents});plans.append(value)
                        elif op=="prepare_delete":
                            value=self.broker.request(op,{"run_id":req["run_id"]});plans.append(value)
                        elif op=="commit_intent":value=self.broker.request(op,{k:req[k] for k in ("challenge","confirmation")})
                        elif op=="cancel":value=self.broker.request("cancel",{})
                        elif op=="quit":value=None
                        else:raise AssertionError("unexpected fixture operation")
                        if corrupt==op:
                            if op=="prepare_create":value={**value,"details":{**value["details"],"title":"altered"}}
                            elif op=="commit_intent":value={**value,"run_id":"local-other"}
                        parent.sendall(json.dumps({"v":2,"seq":seq,"ok":True,"data":value}).encode()+b"\n")
                        seq+=1
                        if op=="quit":return
            except (BrokenPipeError,ConnectionResetError):
                return
            except Exception as e:errors.append(e)
        thread=threading.Thread(target=serve,daemon=True);thread.start()
        try:
            if tty:
                os.write(master,commands);out=bytearray();deadline=time.monotonic()+10
                while time.monotonic()<deadline:
                    ready,_,_=select.select([master],[],[],0.1)
                    if ready:
                        try:piece=os.read(master,8192)
                        except OSError:break
                        if not piece:break
                        out.extend(piece)
                    elif proc.poll() is not None:break
                proc.wait(timeout=2)
                output=bytes(out)
            else:
                out,err=proc.communicate(commands,timeout=5);output=out+err
        finally:
            if master is not None:os.close(master)
            if proc.poll() is None:proc.kill();proc.wait(timeout=2)
        thread.join(8)
        self.assertFalse(thread.is_alive())
        if errors:raise errors[0]
        for plan in plans:self.assertNotIn(plan["challenge"].encode(),output)
        return proc.returncode,output,seen
    def test_exact_native_source_file(self):
        self.assertFalse(SOURCE.is_symlink())
        launcher=SOURCE.with_name("sdk_handoff.rs").read_text(encoding="utf-8")
        self.assertIn('include_bytes!("sdk_handoff_write_receiver.py")',launcher)
        self.assertIn('--desktop-write-handoff-v2',launcher)
        self.assertIn('src-tauri/src/sdk_handoff_write_receiver.py -text',
                      (SOURCE.parents[2]/".gitattributes").read_text(encoding="utf-8"))
    def test_real_tty_create_delete(self):
        code,out,seen=self.session(CREATE+CONFIRM+b"delete-run local-a\nDELETE local-a\nquit\n")
        self.assertEqual(code,0,out)
        self.assertEqual([q["op"] for q in seen],["hello","prepare_create","commit_intent","prepare_delete","commit_intent","quit"])
        self.assertEqual([op for op,_ in self.writes],["create","delete"])
        self.assertEqual(self.call("list_runs",{})["runs"],[])
        self.assertTrue((self.root/"workflow-runs/local-a").is_dir())
        self.assertIn(b"artifacts_retained",out)
    def test_wrong_phrase_cancel(self):
        code,out,seen=self.session(CREATE+b"yes\nquit\n")
        self.assertEqual(code,0,out);self.assertEqual(self.writes,[])
        self.assertEqual([q["op"] for q in seen],["hello","prepare_create","cancel","quit"])
    def test_wrong_scope_and_non_tty_never_write(self):
        code,out,seen=self.session(CREATE+CONFIRM,scope="local_read")
        self.assertNotEqual(code,0);self.assertEqual([q["op"] for q in seen],["hello"])
        code,out,seen=self.session(CREATE+CONFIRM,tty=False)
        self.assertNotEqual(code,0);self.assertEqual(seen,[]);self.assertEqual(self.writes,[])
    def test_altered_plan_denied_before_mutation(self):
        code,out,seen=self.session(CREATE+CONFIRM,corrupt="prepare_create")
        self.assertNotEqual(code,0);self.assertEqual(self.writes,[])
        self.assertEqual([q["op"] for q in seen],["hello","prepare_create"])
    def test_ambiguous_receipt_never_retries(self):
        code,out,seen=self.session(CREATE+CONFIRM+b"create-run\n",corrupt="commit_intent")
        self.assertNotEqual(code,0);self.assertIn(b"outcome not confirmed",out)
        self.assertEqual([q["op"] for q in seen],["hello","prepare_create","commit_intent"])
        self.assertEqual(len(self.writes),1);self.assertEqual(len(self.call("list_runs",{})["runs"]),1)

if __name__=="__main__":unittest.main()
