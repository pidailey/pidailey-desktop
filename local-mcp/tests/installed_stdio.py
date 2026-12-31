"""Real official SDK stdio handshake to the installed console-script wheel."""
import asyncio
from pathlib import Path
import sys
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def main(executable):
    launcher = Path(__file__).with_name('launch_fixture.py')
    runtime_source = launcher.parent.parent.parent / "local-runtime-v3"
    args = StdioServerParameters(command=sys.executable,args=[str(launcher),executable],env={"PYTHONPATH":str(runtime_source),"PYTHONDONTWRITEBYTECODE":"1"})
    async with stdio_client(args) as (r,w):
        async with ClientSession(r,w) as session:
            initialized=await session.initialize()
            print('MCP protocol:',initialized.protocolVersion)
            tools=await session.list_tools()
            assert {t.name for t in tools.tools}=={'list_local_runs','get_local_run','get_local_stage'}
            assert all(t.inputSchema['additionalProperties'] is False and t.annotations.readOnlyHint for t in tools.tools)
            assert not (await session.list_prompts()).prompts
            assert not (await session.list_resources()).resources
            for op,args in [('list_local_runs',{}),('get_local_run',{'run_id':'local-test'}),('get_local_stage',{'run_id':'local-test','stage_id':'01-reference'})]:
                res=await session.call_tool(op,args)
                assert not res.isError,res
                assert 'PRIVATE' not in str(res)
            for op,args in [('list_local_runs',{'actor':'owner'}),('get_local_run',{'run_id':'server-r'}),('get_local_run',{'run_id':'local-foreign'}),('get_local_stage',{'run_id':'local-test','stage_id':'01-autoclip'}),('execute',{})]:
                res=await session.call_tool(op,args)
                assert res.isError,res
                assert 'PRIVATE' not in str(res)
            print('Installed-wheel stdio three read tools and five rejection boundaries: PASS')

if __name__=='__main__': asyncio.run(main(sys.argv[1]))
