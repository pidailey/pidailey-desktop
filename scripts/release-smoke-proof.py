#!/usr/bin/env python3
"""Exact hosted installed-preview proof, never signs, installs or publishes."""
from __future__ import annotations
import hashlib
import io
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile
import zipfile

REPO = "pidailey/pidailey-desktop"
REPO_ID = 1518476337
SHA = re.compile(r"[a-f0-9]{40}\Z")
DIGEST = re.compile(r"sha256:[a-f0-9]{64}\Z")
MAX_PROOF = 4096
MAX_PROOF_ZIP = 32768
PLATFORMS = {
    "windows-x64": ("desktop-windows-preview-smoke.yml", "windows-installed",
        "Install and verify signed-out native workspace (interactive desktop required)", "_x64-setup.exe"),
    "linux-x64": ("desktop-preview-smoke.yml", "linux-offline",
        "Verify offline installed app window and graceful exit", "_amd64.deb"),
}
FIELDS = frozenset({"schema", "repository", "build_run_id", "build_sha", "platform", "smoke_run_id",
    "smoke_attempt", "smoke_sha", "artifact_id", "artifact_size", "artifact_digest", "installer_name",
    "installer_sha256", "result"})


def require(ok, message):
    if not ok:
        raise ValueError(message)


def positive(value):
    return type(value) is int and 0 < value < 10**20


def integer(raw):
    require(isinstance(raw, str) and re.fullmatch(r"[1-9][0-9]{0,19}", raw), "Invalid run identity")
    return int(raw)


def file_digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024*1024), b""):
            h.update(block)
    return h.hexdigest()


def _unique(pairs):
    result = {}
    for k, v in pairs:
        require(k not in result, "Duplicate proof key")
        result[k] = v
    return result


def decode_proof(data):
    require(0 < len(data) <= MAX_PROOF, "Invalid proof size")
    proof = json.loads(data.decode("utf-8"), object_pairs_hook=_unique)
    require(type(proof) is dict and set(proof) == FIELDS, "Invalid proof schema")
    require(type(proof["schema"]) is int and proof["schema"] == 1 and proof["repository"] == REPO
        and proof["result"] == "installed-signed-out-workspace-passed", "Invalid proof scope/result")
    require(all(positive(proof[k]) for k in ("build_run_id", "smoke_run_id", "smoke_attempt", "artifact_id", "artifact_size")), "Invalid proof numeric fields")
    require(proof["artifact_size"] < 2**30 and proof["platform"] in PLATFORMS
        and isinstance(proof["build_sha"], str) and SHA.fullmatch(proof["build_sha"])
        and proof["smoke_sha"] == proof["build_sha"], "Invalid proof source")
    require(isinstance(proof["artifact_digest"], str) and DIGEST.fullmatch(proof["artifact_digest"])
        and isinstance(proof["installer_sha256"], str) and re.fullmatch(r"[a-f0-9]{64}",proof["installer_sha256"]), "Invalid proof digests")
    suffix = re.escape(PLATFORMS[proof["platform"]][3])
    require(isinstance(proof["installer_name"], str) and re.fullmatch(r"Pidailey_[0-9]+\.[0-9]+\.[0-9]+"+suffix,proof["installer_name"]), "Invalid proof installer")
    return proof


def proof_name(platform, sha, run_id, attempt):
    return f"pidailey-installed-proof-{platform}-{sha}-{run_id}-{attempt}"


def verify_run(api, run_id, sha, workflow_name, *, success=True):
    r = api(f"actions/runs/{run_id}")
    wf = api(f"actions/workflows/{workflow_name}")
    require(r["id"] == run_id and r["workflow_id"] == wf["id"]
        and r["path"] == wf["path"] == ".github/workflows/" + workflow_name
        and r["repository"]["id"] == r["head_repository"]["id"] == REPO_ID
        and r["head_branch"] == "main" and r["event"] == "workflow_dispatch"
        and r["head_sha"] == sha and positive(r["run_attempt"]), "Unexpected workflow provenance")
    if success:
        require(r["status"] == "completed" and r["conclusion"] == "success", "Required workflow did not succeed")
    return r


def artifacts(api, run_id):
    listing = api(f"actions/runs/{run_id}/artifacts?per_page=100")
    items = listing["artifacts"]
    require(type(items) is list and listing["total_count"] == len(items) <= 100, "Incomplete artifact list")
    return items


