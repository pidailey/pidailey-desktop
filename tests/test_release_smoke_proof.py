"""Offline acceptance path; no GitHub requests, credentials, signing or publish."""
import copy
import hashlib
import importlib.util
import io
import json
import os
import tempfile
import sys
from unittest.mock import patch
from pathlib import Path
import unittest
import zipfile

path = Path(__file__).resolve().parents[1] / "scripts" / "release-smoke-proof.py"
spec = importlib.util.spec_from_file_location("proof", path)
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
SHA = "1"*40
BUILD = 31
SMOKES = {"windows-x64":32,"linux-x64":33}
VERSION = "0.1.1"


def zip_proof(data, name="proof.json"):
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,"w",compression=zipfile.ZIP_DEFLATED) as z:
        z.writestr(name,data)
    return buf.getvalue()


def provenance(run):
    return dict(id=run,head_sha=SHA,head_branch="main", head_repository_id=mod.REPO_ID,repository_id=mod.REPO_ID)


def artifact(run, artifact_id, name, size, digest):
    return dict(id=artifact_id,name=name,size_in_bytes=size,digest=digest,expired=False,workflow_run=provenance(run))


class Fixture:
    def __init__(self):
        self.responses={}
        self.zips={}
        self.build_items=[]
        self.proofs={}
        self.artifacts={}
        self.run(BUILD, "desktop-build.yml", 100)
        for i,plat in enumerate(("windows-x64","linux-x64","macos-arm64","macos-x64")):
            a=artifact(BUILD,1000+i,f"pidailey-{plat}-{SHA}",4321,"sha256:"+"a"*64)
            self.build_items.append(a)
        self.responses[f"actions/runs/{BUILD}/artifacts?per_page=100"]={"total_count":4,"artifacts":self.build_items}
        for i,(plat,run) in enumerate(SMOKES.items()):
            wf, job_name, step, suffix=mod.PLATFORMS[plat]
            self.run(run,wf,200+i)
            self.responses[f"actions/runs/{run}/jobs?per_page=100&filter=latest"]={"total_count":1,"jobs":[{
                "name":job_name,"head_sha":SHA,"run_id":run,"run_attempt":1,"status":"completed","conclusion":"success",
                "steps":[{"name":n,"status":"completed","conclusion":"success"} for n in (
                    "Verify exact "+("Windows" if plat.startswith("windows") else "Linux")+" artifact",
                    step,"Create exact installed-preview proof","Retain exact installed-preview proof")]}]}
            a=self.build_items[i]
            proof=dict(schema=1,repository=mod.REPO,build_run_id=BUILD,build_sha=SHA,platform=plat,
                smoke_run_id=run,smoke_attempt=1,smoke_sha=SHA,artifact_id=a["id"],artifact_size=a["size_in_bytes"],
                artifact_digest=a["digest"],installer_name="Pidailey_"+VERSION+suffix,installer_sha256="b"*64,
                result="installed-signed-out-workspace-passed")
            self.proofs[plat]=proof
            pa=artifact(run,2000+i,mod.proof_name(plat,SHA,run,1),1,"sha256:"+"0"*64)
            self.artifacts[plat]=pa
            self.responses[f"actions/runs/{run}/artifacts?per_page=100"]={"total_count":1,"artifacts":[pa]}
            self.replace_proof(plat)

    def run(self,num,wf,workflow_id):
        self.responses[f"actions/runs/{num}"]=dict(id=num,workflow_id=workflow_id,path=".github/workflows/"+wf,
            repository={"id":mod.REPO_ID},head_repository={"id":mod.REPO_ID},head_branch="main",
            event="workflow_dispatch",head_sha=SHA,run_attempt=1,status="completed",conclusion="success")
        self.responses[f"actions/workflows/{wf}"]={"id":workflow_id,"path":".github/workflows/"+wf}

    def replace_proof(self,plat,data=None,name="proof.json"):
        raw=json.dumps(self.proofs[plat]).encode() if data is None else data
        buf=zip_proof(raw,name)
        a=self.artifacts[plat]
        a["size_in_bytes"]=len(buf)
        a["digest"]="sha256:"+hashlib.sha256(buf).hexdigest()
        self.zips[a["id"]]=buf

    def api(self,path):
        return self.responses[path]

    def download(self,num,limit):
        assert len(self.zips[num]) <= limit
        return self.zips[num]

    def accept(self):
        return mod.verify(self.api,self.download,BUILD,SHA,SMOKES)


def ci_env():
    return dict(GITHUB_ACTIONS="true",RUNNER_ENVIRONMENT="github-hosted",GITHUB_REPOSITORY=mod.REPO,
        GITHUB_REPOSITORY_ID=str(mod.REPO_ID),GITHUB_REF="refs/heads/main",GITHUB_SHA=SHA,
        EXPECTED_SHA=SHA,BUILD_RUN_ID=str(BUILD),GITHUB_RUN_ID=str(SMOKES["windows-x64"]),
        GITHUB_RUN_ATTEMPT="1",WINDOWS_SMOKE_RUN_ID=str(SMOKES["windows-x64"]),LINUX_SMOKE_RUN_ID=str(SMOKES["linux-x64"]))


