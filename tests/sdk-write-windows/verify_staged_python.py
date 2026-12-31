"""Re-verify the already staged official Windows Python, no network or execution."""
import hashlib
import importlib.util
from pathlib import Path
import stat

ROOT=Path(__file__).resolve().parents[2]
PREPARE=ROOT/"scripts/prepare-windows-python.py"
STAGE=ROOT/"src-tauri/windows-python"
REPARSE=getattr(stat,"FILE_ATTRIBUTE_REPARSE_POINT",0x400)


def regular(path,directory=False):
    info=path.lstat()
    if path.is_symlink() or getattr(info,"st_file_attributes",0)&REPARSE or not (stat.S_ISDIR(info.st_mode) if directory else stat.S_ISREG(info.st_mode)):
        raise ValueError("Nonregular/reparse Python resource")
    return info


def verified(stage, pin, hashes, sizes):
    regular(stage,True)
    if len(hashes)!=34 or set(hashes)!=set(sizes) or "python.exe" not in hashes or "RUNTIME-SHA256SUMS" in hashes:
        raise ValueError("Invalid pinned runtime closure")
    expected=set(hashes)|{"RUNTIME-SHA256SUMS"}
    if {p.name for p in stage.iterdir()}!=expected:
        raise ValueError("Unexpected/missing staged Python member")
    for name in expected:
        path=stage/name
        info=regular(path)
        cap=len(pin) if name=="RUNTIME-SHA256SUMS" else sizes[name]
        if info.st_size!=cap or cap>24*1024*1024:
            raise ValueError("Python member length mismatch")
        with path.open("rb") as stream:data=stream.read(cap+1)
        if len(data)!=cap:
            raise ValueError("Python resource changed during verification")
        if name=="RUNTIME-SHA256SUMS":
            if data!=pin:raise ValueError("Runtime manifest differs from source pin")
        elif hashlib.sha256(data).hexdigest()!=hashes[name]:
            raise ValueError("Runtime hash mismatch")


def main():
    regular(PREPARE)
    spec=importlib.util.spec_from_file_location("prepare_pinned_python",PREPARE)
    provider=importlib.util.module_from_spec(spec)
    spec.loader.exec_module(provider)
    pin,hashes,sizes=provider.pinned_members()  # Only read source pins; no download/stage/exec.
    verified(STAGE,pin,hashes,sizes)
    print("Re-verified exact official staged CPython 3.13.17 x64 closure before inactive v2 hello")


if __name__=="__main__":main()