def exact_artifact(items, run_id, sha, name, *, max_size):
    found = [a for a in items if a["name"] == name]
    require(len(found) == 1, "Expected one exact artifact")
    a = found[0]
    require(positive(a["id"]) and positive(a["size_in_bytes"]) and a["size_in_bytes"] <= max_size
        and a["expired"] is False and isinstance(a.get("digest"), str)
        and DIGEST.fullmatch(a["digest"]), "Invalid artifact identity")
    w = a.get("workflow_run")
    require(type(w) is dict and w.get("id") == run_id and w.get("head_sha") == sha
        and w.get("head_repository_id") == w.get("repository_id") == REPO_ID
        and w.get("head_branch") == "main", "Artifact provenance mismatch")
    return a


def decode_zip(data, artifact):
    require(len(data) == artifact["size_in_bytes"] <= MAX_PROOF_ZIP
         and "sha256:" + hashlib.sha256(data).hexdigest() == artifact["digest"], "Proof archive hash/length mismatch")
    with zipfile.ZipFile(io.BytesIO(data)) as bundle:
        info = bundle.infolist()
        require(len(info) == 1 and info[0].filename == "proof.json"
            and not info[0].is_dir() and stat.S_IFMT(info[0].external_attr >> 16) in (0, stat.S_IFREG)
            and 0 < info[0].file_size <= MAX_PROOF and not info[0].flag_bits & 1, "Invalid proof ZIP closure")
        with bundle.open(info[0]) as stream:
            payload = stream.read(MAX_PROOF + 1)
        require(len(payload) == info[0].file_size, "Proof ZIP member length mismatch")
        return decode_proof(payload)


def check_success_step(api, smoke_run, platform):
    steps = api(f"actions/runs/{smoke_run['id']}/jobs?per_page=100&filter=latest")
    wf, expected_job, expected_step, suffix = PLATFORMS[platform]
    require(steps["total_count"] == len(steps["jobs"]) == 1, "Unexpected smoke jobs")
    job = steps["jobs"][0]
    require(job["name"] == expected_job and job["head_sha"] == smoke_run["head_sha"]
        and job["run_id"] == smoke_run["id"] and job["run_attempt"] == smoke_run["run_attempt"]
        and job["status"] == "completed" and job["conclusion"] == "success", "Smoke job unsuccessful or mismatched")
    for step in ("Verify exact " + ("Windows" if platform == "windows-x64" else "Linux") + " artifact",
                 expected_step, "Create exact installed-preview proof", "Retain exact installed-preview proof"):
        hits = [s for s in job["steps"] if s["name"] == step]
        require(len(hits) == 1 and hits[0]["status"] == "completed" and hits[0]["conclusion"] == "success", "Missing successful installed smoke step")


def verify(api, download, build_id, sha, smoke_ids):
    require(positive(build_id) and isinstance(sha,str) and SHA.fullmatch(sha), "Invalid build identity")
    require(set(smoke_ids) == set(PLATFORMS) and all(positive(v) for v in smoke_ids.values())
        and len(set(smoke_ids.values())) == len(PLATFORMS), "Expected distinct exact smoke runs")
    verify_run(api, build_id, sha, "desktop-build.yml")
    build_artifacts = artifacts(api, build_id)
    all_platforms = ("windows-x64","linux-x64","macos-arm64","macos-x64")
    require(len(build_artifacts) == len(all_platforms) and len({x["id"] for x in build_artifacts}) == len(all_platforms),
        "Expected all four exact build artifacts")
    for platform in all_platforms:
        exact_artifact(build_artifacts, build_id, sha, f"pidailey-{platform}-{sha}", max_size=2**30)
    proofs = {}
    for platform, smoke_id in smoke_ids.items():
        smoke = verify_run(api, smoke_id, sha, PLATFORMS[platform][0])
        check_success_step(api, smoke, platform)
        a = exact_artifact(build_artifacts, build_id, sha, f"pidailey-{platform}-{sha}", max_size=2**30)
        p = exact_artifact(artifacts(api, smoke_id), smoke_id, sha,
            proof_name(platform, sha, smoke_id, smoke["run_attempt"]), max_size=MAX_PROOF_ZIP)
        proof = decode_zip(download(p["id"], MAX_PROOF_ZIP), p)
        expected = {"platform":platform,"build_run_id":build_id,"build_sha":sha,
            "smoke_run_id":smoke_id,"smoke_attempt":smoke["run_attempt"],"smoke_sha":sha,
            "artifact_id":a["id"],"artifact_size":a["size_in_bytes"],"artifact_digest":a["digest"]}
        require(all(proof[k] == value for k,value in expected.items()), "Installed proof does not match selected build artifact")
        proofs[platform] = proof
    return proofs


def api(path):
    return json.loads(subprocess.check_output(["gh","api",f"repos/{REPO}/{path}"], timeout=30))


