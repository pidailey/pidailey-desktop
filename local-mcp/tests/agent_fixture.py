"""TEST ONLY one approved-grant native analogue with actual v3 worker dispatch.
No real token/account, path discovery, external authorization or deployment.
"""
import tempfile
from pathlib import Path
from dataclasses import asdict,replace
import time
from pidailey_mcp.local_runtime import Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.agent_scope import AgentGrant
from agent_runtime_entry import dispatch
from pidailey_local_mcp.wire import VERSION,recv,send,Unavailable
from pidailey_local_mcp.agent_wire import validate_args,validate_grant,validate_task

OPS={"get_assigned_task":"status","claim_assigned_task":"claim","update_assigned_progress":"progress","submit_assigned_manifest":"submit"}

class RealAssigned:
    def __init__(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name)/"workspace"
        self.human=Principal("A"*22,1,1,int(time.time())+600,"full")
        initialize_runtime(self.root,lambda:self.human)
        self.workspace=LocalWorkspace(self.root,lambda:self.human)
        created=self.workspace.create("local-test","short-v7","PRIVATE TITLE",{
            "01-reference":"chatgpt","02-voiceover":"gemini","03-production":"chatgpt","04-upload":"claude",
        },run_type="reference",reference_url="https://www.youtube.com/watch?v=AAAAAAAAAAA")
        self.revision=created['revision']
        now=int(time.time());self.grant=AgentGrant("a"*32,self.human.account_id,self.human.account_revision,self.human.generation,
            "chatgpt","local-test","short-v7",created['run_instance'],"01-reference",1,now,now+500)
        # Explicit fixture-only manual creation of the required stage files.
        # The MCP tools never receive, open, write or execute file content.
        folder=self.root/"workflow-runs/local-test/01-reference/attempt-1"
        for name in ("01-reference.md","script.md","voice-direction.md","beat-sheet.json","gemini-prompt.md"):
            (folder/name).write_text("synthetic fixture metadata\n")
            (folder/name).chmod(0o600)
    def descriptor(self):
        g=self.grant
        return validate_grant({"scope":"local_only","mode":"assigned_agent","run_id":g.run_id,"graph":g.graph,
            "run_instance":g.run_instance,"stage_id":g.stage_id,"agent_id":g.agent_id,"attempt":g.attempt,
            "revision":self.revision,"expires_at":g.expires_at})
    def call(self,op,args):
        # Actual one-shot worker dispatch, test analogue owns trusted principal,
        # exact grant and revision; no client actor or identifiers.
        result=dispatch({"schema":1,"workspace":str(self.root),"principal":asdict(self.human),"grant":asdict(self.grant),
                         "expected_revision":self.revision,"operation":OPS[op],"args":args})
        validate_task(result,self.descriptor(),op,self.revision)
        self.revision=result['revision']
        return result
    def close(self):self.tmp.cleanup()

def serve(sock,fixture):
    seq=0;established=False
    try:
        while True:
            req=recv(sock);seq+=1
            if req.keys()!={"v","seq","op","args"} or type(req['v']) is not int or req['v']!=VERSION or type(req['seq']) is not int or req['seq']!=seq:raise Unavailable()
            op=req['op'];args=validate_args(op,req['args'])
            if not established:
                if op!="describe_agent_grant":raise Unavailable()
                data=fixture.descriptor();established=True
            elif op=="describe_agent_grant":raise Unavailable()
            else:data=fixture.call(op,args)
            send(sock,{"v":VERSION,"seq":seq,"ok":True,"data":data})
    except (EOFError,OSError):pass
    except Exception:
        try:send(sock,{"v":VERSION,"seq":seq,"ok":False})
        except Exception:pass
    finally:sock.close()
