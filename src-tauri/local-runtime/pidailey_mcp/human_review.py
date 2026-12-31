"""Explicit native human review of an exact, account-bound local attempt.

The trusted native host supplies the verified human Principal. WebView inputs
are only a fixed run/stage selection, manifest digest and explicit decision.
No agent grants, execution, provider calls, publication or cloud authority.
The actual LocalWorkspace gate/review methods remain the business-rule layer;
this wrapper adds the run revision/instance/manifest fence within their exact
BEGIN IMMEDIATE transaction, and a total bounded cooperative hash deadline.
"""
from __future__ import annotations

import contextlib
import hashlib
import hmac
import json
import os
import re
import sys
import time

from . import artifacts as a
from . import workflow_engine as base
from .local_runtime import LocalWorkspace, INSTANCE, MAX_REVISION, _private, _artifact_name_identity, _distinct_artifact_names
from .store import IDENT, RUN, SCOPE, StoreError, _valid

TOTAL_REVIEW_SECONDS = 25
SHA = re.compile(r"[a-f0-9]{64}\Z")
ERROR = "reviewed local attempt unavailable or changed"
IDENTITY_KEYS = ("run_id", "graph", "run_instance", "expected_revision", "stage_id", "expected_attempt")
GRAPHS = frozenset(("short-v7","video-v8-topic","video-v8-reference","clip-v9"))
MAX_MANIFEST_FILES = base.LIMIT_FILES * 6


def _identity(args):
    if type(args) is not dict or set(args) != set(IDENTITY_KEYS):
        raise StoreError(ERROR)
    rid = _valid(args["run_id"], RUN)
    sid = _valid(args["stage_id"], IDENT)
    graph = args["graph"]
    instance = args["run_instance"]
    revision = args["expected_revision"]
    attempt = args["expected_attempt"]
    if (type(graph) is not str or graph not in GRAPHS
            or type(instance) is not str or INSTANCE.fullmatch(instance) is None
            or type(revision) is not int or not 1 <= revision <= MAX_REVISION
            or type(attempt) is not int or not 1 <= attempt <= base.LIMIT_ATTEMPTS):
        raise StoreError(ERROR)
    return dict(run_id=rid, graph=graph, run_instance=instance, expected_revision=revision,
                stage_id=sid, expected_attempt=attempt)


def _manifest(rows, rid, source):
    result = []
    for row in rows:
        role, name, digest, size = row["role"], row["name"], row["sha"], row["size"]
        if (row["run_id"] != rid or type(row["stage_id"]) is not str
                or IDENT.fullmatch(row["stage_id"]) is None
                or type(row["attempt"]) is not int or not 1<=row["attempt"]<=base.LIMIT_ATTEMPTS
                or type(role) is not str or IDENT.fullmatch(role) is None
                or not a.valid_artifact_name(name)
                or type(digest) is not str or SHA.fullmatch(digest) is None
                or type(size) is not int or not 0<size<=a.MAX_ARTIFACT_BYTES):
            raise StoreError(ERROR)
        result.append({"source":source,"stageId":row["stage_id"],"attempt":row["attempt"],
                       "role":role,"artifactName":name,"sha256":digest,"sizeBytes":size})
    result.sort(key=lambda r:(r["stageId"],r["attempt"],r["role"],r["artifactName"]))
    if len(result)>MAX_MANIFEST_FILES or len({(r["stageId"],r["attempt"],_artifact_name_identity(r["artifactName"])) for r in result})!=len(result):
        raise StoreError(ERROR)
    return result


