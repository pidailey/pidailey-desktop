"""Authenticated-desktop local workflow lifecycle, schema v3 (POSIX and guarded Windows candidate).

Only a trusted native host supplies Principal; this is not a verifier for raw
WebView claims, session cookies, environment variables, or arbitrary CLI input.
Database and artifacts stay in an explicitly initialized private local workspace.
Legacy v2 workspaces are never migrated or assigned an inferred owner.
"""
from __future__ import annotations

import contextlib
import dataclasses
import datetime
import os
from pathlib import Path
import re
import secrets
import sqlite3
import stat
import sys
import time
from typing import Callable
from urllib.parse import parse_qs, urlsplit

from . import workflow_engine as base
from .artifacts import ArtifactError, verify_artifact, valid_artifact_name
from .store import IDENT, RUN, SCOPE, StoreError, _no_link, _root, _text, _valid

ACCOUNT = re.compile(r"[A-Za-z0-9_-]{22}\Z")
INSTANCE = re.compile(r"[a-f0-9]{32}\Z")
VIDEO_ID = re.compile(r"[A-Za-z0-9_-]{11}\Z")
DB = "pidailey-local-runtime.sqlite3"
DIRECTORY = "workflow-runs"
MAX_REVISION = 2**31 - 1
ACTIVE_STATES = frozenset(("claimed", "in_progress", "awaiting_review"))
STAGE_STATES = frozenset(("assigned", "claimed", "in_progress", "awaiting_review", "approved_local", "rejected_local"))
GRAPH_TYPES = {
    "short-v7": ("original", "reference"),
    "video-v8-topic": ("original",),
    "video-v8-reference": ("reference",),
    "clip-v9": ("reference",),
}

# Keep the exact recovered stage/artifact/gate/event schema and pinned definitions.
# Replace only the run identity fields and version, plus v3 binding/receipts.
_OLD_RUNS = "CREATE TABLE runs(id TEXT PRIMARY KEY,graph TEXT NOT NULL,title TEXT NOT NULL,definition_sha TEXT NOT NULL);"
assert base.SCHEMA.count(_OLD_RUNS) == 1
SCHEMA = base.SCHEMA.replace("PRAGMA user_version=2;", "PRAGMA user_version=3;", 1).replace(
    _OLD_RUNS,
    """CREATE TABLE runs(
        id TEXT PRIMARY KEY,
        graph TEXT NOT NULL,
        title TEXT NOT NULL,
        definition_sha TEXT NOT NULL,
        owner_id TEXT NOT NULL,
        instance TEXT NOT NULL UNIQUE,
        revision INTEGER NOT NULL CHECK(revision BETWEEN 0 AND 2147483647),
        run_type TEXT NOT NULL CHECK(run_type IN ('original','reference')),
        topic TEXT,
        reference_url TEXT,
        created_at INTEGER NOT NULL CHECK(created_at>0),
        deleted_at INTEGER,
        CHECK((run_type='original' AND topic IS NOT NULL AND reference_url IS NULL)
            OR (run_type='reference' AND topic IS NULL AND reference_url IS NOT NULL))
    );""",
) + """
CREATE TABLE workspace_binding(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    account_id TEXT NOT NULL,
    workspace_id TEXT NOT NULL
);
CREATE TABLE deletion_receipts(
    run_id TEXT PRIMARY KEY REFERENCES runs(id),
    owner_id TEXT NOT NULL,
    graph TEXT NOT NULL,
    instance TEXT NOT NULL,
    prior_revision INTEGER NOT NULL,
    revision INTEGER NOT NULL,
    deleted_at INTEGER NOT NULL CHECK(deleted_at>0),
    CHECK(revision=prior_revision+1)
);
CREATE TRIGGER binding_immutable BEFORE UPDATE ON workspace_binding
BEGIN SELECT RAISE(ABORT,'workspace binding is immutable'); END;
CREATE TRIGGER binding_no_delete BEFORE DELETE ON workspace_binding
BEGIN SELECT RAISE(ABORT,'workspace binding is immutable'); END;
CREATE TRIGGER run_identity_immutable
BEFORE UPDATE OF id,graph,title,definition_sha,owner_id,instance,run_type,topic,reference_url,created_at ON runs
BEGIN SELECT RAISE(ABORT,'local run identity is immutable'); END;
CREATE TRIGGER run_no_hard_delete BEFORE DELETE ON runs
BEGIN SELECT RAISE(ABORT,'local run identity is durable'); END;
CREATE TRIGGER run_no_resurrection BEFORE UPDATE ON runs WHEN OLD.deleted_at IS NOT NULL
BEGIN SELECT RAISE(ABORT,'local run is tombstoned'); END;
CREATE TRIGGER run_revision_step BEFORE UPDATE OF revision ON runs WHEN NEW.revision<>OLD.revision+1
BEGIN SELECT RAISE(ABORT,'local run revision must advance'); END;
CREATE TRIGGER receipt_immutable BEFORE UPDATE ON deletion_receipts
BEGIN SELECT RAISE(ABORT,'deletion receipt is immutable'); END;
CREATE TRIGGER receipt_no_delete BEFORE DELETE ON deletion_receipts
BEGIN SELECT RAISE(ABORT,'deletion receipt is durable'); END;
"""

