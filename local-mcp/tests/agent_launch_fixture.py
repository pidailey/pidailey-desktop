"""TEST ONLY broker analogue spawns installed agent wheel on private inherited fd3."""
import os
import socket
import subprocess
import sys
import threading
from agent_fixture import RealAssigned,serve

def main():
    if len(sys.argv)!=2:return 2
    fixture=RealAssigned()
    a,b=socket.socketpair()
    if a.fileno()==3:
        replacement=os.dup(a.fileno());a.close();a=socket.socket(fileno=replacement)
    os.dup2(b.fileno(),3,inheritable=True);b.close()
    # Native test parent selects fixed executable. No shell or MCP-controlled args.
    proc=subprocess.Popen([sys.argv[1]],pass_fds=(3,));os.close(3)
    thread=threading.Thread(target=serve,args=(a,fixture),daemon=True);thread.start()
    try:return proc.wait(timeout=40)
    finally:
        if proc.poll() is None:proc.kill();proc.wait()
        a.close();thread.join(2);fixture.close()
if __name__=='__main__':raise SystemExit(main())
