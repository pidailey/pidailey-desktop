"""Separate explicit agent executable. Native grant is mandatory before tools."""
import sys
from .agent_client import AgentBrokerClient
from .wire import ERROR,Unavailable

def main():
    broker=None
    try:
        if len(sys.argv)==1:broker=AgentBrokerClient.from_inherited()
        elif len(sys.argv)==3 and sys.argv[1]=="--socket":broker=AgentBrokerClient.from_approved_path(sys.argv[2])
        elif len(sys.argv)==3 and sys.argv[1]=="--pipe" and sys.platform=="win32":
            from .windows_pipe_candidate import connect_approved_pipe
            broker=AgentBrokerClient(connect_approved_pipe(sys.argv[2]))
        else:raise Unavailable()
        broker.establish()
        from .agent_server import build_agent_mcp
        build_agent_mcp(broker).run(transport="stdio")
        return 0
    except Unavailable:
        print(ERROR,file=sys.stderr);return 2
    finally:
        if broker is not None:broker.close()
if __name__=="__main__":raise SystemExit(main())
