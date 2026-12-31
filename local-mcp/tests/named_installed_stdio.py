"""Actual external stdio subprocess -> one-shot Unix path -> real SQLite v3.
Native fixture executable is a test-only copy of Python with native basename;
not actual signed Pidailey desktop or live authentication.
"""
import asyncio
import os
from pathlib import Path
import shutil
import subprocess
import sys
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def main(executable):
    fixture=Path(__file__).with_name('named_native_fixture.py')
    runtime_source=fixture.parent.parent.parent/'local-runtime-v3'
    native=Path(sys.executable).parent/'pidailey'
    assert not native.exists()
    shutil.copy2(Path(sys.executable).resolve(),native)
    try:
        env=dict(os.environ,PYTHONPATH=str(runtime_source),PYTHONDONTWRITEBYTECODE='1')
        server=subprocess.Popen([str(native),str(fixture)],env=env,stdout=subprocess.PIPE,text=True)
        try:
            path=server.stdout.readline().strip();assert path.endswith('/dev.pidailey.desktop/mcp-session/pidailey-mcp.sock'),path
            args=StdioServerParameters(command=executable,args=['--socket',path])
            async with stdio_client(args) as (r,w):
                async with ClientSession(r,w) as session:
                    initialized=await session.initialize();assert initialized.protocolVersion=='2025-11-25'
                    assert not Path(path).exists(), 'one-shot path remained reachable'
                    tools=await session.list_tools();assert len(tools.tools)==3
                    for op,params in [('list_local_runs',{}),('get_local_run',{'run_id':'local-test'}),('get_local_stage',{'run_id':'local-test','stage_id':'01-reference'})]:
                        res=await session.call_tool(op,params);assert not res.isError,res;assert 'PRIVATE' not in str(res)
                    res=await session.call_tool('list_local_runs',{'actor':'owner'});assert res.isError
                    res=await session.call_tool('get_local_run',{'run_id':'local-foreign'});assert res.isError
            assert server.wait(timeout=5)==0
            result=subprocess.run([executable,'--socket',path],capture_output=True,text=True,timeout=5)
            assert result.returncode==2 and result.stderr.strip()=='local metadata unavailable'
            print('Linux external installed-wheel one-shot named socket + real SQLite v3; replay blocked: PASS')
        finally:
            if server.poll() is None:server.kill();server.wait()
    finally:
        native.unlink()

if __name__=='__main__': asyncio.run(main(sys.argv[1]))
