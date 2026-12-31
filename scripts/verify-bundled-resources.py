#!/usr/bin/env python3
"""Verify/copy only source-pinned Tauri resources; no network, execution or signing."""
from __future__ import annotations
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat

ROOT = Path(__file__).resolve().parent.parent
HEX = re.compile(r"[a-f0-9]{64}\Z")
SAFE = re.compile(r"[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*\Z")
REPARSE = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
PYTHON_VERSION = "3.13.17"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def ordinary(path: Path, directory: bool) -> os.stat_result:
    meta = path.lstat()
    require(not getattr(meta, "st_file_attributes", 0) & REPARSE
            and (stat.S_ISDIR(meta.st_mode) if directory else stat.S_ISREG(meta.st_mode)),
            "Nonregular resource or reparse point")
    return meta


def safe(name: str) -> bool:
    return bool(SAFE.fullmatch(name)) and all(part not in ("..", ".") for part in PurePosixPath(name).parts)


def bounded(path: Path, cap: int) -> bytes:
    meta = ordinary(path, False)
    require(0 <= meta.st_size <= cap, "Unexpected resource size")
    with path.open("rb") as stream:
        result = stream.read(meta.st_size + 1)
    require(len(result) == meta.st_size, "Resource changed or incomplete")
    return result


def digest(content: bytes) -> str:
    return hashlib.sha256(content).hexdigest()


def parse_digest_lines(raw: bytes) -> dict[str, str]:
    result = {}
    for line in raw.decode("ascii").splitlines():
        checksum, sep, name = line.partition("  ")
        require(sep and HEX.fullmatch(checksum) and safe(name)
                and name.lower() not in {n.lower() for n in result}, "Invalid manifest member")
        result[name] = checksum
    require(result, "Empty manifest")
    return result


def parse_size_lines(raw: bytes) -> dict[str, int]:
    result = {}
    for line in raw.decode("ascii").splitlines():
        size, sep, name = line.partition("  ")
        require(sep and re.fullmatch(r"[0-9]{1,8}", size) and safe(name)
                and name not in result, "Invalid size pin")
        result[name] = int(size)
    return result


def specs(source: Path, platform: str) -> dict[str, dict[str, tuple[str, int | None]]]:
    tauri = source / "src-tauri"
    runtime_pin = bounded(tauri / "local-runtime" / "RUNTIME-SHA256SUMS", 16384)
    runtime = {name: (hash_, None) for name, hash_ in parse_digest_lines(runtime_pin).items()}
    require("RUNTIME-SHA256SUMS" not in runtime and "runtime_entry.py" in runtime,
            "Invalid runtime pin closure")
    runtime["RUNTIME-SHA256SUMS"] = (digest(runtime_pin), len(runtime_pin))

    static_pin = bounded(tauri / "local-workflow-static" / "manifest.json", 65536)
    # Compare source manifest to the immutable Rust literal used by the app.
    rust = bounded(tauri / "src" / "local_workflow_static.rs", 1024 * 1024).decode("utf-8")
    literals = re.findall(r'pub const MANIFEST_SHA256: &str = "([a-f0-9]{64})";', rust)
    require(literals == [digest(static_pin)], "Static manifest differs from compiled pin")
    obj = json.loads(static_pin)
    require(obj["schema"] == 1 and isinstance(obj["files"], dict), "Invalid static manifest")
    assets = {}
    for row in obj["files"].values():
        name, sha, size = row["file"], row["sha256"], row["bytes"]
        require(safe(name) and HEX.fullmatch(sha) and type(size) is int and 0 < size <= 32 * 1024**2
                and name.lower() not in {n.lower() for n in assets}, "Invalid static asset pin")
        assets[name] = (sha, size)
    require("manifest.json" not in assets, "Static manifest name collision")
    assets["manifest.json"] = (digest(static_pin), len(static_pin))
    result = {"local-runtime": runtime, "local-workflow-static": assets}

    if platform == "windows":
        pin = bounded(source / "scripts" / f"windows-python-{PYTHON_VERSION}.sha256", 32768).replace(b"\r\n", b"\n")
        sizes = parse_size_lines(bounded(source / "scripts" / f"windows-python-{PYTHON_VERSION}.sizes", 32768))
        digests = parse_digest_lines(pin)
        require(len(digests) == 34 and digests.keys() == sizes.keys(), "Incomplete Python pins")
        python = {name: (sha, sizes[name]) for name, sha in digests.items()}
        require("python.exe" in python and "RUNTIME-SHA256SUMS" not in python, "Invalid Python manifest")
        python["RUNTIME-SHA256SUMS"] = (digest(pin), len(pin))
        result["windows-python"] = python
    return result


def inspect(root: Path, expected: dict[str, tuple[str, int | None]]) -> None:
    ordinary(root, True)
    dirs = {str(p) for name in expected for p in PurePosixPath(name).parents if str(p) != "."}
    found = set()

    def walk(path: Path, relative=""):
        for child in path.iterdir():
            n = relative + child.name
            require(safe(n), "Unsafe resource path")
            m = child.lstat()
            require(not getattr(m, "st_file_attributes", 0) & REPARSE, "Resource reparse point")
            if stat.S_ISDIR(m.st_mode):
                require(n in dirs, "Unexpected resource directory")
                walk(child, n + "/")
            else:
                require(n in expected and n not in found, "Unexpected resource file")
                sha, size = expected[n]
                content = bounded(child, size if size is not None else 1024**2)
                require((size is None or len(content) == size) and digest(content) == sha,
                        "Resource hash or length mismatch")
                found.add(n)
    walk(root)
    require(found == expected.keys(), "Incomplete resource closure")


def verify(source: Path, resource_root: Path, platform: str, destination: Path | None = None):
    expected = specs(source, platform)
    ordinary(resource_root, True)
    for directory, pins in expected.items():
        inspect(resource_root / directory, pins)
    if destination is not None:
        ordinary(destination, True)
        require(all(not (destination / d).exists() and not (destination / d).is_symlink()
                    for d in expected), "Resource destination already exists")
        for directory, pins in expected.items():
            target = destination / directory
            target.mkdir()
            for name, (sha, size) in pins.items():
                data = bounded(resource_root / directory / name, size if size is not None else 1024**2)
                require((size is None or len(data) == size) and digest(data) == sha,
                        "Resource changed during copy")
                out = target / name
                out.parent.mkdir(parents=True, exist_ok=True)
                with out.open("xb") as stream:
                    stream.write(data)
            inspect(target, pins)
    return sum(len(pins) for pins in expected.values())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--platform", choices=("windows", "linux"), required=True)
    p.add_argument("--resource-root", type=Path, required=True)
    p.add_argument("--copy-to", type=Path)
    args = p.parse_args()
    n = verify(ROOT, args.resource_root, args.platform, args.copy_to)
    print(f"Verified {n} exact bundled {args.platform} resource files and closure")


if __name__ == "__main__":
    main()
