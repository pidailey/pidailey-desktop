"""Release-only consistency check; never enrolls a pin or signs/publishes.

Expected digests must originate from an independently verified and approved
release manifest and signer identity. This tool verifies exact final native
executable bytes and one immutable companion source pin from the candidate
wheel; it does not confer trust on unsigned binaries or the manifest.
"""
from __future__ import annotations
import argparse
import ast
import base64
import csv
import hashlib
import io
from pathlib import Path
import re
import stat
import zipfile

NATIVE_MAX=512*1024*1024
WHEEL_MAX=32*1024*1024
SOURCE_MAX=256*1024
SOURCE="pidailey_local_mcp/windows_pipe_candidate.py"
PIN="_TRUSTED_RELEASE_HASHES"

def digest(value):
    return type(value) is str and re.fullmatch(r"[a-f0-9]{64}",value) is not None

def exact_hash(path,expected,cap):
    if not digest(expected) or path.is_symlink():raise ValueError("invalid approved digest or file")
    before=path.stat()
    if not stat.S_ISREG(before.st_mode) or not 0<before.st_size<=cap:raise ValueError("invalid release artifact")
    sha=hashlib.sha256();total=0
    with path.open("rb") as file:
        while chunk:=file.read(1024*1024):
            total+=len(chunk)
            if total>cap:raise ValueError("release artifact exceeds bound")
            sha.update(chunk)
    after=path.stat()
    if total!=before.st_size or (before.st_dev,before.st_ino,before.st_size,before.st_mtime_ns)!=(after.st_dev,after.st_ino,after.st_size,after.st_mtime_ns) or sha.hexdigest()!=expected:
        raise ValueError("release artifact changed or digest mismatch")

def verify(native,wheel,expected_native,expected_wheel):
    exact_hash(native,expected_native,NATIVE_MAX)
    exact_hash(wheel,expected_wheel,WHEEL_MAX)
    with zipfile.ZipFile(wheel) as archive:
        names=archive.namelist()
        if len(names)>1000 or len(set(n.lower() for n in names))!=len(names) or names.count(SOURCE)!=1:raise ValueError("ambiguous companion wheel")
        records=[n for n in names if re.fullmatch(r"pidailey_local_mcp-[A-Za-z0-9_.-]+\.dist-info/RECORD",n)]
        if len(records)!=1:raise ValueError("missing exact companion record")
        for name in (SOURCE,records[0]):
            info=archive.getinfo(name)
            if not 0<info.file_size<=SOURCE_MAX or info.is_dir() or stat.S_IFMT(info.external_attr>>16) not in (0,stat.S_IFREG):raise ValueError("invalid wheel member")
        source=archive.read(SOURCE)
        rows=list(csv.reader(io.StringIO(archive.read(records[0]).decode("utf-8"))))
        matched=[row for row in rows if row and row[0]==SOURCE]
        expected_record="sha256="+base64.urlsafe_b64encode(hashlib.sha256(source).digest()).decode("ascii").rstrip("=")
        if matched!=[[SOURCE,expected_record,str(len(source))]]:raise ValueError("wheel source record mismatch")
    parsed=ast.parse(source.decode("utf-8"))
    assignments=[n for n in ast.walk(parsed) if isinstance(n,ast.Name) and n.id==PIN and isinstance(n.ctx,ast.Store)]
    ann=[n for n in parsed.body if isinstance(n,ast.AnnAssign) and isinstance(n.target,ast.Name) and n.target.id==PIN]
    if len(assignments)!=1 or len(ann)!=1:raise ValueError("ambiguous release pin assignment")
    value=ann[0].value
    if not isinstance(value,ast.Call) or not isinstance(value.func,ast.Name) or value.func.id!="frozenset" or value.keywords or len(value.args)!=1 or not isinstance(value.args[0],ast.Set):
        raise ValueError("release pin must be a single immutable literal set")
    elements=value.args[0].elts
    if len(elements)!=1 or not isinstance(elements[0],ast.Constant) or elements[0].value!=expected_native:
        raise ValueError("companion must pin only the exact approved native executable digest")
    # Recheck wheel bytes after parsing. No code execution or extraction.
    exact_hash(wheel,expected_wheel,WHEEL_MAX)
    return True

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--native-exe",type=Path,required=True);p.add_argument("--wheel",type=Path,required=True)
    p.add_argument("--expected-native-sha256",required=True);p.add_argument("--expected-wheel-sha256",required=True)
    a=p.parse_args();verify(a.native_exe,a.wheel,a.expected_native_sha256,a.expected_wheel_sha256)
    print("EXACT_WINDOWS_MCP_COMPANION_PIN_MATCH")
if __name__=="__main__":main()
