"""INACTIVE specification fixture for a future native LOCAL write terminal.

Not the desktop authentication boundary; no listener, process launcher, file
store, Server route, credential, or entrypoint registration. Only a future
trusted native host may establish the separate writable grant after explicit
consent. The current shipped read-only terminal remains unchanged. Tests
exercise an account-scoped disposable actual LocalWorkspace.
"""
from __future__ import annotations

from dataclasses import dataclass
import hmac
import json
import re
import secrets
import threading
import time

RUN = re.compile(r"local-[a-z0-9][a-z0-9_-]{0,54}\Z")
INSTANCE = re.compile(r"[0-9a-f]{32}\Z")
ACCOUNT = re.compile(r"[A-Za-z0-9_-]{22}\Z")
CHALLENGE = re.compile(r"[A-Za-z0-9_-]{32}\Z")
MAX_REVISION = 2**31-1
STAGES = {
    "short-v7": ("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-reference": ("01-reference","02-voiceover","03-production","04-upload"),
    "video-v8-topic": ("01-research","02-storyboard","03-voiceover","04-assembly","05-render","06-upload"),
    "clip-v9": ("01-autoclip","02-upload"),
}
TYPES = {
    "short-v7": ("original","reference"),
    "video-v8-reference": ("reference",),
    "video-v8-topic": ("original",),
    "clip-v9": ("reference",),
}
AGENTS = frozenset(("chatgpt","gemini","claude","muse"))
REFERENCE = re.compile(r"https://www\.youtube\.com/watch\?v=[A-Za-z0-9_-]{11}\Z")


class Denied(RuntimeError):
    """Only sanitized error text. No raw runtime exception or private fields."""


class Unconfirmed(RuntimeError):
    """Worker may have committed. Never auto-retry."""


def denied():
    return Denied("Local action unavailable. Reopen or review the current run.")


def uncertain():
    return Unconfirmed("Local action outcome not confirmed. Inspect the current run; do not retry automatically.")


def exact(value, fields):
    if type(value) is not dict or set(value) != set(fields):
        raise denied()


def matches(value, pattern):
    return type(value) is str and pattern.fullmatch(value) is not None


def integer(value, lo, hi):
    return type(value) is int and lo <= value <= hi


def text(value, maximum):
    return (type(value) is str and 0 < len(value) <= maximum and value.strip() == value
            and value.isprintable() and not any(c in value for c in ("\x1b","\x7f")))


@dataclass(frozen=True)
class Identity:
    account_id: str
    revision: int
    generation: int
    access: str
    status: str

    def eligible(self):
        return (matches(self.account_id, ACCOUNT) and integer(self.revision,1,2**53-1)
                and integer(self.generation,1,2**53-1)
                and self.access=="full" and self.status=="approved")


@dataclass(frozen=True)
class Pending:
    nonce: str
    deadline: float
    operation: str
    args_json: str
    phrase: str


def create_args(value):
    """Pure bounded exact input check, authoritative engine still validates."""
    exact(value, ("run_id","graph","title","agents","run_type","topic","reference_url"))
    rid,graph,kind=value["run_id"],value["graph"],value["run_type"]
    if (not matches(rid,RUN) or type(graph) is not str or graph not in STAGES
            or type(kind) is not str or kind not in TYPES[graph]
            or not text(value["title"],120)):
        raise denied()
    if kind=="original":
        if not text(value["topic"],400) or value["reference_url"] is not None:
            raise denied()
    elif value["topic"] is not None or not matches(value["reference_url"],REFERENCE):
        # Request the canonical public locator only in this terminal fixture;
        # do not fetch a URL or silently alter the input the user confirms.
        raise denied()
    agents=value["agents"]
    steps=STAGES[graph]
    if (type(agents) is not dict or set(agents)!=set(steps)
            or any(type(a) is not str or a not in AGENTS for a in agents.values())
            or (graph=="clip-v9" and agents["01-autoclip"]!="muse")
            or agents[steps[-1]]=="muse" or agents[steps[-1]]==agents[steps[-2]]):
        raise denied()
    return json.loads(json.dumps(value,ensure_ascii=True,separators=(",",":"),sort_keys=True))


def delete_args(rid, row):
    """Read from trusted account-local status, never accept identity from CLI."""
    if (not matches(rid,RUN) or type(row) is not dict
            or row.get("scope")!="local_only" or row.get("mode")!="local"
            or row.get("runId")!=rid or type(row.get("graph")) is not str
            or row["graph"] not in STAGES or not matches(row.get("runInstance"),INSTANCE)
            or not integer(row.get("revision"),1,MAX_REVISION-1)
            or row.get("canDelete") is not True
            or row.get("cloudCompleted") is not False or row.get("publicationAuthorized") is not False):
        raise denied()
    return dict(run_id=rid,graph=row["graph"],run_instance=row["runInstance"],expected_revision=row["revision"])


def receipt(operation,args,value):
    """Only bounded metadata. Uncertain if native acknowledged wrong data."""
    if (type(value) is not dict or value.get("scope")!="local_only" or value.get("mode")!="local"
            or value.get("runId")!=args["run_id"] or value.get("graph")!=args["graph"]
            or not matches(value.get("runInstance"),INSTANCE)
            or not integer(value.get("revision"),1,MAX_REVISION)):
        raise uncertain()
    if operation=="delete":
        if (value["runInstance"]!=args["run_instance"] or value["revision"]!=args["expected_revision"]+1
                or value.get("status")!="deleted" or value.get("artifactsRetained") is not True):
            raise uncertain()
        return {"op":"delete","run_id":value["runId"],"graph":value["graph"],"run_instance":value["runInstance"],
                "revision":value["revision"],"artifacts_retained":True,"scope":"local_only"}
    if (value.get("runType")!=args["run_type"] or value.get("cloudCompleted") is not False
            or value.get("publicationAuthorized") is not False or value["revision"]!=1):
        raise uncertain()
    return {"op":"create","run_id":value["runId"],"graph":value["graph"],"run_instance":value["runInstance"],
            "revision":value["revision"],"scope":"local_only","publication_authorized":False}


class WritableIntentFixture:
    """Native broker state-machine reference, not an actual authorization source.

    A future Rust host must bind this to the separately consented direct child's
    OS IPC grant and pass results exclusively from its own owner-scoped verified
    runtime transaction. No authority or account information accepted per request.
    The actual installed SDK does not reference this class.
    """
    def __init__(self, *, scope, native_confirmed, initial, fresh, status, create, delete, clock=time.monotonic):
        if scope!="local_write" or native_confirmed is not True or type(initial) is not Identity or not initial.eligible():
            raise denied()
        self.initial=initial
        self.fresh=fresh
        self.status=status
        self.create=create
        self.delete=delete
        self.clock=clock
        self.deadline=clock()+900
        self.pending=None
        self.closed=False
        self.lock=threading.Lock()
        self._check()

    def _check(self):
        try:
            found=self.fresh()
            if self.closed or self.clock()>=self.deadline or type(found) is not Identity or not found.eligible() or found!=self.initial:
                raise denied()
        except Exception:
            self.pending=None;self.closed=True
            raise denied() from None

    def _prepare(self,operation,args):
        self._check()
        now=self.clock()
        pending=Pending(secrets.token_urlsafe(24),min(now+45,self.deadline),operation,
                       json.dumps(args,sort_keys=True,separators=(",",":"),ensure_ascii=True),
                       f"{operation.upper()} {args['run_id']}")
        self.pending=pending
        return {"scope":"local_write","intent":operation,"details":json.loads(pending.args_json),
                "challenge":pending.nonce,"confirmation":pending.phrase,"expires_in":int(pending.deadline-now)}

    def request(self,op,args):
        with self.lock:
            self._check()
            if op=="cancel":
                exact(args,())
                self.pending=None
                return {"cancelled":True}
            if op=="prepare_create":
                self.pending=None
                return self._prepare("create",create_args(args))
            if op=="prepare_delete":
                self.pending=None
                exact(args,("run_id",))
                rid=args["run_id"]
                if not matches(rid,RUN):
                    raise denied()
                try:
                    row=self.status(rid)
                    frozen=delete_args(rid,row)
                except Exception:
                    raise denied() from None
                return self._prepare("delete",frozen)
            if op=="commit_intent":
                # Consume before ANY validation or callback. No retry, even
                # wrong confirmation, stale revision or ambiguous worker result.
                pending,self.pending=self.pending,None
                exact(args,("challenge","confirmation"))
                if (pending is None or self.clock()>=pending.deadline
                        or not matches(args["challenge"],CHALLENGE)
                        or type(args["confirmation"]) is not str or len(args["confirmation"])>80
                        or not hmac.compare_digest(args["challenge"],pending.nonce)
                        or not args["confirmation"].isascii()
                        or not hmac.compare_digest(args["confirmation"],pending.phrase)):
                    raise denied()
                frozen=json.loads(pending.args_json)
                self._check()
                # A real native provider MUST recheck initial identity and call
                # the exact runtime mutation under its existing bridge lock.
                # Worker enforces immutable owner, graph, run instance, CAS rev.
                try:
                    result=(self.create if pending.operation=="create" else self.delete)(self.initial,frozen)
                    checked=receipt(pending.operation,frozen,result)
                    self._check()
                except Exception:
                    self.closed=True
                    raise uncertain() from None
                return checked
            self.pending=None
            raise denied()


def confirm_interactive(plan, *, stdin, stdout, ask):
    """Terminal-side future receiver helper; no non-TTY mutation.

    The caller supplies a fixed authenticated native channel function. Do not
    log the one-use challenge or echo arbitrary response data. The native
    broker must still enforce matching scope and confirmation.
    """
    if not stdin.isatty() or not stdout.isatty():
        raise denied()
    exact(plan,("scope","intent","details","challenge","confirmation","expires_in"))
    if (plan["scope"]!="local_write" or plan["intent"] not in ("create","delete")
            or not matches(plan["challenge"],CHALLENGE)
            or not integer(plan["expires_in"],1,45)):
        raise denied()
    details=plan["details"]
    if plan["intent"]=="create":
        details=create_args(details)
    else:
        exact(details,("run_id","graph","run_instance","expected_revision"))
        if (not matches(details["run_id"],RUN) or type(details["graph"]) is not str or details["graph"] not in STAGES
                or not matches(details["run_instance"],INSTANCE) or not integer(details["expected_revision"],1,MAX_REVISION-1)):
            raise denied()
    expected=f"{plan['intent'].upper()} {details['run_id']}"
    if plan["confirmation"]!=expected:
        raise denied()
    # ASCII JSON avoids terminal escape/bidi injection. Show full exact
    # reviewed mutation details; never show challenge/account/credentials.
    stdout.write("Local-only action; no Server fallback.\n")
    stdout.write(json.dumps(details,ensure_ascii=True,indent=2,sort_keys=True)+"\n")
    if plan["intent"]=="delete":
        stdout.write("This tombstones the run and retains its artifact bytes.\n")
    stdout.write(f"Type {expected} to confirm, or anything else to cancel: ")
    stdout.flush()
    line=stdin.readline(82)
    if line!=expected+"\n" and line!=expected+"\r\n":
        ask("cancel",{})
        return None
    return ask("commit_intent",{"challenge":plan["challenge"],"confirmation":expected})