class AcceptanceTests(unittest.TestCase):
    def test_actual_verify_entrypoint_offline(self):
        f=Fixture()
        with tempfile.TemporaryDirectory() as t, patch.dict(os.environ,ci_env(),clear=True):
            out=Path(t)/"accepted.json"
            with patch.object(mod,"api",f.api),patch.object(mod,"download",f.download),patch.object(sys,"argv",["release-smoke-proof.py","verify",str(out)]):
                mod.main()
            self.assertEqual(json.loads(out.read_text()),f.proofs)

    def test_actual_emit_entrypoint_exact_zip_and_installer(self):
        f=Fixture()
        a=f.build_items[0]; smoke=f.responses[f"actions/runs/{SMOKES['windows-x64']}"]
        smoke.update(status="in_progress",conclusion=None)
        with tempfile.TemporaryDirectory() as t, patch.dict(os.environ,ci_env(),clear=True):
            root=Path(t); verified=root/"verified"; verified.mkdir()
            installer=verified/"Pidailey_0.1.1_x64-setup.exe"
            installer.write_bytes(b"disposable synthetic installer bytes; never executed")
            h=hashlib.sha256(installer.read_bytes()).hexdigest()
            manifest=verified/"SHA256SUMS.txt";manifest.write_text(h+"  "+installer.name+"\n",encoding="ascii")
            archive=verified.with_suffix(".zip")
            with zipfile.ZipFile(archive,"w") as z:
                z.write(installer,installer.name);z.write(manifest,manifest.name)
            a.update(size_in_bytes=archive.stat().st_size,digest="sha256:"+hashlib.sha256(archive.read_bytes()).hexdigest())
            out=root/"proof"/"proof.json"
            with patch.object(mod,"api",f.api),patch.object(sys,"argv",["release-smoke-proof.py","emit","windows-x64",str(out),str(verified)]):
                mod.main()
            self.assertEqual(mod.decode_proof(out.read_bytes())["installer_sha256"],h)
            # A mutually modified local manifest cannot substitute different bytes.
            installer.write_bytes(b"unverified replacement")
            manifest.write_text(hashlib.sha256(installer.read_bytes()).hexdigest()+"  "+installer.name+"\n",encoding="ascii")
            with patch.object(mod,"api",f.api),patch.object(sys,"argv",["release-smoke-proof.py","emit","windows-x64",str(root/"proof2"/"proof.json"),str(verified)]):
                with self.assertRaisesRegex(ValueError,"not in verified ZIP|differs from verified ZIP"):
                    mod.main()

    def test_exact_both_installed_proofs(self):
        f=Fixture()
        self.assertEqual(f.accept(),f.proofs)

    def test_build_or_smoke_not_successful(self):
        for run in (BUILD,SMOKES["windows-x64"]):
            f=Fixture();f.responses[f"actions/runs/{run}"]["conclusion"]="failure"
            with self.assertRaisesRegex(ValueError,"did not succeed"):f.accept()

    def test_reject_skipped_smoke_even_successful_run(self):
        f=Fixture();f.responses[f"actions/runs/{SMOKES['linux-x64']}/jobs?per_page=100&filter=latest"]["jobs"][0]["steps"][1]["conclusion"]="skipped"
        with self.assertRaisesRegex(ValueError,"Missing successful"):f.accept()

    def test_reject_nonexact_smoke_head_or_repo(self):
        for field,value in (("head_sha","2"*40),("head_repository",{"id":2}),("event","pull_request")):
            f=Fixture();f.responses[f"actions/runs/{SMOKES['windows-x64']}"][field]=value
            with self.assertRaisesRegex(ValueError,"workflow provenance"):f.accept()

    def test_proof_artifact_must_match_selected_build_and_attempt(self):
        for k,v in (("artifact_id",999),("artifact_digest","sha256:"+"f"*64),("artifact_size",555),("smoke_attempt",2),("build_run_id",99),("smoke_run_id",99)):
            f=Fixture();f.proofs["windows-x64"][k]=v;f.replace_proof("windows-x64")
            with self.assertRaisesRegex(ValueError,"does not match"):f.accept()

    def test_reject_incomplete_all_platform_build(self):
        f=Fixture();f.build_items.pop()
        f.responses[f"actions/runs/{BUILD}/artifacts?per_page=100"]["total_count"]=3
        with self.assertRaisesRegex(ValueError,"all four"):f.accept()

    def test_reject_proof_expired_duplicate_or_wrong_archive_bytes(self):
        f=Fixture();f.artifacts["windows-x64"]["expired"]=True
        with self.assertRaisesRegex(ValueError,"Invalid artifact"):f.accept()
        f=Fixture();f.zips[2000]+=b"x"
        with self.assertRaises(ValueError):f.accept()
        f=Fixture();raw=json.dumps(f.proofs["windows-x64"])[:-1]+',"schema":1}'
        f.replace_proof("windows-x64",raw.encode())
        with self.assertRaisesRegex(ValueError,"Duplicate proof key"):f.accept()

    def test_zip_with_unexpected_member_denied(self):
        f=Fixture();f.replace_proof("windows-x64",name="../proof.json")
        with self.assertRaisesRegex(ValueError,"ZIP closure"):f.accept()

    def test_reject_linux_ordinary_or_wrong_result_and_installer(self):
        f=Fixture();f.proofs["linux-x64"]["result"]="ordinary-window-passed";f.replace_proof("linux-x64")
        with self.assertRaisesRegex(ValueError,"scope/result"):f.accept()
        f=Fixture();f.proofs["linux-x64"]["installer_name"]="Pidailey_0.1.1_amd64.AppImage";f.replace_proof("linux-x64")
        with self.assertRaisesRegex(ValueError,"proof installer"):f.accept()


if __name__ == "__main__":
    unittest.main()
