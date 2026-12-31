"""Exact-source, disposable Windows official MCP SDK test-only package verification."""
from __future__ import annotations
import argparse
import base64
import csv
import email.parser
import hashlib
import io
import json
import os
from pathlib import Path,PurePosixPath
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import urllib.parse
import urllib.request
import zipfile

LOCK_SHA="18d16fe6d91f08e80baf770774987c3e7d49261fa214f987e6c43d8c050d5c6b"
SDK_SHA="f5a075bb611f23d6f4d080c6a1699fa62772eebc562ba9e66b306ddde1c755f7"
FILES={"__init__.py","__main__.py","agent_client.py","agent_main.py","agent_server.py",
       "agent_wire.py","broker.py","client.py","server.py","windows_pipe_candidate.py","wire.py"}
MAX_WHEEL=128*1024*1024
ROOT=Path(__file__).resolve().parent.parent
SHA=re.compile(r"[a-f0-9]{64}\Z")

def require(value,message):
    if not value:raise ValueError(message)

def digest(blob):return hashlib.sha256(blob).hexdigest()

def run(args,env,cwd,*,capture=False):
    return subprocess.run([str(a) for a in args],env=env,cwd=cwd,check=True,
                          stdout=subprocess.PIPE if capture else None,timeout=150).stdout

def lock_rows(lock):
    raw=lock.read_bytes()
    require(digest(raw)==LOCK_SHA,"Unreviewed wheel lock")
    doc=json.loads(raw)
    require(set(doc)=={"schema","python","platform","wheels"} and doc["schema"]==1 and
            doc["python"]=="3.13.17" and doc["platform"]=="windows-amd64","Wrong wheel lock")
    rows=doc["wheels"];require(len(rows)==35,"Incomplete wheel closure")
    names=set();files=set();total=0
    for row in rows:
        require(set(row)=={"name","version","filename","sha256","size","url","metadata_url","metadata_sha256"},"Unexpected lock fields")
        name=row["name"];fn=row["filename"];url=urllib.parse.urlsplit(row["url"])
        require(re.fullmatch(r"[a-z0-9-]+",name) and name not in names and
                re.fullmatch(r"[A-Za-z0-9_.+-]+\.whl",fn) and fn.casefold() not in files and
                SHA.fullmatch(row["sha256"]) and SHA.fullmatch(row["metadata_sha256"]) and
                type(row["size"]) is int and 0<row["size"]<=MAX_WHEEL,"Invalid wheel lock record")
        require(url.scheme=="https" and url.netloc=="files.pythonhosted.org" and
                url.path.rsplit("/",1)[-1]==fn and not url.query and not url.fragment,"Unexpected wheel origin")
        require(row["metadata_url"]==f"https://pypi.org/pypi/{name}/{row['version']}/json","Unexpected official metadata origin")
        names.add(name);files.add(fn.casefold());total+=row["size"]
    require(total==20829841,"Wheel byte total mismatch")
    sdk=next(r for r in rows if r["name"]=="mcp")
    require(sdk["version"]=="1.29.0" and sdk["sha256"]==SDK_SHA,"Official SDK pin mismatch")
    require({"colorama","pywin32","pip","setuptools","wheel"}<=names,"Missing runtime/build dependencies")
    return rows

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs):raise ValueError("Unexpected artifact redirect")

def archive_members(z):
    entries=z.infolist();seen=set()
    require(len(entries)<=50000 and sum(i.file_size for i in entries)<=512*1024*1024,"Archive too large")
    result={}
    for i in entries:
        name=i.filename; p=PurePosixPath(name)
        require(name.casefold() not in seen and not p.is_absolute() and not set(name.rstrip("/").split("/"))&{"",".",".."} and
                not any(c in name for c in ("\\",":","\0")) and not i.flag_bits&1 and
                stat.S_IFMT(i.external_attr>>16) in (0,stat.S_IFREG,stat.S_IFDIR),"Unsafe wheel archive")
        seen.add(name.casefold())
        if not i.is_dir():result[name]=i
    return result

def normalize(s):return re.sub(r"[-_.]+","-",s.lower())

