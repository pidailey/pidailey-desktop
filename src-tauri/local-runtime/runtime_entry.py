"""Fixed native-only process entrypoint for the local runtime.

Native Pidailey chooses workspace/Principal after authenticating the account.
The caller is a direct native process using private inherited pipes. This is
not a credential verifier, network service, user CLI, or same-UID malware
sandbox. Unsupported platform or input fails closed; never a Server fallback.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import stat
import sys

# Invoked as /absolute/python -I /verified/bundle/runtime_entry.py. Only the
# trusted script directory supplies imports; never the working directory.
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
from pidailey_mcp.local_runtime import LocalWorkspace, LocalRecoveryRequired, Principal, initialize_runtime, _principal
from pidailey_mcp.store import StoreError

MAX_REQUEST = 65536
MAX_RESPONSE = 2 * 1024 * 1024
ERROR = {"schema": 1, "ok": False, "error": "local_unavailable"}
RECOVERY_REQUIRED = {"schema": 1, "ok": False, "error": "local_recovery_required"}
PRINCIPAL_KEYS = frozenset(("account_id", "account_revision", "generation", "expires_at", "access", "agent_id"))
NATIVE_NAMES = frozenset(("pidailey", "pidailey-desktop"))

def native_pipe():
    """Check expected native process shape; trusted native host is the boundary."""
    if not getattr(sys.flags, "isolated", 0):
        return False
    if sys.platform == "win32":
        from pidailey_mcp.windows_local import native_parent_pipe
        return native_parent_pipe()
    if not sys.platform.startswith("linux"):
        return False
    try:
        parent = os.getppid()
        if parent <= 1 or not stat.S_ISFIFO(os.fstat(0).st_mode) or not stat.S_ISFIFO(os.fstat(1).st_mode):
            return False
        proc = Path("/proc") / str(parent)
        info = proc.stat()
        parent_path = Path(os.readlink(proc / "exe"))
        exe = (proc / "exe").stat()
        return (
            info.st_uid == os.getuid()
            and parent_path.name in NATIVE_NAMES
            and stat.S_ISREG(exe.st_mode)
            and not exe.st_mode & 0o022
            and os.getppid() == parent
        )
    except (OSError, ValueError):
        return False

def exact(value, required, optional=()):
    if type(value) is not dict or not set(required) <= set(value) <= set(required) | set(optional):
        raise StoreError("invalid native local request")
    return value

def unique_pairs(pairs):
    o = {}
    for key, val in pairs:
        if key in o:
            raise ValueError("duplicate key")
        o[key] = val
    return o

def _run(value):
    result = {
        "scope": "local_only", "mode": "local",
        "runId": value["run_id"], "graph": value["graph"], "title": value["title"],
        "status": value["state"], "runInstance": value["run_instance"],
        "revision": value["revision"], "canDelete": value["can_delete"],
        "createdAt": value["created_at"], "runType": value["run_type"],
        "cloudCompleted": False, "publicationAuthorized": False,
    }
    if "topic" in value:
        result["topic"] = value["topic"]
    if "reference_url" in value:
        result["referenceUrl"] = value["reference_url"]
    if "stages" in value:
        result["stages"] = value["stages"]
    if "review_actions" in value:
        result["canReview"] = value["can_review"]
        result["reviewActions"] = value["review_actions"]
    result["agentActions"] = [{"stageId": item["stage_id"], "agentId": item["agent_id"], "attempt": item["attempt"]}
                              for item in value.get("agent_actions", [])]
    result["retryActions"] = [{"stageId":item["stage_id"],"expectedAttempt":item["expected_attempt"]}
                              for item in value.get("retry_actions",[])]
    return result

def dispatch(value):
    exact(value, ("schema", "workspace", "principal", "operation", "args"))
    if type(value["schema"]) is not int or value["schema"] != 1 or type(value["workspace"]) is not str:
        raise StoreError("invalid native local request")
    identity = exact(value["principal"], PRINCIPAL_KEYS)
    # This entrypoint handles the human desktop account only; agent grants
    # must arrive through the independently verified typed native channel.
    if identity["agent_id"] is not None:
        raise StoreError("invalid native local request")
    principal = Principal(**identity)
    if sys.platform == "win32":
        from pidailey_mcp.windows_local import native_workspace_path, path_parts, _same_path
        supplied=value["workspace"]
        expected=native_workspace_path(principal.account_id)
        path_parts(supplied)
        if not _same_path(supplied,expected):
            raise StoreError("invalid native local workspace")
    provider = lambda: principal
    operation = value["operation"]
    args = value["args"]
    if type(operation) is not str:
        raise StoreError("invalid native local request")
    if operation == "initialize":
        exact(args, ())
        return initialize_runtime(value["workspace"], provider)
    if sys.platform == "win32" and operation == "list_runs":
        exact(args, ())
        from pidailey_mcp.windows_local import workspace_exists
        initial=_principal(provider,human=True)
        if not workspace_exists(Path(value["workspace"])):
            if _principal(provider,human=True)!=initial:
                raise StoreError("verified local session changed")
            return {"scope":"local_only","mode":"local","initialized":False,"runs":[]}
    # Explicit human review is a separate narrow operation, not an agent grant.
    if operation in ("review_details", "approve_gate", "review_stage"):
        from pidailey_mcp.human_review import HumanReview, IDENTITY_KEYS
        review=HumanReview(value["workspace"],provider)
        if operation=="review_details":
            exact(args,IDENTITY_KEYS)
            return review.review_details(**args)
        if operation=="approve_gate":
            exact(args,IDENTITY_KEYS+("gate","review_sha","confirmed"))
            return review.approve_reviewed_gate(**args)
        exact(args,IDENTITY_KEYS+("decision","confirmed_gates","review_sha","confirmed"))
        return review.review_stage(**args)
    # List/status add only bounded review-action hints from real account rows.
    # No expensive review hashing on these passive reads.
    if operation in ("list_runs","status"):
        from pidailey_mcp.human_review import HumanReview
        e=HumanReview(value["workspace"],provider)
    else:
        # Open only existing account workspace; no auto setup, no migration/fallback.
        e = LocalWorkspace(value["workspace"], provider)
    if operation == "list_definitions":
        exact(args, ())
        return e.list_definitions()
    if operation == "list_runs":
        exact(args, ())
        return {"scope": "local_only", "mode": "local", "initialized": True, "runs": [_run(v) for v in e.list_runs()["runs"]]}
    if operation == "status":
        exact(args, ("run_id",))
        return _run(e.status(args["run_id"]))
    if operation == "create":
        exact(args, ("run_id", "graph", "title", "agents", "run_type"), ("topic", "reference_url"))
        return _run(e.create(**args))
    if operation == "retry_rejected":
        exact(args, ("run_id","graph","run_instance","expected_revision","stage_id","expected_attempt","confirmed"))
        d=e.retry_rejected(**args)
        return {"scope":"local_only","mode":"local","runId":d["run_id"],"graph":d["graph"],
                "runInstance":d["run_instance"],"stageId":d["stage_id"],"attempt":d["attempt"],
                "revision":d["revision"],"status":"assigned","artifactsRetained":True}
    if operation == "delete":
        exact(args, ("run_id", "graph", "run_instance", "expected_revision"))
        d = e.delete(**args)
        return {"scope": "local_only", "mode": "local", "runId": d["run_id"],
                "graph": d["graph"], "runInstance": d["run_instance"], "revision": d["revision"],
                "status": "deleted", "artifactsRetained": True,
                "deletedAt": d["deleted_at"]}
    raise StoreError("unsupported native local operation")

def _emit(obj):
    data = json.dumps(obj, ensure_ascii=False, separators=(",", ":"), allow_nan=False).encode("utf-8") + b"\n"
    if len(data) > MAX_RESPONSE:
        data = json.dumps(ERROR, separators=(",", ":")).encode("utf-8") + b"\n"
    sys.stdout.buffer.write(data)
    sys.stdout.buffer.flush()

def main():
    if len(sys.argv) != 1 or not native_pipe():
        _emit(ERROR)
        return 1
    try:
        data = sys.stdin.buffer.read(MAX_REQUEST + 1)
        if not data or len(data) > MAX_REQUEST:
            raise StoreError("invalid native local request")
        request = json.loads(data.decode("utf-8"), object_pairs_hook=unique_pairs,
                             parse_constant=lambda _: (_ for _ in ()).throw(ValueError("constant")))
        result = dispatch(request)
        _emit({"schema": 1, "ok": True, "result": result})
        return 0
    except LocalRecoveryRequired:
        # A fixed indication only, no file names, credentials, account proof
        # or operation authority. No writable recovery route exists.
        _emit(RECOVERY_REQUIRED)
        return 1
    except (StoreError, OSError, ValueError, TypeError, KeyError, RecursionError, OverflowError):
        _emit(ERROR)
        return 1

if __name__ == "__main__":
    raise SystemExit(main())
