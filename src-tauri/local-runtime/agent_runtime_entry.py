"""Native-only assigned Local agent worker; no external listener or general CLI."""
from __future__ import annotations
import json
from pathlib import Path
import sys

sys.dont_write_bytecode=True
sys.path.insert(0,str(Path(__file__).resolve().parent))
from runtime_entry import native_pipe,exact,unique_pairs,MAX_REQUEST,MAX_RESPONSE,PRINCIPAL_KEYS
from pidailey_mcp.local_runtime import Principal
from pidailey_mcp.store import StoreError
from pidailey_mcp.agent_scope import AgentGrant,ScopedAgentLifecycle

GRANT_KEYS=frozenset(("grant_id","account_id","account_revision","generation","agent_id","run_id",
                     "graph","run_instance","stage_id","attempt","issued_at","expires_at"))
ERROR={"schema":1,"ok":False,"error":"local_agent_unavailable"}

def dispatch(value):
    exact(value,("schema","workspace","principal","grant","expected_revision","operation","args"))
    if type(value["schema"]) is not int or value["schema"]!=1 or type(value["workspace"]) is not str:
        raise StoreError("invalid native agent request")
    identity=exact(value["principal"],PRINCIPAL_KEYS)
    if identity["agent_id"] is not None:raise StoreError("invalid native agent request")
    grant=AgentGrant(**exact(value["grant"],GRANT_KEYS))
    human=Principal(**identity)
    if sys.platform=="win32":
        from pidailey_mcp.windows_local import native_workspace_path,path_parts,_same_path
        supplied=value["workspace"]
        path_parts(supplied)
        if not _same_path(supplied,native_workspace_path(human.account_id)):
            raise StoreError("invalid native agent workspace")
    operation=value["operation"];args=value["args"];revision=value["expected_revision"]
    # Reject unknown/caller-added fields before opening any workspace.
    if operation in ("status","claim"):exact(args,())
    elif operation=="progress":exact(args,("progress",))
    elif operation=="submit":exact(args,("role_files",))
    else:raise StoreError("unsupported assigned local operation")
    lifecycle=ScopedAgentLifecycle(value["workspace"],lambda:human,grant)
    if operation=="status":return lifecycle.status(revision)
    if operation=="claim":return lifecycle.claim(revision)
    if operation=="progress":return lifecycle.progress(revision,args["progress"])
    return lifecycle.submit(revision,args["role_files"])

def emit(value):
    data=json.dumps(value,ensure_ascii=False,separators=(",",":"),allow_nan=False).encode("utf-8")+b"\n"
    if len(data)>MAX_RESPONSE:data=json.dumps(ERROR,separators=(",",":")).encode()+b"\n"
    sys.stdout.buffer.write(data);sys.stdout.buffer.flush()

def main():
    # Existing fixed native parent proof on Linux/Windows. Windows activation
    # remains a native host release gate pending actual hosted verification.
    if len(sys.argv)!=1 or not (sys.platform.startswith("linux") or sys.platform=="win32") or not native_pipe():
        emit(ERROR);return 1
    try:
        raw=sys.stdin.buffer.read(MAX_REQUEST+1)
        if not raw or len(raw)>MAX_REQUEST:raise StoreError("invalid native agent request")
        request=json.loads(raw.decode("utf-8"),object_pairs_hook=unique_pairs,
                           parse_constant=lambda _:(_ for _ in ()).throw(ValueError("constant")))
        result=dispatch(request)
        emit({"schema":1,"ok":True,"result":result})
        return 0
    except (StoreError,OSError,ValueError,TypeError,KeyError,RecursionError,OverflowError):
        emit(ERROR);return 1

if __name__=="__main__":raise SystemExit(main())