@dataclasses.dataclass(frozen=True)
class Principal:
    """Trusted host's already-verified session projection, without any bearer."""
    account_id: str
    account_revision: int
    generation: int
    expires_at: int
    access: str
    agent_id: str | None = None


class LocalRecoveryRequired(StoreError):
    """A guarded selected database needs SQLite rollback; no recovery is attempted."""


def _positive(v):
    return type(v) is int and 0 < v <= 2**53 - 1


def _principal(provider: Callable[[], Principal | None], *, write=False, human=None):
    try:
        p = provider()
    except Exception:
        raise StoreError("verified local session unavailable") from None
    if (
        type(p) is not Principal
        or not isinstance(p.account_id, str)
        or ACCOUNT.fullmatch(p.account_id) is None
        or not _positive(p.account_revision)
        or not _positive(p.generation)
        or not _positive(p.expires_at)
        or p.expires_at <= int(time.time())
        or p.access not in ("full", "read_only")
        or (write and p.access != "full")
        or (p.agent_id is not None and (not isinstance(p.agent_id, str) or IDENT.fullmatch(p.agent_id) is None))
        or (human is True and p.agent_id is not None)
        or (human is False and p.agent_id is None)
    ):
        raise StoreError("verified local session unavailable")
    return p


def _absolute(root):
    if os.name not in ("posix", "nt"):
        raise StoreError("private local runtime unavailable on this platform")
    if os.name == "nt":
        from .windows_local import path_parts
        path_parts(str(root))
    try:
        p = Path(root)
    except (TypeError, ValueError):
        raise StoreError("private local workspace unavailable") from None
    if not p.is_absolute() or ".." in p.parts or any(ord(c) < 32 or ord(c) == 127 for c in str(p)):
        raise StoreError("private local workspace unavailable")
    return p


def _private(p, directory=False):
    if os.name == "nt":
        from .windows_local import guard_path
        with guard_path(p, directory=directory, private=True) as guard:
            guard.recheck()
        return p
    _no_link(p, directory)
    info = p.stat()
    if info.st_uid != os.getuid() or info.st_mode & 0o077:
        raise StoreError("private local workspace unavailable")
    return p


def _artifact_name_identity(name):
    # The Windows verifier canonicalizes NTFS aliases case-insensitively.
    # One actual file cannot satisfy multiple manifest roles through spelling.
    if not valid_artifact_name(name):
        raise StoreError("invalid local artifact identity")
    return name.lower() if sys.platform=="win32" else name


def _distinct_artifact_names(names):
    items=list(names)
    return len({_artifact_name_identity(n) for n in items})==len(items)


def _mkdir_local(path):
    if os.name == "nt":
        from .windows_local import create_private_child
        create_private_child(path)
    else:
        path.mkdir(mode=0o700)


def _safe_sidecars(root):
    # A SQLite journal is allowed only if it is an ordinary private file; never
    # allow symlink/reparse paths or hardlinks. Same-UID mutation is outside the
    # desktop-to-child trust boundary.
    for name in (DB + "-journal", DB + "-wal", DB + "-shm"):
        p = root / name
        try:
            p.lstat()
        except FileNotFoundError:
            continue
        _private(p)


def _utc(v):
    return datetime.datetime.fromtimestamp(v, datetime.timezone.utc).isoformat().replace("+00:00", "Z")


@contextlib.contextmanager
def _new_workspace(target):
    if os.name == "nt":
        from .windows_local import new_workspace_guard
        with new_workspace_guard(target) as guard:
            yield guard
        return
    for parent in target.parents:
        _no_link(parent, True)
    _private(target.parent, True)
    target.mkdir(mode=0o700, exist_ok=False)
    yield None


@contextlib.contextmanager
def _existing_workspace(target):
    if os.name == "nt":
        from .windows_local import workspace_guard
        with workspace_guard(target, DB) as guard:
            yield guard
        return
    _root(target)
    _private(target / DIRECTORY, True)
    _private(target / DB)
    yield None


