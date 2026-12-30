"""Strict OFFLINE Windows signed native-update candidate verifier.

No network, installer execution, key provisioning, or automatic updates. The
committed policy is disabled until explicitly reviewed and pinned.
"""
import argparse
import base64
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent.parent
POLICY = ROOT / "native-updates" / "trust.json"
PUBLIC_KEY = ROOT / "native-updates" / "release-public.pem"
AUTHENTICODE_SCRIPT = ROOT / "scripts" / "verify-update-authenticode.ps1"
REPOSITORY = "pidailey/pidailey-desktop"
MAX_BYTES = 1024**3
MAX_MANIFEST = 16384
MAX_LIFETIME = dt.timedelta(days=7)

class Rejected(Exception):
    pass

def require(result, detail):
    if not result:
        raise Rejected(detail)

def no_duplicates(pairs):
    obj = {}
    for k, v in pairs:
        require(k not in obj, "duplicate JSON key")
        obj[k] = v
    return obj

def strict_json(raw):
    require(len(raw) <= MAX_MANIFEST, "JSON size limit")
    try:
        return json.loads(raw.decode("utf-8"), object_pairs_hook=no_duplicates,
                          parse_constant=lambda _: (_ for _ in ()).throw(Rejected("invalid JSON constant")))
    except (UnicodeDecodeError, ValueError, RecursionError) as exc:
        raise Rejected("invalid JSON") from exc

def exact_keys(obj, keys):
    require(type(obj) is dict and set(obj) == set(keys), "unexpected or missing fields")

def hex64(v):
    return type(v) is str and re.fullmatch("[0-9a-f]{64}", v) is not None

def version(v):
    require(type(v) is str and re.fullmatch(r"(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})\.(0|[1-9][0-9]{0,5})", v),
            "invalid stable version")
    return tuple(map(int, v.split(".")))