class HumanReview(LocalWorkspace):
    """One explicit local human gate/review with an exact transaction fence."""

    def __init__(self, root, principal_provider):
        self._intent = None
        self._deadline = None
        super().__init__(root, principal_provider)
        self._current(human=True)

    @contextlib.contextmanager
    def _operation(self, *, intent=None):
        # The trusted host already serializes human actions; refuse accidental
        # overlapping use of the same wrapper/intent/deadline.
        if self._deadline is not None:
            raise StoreError(ERROR)
        self._deadline=time.monotonic()+TOTAL_REVIEW_SECONDS
        self._intent=intent
        try:
            yield
        finally:
            self._intent=None
            self._deadline=None

    def _check_deadline(self):
        if self._deadline is None:
            raise StoreError(ERROR)
        try:
            a._deadline_guard(self._deadline)
        except a.ArtifactError:
            raise StoreError("local review verification timed out") from None

    @contextlib.contextmanager
    def _db(self, write=False):
        # The actual LocalWorkspace opens its account-bound SQLite transaction
        # (BEGIN IMMEDIATE for writes), then we guard exact reviewed state
        # before its existing gate/review business logic can modify rows.
        with super()._db(write) as c:
            if write:
                if self._intent is None:
                    raise StoreError(ERROR)
                self._current(write=True,human=True)
                self._check_deadline()
                selected=self._describe(c,self._intent["identity"],verify=False)
                self._fence(selected,self._intent)
            yield c
            if self._deadline is not None:
                self._check_deadline()

    def _verify_scoped_file(self,rid,sid,attempt,name):
        self._check_deadline()
        if not a.valid_artifact_name(name):
            raise StoreError(ERROR)
        if sys.platform=="win32":
            from .windows_local_artifacts import ArtifactAPI,_scope,_verify
            # Reuse exact existing Windows scoped protected ACL/no-reparse and
            # locked read implementation, with this operation's single budget.
            try:
                folder=_scope(self._root,rid,sid,attempt,name)
                api=ArtifactAPI()
                return _verify(api,api.user_sid(),self._root,folder,name,self._deadline)
            except a.ArtifactError:
                raise
            except (StoreError,OSError,ValueError,TypeError,AttributeError,OverflowError):
                raise StoreError(ERROR) from None
        if not sys.platform.startswith("linux") or not a._supported():
            raise StoreError(ERROR)
        # Existing POSIX descriptor-relative no-follow hash primitives. Keep
        # the exact account/run/stage/attempt folder private and never expose
        # actual paths or file content. No mmap/ffmpeg/media execution.
        folder=self._folder(rid,sid,attempt)
        for directory in (folder.parent.parent,folder.parent,folder):
            _private(directory,True)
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
            self._check_deadline()
            return result
        finally:
            os.close(descriptor)

    def _verify_rows(self,rid,sid,attempt,rows):
        if (not rows or len(rows)>base.LIMIT_FILES
                or any(type(r["size"]) is not int or not 0<r["size"]<=a.MAX_ARTIFACT_BYTES for r in rows)
                or sum(r["size"] for r in rows)>base.LIMIT_BYTES
                or not _distinct_artifact_names(r["name"] for r in rows)):
            raise StoreError(ERROR)
        for row in rows:
            if (row["run_id"],row["stage_id"],row["attempt"])!=(rid,sid,attempt):
                raise StoreError(ERROR)
            observed=self._verify_scoped_file(rid,sid,attempt,row["name"])
            if observed!={"artifact_name":row["name"],"sha256":row["sha"],"size_bytes":row["size"]}:
                raise StoreError("local stage evidence changed")

    def _project(self,c,run,with_stages=False):
        result=super()._project(c,run,with_stages=with_stages)
        actions=[]
        p=self._current(human=True)
        # Only cheap local metadata candidate hints. No artifact hashing or
        # provider call during list/status; the native detail command verifies.
        if p.access=="full" and run["revision"]<MAX_REVISION:
            for row in self._stages(c,run):
                sid=row["id"]
                step=next(s for s in self._g[run["graph"]] if s["id"]==sid)
                if row["state"]=="awaiting_review":
                    actions.append({"stageId":sid,"expectedAttempt":row["attempt"],"kind":"review"})
                elif row["state"]=="assigned":
                    gate=self._required_gate(run,step)
                    if gate is None or c.execute(
                        "SELECT 1 FROM gates WHERE run_id=? AND stage_id=? AND attempt=? AND gate=?",
                        (run["id"],sid,row["attempt"],gate)).fetchone():
                        continue
                    try:
                        self._dependencies(c,run["id"],run,step,verify=False)
                    except StoreError:
                        continue
                    actions.append({"stageId":sid,"expectedAttempt":row["attempt"],"kind":"preclaim"})
        result["can_review"]=bool(actions)
        result["review_actions"]=actions
        return result

    def _describe(self,c,identity,*,verify):
        p=self._current(human=True)
        rid,sid=identity["run_id"],identity["stage_id"]
        run,step,row=self._stage(c,rid,sid)
        allowed_agents={agent.lower() for agent in self._w["manual_assignment_policy"]["agents"]}
        if (run["owner_id"]!=p.account_id or run["graph"]!=identity["graph"]
                or run["instance"]!=identity["run_instance"] or run["revision"]!=identity["expected_revision"]
                or row["attempt"]!=identity["expected_attempt"] or type(row["agent"]) is not str
                or row["agent"] not in allowed_agents):
            raise StoreError(ERROR)
        gate=self._required_gate(run,step)
        if gate is not None and (type(gate) is not str or gate not in self._w["gates"]):
            raise StoreError(ERROR)
        if row["state"]=="assigned" and gate is not None:
            kind="preclaim"
            review_gates=[]
        elif row["state"]=="awaiting_review":
            kind="review"
            review_gates=sorted(self._review_gates(run,step))
        else:
            raise StoreError(ERROR)
        # Metadata itself must always be well-formed and bound to the exact
        # graph/attempt. Missing dependency identities are not invented.
        dependencies=self._dependency_rows(c,rid,run,step)
        own=[] if kind=="preclaim" else c.execute(
            "SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=?",(rid,sid,row["attempt"])).fetchall()
        if any((r["stage_id"],r["attempt"])!=(sid,row["attempt"]) for r in own):
            raise StoreError(ERROR)
        manifest=_manifest(dependencies,rid,"dependency")+_manifest(own,rid,"submitted")
        if len(manifest)>MAX_MANIFEST_FILES or (kind=="review" and (not own or len(own)>base.LIMIT_FILES)):
            raise StoreError(ERROR)
        gate_approved=False
        gate_exists=False
        if gate is not None:
            gate_exists=c.execute(
                "SELECT 1 FROM gates WHERE run_id=? AND stage_id=? AND attempt=? AND gate=?",
                (rid,sid,row["attempt"],gate)).fetchone() is not None
            try:
                self._check_preclaim_gate(c,rid,run,step,row)
            except StoreError:
                pass
            else:
                gate_approved=True
        # SHA binds exact source revision, immutable run, assigned stage,
        # native account revision/process generation and reviewed metadata.
        # The actual approval path rehashes files under the transaction; the
        # SHA excludes a volatile "verified" flag to avoid duplicate hashing.
        payload={"schema":1,"scope":base.LOCAL_REVIEW_SCOPE,"kind":kind,"identity":identity,
                 "account":p.account_id,"account_revision":p.account_revision,
                 "session_generation":p.generation,"agent":row["agent"],"gate":gate,
                 "gate_exists":gate_exists,"gate_approved":gate_approved,
                 "required_review_gates":review_gates,"artifacts":manifest}
        digest=hashlib.sha256(json.dumps(payload,sort_keys=True,separators=(",",":"),allow_nan=False).encode()).hexdigest()
        integrity="not_checked"
        if verify:
            try:
                self._dependencies(c,rid,run,step)
                if kind=="review":
                    self._check_preclaim_gate(c,rid,run,step,row)
                    self._verify_draft_rows(run,step,own)
                    self._verify_rows(rid,sid,row["attempt"],own)
                integrity="verified"
            except (StoreError,a.ArtifactError,OSError):
                self._check_deadline()
                integrity="invalid"
        eligible=p.access=="full" and identity["expected_revision"]<MAX_REVISION
        structural_approve=(kind=="preclaim" and not gate_exists) or (kind=="review" and (gate is None or gate_approved))
        return {"scope":SCOPE,"mode":"local","runId":rid,"graph":run["graph"],
                "runInstance":run["instance"],"revision":run["revision"],"stageId":sid,"attempt":row["attempt"],
                "state":row["state"],"agent":row["agent"],"kind":kind,"reviewSha":digest,
                "requiredGate":gate,"requiredReviewGates":review_gates,"gateApproved":gate_approved,
                "manifestIntegrity":integrity,"artifacts":manifest,
                "canApprove":bool(eligible and structural_approve and (not verify or integrity=="verified")),
                "canReject":bool(eligible and kind=="review"),
                "approvalScope":base.LOCAL_REVIEW_SCOPE,"canonicalOwnerAuthorized":False,
                "cloudCompleted":False,"publicationAuthorized":False}

    def review_details(self, **args):
        identity=_identity(args)
        with self._operation():
            with self._db() as c:
                return self._describe(c,identity,verify=True)

    def _fence(self,selected,intent):
        if not hmac.compare_digest(selected["reviewSha"],intent["review_sha"]):
            raise StoreError(ERROR)
        op=intent["operation"]
        if op=="approve_gate":
            if selected["kind"]!="preclaim" or not selected["canApprove"] or selected["requiredGate"]!=intent["gate"]:
                raise StoreError(ERROR)
        elif op=="review_stage":
            if selected["kind"]!="review":
                raise StoreError(ERROR)
            if intent["decision"]=="approve":
                if not selected["canApprove"] or sorted(intent["confirmed_gates"])!=selected["requiredReviewGates"]:
                    raise StoreError(ERROR)
            elif not selected["canReject"] or intent["confirmed_gates"]:
                raise StoreError(ERROR)
        else:
            raise StoreError(ERROR)

    def _mutation(self,identity,review_sha,confirmed,operation,**extra):
        identity=_identity(identity)
        self._current(write=True,human=True)
        if confirmed is not True or type(review_sha) is not str or SHA.fullmatch(review_sha) is None:
            raise StoreError(ERROR)
        if identity["expected_revision"]>=MAX_REVISION:
            raise StoreError(ERROR)
        intent=dict(identity=identity,review_sha=review_sha,operation=operation,**extra)
        rid,sid,attempt=identity["run_id"],identity["stage_id"],identity["expected_attempt"]
        with self._operation(intent=intent):
            if operation=="approve_gate":
                result=super().approve_gate(rid,sid,extra["gate"],
                    "Local human confirmed exact reviewed metadata",expected_attempt=attempt)
                state="assigned"
            else:
                result=super().review(rid,sid,extra["decision"],extra["confirmed_gates"],expected_attempt=attempt)
                state=result["state"]
        return {"scope":SCOPE,"mode":"local","runId":rid,"graph":identity["graph"],
                "runInstance":identity["run_instance"],"revision":identity["expected_revision"]+1,
                "stageId":sid,"attempt":attempt,"state":state,"reviewSha":review_sha,
                "approvalScope":base.LOCAL_REVIEW_SCOPE,"canonicalOwnerAuthorized":False,
                "cloudCompleted":False,"publicationAuthorized":False,**({"gateApproved":True} if operation=="approve_gate" else {})}

    def approve_reviewed_gate(self, *, gate, review_sha, confirmed, **identity):
        if type(gate) is not str or not gate or len(gate)>64:
            raise StoreError(ERROR)
        return self._mutation(identity,review_sha,confirmed,"approve_gate",gate=gate)

    def review_stage(self, *, decision, confirmed_gates, review_sha, confirmed, **identity):
        if (type(decision) is not str or decision not in ("approve","reject")
                or type(confirmed_gates) is not list or len(confirmed_gates)>8
                or any(type(g) is not str or not g or len(g)>64 for g in confirmed_gates)
                or len(set(confirmed_gates))!=len(confirmed_gates)):
            raise StoreError(ERROR)
        return self._mutation(identity,review_sha,confirmed,"review_stage",
                              decision=decision,confirmed_gates=confirmed_gates)
