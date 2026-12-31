"""Build-only staging of the official isolated Windows Python x64 runtime."""
from __future__ import annotations

import argparse
import hashlib
import io
import pathlib
import re
import stat
import tempfile
import urllib.request
import zipfile

VERSION = "3.13.17"
ARCHIVE_SHA256 = "9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38"
URL = f"https://www.python.org/ftp/python/{VERSION}/python-{VERSION}-embed-amd64.zip"
MAX_ARCHIVE = 12 * 1024 * 1024
MAX_UNPACKED = 24 * 1024 * 1024
ROOT = pathlib.Path(__file__).resolve().parent.parent
PIN = ROOT / "scripts" / f"windows-python-{VERSION}.sha256"
SIZE_PIN = ROOT / "scripts" / f"windows-python-{VERSION}.sizes"
MANIFEST = "RUNTIME-SHA256SUMS"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        raise ValueError("Python distribution redirected")


def pinned_members() -> tuple[bytes, dict[str, str], dict[str, int]]:
    pin = PIN.read_bytes()
    # Git's Windows CRLF checkout is normalized for resource-manifest compatibility.
    pin = pin.replace(b"\r\n", b"\n")
    entries = {}
    for line in pin.decode("ascii").splitlines():
        match = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9_.-]+)", line)
        if not match:
            raise ValueError("Malformed source-pinned runtime manifest")
        digest, name = match.groups()
        if name in (".", "..", MANIFEST) or name.lower() in {n.lower() for n in entries}:
            raise ValueError("Duplicate or prohibited runtime member")
        entries[name] = digest
    if len(entries) != 34:
        raise ValueError("Runtime source pin incomplete")
    sizes = {}
    for line in SIZE_PIN.read_text(encoding="ascii").splitlines():
        match = re.fullmatch(r"([0-9]{1,8})  ([A-Za-z0-9_.-]+)", line)
        if not match or match.group(2) in sizes:
            raise ValueError("Malformed runtime size pin")
        sizes[match.group(2)] = int(match.group(1))
    if sizes.keys() != entries.keys() or sum(sizes.values()) > MAX_UNPACKED:
        raise ValueError("Runtime size pin incomplete")
    return pin, entries, sizes


def archive_bytes(path: pathlib.Path | None) -> bytes:
    if path is not None:
        with path.open("rb") as stream:
            data = stream.read(MAX_ARCHIVE + 1)
    else:
        opener = urllib.request.build_opener(NoRedirect)
        with opener.open(URL, timeout=40) as stream:
            if stream.geturl() != URL:
                raise ValueError("Runtime download origin mismatch")
            data = stream.read(MAX_ARCHIVE + 1)
    if len(data) > MAX_ARCHIVE or hashlib.sha256(data).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("Runtime archive SHA-256 mismatch")
    return data


def extract_runtime(data: bytes, destination: pathlib.Path) -> None:
    pin, expected, sizes = pinned_members()
    if destination.exists() or destination.is_symlink():
        raise ValueError("Runtime staging destination must not already exist")
    if destination.parent.is_symlink() or not destination.parent.is_dir():
        raise ValueError("Runtime staging parent must be an existing directory")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        infos = archive.infolist()
        if len(infos) != len(expected) or {i.filename for i in infos} != expected.keys():
            raise ValueError("Runtime archive member set mismatch")
        if sum(i.file_size for i in infos) > MAX_UNPACKED:
            raise ValueError("Runtime archive expanded size exceeds bound")
        # Stage into a new private temporary sibling. A failed validation never
        # publishes a partially extracted interpreter.
        with tempfile.TemporaryDirectory(prefix="python-stage-", dir=destination.parent) as temp:
            stage = pathlib.Path(temp) / "runtime"
            stage.mkdir()
            for info in infos:
                unix_type = stat.S_IFMT(info.external_attr >> 16)
                if info.is_dir() or unix_type not in (0, stat.S_IFREG) or info.flag_bits & 1:
                    raise ValueError("Invalid runtime archive member type")
                if info.file_size != sizes[info.filename]:
                    raise ValueError("Runtime member size mismatch")
                content = archive.read(info)
                if hashlib.sha256(content).hexdigest() != expected[info.filename]:
                    raise ValueError("Runtime member SHA-256 mismatch")
                with (stage / info.filename).open("xb") as target:
                    target.write(content)
            (stage / MANIFEST).write_bytes(pin)
            if destination.exists() or destination.is_symlink():
                raise ValueError("Runtime staging destination already exists")
            stage.rename(destination)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=pathlib.Path, help="Optional previously downloaded official ZIP")
    parser.add_argument("--destination", type=pathlib.Path, default=ROOT / "src-tauri" / "windows-python")
    args = parser.parse_args()
    extract_runtime(archive_bytes(args.archive), args.destination)
    print(f"Staged verified CPython {VERSION} x64, 34 file closure, no site packages")


if __name__ == "__main__":
    main()
