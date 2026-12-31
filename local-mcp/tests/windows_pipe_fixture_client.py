"""TEST ONLY: real Windows companion connecting to exact disposable Rust test parent.

Not packaged, no general executable trust bypass. The fixture parent passes
its exact PID and binary digest from known build output. No credentials.
"""
import re
import sys
from pathlib import Path

# Embedded CPython's python313._pth ignores PYTHONPATH; the only added import
# location comes from this exact trusted test source, not argv/env/cwd.
if sys.platform!="win32" or sys.version_info[:3]!=(3,13,17) or not (sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode):
    raise SystemExit("Windows fixture requires exact isolated bundled CPython")
_source=Path(__file__).resolve(strict=True).parent.parent/"src"
_repo=_source.parent.parent
_expected_python=_repo/"src-tauri"/"windows-python"/"python.exe"
if not _source.is_dir() or Path(sys.executable).resolve(strict=True)!=_expected_python.resolve(strict=True):
    raise SystemExit("Windows fixture source/interpreter mismatch")
sys.path.insert(0,str(_source))

from pidailey_local_mcp.windows_pipe_candidate import _connect
from pidailey_local_mcp.client import BrokerClient
from pidailey_local_mcp.agent_client import AgentBrokerClient
from pidailey_local_mcp.wire import Unavailable

def main():
    if sys.platform!="win32" or len(sys.argv)!=5:return 2
    path,pid,pin,mode=sys.argv[1:]
    if re.fullmatch(r"[1-9][0-9]{0,9}",pid) is None or re.fullmatch(r"[0-9a-f]{64}",pin) is None or mode not in {"read","agent","reject"}:return 2
    try:pipe=_connect(path,frozenset({pin}),fixture_pid=int(pid))
    except (Unavailable,EOFError,OSError):
        if mode=="reject":return 0
        raise
    try:
        if mode=="read":
            broker=BrokerClient(pipe)
            assert broker.call("list_local_runs",{})=={"scope":"local_only","runs":[{"run_id":"local-a","graph":"short-v7","mode":"local"}]}
        elif mode=="agent":
            broker=AgentBrokerClient(pipe);broker.establish()
            task=broker.call("get_assigned_task",{})
            assert task["run_id"]=="local-a" and task["stage_id"]=="01-reference" and task["state"]=="assigned"
            assert not task["cloud_completed"] and not task["publication_authorized"]
        else:
            try:BrokerClient(pipe).call("list_local_runs",{})
            except (Unavailable,EOFError,OSError):return 0
            raise AssertionError("rejected connection supplied response")
        return 0
    finally:pipe.close()

if __name__=="__main__":raise SystemExit(main())