def wheel_meta(z,members):
    fields=[n for n in members if re.fullmatch(r"[^/]+\.dist-info/METADATA",n)]
    require(len(fields)==1 and members[fields[0]].file_size<1024*1024,"Malformed wheel metadata")
    meta=email.parser.BytesParser().parsebytes(z.read(fields[0]))
    require(len(meta.get_all("Name",[]))==1 and len(meta.get_all("Version",[]))==1,"Ambiguous wheel identity")
    return fields[0],meta

def stage_wheels(rows,wheelhouse,destination):
    destination.mkdir()
    if wheelhouse:
        require(not wheelhouse.is_symlink() and wheelhouse.is_dir() and
                {x.name for x in wheelhouse.iterdir()}=={r["filename"] for r in rows},"Non-exact supplied wheelhouse")
    opener=urllib.request.build_opener(urllib.request.ProxyHandler({}),NoRedirect())
    result=[]
    for row in rows:
        if wheelhouse:
            p=wheelhouse/row["filename"]
            require(p.is_file() and not p.is_symlink() and p.stat().st_size==row["size"],"Invalid local wheel")
            raw=p.read_bytes()
        else:
            request=urllib.request.Request(row["url"],headers={"User-Agent":"Pidailey-Hosted-MCP-QA"})
            with opener.open(request,timeout=45) as response:
                require(response.geturl()==row["url"],"Unexpected final artifact URL")
                raw=response.read(row["size"]+1)
        require(len(raw)==row["size"] and digest(raw)==row["sha256"],"Official artifact drift")
        with zipfile.ZipFile(io.BytesIO(raw)) as z:
            members=archive_members(z);_,meta=wheel_meta(z,members)
            require(normalize(meta["Name"])==row["name"] and meta["Version"]==row["version"],"Wheel lock identity mismatch")
        p=destination/row["filename"];p.write_bytes(raw);result.append(p)
    return result

def source_snapshot(git,env,source,claim):
    head=run([git,"rev-parse","HEAD"],env,ROOT,capture=True).decode().strip()
    require(head==claim,"QA candidate checkout mismatch")
    prefix="local-mcp/src/pidailey_local_mcp/"
    rows=run([git,"ls-tree","-r","--name-only",head,"--",prefix],env,ROOT,capture=True).decode().splitlines()
    require(set(rows)=={prefix+f for f in FILES},"Package source closure changed")
    source.mkdir()
    pins={}
    for name in rows+["local-mcp/pyproject.toml"]:
        raw=run([git,"show",f"{head}:{name}"],env,ROOT,capture=True)
        require(0<len(raw)<=1024*1024,"Invalid reviewed source member")
        local=source/name.removeprefix("local-mcp/")
        local.parent.mkdir(parents=True,exist_ok=True);local.write_bytes(raw)
        if name.startswith(prefix):pins[name.removeprefix("local-mcp/src/")]=digest(raw)
    return pins