def initialize_runtime(root, principal_provider):
    """Explicit one-time setup of a NEW account-specific native-derived path."""
    p = _principal(principal_provider, write=True, human=True)
    target = _absolute(root)
    try:
        with _new_workspace(target) as guard:
            if guard is not None:
                guard.api.make_private_directory(str(target / DIRECTORY),guard.user_sid)
                guard.open(str(target / DIRECTORY),directory=True,private=True,protected=True)
                guard.api.make_private_file(str(target / DB),guard.user_sid)
                guard.open(str(target / DB),directory=False,private=True,protected=True)
            else:
                (target / DIRECTORY).mkdir(mode=0o700, exist_ok=False)
                fd = os.open(target / DB, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600)
                os.close(fd)
            con = sqlite3.connect(target / DB, isolation_level=None)
            try:
                con.execute("PRAGMA journal_mode=DELETE")
                con.execute("PRAGMA foreign_keys=ON")
                con.execute("PRAGMA trusted_schema=OFF")
                con.executescript("BEGIN IMMEDIATE;\n" + SCHEMA)
                if _principal(principal_provider, write=True, human=True) != p:
                    raise StoreError("verified local session changed")
                workspace_id = secrets.token_hex(16)
                con.execute("INSERT INTO workspace_binding VALUES(1,?,?)", (p.account_id, workspace_id))
                if guard is not None:
                    guard.recheck()
                con.commit()
            except BaseException:
                if con.in_transaction:
                    con.rollback()
                raise
            finally:
                con.close()
            _private(target, True)
            _private(target / DB)
    except (OSError, sqlite3.Error):
        raise StoreError("local workspace setup failed; existing data was not migrated") from None
    return {"scope": SCOPE, "initialized": True, "execution_mode": "local", "cloud_completed": False}


def _canonical_reference(value):
    if type(value) is not str or not 1 <= len(value) <= 2048 or any(ord(c) < 33 or ord(c) == 127 for c in value):
        raise StoreError("valid YouTube reference required")
    try:
        u = urlsplit(value)
        if u.scheme != "https" or u.username is not None or u.password is not None or u.port is not None:
            raise StoreError("valid YouTube reference required")
        video_id = None
        if u.hostname == "youtu.be":
            video_id = u.path.strip("/")
        elif u.hostname in ("youtube.com", "www.youtube.com", "m.youtube.com"):
            if u.path == "/watch":
                values = parse_qs(u.query, keep_blank_values=True, max_num_fields=64).get("v", [])
                if len(values) == 1:
                    video_id = values[0]
            else:
                m = re.fullmatch(r"/(?:shorts|live)/([^/]+)/?", u.path)
                if m:
                    video_id = m.group(1)
        if not isinstance(video_id, str) or VIDEO_ID.fullmatch(video_id) is None:
            raise StoreError("valid YouTube reference required")
        # Store only canonical public locator; never fetch it or retain tracking parameters.
        return "https://www.youtube.com/watch?v=" + video_id
    except (ValueError, UnicodeError):
        raise StoreError("valid YouTube reference required") from None


