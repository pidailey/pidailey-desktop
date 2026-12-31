"""Separate official MCP stdio tool surface, bound to one native grant."""
from typing import Annotated
from mcp.server.fastmcp import FastMCP
from mcp.server.fastmcp.exceptions import ToolError
from mcp.types import ToolAnnotations
from pydantic import Field
from .wire import ERROR
from .agent_wire import validate_args

TOOL_FIELDS={"get_assigned_task","claim_assigned_task","update_assigned_progress","submit_assigned_manifest"}
Progress=Annotated[int,Field(strict=True,ge=0,le=100)]
SafeRole=Annotated[str,Field(strict=True,pattern=r"^[a-z][a-z0-9_]{0,63}$")]
SafeFile=Annotated[str,Field(strict=True,pattern=r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")]
Manifest=Annotated[dict[SafeRole,Annotated[list[SafeFile],Field(min_length=1,max_length=16)]],Field(min_length=0,max_length=16)]

class AssignedAgentMCP(FastMCP):
    async def list_tools(self):
        tools=await super().list_tools()
        return [t.model_copy(update={"inputSchema":{**t.inputSchema,"additionalProperties":False}}) for t in tools]
    async def call_tool(self,name,arguments):
        try:
            if name not in TOOL_FIELDS:raise ToolError(ERROR)
            validate_args(name,arguments)
            return await super().call_tool(name,arguments)
        except Exception:raise ToolError(ERROR) from None

def build_agent_mcp(broker):
    mcp=AssignedAgentMCP("Pidailey Assigned Local Task",instructions="One native-approved local stage attempt only. No actor/run selection, file operations, network, shell, cloud completion, or publishing. Stage output file basenames are manifest metadata, verified by the native workspace.",log_level="ERROR")
    read_hint=ToolAnnotations(readOnlyHint=True,destructiveHint=False,idempotentHint=True,openWorldHint=False)
    write_hint=ToolAnnotations(readOnlyHint=False,destructiveHint=False,idempotentHint=False,openWorldHint=False)
    def call(op,args): return broker.call(op,args)
    @mcp.tool(name="get_assigned_task",description="Read only this native-approved local stage and attempt.",annotations=read_hint)
    def get_assigned_task()->dict:return call("get_assigned_task",{})
    @mcp.tool(name="claim_assigned_task",description="Claim only this native-approved local stage attempt; permission and gates are checked natively.",annotations=write_hint)
    def claim_assigned_task()->dict:return call("claim_assigned_task",{})
    @mcp.tool(name="update_assigned_progress",description="Update progress 0–100 for this granted local stage; cannot complete or approve a run.",annotations=write_hint)
    def update_assigned_progress(progress:Progress)->dict:return call("update_assigned_progress",{"progress":progress})
    @mcp.tool(name="submit_assigned_manifest",description="Submit artifact role and basename metadata for files already in this attempt's approved folder; native verification and owner review are required.",annotations=write_hint)
    def submit_assigned_manifest(role_files:Manifest)->dict:return call("submit_assigned_manifest",{"role_files":role_files})
    return mcp
