#!/usr/bin/env python3
"""Select the verified build source for an installed-app smoke.

This helper is only a provenance guard for disposable GitHub-hosted smoke jobs.
It permits an exact build checkout, or at most two linear smoke-only
successors (or one exact documented exception) containing ONLY reviewed smoke harness/test files (no app,
resource or build changes at either hop).
The artifact verifier must already have verified the successful build run,
repository, expected SHA, archive digest and installer digest.
"""
import os
import pathlib
import re
import subprocess
import sys
import tempfile

REPO = "pidailey/pidailey-desktop"
REPO_ID = "1518476337"
SMOKE_FILES = frozenset({
    ".github/workflows/desktop-preview-smoke.yml",
    ".github/workflows/desktop-windows-preview-smoke.yml",
    "scripts/linux-package-smoke.sh",
    "scripts/windows-installed-preview-smoke.ps1",
    "scripts/verify-smoke-source.py",
    "tests/test_smoke_source.py",
})
SHA = re.compile(r"[0-9a-f]{40}\Z")
MAX_SMOKE_SUCCESSORS = 2
# One specifically reviewed exception: a third smoke-only Windows harness
# correction for the already verified ca2158 desktop installer, after these
# exact two immutable smoke-only revisions. Never generalize to older builds.
REVIEWED_EXTRA_CHAIN = {
    "ca2158a4005df066c839273e640a0fd99f9133cf": (
        "1e9b828862afa8def615d3ca0e412f98e2b91a97",
        "560035c670f779cf6015c11e72f50f5f71764ede",
    ),
}

def require(ok, message):
    if not ok:
        raise RuntimeError(message)

def git(root, *args):
    return subprocess.run(
        ["git", "-C", str(root), *args], check=True,
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=False, timeout=30,
    ).stdout

def verify_revision(root, current, built, *, reviewed_extra_chain=REVIEWED_EXTRA_CHAIN):
    require(bool(SHA.fullmatch(current)) and bool(SHA.fullmatch(built)), "Invalid source identity")
    require(git(root, "rev-parse", "HEAD").decode("ascii").strip() == current, "Trusted checkout mismatch")
    require(not git(root, "status", "--porcelain", "--untracked-files=no"), "Tracked smoke source is modified")
    if current == built:
        return False
    # A bounded linear chain only; every individual hop, not merely the
    # aggregate diff, must contain smoke-only changes. A reverted app
    # change, merge, unrelated branch or older history is refused.
    cursor = current
    known = reviewed_extra_chain.get(built, ())
    require(not known or (len(known) == MAX_SMOKE_SUCCESSORS and all(SHA.fullmatch(x) for x in known)), "Invalid reviewed exception")
    seen = []
    for hop in range(MAX_SMOKE_SUCCESSORS + bool(known)):
        parents = git(root, "rev-list", "--parents", "-n", "1", cursor).decode("ascii").split()
        require(len(parents) == 2 and parents[0] == cursor, "Not an exact single-parent smoke-only successor")
        parent = parents[1]
        require(bool(SHA.fullmatch(parent)), "Invalid parent identity")
        changes = git(root, "diff", "--name-status", "--no-renames", "-z", parent, cursor).split(b"\0")
        require(changes and changes[-1] == b"" and (len(changes)-1) % 2 == 0, "Invalid smoke diff")
        rows = [(changes[i].decode("ascii"), changes[i+1].decode("ascii")) for i in range(0, len(changes)-1, 2)]
        require(bool(rows) and len({path for _, path in rows}) == len(rows), "Empty or ambiguous smoke diff")
        require(all(status in {"A", "M"} and path in SMOKE_FILES for status, path in rows), "Non-smoke source changed")
        if parent == built:
            if hop >= MAX_SMOKE_SUCCESSORS:
                require(tuple(seen) == known, "Unexpected reviewed smoke-only exception chain")
            return True
        seen.append(parent)
        cursor = parent
    raise RuntimeError("Not within bounded smoke-only successor depth")

def select(root, runner_temp, current, built):
    if not verify_revision(root, current, built):
        return root
    base = pathlib.Path(runner_temp)
    require(base.is_absolute() and base.is_dir() and not base.is_symlink(), "Invalid runner temporary directory")
    container = pathlib.Path(tempfile.mkdtemp(prefix="pidailey-verified-build-source-", dir=base))
    worktree = container / "source"
    git(root, "worktree", "add", "--detach", str(worktree), built)
    require(worktree.is_dir() and not worktree.is_symlink(), "Build source missing")
    require(git(worktree, "rev-parse", "HEAD").decode("ascii").strip() == built, "Build source checkout mismatch")
    require(not git(worktree, "status", "--porcelain", "--untracked-files=no"), "Build source is modified")
    return worktree

def main():
    require(os.environ.get("GITHUB_ACTIONS") == "true"
            and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
            and os.environ.get("GITHUB_REPOSITORY") == REPO
            and os.environ.get("GITHUB_REPOSITORY_ID") == REPO_ID
            and os.environ.get("GITHUB_REF") == "refs/heads/main",
            "Expected isolated hosted main-branch CI")
    root = pathlib.Path(__file__).resolve().parents[1]
    print(select(root, os.environ["RUNNER_TEMP"], os.environ["GITHUB_SHA"], os.environ["EXPECTED_SHA"]))

if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        print("Smoke source provenance check failed: " + str(exc), file=sys.stderr)
        raise SystemExit(1)