class LocalWorkspace(base.Engine):
    """Account-bound, private v3 engine using exact existing graph semantics."""
    def __init__(self, root, principal_provider):
        self._provider = principal_provider
        self._principal = _principal(principal_provider)
        self._root = _absolute(root)
        if os.name == "posix":
            self._root = _root(self._root)
            _private(self._root / DIRECTORY, True)
        self._w, self._c, self._g = base.definitions()
        self._workspace_id = None
        with self._db():
            pass

    def _current(self, write=False, human=None):
        p = _principal(self._provider, write=write, human=human)
        if p != self._principal:
            raise StoreError("verified local session changed")
        return p

    @contextlib.contextmanager
    def _db(self, write=False):
        p = self._current(write=write)
        con = None
        try:
            with _existing_workspace(self._root) as guard:
                db = self._root / DB
                _safe_sidecars(self._root)
                con = sqlite3.connect(db.as_uri() + ("?mode=rw" if write else "?mode=ro"), uri=True, timeout=5, isolation_level=None)
                try:
                    con.row_factory = sqlite3.Row
                    con.execute("PRAGMA foreign_keys=ON")
                    con.execute("PRAGMA trusted_schema=OFF")
                    con.execute("PRAGMA busy_timeout=5000")
                    if con.execute("PRAGMA user_version").fetchone()[0] != 3:
                        raise StoreError("unsupported local workspace; no automatic migration")
                    # Preserve the known rollback-journal mode; refuse unknown
                    # copied database formats (no automatic journal migration).
                    if con.execute("PRAGMA journal_mode").fetchone()[0].lower()!="delete":
                        raise StoreError("unsupported local workspace journal")
                    con.execute("BEGIN IMMEDIATE" if write else "BEGIN")
                    binding = con.execute("SELECT account_id,workspace_id FROM workspace_binding WHERE singleton=1").fetchone()
                    if (
                        binding is None
                        or binding["account_id"] != p.account_id
                        or not isinstance(binding["workspace_id"], str)
                        or INSTANCE.fullmatch(binding["workspace_id"]) is None
                        or self._workspace_id not in (None, binding["workspace_id"])
                    ):
                        raise StoreError("private local workspace unavailable")
                    self._workspace_id = binding["workspace_id"]
                    yield con
                    self._current(write=write)
                    if guard is not None:
                        guard.recheck()
                    con.commit()
                except BaseException:
                    if con.in_transaction:
                        con.rollback()
                    raise
                finally:
                    con.close()
        except (StoreError, KeyboardInterrupt):
            raise
        except sqlite3.Error as exc:
            # SQLITE_READONLY_ROLLBACK is SQLite's precise extended error for
            # a readonly connection encountering a hot rollback journal.
            # Do NOT retry rw, delete the journal, ignore it, or infer binding.
            # The native-selected path was guarded above, but DB ownership
            # remains unproved until SQLite can safely expose its binding.
            if not write and getattr(exc,"sqlite_errorcode",None)==getattr(sqlite3,"SQLITE_READONLY_ROLLBACK",776):
                self._current()
                raise LocalRecoveryRequired("selected local database requires recovery") from None
            raise StoreError("local record conflict or workspace unavailable") from None
        except (OSError, ArtifactError):
            raise StoreError("local record conflict or workspace unavailable") from None

    def _run(self, c, rid):
        row = c.execute("SELECT * FROM runs WHERE id=? AND owner_id=? AND deleted_at IS NULL", (rid, self._principal.account_id)).fetchone()
        if row is None or row["graph"] not in self._g or row["definition_sha"] != base.PINNED["workflow.json"]:
            raise StoreError("local workflow unavailable")
        return row

    def _event(self, c, rid, sid, attempt, kind):
        # Exact base event is transactional with one monotonically increasing
        # revision per observable mutation; claims that are idempotent emit no event.
        super()._event(c, rid, sid, attempt, kind)
        result = c.execute(
            "UPDATE runs SET revision=revision+1 WHERE id=? AND owner_id=? AND deleted_at IS NULL AND revision<?",
            (rid, self._principal.account_id, MAX_REVISION),
        )
        if result.rowcount != 1:
            raise StoreError("local workflow revision conflict")

    def _folder(self, rid, sid, attempt):
        folder = super()._folder(rid, sid, attempt)
        if os.name == "nt":
            from .windows_local import guard_path
            # No arbitrary path from agent. All components are derived from
            # the currently verified account/run/stage/attempt records.
            for item in (folder.parent.parent, folder.parent, folder):
                with guard_path(item,directory=True,private=True,protected=True) as guard:
                    guard.recheck()
        return folder

    def _verify_local_artifact(self, rid, sid, attempt, name):
        if os.name == "nt":
            from .windows_local_artifacts import verify_scoped_artifact
            return verify_scoped_artifact(self._root, rid, sid, attempt, name)
        return verify_artifact(self._folder(rid,sid,attempt),name)

    def _verify_rows(self, rid, sid, attempt, rows):
        if os.name != "nt":
            return super()._verify_rows(rid,sid,attempt,rows)
        if not rows or not _distinct_artifact_names(r["name"] for r in rows):
            raise StoreError("local stage evidence missing or ambiguous")
        for r in rows:
            if r["run_id"]!=rid or r["stage_id"]!=sid or r["attempt"]!=attempt:
                raise StoreError("local stage evidence identity changed")
            observed=self._verify_local_artifact(rid,sid,attempt,r["name"])
            if observed!={"artifact_name":r["name"],"sha256":r["sha"],"size_bytes":r["size"]}:
                raise StoreError("local stage evidence changed")

    def _stages(self, c, run):
        rows = c.execute("SELECT id,agent,state,attempt,progress FROM stages WHERE run_id=? ORDER BY id", (run["id"],)).fetchall()
        expected = {s["id"] for s in self._g[run["graph"]]}
        if {r["id"] for r in rows} != expected or len(rows) != len(expected) or any(r["state"] not in STAGE_STATES for r in rows):
            raise StoreError("local workflow unavailable")
        return [dict(r) for r in rows]

    def _project(self, c, run, with_stages=False):
        stages = self._stages(c, run)
        active = any(s["state"] in ACTIVE_STATES for s in stages)
        terminal = all(s["state"] == "approved_local" for s in stages)
        result = {
            "scope": SCOPE, "execution_mode": "local", "run_id": run["id"],
            "graph": run["graph"], "title": run["title"], "run_instance": run["instance"],
            "revision": run["revision"], "created_at": _utc(run["created_at"]),
            "run_type": run["run_type"], "state": "local_review_complete" if terminal else "local_pending",
            "can_delete": self._principal.access == "full" and self._principal.agent_id is None and not active,
            "cloud_completed": False, "publication_authorized": False,
            "approval_scope": base.LOCAL_REVIEW_SCOPE, "canonical_owner_authorized": False,
        }
        if run["topic"] is not None:
            result["topic"] = run["topic"]
        if run["reference_url"] is not None:
            result["reference_url"] = run["reference_url"]
        if with_stages:
            result["stages"] = stages
        # Assignment eligibility only, not a paired-agent grant. Candidate
        # Windows and Linux scoped workers know exact owner/stage metadata;
        # external transport activation is separately gated by native broker.
        result["agent_actions"] = []
        if (sys.platform.startswith("linux") or sys.platform=="win32") and self._principal.access == "full" and self._principal.agent_id is None:
            allowed = {name.lower() for name in self._w["manual_assignment_policy"]["agents"]}
            result["agent_actions"] = [
                {"stage_id": s["id"], "agent_id": s["agent"], "attempt": s["attempt"]}
                for s in stages
                if s["state"] in ("assigned","claimed","in_progress")
                and s["agent"] in allowed and type(s["attempt"]) is int
                and 1 <= s["attempt"] <= base.LIMIT_ATTEMPTS
            ]
        result["retry_actions"] = []
        if (sys.platform.startswith("linux") or sys.platform=="win32") and self._principal.access=="full" and self._principal.agent_id is None and run["revision"]<MAX_REVISION:
            result["retry_actions"] = [{"stage_id":s["id"],"expected_attempt":s["attempt"]}
                        for s in stages if s["state"]=="rejected_local" and type(s["attempt"]) is int
                        and 1<=s["attempt"]<base.LIMIT_ATTEMPTS]
        return result

    def list_definitions(self):
        self._current(human=True)
        out = base.list_definitions()
        for graph in out["native"]:
            graph["run_types"] = list(GRAPH_TYPES[graph["id"]])
            graph["local_available"] = True
        for graph in out["other_frameworks"]:
            graph["local_available"] = False
        return out

    def create(self, run_id, graph, title, agents, *, run_type, topic=None, reference_url=None):
        p = self._current(write=True, human=True)
        rid = _valid(run_id, RUN)
        title = _text(title, 120)
        if type(graph) is not str or graph not in self._g or run_type not in GRAPH_TYPES.get(graph, ()):
            raise StoreError("local graph/type unavailable")
        if run_type == "original":
            topic = _text(topic, 400)
            if reference_url is not None:
                raise StoreError("local intake mismatch")
        else:
            if topic is not None:
                raise StoreError("local intake mismatch")
            reference_url = _canonical_reference(reference_url)
        steps = self._g[graph]
        allowed = {a.lower() for a in self._w["manual_assignment_policy"]["agents"]}
        if not isinstance(agents, dict) or set(agents) != {s["id"] for s in steps} or any(type(a) is not str or a not in allowed for a in agents.values()):
            raise StoreError("explicit local agent assignments required")
        if graph == "clip-v9" and agents["01-autoclip"] != "muse":
            raise StoreError("clip requires Muse")
        if agents[steps[-1]["id"]] == "muse" or agents[steps[-1]["id"]] == agents[steps[-2]["id"]]:
            raise StoreError("independent final reviewer required")

        created = []
        try:
            with self._db(True) as c:
                if c.execute("SELECT COUNT(*) FROM runs WHERE deleted_at IS NULL").fetchone()[0] >= base.LIMIT_RUNS:
                    raise StoreError("local workflow run limit reached")
                # Never reuse a tombstoned ID. Uncertain crash-orphan folder also
                # refuses the operation; no recursive cleanup or inferred ownership.
                if c.execute("SELECT 1 FROM runs WHERE id=?", (rid,)).fetchone():
                    raise StoreError("local workflow ID unavailable")
                instance = secrets.token_hex(16)
                c.execute(
                    """INSERT INTO runs(id,graph,title,definition_sha,owner_id,instance,revision,
                       run_type,topic,reference_url,created_at,deleted_at)
                       VALUES(?,?,?,?,?,?,0,?,?,?,?,NULL)""",
                    (rid, graph, title, base.PINNED["workflow.json"], p.account_id, instance,
                     run_type, topic, reference_url, int(time.time())),
                )
                directory = _private(self._root / DIRECTORY, True) / rid
                _mkdir_local(directory)
                created.append(directory)
                for step in steps:
                    sid = step["id"]
                    c.execute("INSERT INTO stages(run_id,id,agent,state) VALUES(?,?,?,'assigned')", (rid, sid, agents[sid]))
                    stage = directory / sid
                    _mkdir_local(stage)
                    created.append(stage)
                    attempt = stage / "attempt-1"
                    _mkdir_local(attempt)
                    created.append(attempt)
                self._event(c, rid, None, None, "created_local")
                result = self._project(c, self._run(c, rid), with_stages=True)
        except BaseException:
            # Windows candidate preserves partial directories after any failure;
            # no unverified cross-platform cleanup, recursive deletion or reuse.
            if os.name == "nt":
                raise
            # Remove only known newly-created, still-empty directories. Preserve
            # unknown or nonempty bytes; never recursively remove artifacts.
            # A commit error or interruption may be ambiguous. Never remove
            # even empty directories until a separate read confirms no durable
            # run row exists. Uncertain state remains preserved for review.
            absent = False
            check = None
            try:
                db = _private(self._root / DB)
                check = sqlite3.connect(db.as_uri() + "?mode=ro", uri=True, timeout=3)
                check.execute("PRAGMA trusted_schema=OFF")
                binding = check.execute("SELECT account_id,workspace_id FROM workspace_binding WHERE singleton=1").fetchone()
                absent = (binding == (p.account_id,self._workspace_id)
                          and check.execute("SELECT 1 FROM runs WHERE id=?", (rid,)).fetchone() is None)
            except (OSError, sqlite3.Error, StoreError):
                pass
            finally:
                if check is not None:
                    check.close()
            if absent:
                for item in reversed(created):
                    try:
                        _private(item, True)
                        item.rmdir()
                    except (OSError, StoreError):
                        pass
            raise
        return result

    def list_runs(self):
        self._current(human=True)
        with self._db() as c:
            rows = c.execute(
                "SELECT id FROM runs WHERE owner_id=? AND deleted_at IS NULL ORDER BY created_at DESC,id LIMIT ?",
                (self._principal.account_id, base.LIMIT_RUNS),
            ).fetchall()
            return {"scope": SCOPE, "execution_mode": "local", "cloud_completed": False,
                    "runs": [self._project(c, self._run(c, r["id"])) for r in rows]}

    def status(self, run_id):
        self._current(human=True)
        rid = _valid(run_id, RUN)
        with self._db() as c:
            return self._project(c, self._run(c, rid), with_stages=True)

    get_run = status

    def delete(self, run_id, graph, run_instance, expected_revision):
        """Atomic, owner-only durable tombstone; local artifact bytes are retained."""
        p = self._current(write=True, human=True)
        rid = _valid(run_id, RUN)
        if type(graph) is not str or graph not in self._g or not isinstance(run_instance, str) or INSTANCE.fullmatch(run_instance) is None or not _positive(expected_revision) or expected_revision >= MAX_REVISION:
            raise StoreError("exact local deletion identity required")
        with self._db(True) as c:
            existing = c.execute(
                "SELECT * FROM deletion_receipts WHERE run_id=? AND owner_id=? AND graph=? AND instance=? AND prior_revision=?",
                (rid, p.account_id, graph, run_instance, expected_revision),
            ).fetchone()
            if existing is not None:
                # Idempotent replay of the exact successful reviewed deletion;
                # different graph/instance/revision or foreign account fails closed.
                tombstone = c.execute(
                    "SELECT 1 FROM runs WHERE id=? AND owner_id=? AND graph=? AND instance=? AND revision=? AND deleted_at=?",
                    (rid, p.account_id, graph, run_instance, existing["revision"], existing["deleted_at"]),
                ).fetchone()
                if tombstone is None:
                    raise StoreError("local deletion receipt unavailable")
                return self._deletion_result(existing)
            run = self._run(c, rid)
            if run["graph"] != graph or run["instance"] != run_instance or run["revision"] != expected_revision:
                raise StoreError("local workflow changed; review current state")
            if any(s["state"] in ACTIVE_STATES for s in self._stages(c, run)):
                raise StoreError("active local workflow cannot be deleted")
            self._event(c, rid, None, None, "deleted_local")
            deleted_at = int(time.time())
            # Revision advances in _event under the same write lock. Tombstone
            # update is CAS against exact owner, graph, instance, current revision.
            new_revision = expected_revision + 1
            updated = c.execute(
                "UPDATE runs SET deleted_at=? WHERE id=? AND owner_id=? AND graph=? AND instance=? AND revision=? AND deleted_at IS NULL",
                (deleted_at, rid, p.account_id, graph, run_instance, new_revision),
            )
            if updated.rowcount != 1:
                raise StoreError("local workflow deletion conflict")
            c.execute("INSERT INTO deletion_receipts VALUES(?,?,?,?,?,?,?)",
                      (rid, p.account_id, graph, run_instance, expected_revision, new_revision, deleted_at))
            receipt = c.execute("SELECT * FROM deletion_receipts WHERE run_id=?", (rid,)).fetchone()
            return self._deletion_result(receipt)

    @staticmethod
    def _deletion_result(row):
        return {"scope": SCOPE, "execution_mode": "local", "run_id": row["run_id"],
                "graph": row["graph"], "run_instance": row["instance"], "revision": row["revision"],
                "state": "deleted", "deleted_at": _utc(row["deleted_at"]),
                "artifacts_retained": True, "cloud_completed": False, "publication_authorized": False}

    def approve_gate(self, run_id, stage_id, gate, evidence, *, expected_attempt=None):
        self._current(write=True, human=True)
        if not _positive(expected_attempt):
            raise StoreError("exact reviewed local attempt required")
        return super().approve_gate(run_id, stage_id, gate, evidence, expected_attempt=expected_attempt)

    def review(self, run_id, stage_id, decision, confirmed_gates=(), *, expected_attempt=None):
        self._current(write=True, human=True)
        if not _positive(expected_attempt):
            raise StoreError("exact reviewed local attempt required")
        return super().review(run_id, stage_id, decision, confirmed_gates, expected_attempt=expected_attempt)

    def retry_rejected(self, run_id, stage_id, *, graph=None, run_instance=None,
                       expected_revision=None, expected_attempt=None, confirmed=False):
        """Explicit owner retry; never adopt an orphan or discard old evidence.

        Linux descriptor fsync or Windows checked NTFS write-through rename
        prepares filesystem state before SQLite commit. If interrupted,
        a new directory may remain unreferenced: later retry refuses to adopt
        it, and never removes it. Same-UID external mutation is out of scope.
        """
        from . import artifacts as a
        self._current(write=True, human=True)
        rid, sid = _valid(run_id, RUN), _valid(stage_id, IDENT)
        linux = sys.platform.startswith("linux") and a._supported() and os.mkdir in os.supports_dir_fd
        windows = sys.platform == "win32"
        if (not (linux or windows)
                or confirmed is not True or type(graph) is not str or graph not in self._g
                or type(run_instance) is not str or INSTANCE.fullmatch(run_instance) is None
                or type(expected_revision) is not int or not 1 <= expected_revision < MAX_REVISION
                or type(expected_attempt) is not int or not 1 <= expected_attempt < base.LIMIT_ATTEMPTS):
            raise StoreError("reviewed local retry unavailable")
        def private_identity(fd):
            info = os.fstat(fd)
            if info.st_uid != os.getuid() or info.st_mode & 0o077:
                raise StoreError("reviewed local retry unavailable")
            return a._directory_identity(info)
        flags = (os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | getattr(os, "O_CLOEXEC", 0)) if linux else 0
        # Hold directory descriptors through commit, not just until the SQL
        # update. No recursive cleanup if commit result is uncertain.
        with contextlib.ExitStack() as close:
            with self._db(True) as c:
                self._current(write=True, human=True)
                run, step, row = self._stage(c, rid, sid)
                if (run["graph"] != graph or run["instance"] != run_instance
                        or run["revision"] != expected_revision
                        or row["state"] != "rejected_local" or row["attempt"] != expected_attempt
                        or c.execute("PRAGMA synchronous").fetchone()[0] < 2):
                    raise StoreError("reviewed local retry unavailable")
                # An existing downstream active or reviewed stage should not be
                # possible under the graph's dependency gates. Refuse rather
                # than reset other stages if records have unexpected state.
                stages = self._stages(c, run)
                after = False
                for stage in self._g[graph]:
                    if stage["id"] == sid:
                        after = True
                        continue
                    if after and next(r for r in stages if r["id"] == stage["id"])["state"] != "assigned":
                        raise StoreError("reviewed local retry unavailable")
                old = self._folder(rid, sid, expected_attempt)
                for directory in (self._root / DIRECTORY, old.parent.parent, old.parent, old):
                    _private(directory, True)
                new_attempt = expected_attempt + 1
                # Never adopt future database evidence.
                for table in ("artifacts", "gates", "events"):
                    if c.execute(f"SELECT 1 FROM {table} WHERE run_id=? AND stage_id=? AND attempt>=? LIMIT 1",
                                 (rid,sid,new_attempt)).fetchone() is not None:
                        raise StoreError("reviewed local retry unavailable")
                if windows:
                    from .windows_local import prepare_retry_directory
                    guard=close.enter_context(prepare_retry_directory(old,new_attempt))
                    guard.recheck()
                else:
                    parent = a._open_directory(old.parent)
                    close.callback(os.close, parent)
                    parent_id = private_identity(parent)
                    old_fd = os.open(old.name, flags, dir_fd=parent)
                    close.callback(os.close, old_fd)
                    old_id = private_identity(old_fd)
                    new_name = f"attempt-{new_attempt}"
                    os.mkdir(new_name, mode=0o700, dir_fd=parent)
                    new_fd = os.open(new_name, flags, dir_fd=parent)
                    close.callback(os.close,new_fd)
                    new_id = private_identity(new_fd)
                    if os.listdir(new_fd):
                        raise StoreError("reviewed local retry unavailable")
                    # Persist the new empty directory and its parent name before
                    # writing SQLite state. Filesystem failures preserve the
                    # rejected stage and any unreferenced directory for review.
                    os.fsync(new_fd)
                    os.fsync(parent)
                    recheck = a._open_directory(old.parent)
                    close.callback(os.close,recheck)
                    if (private_identity(recheck) != parent_id
                            or a._directory_identity(os.stat(old.name,dir_fd=recheck,follow_symlinks=False)) != old_id
                            or a._directory_identity(os.stat(new_name,dir_fd=recheck,follow_symlinks=False)) != new_id):
                        raise StoreError("reviewed local retry unavailable")
                updated = c.execute(
                    "UPDATE stages SET state='assigned',attempt=?,progress=0 WHERE run_id=? AND id=? AND state='rejected_local' AND attempt=?",
                    (new_attempt,rid,sid,expected_attempt))
                if updated.rowcount != 1:
                    raise StoreError("reviewed local retry unavailable")
                self._event(c,rid,sid,new_attempt,"retry_local")
                if self._run(c,rid)["revision"] != expected_revision+1:
                    raise StoreError("reviewed local retry unavailable")
                if windows:
                    guard.recheck()
                result = {"scope":SCOPE,"execution_mode":"local","run_id":rid,"graph":graph,
                          "run_instance":run_instance,"stage_id":sid,"attempt":new_attempt,
                          "revision":expected_revision+1,"state":"assigned","artifacts_retained":True,
                          "cloud_completed":False,"publication_authorized":False}
        return result

    def events(self, run_id, after=0):
        self._current(human=True)
        return super().events(run_id, after)

    def agent(self, agent_id=None):
        p = self._current(human=False)
        if agent_id is not None and agent_id != p.agent_id:
            raise StoreError("local agent unavailable")
        return _VerifiedAgent(self, p.agent_id)


