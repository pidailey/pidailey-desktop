"""Single native-selected, account-bound Local agent lifecycle grant.

Not a grant issuer, credential verifier, arbitrary agent launcher, network API,
or external write activation. The trusted native host must explicitly pair and
authorize the exact local assignment; MCP caller never supplies identity/paths.
Each operation compares exact grant, immutable run/stage/attempt and native
expected revision under the same SQLite transaction. Linux and guarded Windows candidate.
"""
from __future__ import annotations

from dataclasses import dataclass
import os
import re
import sys
import time
import threading
from functools import wraps

from . import artifacts as a
from . import workflow_engine as base
from .local_runtime import (ACCOUNT,INSTANCE,MAX_REVISION,LocalWorkspace,Principal,
                            _principal,_positive,_private,_distinct_artifact_names)
from .store import RUN,IDENT,SCOPE,StoreError,_valid

MAX_GRANT_SECONDS=900
TOTAL_HASH_SECONDS=25
GRANT_ID=re.compile(r"[a-f0-9]{32}\Z")
AGENTS=frozenset(("chatgpt","gemini","claude","muse"))
ERROR="assigned local agent operation unavailable"


@dataclass(frozen=True)
class AgentGrant:
    grant_id:str
    account_id:str
    account_revision:int
    generation:int
    agent_id:str
    run_id:str
    graph:str
    run_instance:str
    stage_id:str
    attempt:int
    issued_at:int
    expires_at:int


def _grant(g,h):
    now=int(time.time())
    if (
        type(g) is not AgentGrant or type(h) is not Principal or h.agent_id is not None
        or h.access!="full"
        or type(g.grant_id) is not str or GRANT_ID.fullmatch(g.grant_id) is None
        or type(g.account_id) is not str or ACCOUNT.fullmatch(g.account_id) is None
        or not _positive(g.account_revision) or not _positive(g.generation)
        or (g.account_id,g.account_revision,g.generation)!=(h.account_id,h.account_revision,h.generation)
        or type(g.agent_id) is not str or g.agent_id not in AGENTS
        or type(g.run_id) is not str or RUN.fullmatch(g.run_id) is None
        or type(g.graph) is not str or g.graph not in ("short-v7","video-v8-topic","video-v8-reference","clip-v9")
        or type(g.run_instance) is not str or INSTANCE.fullmatch(g.run_instance) is None
        or type(g.stage_id) is not str or IDENT.fullmatch(g.stage_id) is None
        or type(g.attempt) is not int or not 1<=g.attempt<=base.LIMIT_ATTEMPTS
        or not _positive(g.issued_at) or not _positive(g.expires_at)
        or not g.issued_at<=now<g.expires_at<=h.expires_at
        or g.expires_at-g.issued_at>MAX_GRANT_SECONDS
    ):
        raise StoreError(ERROR)
    return g


