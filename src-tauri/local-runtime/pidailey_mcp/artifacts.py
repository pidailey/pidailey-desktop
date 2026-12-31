"""Bounded local artifact manifest verification, no content exposure.

The caller supplies the operator-approved output directory for an authorized
run. Only a basename comes from the MCP tool. This is a point-in-time manifest,
not a lock on later changes to the artifact. Windows and platforms without
descriptor-relative no-follow operations fail closed.
"""
from __future__ import annotations

import hashlib
import os
from pathlib import Path
import re
import stat
import sys
import time

MAX_ARTIFACT_BYTES = 2 * 1024 * 1024 * 1024
CHUNK_BYTES = 256 * 1024
MAX_VERIFY_SECONDS = 120
WINDOWS_DEVICE_VERIFIED = False  # requires reviewed native Win10/11 QA
_BASENAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}\Z", re.ASCII)
_RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{x}" for x in range(1, 10)),
             *(f"LPT{x}" for x in range(1, 10))}


class ArtifactError(Exception):
    """Sanitized failure: never include local path, user content, or OS error."""


def valid_artifact_name(name: object) -> bool:
    return (type(name) is str and _BASENAME.fullmatch(name) is not None
            and not name.endswith(".") and name.split(".", 1)[0].upper() not in _RESERVED)


def _supported() -> bool:
    return (os.name == "posix"
            and all(hasattr(os, flag) for flag in ("O_NOFOLLOW", "O_DIRECTORY", "O_NONBLOCK"))
            and os.open in os.supports_dir_fd
            and os.stat in os.supports_dir_fd and os.stat in os.supports_follow_symlinks)


def _open_directory(path: Path) -> int:
    """Open all path components without following symlinks, from filesystem root."""
    if path.anchor != "/" or any(part in ("", ".", "..") for part in path.parts[1:]):
        raise ArtifactError("Artifact output directory is not approved.")
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | getattr(os, "O_CLOEXEC", 0)
    descriptor = os.open("/", flags)
    try:
        for part in path.parts[1:]:
            next_descriptor = os.open(part, flags, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = next_descriptor
        return descriptor
    except BaseException:
        os.close(descriptor)
        raise


def _directory_identity(info: os.stat_result) -> tuple[int, int]:
    if not stat.S_ISDIR(info.st_mode):
        raise ArtifactError("Artifact output directory is not approved.")
    return info.st_dev, info.st_ino


def _file_identity(info: os.stat_result) -> tuple[int, ...]:
    """Reject nonregular, multiply-linked, empty and oversized files."""
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise ArtifactError("Artifact is not a single regular file.")
    if not 0 < info.st_size <= MAX_ARTIFACT_BYTES:
        raise ArtifactError("Artifact size is outside the allowed range.")
    return (info.st_dev, info.st_ino, info.st_mode, info.st_nlink, info.st_size,
            info.st_mtime_ns, info.st_ctime_ns)


def _deadline_guard(deadline: float) -> None:
    if time.monotonic() >= deadline:
        raise ArtifactError("Artifact verification exceeded its time limit.")


def _stream_digest(read, size: int, deadline: float) -> str:
    """One hash pass with fixed-size reads; deadline is cooperative between reads."""
    if not 0 < size <= MAX_ARTIFACT_BYTES:
        raise ArtifactError("Artifact size is outside the allowed range.")
    hasher = hashlib.sha256()
    remaining = size
    while remaining:
        _deadline_guard(deadline)
        requested = min(CHUNK_BYTES, remaining)
        data = read(requested)
        if not data or len(data) > requested:
            raise ArtifactError("Artifact changed during verification.")
        remaining -= len(data)
        hasher.update(data)
    _deadline_guard(deadline)
    if read(1):
        raise ArtifactError("Artifact changed during verification.")
    _deadline_guard(deadline)
    return hasher.hexdigest()


def _read_manifest(folder: int, name: str, deadline: float) -> dict[str, str | int]:
    # Precheck avoids knowingly opening special files. Relative no-follow open
    # and a second identity check reject path replacement before hashing.
    before = os.stat(name, dir_fd=folder, follow_symlinks=False)
    initial = _file_identity(before)
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | getattr(os, "O_CLOEXEC", 0)
    descriptor = os.open(name, flags, dir_fd=folder)
    try:
        if _file_identity(os.fstat(descriptor)) != initial:
            raise ArtifactError("Artifact changed during verification.")
        checksum = _stream_digest(lambda count: os.read(descriptor, count), before.st_size, deadline)
        after = _file_identity(os.fstat(descriptor))
        named = _file_identity(os.stat(name, dir_fd=folder, follow_symlinks=False))
        if initial != after or initial != named:
            raise ArtifactError("Artifact changed during verification.")
        return {"artifact_name": name, "sha256": checksum, "size_bytes": before.st_size}
    finally:
        os.close(descriptor)


def verify_artifact(output_dir: Path, artifact_name: str) -> dict[str, str | int]:
    """Read and hash one approved output file, returning only relative manifest data.

    No content, absolute path, directory listing, execution, copy or deletion.
    The operator-supplied directory must be absolute and already scoped to the
    authenticated run/assignment; the store is responsible for that authority.
    """
    if not valid_artifact_name(artifact_name):
        raise ArtifactError("Artifact name must be a single safe basename.")
    deadline = time.monotonic() + MAX_VERIFY_SECONDS
    if sys.platform == "win32":
        if not WINDOWS_DEVICE_VERIFIED:
            raise ArtifactError("Secure artifact verification is unavailable on this platform.")
        from .windows_artifacts import verify_windows
        return verify_windows(str(output_dir), artifact_name, deadline)
    if not _supported():
        # Win32 CreateFileW alone is insufficient: intermediate reparse points
        # and path replacement require a separately reviewed native handle walk.
        raise ArtifactError("Secure artifact verification is unavailable on this platform.")
    try:
        directory = Path(output_dir)
        folder = _open_directory(directory)
        try:
            original_folder = _directory_identity(os.fstat(folder))
            manifest = _read_manifest(folder, artifact_name, deadline)
            # Read back the configured directory itself without following links;
            # reject a replaced or renamed run output path during the operation.
            current = _open_directory(directory)
            try:
                if _directory_identity(os.fstat(current)) != original_folder:
                    raise ArtifactError("Artifact output directory changed during verification.")
            finally:
                os.close(current)
            _deadline_guard(deadline)
            return manifest
        finally:
            os.close(folder)
    except ArtifactError:
        raise
    except (OSError, TypeError, ValueError, OverflowError):
        raise ArtifactError("Artifact could not be safely verified.") from None