class _VerifiedAgent(base.ManualAgent):
    # The recovered agent list did not know about tombstones. Override only its
    # list projection and reuse existing per-stage graph/manifest gates.
    def _projection(self, c, run, step, row):
        result = super()._projection(c, run, step, row)
        result["graph"] = run["graph"]
        result["run_instance"] = run["instance"]
        result["revision"] = run["revision"]
        # Intake is only exposed to the verified first assigned stage. Later
        # stages receive approved dependency manifests, not raw intake links.
        if step["id"] == self._e._g[run["graph"]][0]["id"]:
            result["intake"] = {"run_type": run["run_type"]}
            if run["topic"] is not None:
                result["intake"]["topic"] = run["topic"]
            if run["reference_url"] is not None:
                result["intake"]["reference_url"] = run["reference_url"]
        return result

    def submit(self, run_id, stage_id, role_files, *, expected_attempt=None,
               expected_graph=None, expected_run_instance=None):
        # Preserve previous Linux trusted API when no extra exact guard supplied.
        # Windows new verifier requires immutable graph/instance/exact attempt
        # reviewed in this same account-bound native channel.
        if os.name != "nt" and expected_attempt is None and expected_graph is None and expected_run_instance is None:
            return super().submit(run_id,stage_id,role_files)
        e=self._e
        p=e._current(write=True,human=False)
        if p.agent_id!=self._agent:
            raise StoreError("local agent unavailable")
        rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        if (type(expected_attempt) is not int or not 1<=expected_attempt<=base.LIMIT_ATTEMPTS
            or type(expected_graph) is not str or expected_graph not in e._g
            or not isinstance(expected_run_instance,str) or INSTANCE.fullmatch(expected_run_instance) is None):
            raise StoreError("exact local artifact attempt required")
        with e._db(True) as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if (run["graph"]!=expected_graph or run["instance"]!=expected_run_instance
                or row["attempt"]!=expected_attempt or row["state"] not in ("claimed","in_progress")):
                raise StoreError("local stage submission unavailable")
            e._dependencies(c,rid,run,step)
            e._check_preclaim_gate(c,rid,run,step,row)
            if not isinstance(role_files,dict) or set(role_files)!=set(step.get("produces",[])):
                raise StoreError("all exact artifact roles required")
            pairs=[("report",step["report"]),*e._draft_requirements(run,step).items()]
            if step["id"]==e._g[run["graph"]][-1]["id"]:
                pairs.append(("review_metadata","upload-metadata.json"))
            for role,names in role_files.items():
                if not isinstance(names,list) or not 1<=len(names)<=base.LIMIT_FILES or any(not valid_artifact_name(n) for n in names):
                    raise StoreError("invalid stage artifact list")
                pairs.extend((role,n) for n in names)
            if len(pairs)>base.LIMIT_FILES or not _distinct_artifact_names(n for _,n in pairs):
                raise StoreError("stage file limit or duplicate artifact")
            total=0
            for role,name in pairs:
                m=e._verify_local_artifact(rid,sid,row["attempt"],name)
                total+=m["size_bytes"]
                if total>base.LIMIT_BYTES:
                    raise StoreError("local stage artifact size limit")
                c.execute("INSERT INTO artifacts VALUES(?,?,?,?,?,?,?)",
                          (rid,sid,row["attempt"],role,name,m["sha256"],m["size_bytes"]))
            # Keep same write-lock/CAS tied to immutable account/run and exact attempt.
            changed=c.execute("""UPDATE stages SET state='awaiting_review' WHERE run_id=? AND id=?
                                AND attempt=? AND agent=? AND state IN ('claimed','in_progress')""",
                              (rid,sid,expected_attempt,self._agent))
            if changed.rowcount!=1:
                raise StoreError("local stage submission conflict")
            e._event(c,rid,sid,row["attempt"],"submitted_local")
        return {"scope":SCOPE,"state":"awaiting_review","cloud_completed":False,
                "artifact_count":len(pairs),"validation":"manifest_only","canonical_owner_authorized":False}

    def list_runs(self):
        e = self._e
        p = e._current(human=False)
        if p.agent_id != self._agent:
            raise StoreError("local agent unavailable")
        with e._db() as c:
            rows = c.execute(
                """SELECT r.id,r.graph,r.title FROM runs r WHERE r.owner_id=? AND r.deleted_at IS NULL
                 AND EXISTS(SELECT 1 FROM stages s WHERE s.run_id=r.id AND s.agent=?) ORDER BY r.id LIMIT ?""",
                (p.account_id, self._agent, base.LIMIT_RUNS),
            ).fetchall()
            return {"scope": SCOPE, "runs": [{"run_id": r["id"], "graph": r["graph"], "title": r["title"]} for r in rows]}
