"""Separate one-grant agent protocol. No caller identity, paths or routing.

The native parent is the authority. This module validates wire data and
strictly whitelists display metadata; it cannot grant or authenticate anything.
"""
from __future__ import annotations
import re
import time
from .wire import GRAPHS, RUN, STATES, Unavailable

GRANT_SCOPE="local_only"
AGENT_MODE="assigned_agent"
AGENTS=frozenset(("chatgpt","gemini","claude","muse"))
INSTANCE=re.compile(r"[a-f0-9]{32}\Z")
ROLE=re.compile(r"[a-z][a-z0-9_]{0,63}\Z")
BASENAME=re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}\Z")
RESERVED={"CON","PRN","AUX","NUL",*(f"COM{i}" for i in range(1,10)),*(f"LPT{i}" for i in range(1,10))}
MAX_FILES=16
MAX_REVISION=2**31-1
GATES=frozenset(("topic","storyline","render","final"))
DRAFT_FILES={"draft_script":"script.md","draft_voice_direction":"voice-direction.md","draft_beat_sheet":"beat-sheet.json","draft_gemini_prompt":"gemini-prompt.md","draft_chapters":"chapters.json","review_metadata":"upload-metadata.json"}
SHA256=re.compile(r"[a-f0-9]{64}\Z")
GRANT_FIELDS={"scope","mode","run_id","graph","run_instance","stage_id","agent_id","attempt","revision","expires_at"}
IDENTITY_FIELDS=("run_id","graph","run_instance","stage_id","agent_id","attempt")
FIELDS={"describe_agent_grant":set(),"get_assigned_task":set(),"claim_assigned_task":set(),
        "update_assigned_progress":{"progress"},"submit_assigned_manifest":{"role_files"}}

def _int(v,lo,hi): return type(v) is int and lo<=v<=hi

def _text(v,limit):
    return type(v) is str and 1<=len(v)<=limit and not any(ord(c)<32 and c not in "\n\t" or ord(c)==127 for c in v)

def _role(v): return type(v) is str and ROLE.fullmatch(v) is not None

def _name(v):
    return (type(v) is str and BASENAME.fullmatch(v) is not None and not v.endswith(".")
            and v.split(".",1)[0].upper() not in RESERVED)

def validate_args(op,args):
    if type(op) is not str or op not in FIELDS or type(args) is not dict or args.keys()!=FIELDS[op]:raise Unavailable()
    if op=="update_assigned_progress" and not _int(args["progress"],0,100):raise Unavailable()
    if op=="submit_assigned_manifest":
        files=args["role_files"]
        if type(files) is not dict or not 0<=len(files)<=MAX_FILES or not all(_role(k) for k in files):raise Unavailable()
        seen=set()
        for values in files.values():
            if type(values) is not list or not 1<=len(values)<=MAX_FILES:raise Unavailable()
            for value in values:
                if not _name(value) or value.casefold() in seen:raise Unavailable()
                seen.add(value.casefold())
        if len(seen)>MAX_FILES:raise Unavailable()
    return args

def _identity(v):
    if (type(v.get("run_id")) is not str or RUN.fullmatch(v["run_id"]) is None
        or type(v.get("graph")) is not str or v["graph"] not in GRAPHS
        or type(v.get("run_instance")) is not str or INSTANCE.fullmatch(v["run_instance"]) is None
        or type(v.get("stage_id")) is not str or v["stage_id"] not in GRAPHS[v["graph"]]
        or type(v.get("agent_id")) is not str or v["agent_id"] not in AGENTS
        or not _int(v.get("attempt"),1,8) or not _int(v.get("revision"),1,MAX_REVISION)):
        raise Unavailable()

def validate_grant(v):
    if type(v) is not dict or v.keys()!=GRANT_FIELDS or v["scope"]!=GRANT_SCOPE or v["mode"]!=AGENT_MODE:raise Unavailable()
    _identity(v)
    now=int(time.time())
    if not _int(v["expires_at"],now+1,now+900):raise Unavailable()
    return v.copy()

# Worker projection contract. Native should whitelist these fields before IPC.
# Optional fields only describe the granted attempt, never arbitrary paths or
# unseen run/account/credential data. Unknown response fields rejected in child.
TASK_REQUIRED={"scope","mode",*IDENTITY_FIELDS,"revision","state","progress","role","instructions","required_roles","required_report","required_draft_files","required_owner_gate","owner_gate_approved","required_review_gates","cloud_completed","publication_authorized","canonical_owner_authorized"}
TASK_OPTIONAL={"relative_output_dir","intake","input_manifest","artifact_count","validation"}

def _files(v):
    # required_draft_files exact role -> basename map from native pinned graph.
    return type(v) is dict and len(v)<=MAX_FILES and all(k in DRAFT_FILES and x==DRAFT_FILES[k] for k,x in v.items())