def download(artifact_id, max_bytes):
    with subprocess.Popen(["gh","api",f"repos/{REPO}/actions/artifacts/{artifact_id}/zip"], stdout=subprocess.PIPE) as p:
        # The workflow itself has a finite timeout. Bound proof memory/size.
        data = p.stdout.read(max_bytes + 1)
        if len(data) > max_bytes:
            p.kill()
            raise ValueError("Proof archive exceeds size bound")
        require(p.wait(timeout=30) == 0, "Proof download failed")
    return data


def environment():
    require(os.environ.get("GITHUB_ACTIONS") == "true" and os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted"
        and os.environ.get("GITHUB_REPOSITORY") == REPO
        and os.environ.get("GITHUB_REPOSITORY_ID") == str(REPO_ID)
        and os.environ.get("GITHUB_REF") == "refs/heads/main", "Expected exact hosted main workflow")
    build_id = integer(os.environ["BUILD_RUN_ID"])
    sha = os.environ["EXPECTED_SHA"]
    require(SHA.fullmatch(sha) and os.environ["GITHUB_SHA"] == sha, "Exact main build SHA required")
    return build_id, sha


def emit(platform, output, verified_dir):
    require(platform in PLATFORMS, "Unsupported installed smoke platform")
    build_id, sha = environment()
    run_id = integer(os.environ["GITHUB_RUN_ID"])
    attempt = integer(os.environ["GITHUB_RUN_ATTEMPT"])
    verify_run(api, build_id, sha, "desktop-build.yml")
    r = verify_run(api, run_id, sha, PLATFORMS[platform][0], success=False)
    require(r["run_attempt"] == attempt and r["status"] == "in_progress" and r["conclusion"] is None, "Smoke run attempt mismatch")
    a = exact_artifact(artifacts(api, build_id), build_id, sha, f"pidailey-{platform}-{sha}", max_size=2**30)
    archive = verified_dir.with_suffix(".zip")
    require(archive.is_file() and archive.stat().st_size == a["size_in_bytes"]
        and "sha256:" + file_digest(archive) == a["digest"], "Verified smoke artifact bytes changed")
    installers = [p for p in verified_dir.iterdir() if p.is_file() and p.name.endswith(PLATFORMS[platform][3])]
    require(len(installers)==1, "Expected exact tested installer")
    installer = installers[0]
    manifest = (verified_dir/"SHA256SUMS.txt").read_text(encoding="ascii")
    listed = [line.split("  ",1)[0] for line in manifest.splitlines() if line.endswith("  "+installer.name)]
    h = file_digest(installer)
    require(listed == [h], "Verified installer hash changed")
    # Also independently hash the exact installer within the verified original
    # build ZIP, rather than trusting a mutually modified extracted manifest.
    with zipfile.ZipFile(archive) as bundle:
        names = [i for i in bundle.infolist() if i.filename == installer.name]
        require(len(names)==1 and 0 < names[0].file_size == installer.stat().st_size, "Smoke installer not in verified ZIP")
        hh = hashlib.sha256()
        with bundle.open(names[0]) as stream:
            for block in iter(lambda:stream.read(1024*1024),b""):
                hh.update(block)
        require(hh.hexdigest()==h, "Tested installer differs from verified ZIP")
    proof = dict(schema=1,repository=REPO,build_run_id=build_id,build_sha=sha,platform=platform,
        smoke_run_id=run_id,smoke_attempt=attempt,smoke_sha=sha,artifact_id=a["id"],artifact_size=a["size_in_bytes"],
        artifact_digest=a["digest"],installer_name=installer.name,installer_sha256=h,
        result="installed-signed-out-workspace-passed")
    raw=json.dumps(proof,sort_keys=True,separators=(",",":")).encode()
    decode_proof(raw)
    output.parent.mkdir(mode=0o700,exist_ok=False)
    with output.open("xb") as stream:
        stream.write(raw)
    print("Created exact installed-preview proof; no credentials or provider data")


def main():
    if len(sys.argv)==5 and sys.argv[1]=="emit":
        emit(sys.argv[2],Path(sys.argv[3]),Path(sys.argv[4]))
    elif len(sys.argv)==3 and sys.argv[1]=="verify":
        build_id,sha=environment()
        result=verify(api,download,build_id,sha,{
            "windows-x64":integer(os.environ["WINDOWS_SMOKE_RUN_ID"]),
            "linux-x64":integer(os.environ["LINUX_SMOKE_RUN_ID"])})
        with Path(sys.argv[2]).open("x",encoding="utf-8") as f:
            json.dump(result,f,sort_keys=True)
        print("Exact installed Windows and Linux signed-out smoke proof verified")
    else:
        raise ValueError("Invalid proof command")


if __name__ == "__main__":
    main()
