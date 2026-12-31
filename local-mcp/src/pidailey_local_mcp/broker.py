"""Native-owned broker adapter. Not a listener or standalone launcher.

Call inside the trusted native local service after verifying the session and
user approval of the MCP client. This module never determines an account from
an MCP request or establishes authentication. The supplied workspace must
revalidate its native principal on every public read.
"""
from __future__ import annotations
from .wire import GRAPHS, VERSION, Unavailable, recv, send, validate_args, validate_result

def _base(row):
    if type(row) is not dict or row.get("execution_mode") != "local":
        raise Unavailable()
    return {"run_id": row.get("run_id"), "graph": row.get("graph"), "mode": "local"}

def _stage(row):
    if type(row) is not dict:
        raise Unavailable()
    return {"stage_id": row.get("id"), **{k: row.get(k) for k in ("state", "attempt", "progress")}}

def read_workspace(workspace, op, args):
    """Fixed operation dispatch; only already-authorized Workspace API reads."""
    validate_args(op, args)
    if op == "list_local_runs":
        data = workspace.list_runs()
        if type(data) is not dict or data.get("scope") != "local_only" or type(data.get("runs")) is not list or len(data["runs"]) > 100:
            raise Unavailable()
        result = {"scope": "local_only", "runs": [_base(r) for r in data["runs"]]}
    else:
        data = workspace.status(args["run_id"])
        if type(data) is not dict or data.get("scope") != "local_only" or type(data.get("stages")) is not list or len(data["stages"]) > 6:
            raise Unavailable()
        base = _base(data)
        if type(base["graph"]) is not str or base["graph"] not in GRAPHS:
            raise Unavailable()
        stages = [_stage(r) for r in data["stages"]]
        run = {"scope": "local_only", **base, "stages": stages}
        validate_result("get_local_run", {"run_id": args["run_id"]}, run)
        if op == "get_local_run":
            result = run
        else:
            stage = next((r for r in stages if r["stage_id"] == args["stage_id"]), None)
            if stage is None:
                raise Unavailable()
            result = {"scope": "local_only", **base, "stage": stage}
    return validate_result(op, args, result)

def serve_workspace(sock, workspace):
    """Serve existing private connected socket; no socket creation or credentials.

    Each request re-enters workspace's trusted principal check. Workspace
    logout/revocation/mismatch produces no data; no reconnection or fallback.
    On malformed wire close immediately. All proper but denied reads return
    identical error, suppressing exception messages and tracebacks.
    """
    seq = 0
    try:
        while True:
            req = recv(sock)
            seq += 1
            if (req.keys() != {"v", "seq", "op", "args"}
                or type(req["v"]) is not int or req["v"] != VERSION
                or type(req["seq"]) is not int or req["seq"] != seq):
                raise Unavailable()
            validate_args(req["op"], req["args"])
            try:
                data = read_workspace(workspace, req["op"], req["args"])
            except Exception:
                send(sock, {"v": VERSION, "seq": seq, "ok": False})
            else:
                send(sock, {"v": VERSION, "seq": seq, "ok": True, "data": data})
    except (OSError, EOFError, ValueError, RecursionError, Unavailable):
        pass
    finally:
        sock.close()
