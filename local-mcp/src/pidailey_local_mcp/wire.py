"""Small fixed local protocol. No credentials, paths, or dynamic operations."""
from __future__ import annotations
import json
import re
import socket
import struct

ERROR = "local metadata unavailable"
VERSION = 1
LIMIT = 128 * 1024
FD = 3
RUN = re.compile(r"local-[a-z0-9][a-z0-9_-]{0,54}\Z")
GRAPHS = {
    "short-v7": ("01-reference", "02-voiceover", "03-production", "04-upload"),
    "video-v8-topic": ("01-research", "02-storyboard", "03-voiceover", "04-assembly", "05-render", "06-upload"),
    "video-v8-reference": ("01-reference", "02-voiceover", "03-production", "04-upload"),
    "clip-v9": ("01-autoclip", "02-upload"),
}
STATES = frozenset(("assigned", "claimed", "in_progress", "awaiting_review", "approved_local", "rejected_local"))
FIELDS = {
    "list_local_runs": frozenset(),
    "get_local_run": frozenset(("run_id",)),
    "get_local_stage": frozenset(("run_id", "stage_id")),
}

class Unavailable(Exception):
    def __init__(self):
        super().__init__(ERROR)

def _unique(pairs):
    out = {}
    for k, v in pairs:
        if k in out:
            raise Unavailable()
        out[k] = v
    return out

def _invalid(_):
    raise Unavailable()

def _read(sock, size):
    data = bytearray()
    while len(data) < size:
        b = sock.recv(size - len(data))
        if not b:
            raise EOFError()
        data.extend(b)
    return bytes(data)

def recv(sock):
    size = struct.unpack("!I", _read(sock, 4))[0]
    if not 0 < size <= LIMIT:
        raise Unavailable()
    try:
        value = json.loads(_read(sock, size).decode("utf-8"), object_pairs_hook=_unique,
                           parse_constant=_invalid)
    except (UnicodeError, ValueError, RecursionError):
        raise Unavailable() from None
    if type(value) is not dict:
        raise Unavailable()
    return value

def send(sock, value):
    data = json.dumps(value, ensure_ascii=True, allow_nan=False, separators=(",", ":")).encode()
    if not 0 < len(data) <= LIMIT:
        raise Unavailable()
    sock.sendall(struct.pack("!I", len(data)) + data)

def _keys(value, fields):
    return type(value) is dict and value.keys() == fields

def validate_args(op, args):
    if type(op) is not str or op not in FIELDS or not _keys(args, FIELDS[op]) or any(type(v) is not str for v in args.values()):
        raise Unavailable()
    if "run_id" in args and RUN.fullmatch(args["run_id"]) is None:
        raise Unavailable()
    if "stage_id" in args and not any(args["stage_id"] in v for v in GRAPHS.values()):
        raise Unavailable()

def _run_base(value):
    if (type(value["run_id"]) is not str or RUN.fullmatch(value["run_id"]) is None
        or type(value["graph"]) is not str or value["graph"] not in GRAPHS
        or value["mode"] != "local"):
        raise Unavailable()

def _stage(value, graph):
    if not _keys(value, {"stage_id", "state", "attempt", "progress"}):
        raise Unavailable()
    if (type(value["stage_id"]) is not str or value["stage_id"] not in GRAPHS[graph]
        or type(value["state"]) is not str or value["state"] not in STATES
        or type(value["attempt"]) is not int or not 1 <= value["attempt"] <= 8
        or type(value["progress"]) is not int or not 0 <= value["progress"] <= 100):
        raise Unavailable()

def validate_result(op, args, data):
    validate_args(op, args)
    if type(data) is not dict or data.get("scope") != "local_only":
        raise Unavailable()
    if op == "list_local_runs":
        if not _keys(data, {"scope", "runs"}) or type(data["runs"]) is not list or len(data["runs"]) > 100:
            raise Unavailable()
        seen = set()
        for row in data["runs"]:
            if not _keys(row, {"run_id", "graph", "mode"}):
                raise Unavailable()
            _run_base(row)
            if row["run_id"] in seen:
                raise Unavailable()
            seen.add(row["run_id"])
    elif op == "get_local_run":
        if not _keys(data, {"scope", "run_id", "graph", "mode", "stages"}):
            raise Unavailable()
        _run_base(data)
        if data["run_id"] != args["run_id"] or type(data["stages"]) is not list or len(data["stages"]) > len(GRAPHS[data["graph"]]):
            raise Unavailable()
        seen = set()
        for stage in data["stages"]:
            _stage(stage, data["graph"])
            if stage["stage_id"] in seen:
                raise Unavailable()
            seen.add(stage["stage_id"])
    else:
        if not _keys(data, {"scope", "run_id", "graph", "mode", "stage"}):
            raise Unavailable()
        _run_base(data)
        _stage(data["stage"], data["graph"])
        if data["run_id"] != args["run_id"] or data["stage"]["stage_id"] != args["stage_id"]:
            raise Unavailable()
    # The broker projects only known fields; invalid or extra fields are rejected.
    return data
