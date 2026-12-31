"""Distinct bundled Linux-only Local SDK write terminal v2.
Native direct anonymous socket only. Never a Server SDK credential or shell.
"""
import json
import os
import re
import socket
import struct
import sys

RUN=re.compile(r"local-[a-z0-9][a-z0-9_-]{0,54}")
INSTANCE=re.compile(r"[a-f0-9]{32}")
ACCOUNT=re.compile(r"[A-Za-z0-9_-]{21}[AQgw]")
CHALLENGE=re.compile(r"[A-Za-z0-9_-]{32}")
REFERENCE=re.compile(r"https://www\.youtube\.com/watch\?v=[A-Za-z0-9_-]{11}")
STAGES={
    "short-v7":("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-reference":("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-topic":("01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"),
    "clip-v9":("01-autoclip","02-upload"),
}
TYPES={"short-v7":("original","reference"),"video-v8-reference":("reference",),"video-v8-topic":("original",),"clip-v9":("reference",)}
AGENTS={"chatgpt","gemini","claude","muse"}
MAX_REV=2**31-1
MAX_RESPONSE=65536
MAX_REQUEST=8192


class Denied(Exception):
    pass


def check(condition):
    if not condition:
        raise Denied()


def match(value,pattern):
    return type(value) is str and pattern.fullmatch(value) is not None


def integer(value,lo,hi):
    return type(value) is int and lo<=value<=hi


def exact(value,fields):
    check(type(value) is dict and set(value)==set(fields))


def unique(pairs):
    out={}
    for k,v in pairs:
        check(k not in out)
        out[k]=v
    return out


def safe(value,maximum):
    return type(value) is str and 0<len(value)<=maximum and value.isprintable() and value.strip()==value


def accept():
    check(sys.platform=="linux" and hasattr(socket,"SO_PEERCRED") and os.getuid()==os.geteuid()
          and sys.stdin.isatty() and sys.stdout.isatty())
    sock=None
    try:
        os.set_inheritable(10,False)
        sock=socket.socket(fileno=10)
        check(sock.family==socket.AF_UNIX and sock.getsockopt(socket.SOL_SOCKET,socket.SO_TYPE)==socket.SOCK_STREAM
              and sock.getsockname() in ("",b"") and sock.getpeername() in ("",b""))
        pid,uid,_=struct.unpack("3i",sock.getsockopt(socket.SOL_SOCKET,socket.SO_PEERCRED,struct.calcsize("3i")))
        check(pid>1 and pid==os.getppid() and uid==os.geteuid())
        sock.settimeout(20)
        return sock
    except (OSError,ValueError,struct.error,Denied):
        if sock is not None:sock.close()
        raise Denied() from None


def run_row(value):
    exact(value,("run_id","graph","title","state","revision","execution_mode"))
    check(match(value["run_id"],RUN) and value["graph"] in STAGES and safe(value["title"],200)
          and safe(value["state"],200) and integer(value["revision"],1,MAX_REV)
          and value["execution_mode"]=="local")


def read_projection(op,value,kwargs):
    if op=="list":
        check(type(value) is list and len(value)<=100)
        ids=set()
        for row in value:
            run_row(row);check(row["run_id"] not in ids);ids.add(row["run_id"])
    elif op=="status" and value is not None:
        exact(value,("run","stages"))
        run_row(value["run"]);check(value["run"]["run_id"]==kwargs["run_id"])
        check(type(value["stages"]) is list and len(value["stages"])<=128)
        ids=set()
        for stage in value["stages"]:
            exact(stage,("id","agent","state","attempt"))
            check(safe(stage["id"],100) and safe(stage["agent"],100) and safe(stage["state"],100)
                  and integer(stage["attempt"],0,MAX_REV) and stage["id"] not in ids)
            ids.add(stage["id"])


class Channel:
    def __init__(self,sock):
        self.sock=sock;self.reader=sock.makefile("rb");self.seq=0;self.identity=None
    def close(self):
        self.reader.close();self.sock.close()
    def request(self,op,**kwargs):
        allowed={"hello":{"pid"},"identity":set(),"list":set(),"status":{"run_id"},"prepare_create":{"request"},
                 "prepare_delete":{"run_id"},"commit_intent":{"challenge","confirmation"},"cancel":set(),"quit":set()}
        check(op in allowed and set(kwargs)==allowed[op])
        check((self.seq==0)==(op=="hello"))
        body={"v":2,"seq":self.seq,"op":op,**kwargs}
        data=json.dumps(body,ensure_ascii=True,separators=(",",":")).encode("ascii")+b"\n"
        check(len(data)<=MAX_REQUEST)
        self.sock.sendall(data)
        line=self.reader.readline(MAX_RESPONSE+1)
        check(0<len(line)<=MAX_RESPONSE and line.endswith(b"\n"))
        response=json.loads(line.decode("utf-8"),object_pairs_hook=unique)
        exact(response,("v","seq","ok","data"))
        check(type(response["v"]) is int and response["v"]==2 and type(response["seq"]) is int
              and response["seq"]==self.seq and response["ok"] is True)
        value=response["data"]
        self.seq+=1
        if op in ("hello","identity"):
            exact(value,("identity","scope","expires_in"))
            exact(value["identity"],("account_id","revision","generation","access","status"))
            uid=value["identity"]
            check(value["scope"]=="local_write" and integer(value["expires_in"],1,900)
                  and match(uid["account_id"],ACCOUNT) and uid["access"]=="full" and uid["status"]=="approved"
                  and integer(uid["revision"],1,2**53-1) and integer(uid["generation"],1,2**53-1))
            if op=="hello":self.identity=dict(uid)
            else:check(uid==self.identity)
        elif op in ("list","status"):read_projection(op,value,kwargs)
        elif op=="quit":check(value is None)
        elif op=="cancel":check(value=={"cancelled":True})
        return value


def ask(label,limit=400):
    print(label,end="",flush=True)
    line=sys.stdin.readline(limit+2)
    if not line or len(line)>limit+1 or not line.endswith("\n"):
        raise Denied()
    value=line.rstrip("\r\n")
    check(value==value.strip() and len(value)<=limit)
    return value


def collect_create():
    run=ask("Run ID (local-…): ",61);check(match(run,RUN))
    graph=ask("Graph (short-v7 / video-v8-topic / video-v8-reference / clip-v9): ",40);check(graph in STAGES)
    kind=ask("Run type ("+" / ".join(TYPES[graph])+"): ",12);check(kind in TYPES[graph])
    title=ask("Title: ",120);check(safe(title,120))
    topic=reference=None
    if kind=="original":
        topic=ask("Topic: ",400);check(safe(topic,400))
    else:
        reference=ask("YouTube URL (https://www.youtube.com/watch?v=…): ",64);check(match(reference,REFERENCE))
    agents=[]
    for step in STAGES[graph]:
        agent=ask(step+" agent (chatgpt / gemini / claude / muse): ",8);check(agent in AGENTS)
        agents.append({"stage":step,"agent":agent})
    check(agents[-1]["agent"]!="muse" and agents[-1]["agent"]!=agents[-2]["agent"]
          and (graph!="clip-v9" or agents[0]["agent"]=="muse"))
    return {"run_id":run,"graph":graph,"title":title,"run_type":kind,"topic":topic,"reference_url":reference,"agents":agents}


def show_plan(plan,op,expected):
    exact(plan,("scope","intent","details","challenge","confirmation","expires_in"))
    check(plan["scope"]=="local_write" and plan["intent"]==op and match(plan["challenge"],CHALLENGE)
          and integer(plan["expires_in"],1,45))
    details=plan["details"]
    if op=="create":
        check(details=={**expected,"agents":{a["stage"]:a["agent"] for a in expected["agents"]}})
    else:
        exact(details,("run_id","graph","run_instance","expected_revision"))
        check(details["run_id"]==expected and details["graph"] in STAGES and match(details["run_instance"],INSTANCE)
              and integer(details["expected_revision"],1,MAX_REV-1))
    phrase=op.upper()+" "+details["run_id"]
    check(plan["confirmation"]==phrase)
    print("Local only. No Server fallback.")
    print(json.dumps(details,ensure_ascii=True,indent=2,sort_keys=True),flush=True)
    if op=="delete":print("This tombstones the run and retains artifact bytes.",flush=True)
    print("Type "+phrase+" to confirm, or anything else to cancel: ",end="",flush=True)
    line=sys.stdin.readline(82)
    return line in (phrase+"\n",phrase+"\r\n")


def receipt(value,plan):
    details=plan["details"];op=plan["intent"]
    field="publication_authorized" if op=="create" else "artifacts_retained"
    exact(value,("op","scope","run_id","graph","run_instance","revision",field))
    check(value["op"]==op and value["scope"]=="local_only" and value["run_id"]==details["run_id"]
          and value["graph"]==details["graph"] and match(value["run_instance"],INSTANCE)
          and integer(value["revision"],1,MAX_REV))
    if op=="create":check(value[field] is False and value["revision"]==1)
    else:check(value[field] is True and value["run_instance"]==details["run_instance"] and value["revision"]==details["expected_revision"]+1)
    return value


def run():
    channel=None;committing=False
    try:
        channel=Channel(accept())
        channel.request("hello",pid=os.getpid())
        print("Pidailey Local SDK | Temporary write access (no Server operations)",flush=True)
        print("Commands: whoami, list-runs, status RUN, create-run, delete-run RUN, quit.",flush=True)
        while True:
            cmd=ask("pidailey local write> ",128)
            words=cmd.split()
            if not words:continue
            if words in (["quit"],["exit"],["logout"]):
                channel.request("quit");return 0
            if words==["whoami"]:
                value=channel.request("identity")
            elif words==["list-runs"]:
                value=channel.request("list")
            elif len(words)==2 and words[0]=="status" and match(words[1],RUN):
                value=channel.request("status",run_id=words[1])
            elif words==["create-run"] or (len(words)==2 and words[0]=="delete-run" and match(words[1],RUN)):
                try:
                    if words[0]=="create-run":
                        op="create";expected=collect_create();plan=channel.request("prepare_create",request=expected)
                    else:
                        op="delete";expected=words[1];plan=channel.request("prepare_delete",run_id=expected)
                    if not show_plan(plan,op,expected):
                        channel.request("cancel");print("Cancelled.",flush=True);continue
                    committing=True
                    result=channel.request("commit_intent",challenge=plan["challenge"],confirmation=plan["confirmation"])
                    value=receipt(result,plan);committing=False
                except KeyboardInterrupt:
                    if committing:raise
                    channel.request("cancel");print("\nCancelled.",flush=True);continue
            else:
                print("Fixed local commands only.",flush=True);continue
            print(json.dumps(value,ensure_ascii=True,indent=2),flush=True)
    except (OSError,ValueError,TypeError,KeyError,RecursionError,Denied,KeyboardInterrupt):
        if committing:
            print("Local action outcome not confirmed. Inspect the current run; do not retry automatically.",file=sys.stderr,flush=True)
        else:
            print("Local write session unavailable or expired. Reopen it from Pidailey.",file=sys.stderr,flush=True)
        return 1
    finally:
        if channel is not None:channel.close()


if __name__=="__main__":
    if (sys.platform!="linux" or not sys.flags.isolated or not sys.dont_write_bytecode
            or sys.argv!=["/proc/self/fd/12","--desktop-write-handoff-v2"]):
        raise SystemExit(1)
    try:
        import fcntl
        if fcntl.fcntl(12,1034)!=15:raise SystemExit(1)  # exact kernel immutable memfd seals
        os.close(12)
    except OSError:
        raise SystemExit(1) from None
    raise SystemExit(run())
