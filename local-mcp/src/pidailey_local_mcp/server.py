"""MCP stdio server: no account selectors, no arbitrary operation names."""
from typing import Annotated
from mcp.server.fastmcp import FastMCP
from mcp.server.fastmcp.exceptions import ToolError
from mcp.types import ToolAnnotations
from pydantic import Field
from .wire import ERROR, FIELDS, validate_args

RunID = Annotated[str, Field(strict=True, pattern=r"^local-[a-z0-9][a-z0-9_-]{0,54}$", max_length=61)]
StageID = Annotated[str, Field(strict=True, pattern=r"^0[1-6]-[a-z-]{1,25}$", max_length=28)]

class LocalMCP(FastMCP):
    async def list_tools(self):
        tools = await super().list_tools()
        return [t.model_copy(update={"inputSchema": {**t.inputSchema, "additionalProperties": False}}) for t in tools]

    async def call_tool(self, name, arguments):
        try:
            validate_args(name, arguments)
            return await super().call_tool(name, arguments)
        except Exception:
            raise ToolError(ERROR) from None

def build_mcp(broker):
    mcp = LocalMCP("Pidailey Local", instructions="Read-only metadata for explicitly authorized local workflow runs. No cloud state, files, mutations, or agent execution.", log_level="ERROR")
    hints = ToolAnnotations(readOnlyHint=True, destructiveHint=False, idempotentHint=True, openWorldHint=False)
    def read(op, args):
        response = broker.call(op, args)
        if response is None:
            raise ToolError(ERROR)
        return response

    @mcp.tool(name="list_local_runs", description="List local run IDs and graphs visible to the current Pidailey account.", annotations=hints)
    def list_local_runs() -> dict:
        return read("list_local_runs", {})

    @mcp.tool(name="get_local_run", description="Retrieve owner-scoped local workflow stage metadata.", annotations=hints)
    def get_local_run(run_id: RunID) -> dict:
        return read("get_local_run", {"run_id": run_id})

    @mcp.tool(name="get_local_stage", description="Retrieve one owner-scoped local workflow stage's state and progress.", annotations=hints)
    def get_local_stage(run_id: RunID, stage_id: StageID) -> dict:
        return read("get_local_stage", {"run_id": run_id, "stage_id": stage_id})

    return mcp