class _ScopedEngine(LocalWorkspace):
    """Keeps a single bounded hash budget across all dependencies/submitted files."""
    def __init__(self,root,provider):
        self._deadline=None
        super().__init__(root,provider)

    def begin_operation(self):
        self._deadline=time.monotonic()+TOTAL_HASH_SECONDS

    def check_deadline(self):
        if self._deadline is None:
            raise StoreError(ERROR)
        a._deadline_guard(self._deadline)

    def _verify_scoped_file(self,rid,sid,attempt,name):
        # Scoped POSIX-only path, no arbitrary caller path or world-writable
        # artifact. Existing descriptor-relative nofollow verifier contributes
        # size, identity, mtime/ctime, hardlink and stream EOF checks.
        if not a.valid_artifact_name(name):
            raise StoreError(ERROR)
        self.check_deadline()
        if sys.platform=="win32":
            # Reuse exact reviewed Windows LocalWorkspace-only NTFS verifier,
            # carrying this operation's single shared deadline instead of the
            # normal per-file budget. Generic Store/Windows flag stays off.
            from .windows_local_artifacts import ArtifactAPI,_scope,_verify
            folder=_scope(self._root,rid,sid,attempt,name)
            api=ArtifactAPI()
            return _verify(api,api.user_sid(),self._root,folder,name,self._deadline)
        if not sys.platform.startswith("linux") or not a._supported():
            raise StoreError(ERROR)
        folder=self._folder(rid,sid,attempt)
        for d in (folder.parent.parent,folder.parent,folder):
            _private(d,True)
        descriptor=a._open_directory(folder)
        try:
            info=os.fstat(descriptor)
            if info.st_uid!=os.getuid() or info.st_mode&0o077:
                raise StoreError(ERROR)
            original=a._directory_identity(info)
            def private_file():
                m=os.stat(name,dir_fd=descriptor,follow_symlinks=False)
                if m.st_uid!=os.getuid() or m.st_mode&0o022:
                    raise StoreError(ERROR)
            private_file()
            result=a._read_manifest(descriptor,name,self._deadline)
            private_file()
            current=a._open_directory(folder)
            try:
                current_info=os.fstat(current)
                if (a._directory_identity(current_info)!=original or current_info.st_uid!=os.getuid()
                    or current_info.st_mode&0o077):
                    raise StoreError(ERROR)
            finally:
                os.close(current)
            self.check_deadline()
            return result
        finally:
            os.close(descriptor)

    def _verify_rows(self,rid,sid,attempt,rows):
        if not rows or len(rows)>base.LIMIT_FILES or sum(r["size"] for r in rows)>base.LIMIT_BYTES or not _distinct_artifact_names(r["name"] for r in rows):
            raise StoreError(ERROR)
        for r in rows:
            if (r["run_id"],r["stage_id"],r["attempt"])!=(rid,sid,attempt):
                raise StoreError(ERROR)
            observed=self._verify_scoped_file(rid,sid,attempt,r["name"])
            if observed!={"artifact_name":r["name"],"sha256":r["sha"],"size_bytes":r["size"]}:
                raise StoreError(ERROR)


def _serialized(fn):
    @wraps(fn)
    def guarded(self,*args,**kwargs):
        # A trusted host should already serialize one grant. Refuse accidental
        # overlapping reuse of the same in-process handle/budget as well.
        if not self._operation_lock.acquire(blocking=False):
            raise StoreError(ERROR)
        try:
            return fn(self,*args,**kwargs)
        finally:
            self._operation_lock.release()
    return guarded