def utc(v):
    require(type(v) is str and re.fullmatch(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z", v), "invalid UTC timestamp")
    try:
        return dt.datetime.strptime(v, "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=dt.timezone.utc)
    except ValueError as exc:
        raise Rejected("invalid UTC date") from exc

def load_policy(raw):
    p = strict_json(raw)
    exact_keys(p, {"schema", "enabled", "manifest_public_key_sha256", "authenticode_certificate_sha256"})
    require(type(p["schema"]) is int and p["schema"] == 1, "unsupported trust schema")
    require(p["enabled"] is True, "standalone signed updates disabled; no trust provisioned")
    require(hex64(p["manifest_public_key_sha256"]) and hex64(p["authenticode_certificate_sha256"]),
            "missing or invalid pinned trust")
    return p

def artifact_name(v):
    version(v)
    return f"Pidailey-windows-x64-{v}.exe"

def artifact_url(v):
    return f"https://github.com/{REPOSITORY}/releases/download/v{v}/{artifact_name(v)}"

def validate_manifest(raw, installed_version, now):
    obj = strict_json(raw)
    exact_keys(obj, {"schema","repository","channel","version","tag","commit","issued_at","expires_at","artifact"})
    require(type(obj["schema"]) is int and obj["schema"] == 1, "unknown manifest schema")
    require(obj["repository"] == REPOSITORY and obj["channel"] == "stable", "wrong repository/channel")
    v = obj["version"]
    require(version(v) > version(installed_version), "not a newer stable version")
    require(obj["tag"] == "v"+v, "tag/version mismatch")
    require(type(obj["commit"]) is str and re.fullmatch("[0-9a-f]{40}",obj["commit"]), "invalid commit")
    issued, expires = utc(obj["issued_at"]), utc(obj["expires_at"])
    require(issued <= now + dt.timedelta(minutes=5) and now < expires and dt.timedelta(0) < expires-issued <= MAX_LIFETIME,
            "expired, future-dated or excessively long manifest")
    a=obj["artifact"]
    exact_keys(a, {"target","name","sha256","bytes"})
    require(a["target"] == "windows-x64" and a["name"] == artifact_name(v), "wrong target or artifact name")
    require(hex64(a["sha256"]), "invalid artifact digest")
    require(type(a["bytes"]) is int and 0 < a["bytes"] <= MAX_BYTES, "invalid artifact size")
    # No URL field accepted. A future downloader derives this fixed origin/path.
    return obj

def regular_file(path):
    st=path.lstat()
    require(stat.S_ISREG(st.st_mode) and not path.is_symlink() and not getattr(st,"st_file_attributes",0)&0x400,
            "expected regular non-reparse file")
    return st

def read_bounded(path, max_size):
    require(regular_file(path).st_size <= max_size, "file size limit")
    with path.open("rb") as f:
        data=f.read(max_size+1)
    require(len(data) <= max_size, "file size limit")
    return data

def verified_manifest(raw, signature, public_key, policy, installed, now, openssl="openssl"):
    require(len(signature)==64, "expected raw Ed25519 signature")
    require(hashlib.sha256(public_key).hexdigest()==policy["manifest_public_key_sha256"], "public key pin mismatch")
    # Verify exactly the supplied bytes, before interpreting untrusted metadata.
    lines=public_key.splitlines()
    require(len(lines)==3 and lines[0]==b"-----BEGIN PUBLIC KEY-----" and lines[2]==b"-----END PUBLIC KEY-----",
            "expected strict Ed25519 public-only PEM")
    try:
        der=base64.b64decode(lines[1],validate=True)
    except ValueError as exc:
        raise Rejected("invalid public key encoding") from exc
    require(len(der)==44 and der[:12]==bytes.fromhex("302a300506032b6570032100"),"not an Ed25519 public key")
    with tempfile.TemporaryDirectory(prefix="pidailey-manifest-verify-") as t:
        p=Path(t)
        (p/"manifest").write_bytes(raw); (p/"signature").write_bytes(signature); (p/"key").write_bytes(public_key)
        command=[openssl,"pkeyutl","-verify","-pubin","-inkey",str(p/"key"),"-rawin","-in",str(p/"manifest"),"-sigfile",str(p/"signature")]
        try:
            result=subprocess.run(command, capture_output=True, timeout=15, check=False)
        except (OSError,subprocess.TimeoutExpired) as exc:
            raise Rejected("signature verifier unavailable") from exc
        require(result.returncode==0, "manifest signature invalid")
    return validate_manifest(raw,installed,now)

def copy_verified_artifact(source,dest,record):
    require(source.name==record["name"], "artifact filename mismatch")
    require(regular_file(source).st_size==record["bytes"], "artifact size mismatch")
    h=hashlib.sha256(); total=0
    with source.open("rb") as src, dest.open("xb") as out:
        for chunk in iter(lambda: src.read(1024*1024),b""):
            total+=len(chunk)
            require(total<=record["bytes"], "artifact grew")
            h.update(chunk); out.write(chunk)
    require(total==record["bytes"] and h.hexdigest()==record["sha256"], "artifact digest mismatch")

def verify_authenticode(path,pin):
    require(sys.platform=="win32", "Windows Authenticode validation required")
    # Use Windows' inbox PowerShell, not an executable selected by release metadata.
    winroot=Path(os.environ.get("SystemRoot",r"C:\Windows"))
    shell=winroot/"System32"/"WindowsPowerShell"/"v1.0"/"powershell.exe"
    require(shell.is_file(), "Windows PowerShell unavailable")
    cmd=[str(shell),"-NoLogo","-NoProfile","-NonInteractive","-File",str(AUTHENTICODE_SCRIPT),
         "-Artifact",str(path),"-ExpectedCertificateSha256",pin]
    try:
        result=subprocess.run(cmd,capture_output=True,timeout=45,check=False)
    except (OSError,subprocess.TimeoutExpired) as exc:
        raise Rejected("OS certificate verifier unavailable or timed out") from exc
    require(result.returncode==0 and result.stdout.strip()==b"OS_SIGNATURE_VALID", "OS signature or signer pin verification failed")

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--manifest",required=True,type=Path)
    p.add_argument("--signature",required=True,type=Path)
    p.add_argument("--artifact",required=True,type=Path)
    p.add_argument("--installed-version",required=True)
    args=p.parse_args()
    try:
        policy=load_policy(read_bounded(POLICY,MAX_MANIFEST))
        require(sys.platform=="win32","Windows Authenticode validation required")
        obj=verified_manifest(read_bounded(args.manifest,MAX_MANIFEST),read_bounded(args.signature,128),
            read_bounded(PUBLIC_KEY,4096),policy,args.installed_version,dt.datetime.now(dt.timezone.utc))
        with tempfile.TemporaryDirectory(prefix="pidailey-native-verify-") as t:
            candidate=Path(t)/obj["artifact"]["name"]
            copy_verified_artifact(args.artifact,candidate,obj["artifact"])
            verify_authenticode(candidate,policy["authenticode_certificate_sha256"])
            # Verification only. Temp copy destroyed; no later use/launch.
        print("SIGNED_CANDIDATE_VERIFIED_ONLY",obj["version"],artifact_url(obj["version"]))
        return 0
    except (Rejected,OSError,ValueError) as exc:
        print("REJECTED:",exc,file=sys.stderr); return 1
if __name__=="__main__":
    sys.exit(main())
