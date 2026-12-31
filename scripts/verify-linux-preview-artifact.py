#!/usr/bin/env python3
"""Verify and extract only an exact Pidailey Linux build artifact; never publish."""
import base64
import hashlib
import json
import os
import re
import stat
import subprocess
import sys
import zipfile
from pathlib import Path

REPO = "pidailey/pidailey-desktop"
REPO_ID = 1518476337
WORKFLOW_PATH = ".github/workflows/desktop-build.yml"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def api(path):
    return json.loads(subprocess.check_output(
        ["gh", "api", f"repos/{REPO}/{path}"], text=True
    ))


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def extract_verified(archive, output, version, artifact_digest):
    require(archive.is_file() and 0 < archive.stat().st_size < 1024 ** 3,
            "Unexpected artifact size")
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", artifact_digest or "")
            and artifact_digest == "sha256:" + digest(archive),
            "Artifact digest mismatch")
    expected = {
        f"Pidailey_{version}_amd64.deb",
        f"Pidailey_{version}_amd64.AppImage",
        "SHA256SUMS.txt",
    }
    output.mkdir(mode=0o700, parents=False, exist_ok=False)
    with zipfile.ZipFile(archive) as bundle:
        entries = bundle.infolist()
        require(len(entries) == len(expected) and {v.filename for v in entries} == expected,
                "Unexpected artifact members")
        for entry in entries:
            require(not entry.is_dir() and not stat.S_ISLNK(entry.external_attr >> 16),
                    "Unexpected archive member type")
            limit = 4096 if entry.filename == "SHA256SUMS.txt" else 1024 ** 3
            require(0 < entry.file_size <= limit, "Unexpected archive member size")
            count = 0
            with bundle.open(entry) as source, (output / entry.filename).open("xb") as target:
                for block in iter(lambda: source.read(1024 * 1024), b""):
                    count += len(block)
                    require(count <= limit and count <= entry.file_size, "Archive expansion limit")
                    target.write(block)
            require(count == entry.file_size, "Truncated member")
    listed = {}
    for line in (output / "SHA256SUMS.txt").read_text(encoding="utf-8").splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        require(match is not None, "Invalid checksum manifest")
        checksum, name = match.groups()
        require(name in expected - {"SHA256SUMS.txt"} and name not in listed,
                "Unexpected checksum member")
        listed[name] = checksum
    require(set(listed) == expected - {"SHA256SUMS.txt"}, "Incomplete checksum manifest")
    for name, checksum in listed.items():
        require(digest(output / name) == checksum, "Installer checksum mismatch")
    print(f"Verified exact Linux package artifact v{version}")


def main():
    require(len(sys.argv) == 2, "Expected new output directory")
    require(os.environ.get("GITHUB_REPOSITORY") == REPO
            and os.environ.get("GITHUB_REPOSITORY_ID") == str(REPO_ID)
            and os.environ.get("GITHUB_REF") == "refs/heads/main"
            and os.environ.get("GITHUB_ACTIONS") == "true",
            "Expected isolated main-branch CI")
    run_id = os.environ["BUILD_RUN_ID"]
    sha = os.environ["EXPECTED_SHA"]
    require(re.fullmatch(r"[1-9][0-9]{0,19}", run_id), "Invalid build ID")
    require(re.fullmatch(r"[0-9a-f]{40}", sha), "Invalid expected commit")
    run = api(f"actions/runs/{run_id}")
    workflow = api("actions/workflows/desktop-build.yml")
    require(run["id"] == int(run_id) and run["workflow_id"] == workflow["id"]
            and run["path"] == workflow["path"] == WORKFLOW_PATH
            and run["repository"]["id"] == run["head_repository"]["id"] == REPO_ID
            and run["head_branch"] == "main" and run["event"] == "workflow_dispatch"
            and run["head_sha"] == sha and run["status"] == "completed"
            and run["conclusion"] == "success", "Unexpected build provenance")
    source = api(f"contents/package.json?ref={sha}")
    require(source["type"] == "file" and source["encoding"] == "base64",
            "Invalid package metadata")
    version = json.loads(base64.b64decode(source["content"]))["version"]
    require(re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", version),
            "Invalid build version")
    listing = api(f"actions/runs/{run_id}/artifacts?per_page=100")
    require(listing["total_count"] == len(listing["artifacts"]), "Incomplete artifact list")
    candidates = [x for x in listing["artifacts"] if x["name"] == f"pidailey-linux-x64-{sha}"]
    require(len(candidates) == 1, "Expected one exact Linux artifact")
    artifact = candidates[0]
    artifact_id = artifact["id"]
    require(isinstance(artifact_id, int) and artifact_id > 0 and not artifact["expired"]
            and 0 < artifact["size_in_bytes"] < 1024 ** 3
            and re.fullmatch(r"sha256:[0-9a-f]{64}", artifact.get("digest") or ""),
            "Invalid Linux artifact metadata")
    if artifact.get("workflow_run"):
        require(artifact["workflow_run"]["id"] == int(run_id)
                and artifact["workflow_run"]["head_sha"] == sha, "Artifact provenance mismatch")
    output = Path(sys.argv[1])
    archive = output.with_suffix(".zip")
    with archive.open("xb") as stream:
        subprocess.run(["gh", "api", f"repos/{REPO}/actions/artifacts/{artifact_id}/zip"],
                       stdout=stream, check=True)
    require(archive.stat().st_size == artifact["size_in_bytes"], "Artifact length mismatch")
    extract_verified(archive, output, version, artifact["digest"])


if __name__ == "__main__":
    main()
