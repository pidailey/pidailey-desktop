"""QA ONLY: official SDK stdio with in-memory brokers; no native grants or live state."""
from __future__ import annotations
import asyncio
import importlib.metadata
import json
import os
from pathlib import Path
import subprocess
import sys

class MetadataFixture:
    def call(self, op, args):
        from pidailey_local_mcp.wire import validate_args, Unavailable
        validate_args(op,args)
        stage={"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0}
        run={"run_id":"local-qa","graph":"short-v7","mode":"local"}
        if op=="list_local_runs":
            return {"scope":"local_only","runs":[run]}
        if args.get("run_id")!="local-qa":
            raise Unavailable()
        if op=="get_local_run":
            return {"scope":"local_only",**run,"stages":[stage]}
        if op=="get_local_stage" and args["stage_id"]==stage["stage_id"]:
            return {"scope":"local_only",**run,"stage":stage}
        raise Unavailable()

class AssignedFixture:
    def __init__(self):
        self.state="assigned"
        self.progress=0
        self.revision=1
    def call(self, op, args):
        from pidailey_local_mcp.agent_wire import validate_args
        from pidailey_local_mcp.wire import Unavailable
        validate_args(op,args)
        if op=="get_assigned_task":
            pass
        elif op=="claim_assigned_task" and self.state=="assigned":
            self.state="claimed";self.revision+=1
        elif op=="update_assigned_progress" and self.state=="claimed":
            self.state="in_progress";self.progress=args["progress"];self.revision+=1
        elif op=="submit_assigned_manifest" and self.state=="in_progress" and args=={"role_files":{}}:
            self.state="awaiting_review";self.revision+=1
        else:
            raise Unavailable()
        # Deliberately synthetic result; no actual artifacts or permissions.
        return {"scope":"local_only","mode":"local","run_id":"local-qa",
                "stage_id":"01-reference","attempt":1,"revision":self.revision,
                "state":self.state,"progress":self.progress,
                "cloud_completed":False,"publication_authorized":False,
                "canonical_owner_authorized":False}

def fixture(mode):
    if mode=="metadata":
        from pidailey_local_mcp.server import build_mcp
        build_mcp(MetadataFixture()).run(transport="stdio")
    elif mode=="assigned":
        from pidailey_local_mcp.agent_server import build_agent_mcp
        build_agent_mcp(AssignedFixture()).run(transport="stdio")
    else:
        raise SystemExit("Unknown synthetic QA mode")

def check_entrypoints():
    from pidailey_local_mcp.windows_pipe_candidate import PIPE_PREFIX,_TRUSTED_RELEASE_HASHES
    assert _TRUSTED_RELEASE_HASHES==frozenset()
    name="Scripts" if sys.platform=="win32" else "bin"
    ext=".exe" if sys.platform=="win32" else ""
    for app in ("pidailey-local-mcp","pidailey-local-agent-mcp"):
        executable=Path(sys.prefix)/name/(app+ext)
        assert executable.is_file() and not executable.is_symlink()
        # Actual installed production entrypoint with NO grant or trusted
        # executable pin. Never creates a server, pipe, or local workspace.
        for args in ([],["--pipe",PIPE_PREFIX+("a"*32)]):
            result=subprocess.run([str(executable),*args],capture_output=True,
                                  text=True,timeout=10)
            assert result.returncode==2, (app,result.returncode)
            assert result.stdout=="" and result.stderr.strip()=="local metadata unavailable",app
    print("Both installed entrypoints refuse ungranted calls: 4/4")

async def check_protocol(mode):
    from mcp import ClientSession,StdioServerParameters
    from mcp.client.stdio import stdio_client
    params=StdioServerParameters(command=sys.executable,args=["-I","-B",str(Path(__file__).resolve()),"--fixture",mode])
    async with stdio_client(params) as (reader,writer):
        async with ClientSession(reader,writer) as session:
            result=await session.initialize()
            assert result.protocolVersion=="2025-11-25"
            tools=(await session.list_tools()).tools
            expected=({"list_local_runs","get_local_run","get_local_stage"} if mode=="metadata" else
                      {"get_assigned_task","claim_assigned_task","update_assigned_progress","submit_assigned_manifest"})
            assert len(tools)==len(expected) and {t.name for t in tools}==expected
            assert all(t.inputSchema["additionalProperties"] is False and
                       t.annotations.openWorldHint is False and t.annotations.destructiveHint is False
                       for t in tools)
            assert all(t.annotations.readOnlyHint==(mode=="metadata" or t.name=="get_assigned_task") for t in tools)
            assert not (await session.list_prompts()).prompts
            assert not (await session.list_resources()).resources
            if mode=="metadata":
                good=[("list_local_runs",{},"local-qa"),("get_local_run",{"run_id":"local-qa"},"assigned"),
                      ("get_local_stage",{"run_id":"local-qa","stage_id":"01-reference"},"assigned")]
                bad=[("list_local_runs",{"actor":"owner"}),("get_local_run",{"run_id":"local-other"}),
                     ("get_local_stage",{"run_id":"local-qa","stage_id":"02-voiceover"}),("execute",{}),
                     ("get_local_run",{"run_id":"local-qa","account":"other"})]
            else:
                good=[("get_assigned_task",{},"assigned"),("claim_assigned_task",{},"claimed"),
                      ("update_assigned_progress",{"progress":42},"in_progress"),
                      ("submit_assigned_manifest",{"role_files":{}},"awaiting_review")]
                bad=[("get_assigned_task",{"run_id":"local-other"}),("claim_assigned_task",{"agent_id":"other"}),
                     ("update_assigned_progress",{"progress":True}),("submit_assigned_manifest",{"role_files":{"artifact":["../outside"]}}),
                     ("list_local_runs",{})]
            for op,args in bad:
                denied=await session.call_tool(op,args)
                assert denied.isError,op
            for index,(op,args,expected_state) in enumerate(good):
                accepted=await session.call_tool(op,args)
                assert not accepted.isError,op
                value=accepted.structuredContent
                if value is None:
                    assert len(accepted.content)==1 and accepted.content[0].type=="text"
                    value=json.loads(accepted.content[0].text)
                assert type(value) is dict and value["scope"]=="local_only",op
                if mode=="assigned":
                    assert set(value)=={"scope","mode","run_id","stage_id","attempt","revision","state","progress","cloud_completed","publication_authorized","canonical_owner_authorized"}
                    assert value["mode"]=="local" and value["run_id"]=="local-qa" and value["stage_id"]=="01-reference"
                    assert value["attempt"]==1 and value["revision"]==index+1
                    assert value["state"]==expected_state and value["progress"]==(42 if index>=2 else 0)
                    assert all(value[k] is False for k in ("cloud_completed","publication_authorized","canonical_owner_authorized"))
                else:
                    expected_run={"run_id":"local-qa","graph":"short-v7","mode":"local"}
                    stage={"stage_id":"01-reference","state":"assigned","attempt":1,"progress":0}
                    expected=({"scope":"local_only","runs":[expected_run]} if index==0 else
                              {"scope":"local_only",**expected_run,**({"stages":[stage]} if index==1 else {"stage":stage})})
                    assert value==expected,op
            print(f"Official SDK {mode} synthetic stdio: {len(good)} calls, {len(bad)} refusals")

async def main():
    import mcp,pidailey_local_mcp
    assert sys.flags.optimize==0 and sys.flags.isolated
    assert sys.prefix!=sys.base_prefix
    for module in (mcp,pidailey_local_mcp):
        assert Path(module.__file__).resolve().is_relative_to(Path(sys.prefix).resolve())
    assert importlib.metadata.version("mcp")=="1.29.0"
    assert importlib.metadata.version("pidailey-local-mcp")=="0.1.1"
    check_entrypoints()
    for mode in ("metadata","assigned"):
        await asyncio.wait_for(check_protocol(mode),30)
    print("EXACT_INSTALLED_OFFICIAL_MCP_SYNTHETIC_STDIO_PASSED")

if __name__=="__main__":
    if len(sys.argv)==3 and sys.argv[1]=="--fixture":
        fixture(sys.argv[2])
    elif len(sys.argv)==1:
        asyncio.run(main())
    else:
        raise SystemExit("Invalid QA invocation")
