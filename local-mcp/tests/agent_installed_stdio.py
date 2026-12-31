"""Real official MCP client to installed agent wheel, with disposable v3 worker."""
import asyncio
from pathlib import Path
import sys
from mcp import ClientSession,StdioServerParameters
from mcp.client.stdio import stdio_client

async def main(executable):
    launcher=Path(__file__).with_name('agent_launch_fixture.py');runtime=launcher.parent.parent.parent/'src-tauri'/'local-runtime'
    args=StdioServerParameters(command=sys.executable,args=[str(launcher),executable],env={'PYTHONPATH':str(runtime),'PYTHONDONTWRITEBYTECODE':'1'})
    async with stdio_client(args) as (r,w):
        async with ClientSession(r,w) as session:
            initialized=await session.initialize();assert initialized.protocolVersion=='2025-11-25'
            tools=await session.list_tools();assert {t.name for t in tools.tools}=={'get_assigned_task','claim_assigned_task','update_assigned_progress','submit_assigned_manifest'}
            assert all(t.inputSchema['additionalProperties'] is False for t in tools.tools)
            assert not (await session.list_prompts()).prompts and not (await session.list_resources()).resources
            for op,params in [('get_assigned_task',{'run_id':'local-foreign'}),('claim_assigned_task',{'agent_id':'claude'}),('update_assigned_progress',{'progress':True}),('submit_assigned_manifest',{'role_files':{'artifact':['../escape']}}),('list_local_runs',{})]:
                denied=await session.call_tool(op,params);assert denied.isError,denied
            for op,params,expected in [('get_assigned_task',{},'assigned'),('claim_assigned_task',{},'claimed'),('update_assigned_progress',{'progress':42},'in_progress'),('submit_assigned_manifest',{'role_files':{}},'awaiting_review')]:
                result=await session.call_tool(op,params);assert not result.isError,result;assert expected in str(result);assert 'PRIVATE TITLE' not in str(result)
            print('Installed agent MCP protocol2025-11-25; four scoped real worker operations and five rejection boundaries: PASS')
if __name__=='__main__':asyncio.run(main(sys.argv[1]))