class ScopedAgentLifecycle:
    """Trusted in-process native selected grant; no arbitrary agent API exposed."""
    def __init__(self,workspace,human_principal_provider,grant):
        if not (sys.platform.startswith("linux") or sys.platform=="win32"):
            raise StoreError(ERROR)
        self._operation_lock=threading.Lock()
        self._human_provider=human_principal_provider
        self._human=_principal(human_principal_provider,write=True,human=True)
        self._grant=_grant(grant,self._human)
        def actor_provider():
            current=_principal(self._human_provider,write=True,human=True)
            if current!=self._human:
                raise StoreError(ERROR)
            g=_grant(self._grant,current)
            return Principal(current.account_id,current.account_revision,current.generation,
                             g.expires_at,"full",g.agent_id)
        self._engine=_ScopedEngine(workspace,actor_provider)

    def _scope(self,c,revision):
        g=self._grant;e=self._engine
        if type(revision) is not int or not 1<=revision<MAX_REVISION:
            raise StoreError(ERROR)
        run,step,row=e._agent_stage(c,g.run_id,g.stage_id,g.agent_id)
        if (run["owner_id"],run["graph"],run["instance"],run["revision"],row["attempt"],row["agent"])!=(
            g.account_id,g.graph,g.run_instance,revision,g.attempt,g.agent_id):
            raise StoreError(ERROR)
        return run,step,row

    def _projection(self,c,run,step,row):
        g=self._grant;e=self._engine
        gate=e._required_gate(run,step)
        approved=False
        if gate is not None:
            try:e._check_preclaim_gate(c,g.run_id,run,step,row)
            except StoreError:pass
            else:approved=True
        drafts=dict(e._draft_requirements(run,step))
        if step["id"]==e._g[run["graph"]][-1]["id"]:
            drafts["review_metadata"]="upload-metadata.json"
        result={
            "scope":SCOPE,"mode":"local","run_id":g.run_id,"graph":g.graph,
            "run_instance":g.run_instance,"revision":run["revision"],
            "stage_id":g.stage_id,"agent_id":g.agent_id,"attempt":g.attempt,
            "state":row["state"],"progress":row["progress"],"role":step["role"],
            "instructions":step["done"],"required_roles":list(step.get("produces",[])),
            "required_report":step["report"],"required_draft_files":drafts,
            "required_owner_gate":gate,"owner_gate_approved":approved,
            "required_review_gates":sorted(e._review_gates(run,step)),
            "cloud_completed":False,"publication_authorized":False,"canonical_owner_authorized":False,
        }
        if step["id"]==e._g[run["graph"]][0]["id"]:
            result["intake"]={"run_type":run["run_type"]}
            if run["topic"] is not None:result["intake"]["topic"]=run["topic"]
            if run["reference_url"] is not None:result["intake"]["reference_url"]=run["reference_url"]
        if row["state"] in ("claimed","in_progress"):
            e._folder(g.run_id,g.stage_id,g.attempt)
            result["relative_output_dir"]=f"workflow-runs/{g.run_id}/{g.stage_id}/attempt-{g.attempt}"
        return result

    def _inputs(self,c,run,step,row,*,verified=False):
        # Current assignment only; exact approved dependency roles from pinned
        # graph. Never directory-list or expose other runs, files or raw bytes.
        g=self._grant;e=self._engine
        if row["state"] not in ("claimed","in_progress","awaiting_review"):
            return None
        e._check_preclaim_gate(c,g.run_id,run,step,row)
        e._dependencies(c,g.run_id,run,step,False)
        full=set()
        for declaration in step.get("inputs",[]):
            dep,separator,mode=declaration.partition(":")
            if separator!=":" or mode!="full":raise StoreError(ERROR)
            full.add(dep)
        needed=set(step.get("needs",[]));items=[];total=0
        for upstream in e._g[run["graph"]]:
            uid=upstream["id"]
            if uid==g.stage_id:break
            wanted=needed.intersection(upstream.get("produces",[]))
            if uid not in full and not wanted:continue
            _,_,approved=e._stage(c,g.run_id,uid)
            if approved["state"]!="approved_local":raise StoreError(ERROR)
            rows=c.execute("SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=? ORDER BY role,name",
                           (g.run_id,uid,approved["attempt"])).fetchall()
            selected=[x for x in rows if uid in full or x["role"] in wanted]
            if not selected or len(selected)>base.LIMIT_FILES or sum(x["size"] for x in selected)>base.LIMIT_BYTES:
                raise StoreError(ERROR)
            total+=sum(x["size"] for x in selected)
            if total>base.LIMIT_BYTES*len(e._g[run["graph"]]):raise StoreError(ERROR)
            if not verified:e._verify_rows(g.run_id,uid,approved["attempt"],selected)
            for x in selected:
                if not a.valid_artifact_name(x["name"]):raise StoreError(ERROR)
                items.append({"stage_id":uid,"attempt":approved["attempt"],"role":x["role"],
                              "artifact_name":x["name"],"sha256":x["sha"],"size_bytes":x["size"],
                              "relative_path":f"workflow-runs/{g.run_id}/{uid}/attempt-{approved['attempt']}/{x['name']}"})
        return items

    @_serialized
    def status(self,expected_revision):
        e=self._engine;e.begin_operation()
        with e._db() as c:
            run,step,row=self._scope(c,expected_revision)
            result=self._projection(c,run,step,row)
            inputs=self._inputs(c,run,step,row)
            if inputs is not None:result["input_manifest"]=inputs
            e.check_deadline()
            return result

    @_serialized
    def claim(self,expected_revision):
        g=self._grant;e=self._engine;e.begin_operation()
        with e._db(True) as c:
            run,step,row=self._scope(c,expected_revision)
            if row["state"] not in ("assigned","claimed"):raise StoreError(ERROR)
            e._dependencies(c,g.run_id,run,step)
            e._check_preclaim_gate(c,g.run_id,run,step,row)
            revision=expected_revision
            if row["state"]=="assigned":
                changed=c.execute("""UPDATE stages SET state='claimed' WHERE run_id=? AND id=?
                                    AND agent=? AND attempt=? AND state='assigned'""",
                                  (g.run_id,g.stage_id,g.agent_id,g.attempt))
                if changed.rowcount!=1:raise StoreError(ERROR)
                e._event(c,g.run_id,g.stage_id,g.attempt,"claimed_local")
                revision+=1
            run,step,row=self._scope(c,revision)
            result=self._projection(c,run,step,row)
            result["input_manifest"]=self._inputs(c,run,step,row,verified=True)
            e.check_deadline()
            return result

    @_serialized
    def progress(self,expected_revision,progress):
        g=self._grant;e=self._engine;e.begin_operation()
        if type(progress) is not int or not 0<=progress<=100:raise StoreError(ERROR)
        with e._db(True) as c:
            run,step,row=self._scope(c,expected_revision)
            if row["state"] not in ("claimed","in_progress") or progress<row["progress"]:
                raise StoreError(ERROR)
            e._dependencies(c,g.run_id,run,step,False)
            e._check_preclaim_gate(c,g.run_id,run,step,row)
            revision=expected_revision
            if row["state"]!="in_progress" or progress!=row["progress"]:
                changed=c.execute("""UPDATE stages SET state='in_progress',progress=?
                                    WHERE run_id=? AND id=? AND agent=? AND attempt=?
                                    AND state IN ('claimed','in_progress') AND progress<=?""",
                                  (progress,g.run_id,g.stage_id,g.agent_id,g.attempt,progress))
                if changed.rowcount!=1:raise StoreError(ERROR)
                e._event(c,g.run_id,g.stage_id,g.attempt,"progress_local")
                revision+=1
            run,step,row=self._scope(c,revision)
            result=self._projection(c,run,step,row)
            e.check_deadline()
            return result

    @_serialized
    def submit(self,expected_revision,role_files):
        g=self._grant;e=self._engine;e.begin_operation()
        with e._db(True) as c:
            run,step,row=self._scope(c,expected_revision)
            if row["state"] not in ("claimed","in_progress"):raise StoreError(ERROR)
            e._dependencies(c,g.run_id,run,step)
            e._check_preclaim_gate(c,g.run_id,run,step,row)
            if type(role_files) is not dict or set(role_files)!=set(step.get("produces",[])):
                raise StoreError(ERROR)
            pairs=[("report",step["report"]),*e._draft_requirements(run,step).items()]
            if step["id"]==e._g[run["graph"]][-1]["id"]:
                pairs.append(("review_metadata","upload-metadata.json"))
            for role,names in role_files.items():
                if type(names) is not list or not 1<=len(names)<=base.LIMIT_FILES or any(not a.valid_artifact_name(n) for n in names):
                    raise StoreError(ERROR)
                pairs.extend((role,n) for n in names)
            if len(pairs)>base.LIMIT_FILES or not _distinct_artifact_names(n for _,n in pairs):raise StoreError(ERROR)
            total=0
            for role,name in pairs:
                m=e._verify_scoped_file(g.run_id,g.stage_id,g.attempt,name)
                total+=m["size_bytes"]
                if total>base.LIMIT_BYTES:raise StoreError(ERROR)
                c.execute("INSERT INTO artifacts VALUES(?,?,?,?,?,?,?)",
                          (g.run_id,g.stage_id,g.attempt,role,name,m["sha256"],m["size_bytes"]))
            e.check_deadline()
            changed=c.execute("""UPDATE stages SET state='awaiting_review' WHERE run_id=? AND id=?
                                AND agent=? AND attempt=? AND state IN ('claimed','in_progress')""",
                              (g.run_id,g.stage_id,g.agent_id,g.attempt))
            if changed.rowcount!=1:raise StoreError(ERROR)
            e._event(c,g.run_id,g.stage_id,g.attempt,"submitted_local")
            run,step,row=self._scope(c,expected_revision+1)
            result=self._projection(c,run,step,row)
            result.update({"artifact_count":len(pairs),"validation":"manifest_only"})
            e.check_deadline()
            return result