def verify_candidate(wheel,pins):
    with zipfile.ZipFile(wheel) as z:
        members=archive_members(z);name,meta=wheel_meta(z,members)
        require(meta["Name"]=="pidailey-local-mcp" and meta["Version"]=="0.1.1" and
                meta.get_all("Requires-Dist") in (["mcp==1.29.0"],["mcp (==1.29.0)"]),"Unexpected local package identity")
        dist=name.rsplit("/",1)[0]+"/";record=dist+"RECORD"
        require(set(members)==set(pins)|{dist+x for x in ("METADATA","WHEEL","entry_points.txt","top_level.txt","RECORD")},"Wheel member closure changed")
        for p,sha in pins.items():require(digest(z.read(p))==sha,"Built package source drift")
        ep=set(x.strip() for x in z.read(dist+"entry_points.txt").decode().splitlines() if x.strip())
        require(ep=={"[console_scripts]","pidailey-local-mcp = pidailey_local_mcp.__main__:main","pidailey-local-agent-mcp = pidailey_local_mcp.agent_main:main"},"Unexpected entrypoints")
        rows=list(csv.reader(io.StringIO(z.read(record).decode())))
        require(all(len(r)==3 for r in rows) and len({r[0] for r in rows})==len(rows),"Malformed RECORD")
        by={r[0]:r[1:] for r in rows}
        require(set(by)==set(members) and by[record]==["",""],"RECORD closure changed")
        for p in set(members)-{record}:
            raw=z.read(p);encoded=base64.urlsafe_b64encode(hashlib.sha256(raw).digest()).decode().rstrip("=")
            require(by[p]==["sha256="+encoded,str(len(raw))],"RECORD member drift")
        print("Verified installed-candidate wheel SHA256",digest(wheel.read_bytes()),flush=True)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected-commit",required=True)
    parser.add_argument("--wheelhouse",type=Path,help="Optional exact pre-acquired wheelhouse; otherwise fixed pinned URLs only")
    args=parser.parse_args()
    require(sys.platform=="win32" and sys.version_info[:3]==(3,13,17) and
            sys.maxsize>2**32,"Full Windows x64 CPython 3.13.17 required")
    require(re.fullmatch(r"[a-f0-9]{40}",args.expected_commit),"Require exact candidate main SHA")
    git=shutil.which("git");require(git is not None,"Trusted Git executable missing")
    rows=lock_rows(ROOT/"qa/windows-mcp-wheelhouse-lock.json")
    with tempfile.TemporaryDirectory(prefix="pidailey-windows-official-mcp-qa-") as d:
        p=Path(d);home=p/"home";tmp=p/"tmp";home.mkdir();tmp.mkdir()
        # Keep only minimum Windows runtime environment; no provider/user secrets.
        env={k:os.environ[k] for k in ("SystemRoot","WINDIR","ComSpec") if k in os.environ}
        env.update({"PATH":os.defpath,"HOME":str(home),"USERPROFILE":str(home),
                    "TMP":str(tmp),"TEMP":str(tmp),"PIP_CONFIG_FILE":os.devnull,
                    "PYTHONDONTWRITEBYTECODE":"1","SOURCE_DATE_EPOCH":"315532800","PYTHONUTF8":"1"})
        pins=source_snapshot(git,env,p/"source",args.expected_commit)
        wheels=stage_wheels(rows,args.wheelhouse,p/"wheelhouse")
        print("Verified exact official Windows wheel closure",len(wheels),flush=True)
        run([sys.executable,"-I","-B","-m","venv","--without-pip","--copies",p/"venv"],env,p)
        py=p/"venv/Scripts/python.exe";pipwheel=next(w for w in wheels if w.name.startswith("pip-"))
        run([py,"-I","-B","-c","import sys;sys.path.insert(0,sys.argv.pop(1));from pip._internal.cli.main import main;raise SystemExit(main())",pipwheel,
             "--isolated","--disable-pip-version-check","install","--no-index","--no-deps","--only-binary=:all:",*wheels],env,p)
        pip=[py,"-I","-B","-m","pip","--isolated","--disable-pip-version-check"]
        run(pip+["check"],env,p)
        dist=p/"dist";dist.mkdir()
        run(pip+["wheel","--no-index","--no-deps","--no-build-isolation","--wheel-dir",dist,p/"source"],env,p)
        wheel=dist/"pidailey_local_mcp-0.1.1-py3-none-any.whl"
        require({f.name for f in dist.iterdir()}=={wheel.name},"Unexpected candidate artifacts")
        verify_candidate(wheel,pins)
        run(pip+["install","--no-index","--no-deps","--only-binary=:all:",wheel],env,p)
        run(pip+["check"],env,p)
        expected={r["name"]:r["version"] for r in rows};expected["pidailey-local-mcp"]="0.1.1"
        check="import importlib.metadata as m,json,re,sys;ds=list(m.distributions());got={re.sub(r'[-_.]+','-',d.metadata['Name'].lower()):d.version for d in ds};want=json.loads(sys.argv[1]);assert got==want and len(ds)==len(want);print('Verified exact installed closure',len(ds))"
        run([py,"-I","-B","-c",check,json.dumps(expected)],env,p)
        run([py,"-I","-B",ROOT/"local-mcp/tests/windows_installed_mcp_smoke.py"],env,p)
    print("EXACT_WINDOWS_OFFICIAL_MCP_SYNTHETIC_QA_PASSED",args.expected_commit,flush=True)

if __name__=="__main__":main()