def validate_task(v,grant,op,revision):
    if type(v) is not dict or not TASK_REQUIRED<=v.keys()<=TASK_REQUIRED|TASK_OPTIONAL:raise Unavailable()
    _identity(v)
    if (v["scope"]!=GRANT_SCOPE or v["mode"]!="local" or any(v[k]!=grant[k] for k in IDENTITY_FIELDS)
        or v["cloud_completed"] is not False or v["publication_authorized"] is not False
        or v["canonical_owner_authorized"] is not False or v["state"] not in STATES
        or not _int(v["progress"],0,100) or type(v["owner_gate_approved"]) is not bool
        or not _text(v["role"],200) or not _text(v["instructions"],8192)
        or type(v["required_roles"]) is not list or len(v["required_roles"])>MAX_FILES
        or not all(_role(r) for r in v["required_roles"]) or len(set(v["required_roles"]))!=len(v["required_roles"])
        or v["required_report"]!=v["stage_id"]+".md" or not _files(v["required_draft_files"])
        or (v["required_owner_gate"] is not None and (type(v["required_owner_gate"]) is not str or v["required_owner_gate"] not in GATES))
        or type(v["required_review_gates"]) is not list or len(v["required_review_gates"])>4
        or not all(type(g) is str and g in GATES for g in v["required_review_gates"])
        or len(set(v["required_review_gates"]))!=len(v["required_review_gates"])):
        raise Unavailable()
    if op=="get_assigned_task":
        if v["revision"]!=revision:raise Unavailable()
    elif op=="submit_assigned_manifest":
        if v["revision"]!=revision+1 or v["state"]!="awaiting_review" or v.get("validation")!="manifest_only" or not _int(v.get("artifact_count"),1,MAX_FILES):raise Unavailable()
    else:
        if v["revision"] not in (revision,revision+1):raise Unavailable()
        if op=="claim_assigned_task" and v["state"]!="claimed":raise Unavailable()
        if op=="update_assigned_progress" and v["state"]!="in_progress":raise Unavailable()
    if "relative_output_dir" in v:
        expected=f"workflow-runs/{grant['run_id']}/{grant['stage_id']}/attempt-{grant['attempt']}"
        if v["relative_output_dir"]!=expected or v["state"] not in {"claimed","in_progress"}:raise Unavailable()
    if "intake" in v:
        intake=v["intake"]
        if grant["stage_id"]!=GRAPHS[grant["graph"]][0] or type(intake) is not dict:raise Unavailable()
        if intake.keys()=={"run_type","topic"} and intake["run_type"]=="original":
            if not _text(intake["topic"],400):raise Unavailable()
        elif intake.keys()=={"run_type","reference_url"} and intake["run_type"]=="reference":
            if type(intake["reference_url"]) is not str or re.fullmatch(r"https://www\.youtube\.com/watch\?v=[A-Za-z0-9_-]{11}",intake["reference_url"]) is None:raise Unavailable()
        else:raise Unavailable()
    if "input_manifest" in v:
        if op not in {"get_assigned_task","claim_assigned_task"} or v["state"] not in {"claimed","in_progress","awaiting_review"}:raise Unavailable()
        rows=v["input_manifest"]
        stages=GRAPHS[grant["graph"]]; upstream=stages[:stages.index(grant["stage_id"])]
        if type(rows) is not list or len(rows)>len(upstream)*MAX_FILES:raise Unavailable()
        seen=set();total=0
        for row in rows:
            if type(row) is not dict or row.keys()!={"stage_id","attempt","role","artifact_name","sha256","size_bytes","relative_path"}:raise Unavailable()
            if (type(row["stage_id"]) is not str or row["stage_id"] not in upstream
                or not _int(row["attempt"],1,8) or not _role(row["role"]) or not _name(row["artifact_name"])
                or type(row["sha256"]) is not str or SHA256.fullmatch(row["sha256"]) is None
                or not _int(row["size_bytes"],1,2*1024**3)):raise Unavailable()
            expected=f"workflow-runs/{grant['run_id']}/{row['stage_id']}/attempt-{row['attempt']}/{row['artifact_name']}"
            key=(row["stage_id"],row["attempt"],row["artifact_name"].casefold())
            if row["relative_path"]!=expected or key in seen:raise Unavailable()
            seen.add(key);total+=row["size_bytes"]
        if total>len(upstream)*4*1024**3:raise Unavailable()
    if "artifact_count" in v or "validation" in v:
        if op!="submit_assigned_manifest" or not _int(v.get("artifact_count"),1,MAX_FILES) or v.get("validation")!="manifest_only":raise Unavailable()
    return v
