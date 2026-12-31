"""Conservative Windows handle candidate, NOT enabled before target-device QA.

The public artifact verifier gates this module behind WINDOWS_DEVICE_VERIFIED.
Only operator-approved local fixed NTFS paths are considered. The strategy
retains every directory handle with no write/delete sharing while validating
the final file handle. Failure, ambiguous metadata or device support denies.
"""
from contextlib import ExitStack
from dataclasses import dataclass
import re
import sys

from .artifacts import (ArtifactError, CHUNK_BYTES, MAX_ARTIFACT_BYTES,
                        _deadline_guard, _stream_digest, valid_artifact_name)

_DIRECTORY = 0x10
# Reparse/device/offline/encrypted/recall attributes are deliberately refused.
_FORBIDDEN = 0x400 | 0x40 | 0x1000 | 0x4000 | 0x40000 | 0x400000
_RESERVED = {"CON", "PRN", "AUX", "NUL", *(f"COM{x}" for x in range(1, 10)),
             *(f"LPT{x}" for x in range(1, 10))}
_VOLUME = re.compile(r"\\\\\?\\Volume\{[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\}\\\Z")
_COMPONENT = re.compile(r"[A-Za-z0-9_ .()-]{1,128}\Z", re.ASCII)


def _path_parts(path):
    if type(path) is not str or len(path) > 1024 or not re.match(r"^[A-Za-z]:\\", path):
        raise ArtifactError("Artifact output directory is not approved.")
    drive, rest = path[:3].upper(), path[3:]
    parts = rest.split("\\")
    if not 1 <= len(parts) <= 64:
        raise ArtifactError("Artifact output directory is not approved.")
    for part in parts:
        if (not _COMPONENT.fullmatch(part) or part in (".", "..") or part.startswith((" ", "."))
                or part.endswith((" ", ".")) or part.split(".", 1)[0].upper() in _RESERVED):
            raise ArtifactError("Artifact output directory is not approved.")
    return drive, parts


@dataclass(frozen=True)
class HandleInfo:
    volume: int
    file_id: int
    attrs: int
    size: int
    links: int
    created: int
    modified: int
    disk: bool


def _identity(info, directory, volume):
    if (not isinstance(info, HandleInfo) or not info.disk or not info.file_id
            or info.volume != volume or info.attrs & _FORBIDDEN
            or bool(info.attrs & _DIRECTORY) != directory):
        raise ArtifactError("Artifact handle is not approved.")
    if directory:
        return (info.volume, info.file_id)
    if info.links != 1 or not 0 < info.size <= MAX_ARTIFACT_BYTES:
        raise ArtifactError("Artifact is not a bounded single regular file.")
    return (info.volume, info.file_id, info.attrs, info.size, info.links, info.created, info.modified)


def _same_path(observed, expected):
    # GUID-normalized path comparison is corroboration in addition to held
    # handles, no-reparse flags and volume/file identity. Not sole authority.
    return type(observed) is str and observed.rstrip("\\").casefold() == expected.rstrip("\\").casefold()


def _verify_with_api(output_dir, name, deadline, api):
    if not valid_artifact_name(name):
        raise ArtifactError("Artifact name must be a single safe basename.")
    drive, parts = _path_parts(output_dir)
    _deadline_guard(deadline)
    guid, serial = api.resolve_fixed_ntfs(drive)
    if not _VOLUME.fullmatch(guid) or not serial:
        raise ArtifactError("Artifact volume is not approved.")
    with ExitStack() as stack:
        ancestors = []
        path = guid
        for component in (None, *parts):
            _deadline_guard(deadline)
            if component is not None:
                path = path.rstrip("\\") + "\\" + component
            handle = api.open_readonly_no_reparse(path, directory=True)
            stack.callback(api.close, handle)
            identity = _identity(api.info(handle), True, serial)
            if not _same_path(api.final_path(handle), path):
                raise ArtifactError("Artifact directory identity could not be verified.")
            ancestors.append((handle, path, identity))
        leaf = path + "\\" + name
        handle = api.open_readonly_no_reparse(leaf, directory=False)
        stack.callback(api.close, handle)
        start = api.info(handle)
        first = _identity(start, False, serial)
        if not _same_path(api.final_path(handle), leaf):
            raise ArtifactError("Artifact identity could not be verified.")
        checksum = _stream_digest(lambda count: api.read(handle, count), start.size, deadline)
        if first != _identity(api.info(handle), False, serial) or not _same_path(api.final_path(handle), leaf):
            raise ArtifactError("Artifact changed during verification.")
        for handle, path, identity in ancestors:
            _deadline_guard(deadline)
            if identity != _identity(api.info(handle), True, serial) or not _same_path(api.final_path(handle), path):
                raise ArtifactError("Artifact output directory changed during verification.")
        if api.resolve_fixed_ntfs(drive) != (guid, serial):
            raise ArtifactError("Artifact volume changed during verification.")
        _deadline_guard(deadline)
        return {"artifact_name": name, "sha256": checksum, "size_bytes": start.size}


class _Win32API:
    """Lazy ctypes binding; Win32 calls cannot run in the Linux fixture."""
    def __init__(self):
        from .artifacts import WINDOWS_DEVICE_VERIFIED
        if sys.platform != "win32" or not WINDOWS_DEVICE_VERIFIED:
            raise ArtifactError("Secure artifact verification is unavailable on this platform.")
        import ctypes as c
        self.c = c
        self.kernel = c.WinDLL("kernel32", use_last_error=True)
        self.DWORD = c.c_uint32
        self.HANDLE = c.c_void_p
        DWORD, HANDLE, BOOL, LPWSTR = self.DWORD, self.HANDLE, c.c_int32, c.c_wchar_p
        pointer = c.POINTER(DWORD)

        class FILETIME(c.Structure):
            _fields_ = [("low", DWORD), ("high", DWORD)]

        class BY_HANDLE_FILE_INFORMATION(c.Structure):
            _fields_ = [("attrs", DWORD), ("created", FILETIME), ("accessed", FILETIME),
                        ("modified", FILETIME), ("volume", DWORD), ("size_high", DWORD),
                        ("size_low", DWORD), ("links", DWORD), ("id_high", DWORD), ("id_low", DWORD)]

        if c.sizeof(BY_HANDLE_FILE_INFORMATION) != 52:
            raise ArtifactError("Unsupported native file information layout.")
        self.INFO = BY_HANDLE_FILE_INFORMATION
        self._invalid = c.c_void_p(-1).value
        self.buffer = c.create_string_buffer(CHUNK_BYTES)

        def bind(name, restype, argtypes):
            fn = getattr(self.kernel, name)
            fn.restype, fn.argtypes = restype, argtypes
            return fn

        self.drive_type = bind("GetDriveTypeW", DWORD, [LPWSTR])
        self.dos_device = bind("QueryDosDeviceW", DWORD, [LPWSTR, LPWSTR, DWORD])
        self.volume_guid = bind("GetVolumeNameForVolumeMountPointW", BOOL, [LPWSTR, LPWSTR, DWORD])
        self.volume_info = bind("GetVolumeInformationW", BOOL, [LPWSTR, LPWSTR, DWORD, pointer, pointer, pointer, LPWSTR, DWORD])
        self.create = bind("CreateFileW", HANDLE, [LPWSTR, DWORD, DWORD, c.c_void_p, DWORD, DWORD, HANDLE])
        self.file_info = bind("GetFileInformationByHandle", BOOL, [HANDLE, c.POINTER(self.INFO)])
        self.file_type = bind("GetFileType", DWORD, [HANDLE])
        self.final_name = bind("GetFinalPathNameByHandleW", DWORD, [HANDLE, LPWSTR, DWORD, DWORD])
        self.read_file = bind("ReadFile", BOOL, [HANDLE, c.c_void_p, DWORD, pointer, c.c_void_p])
        self.close_handle = bind("CloseHandle", BOOL, [HANDLE])

    def resolve_fixed_ntfs(self, drive):
        c = self.c
        if self.drive_type(drive) != 3:  # DRIVE_FIXED
            raise ArtifactError("Artifact volume is not approved.")
        device = c.create_unicode_buffer(1024)
        if not self.dos_device(drive[:2], device, len(device)) or not re.fullmatch(r"\\Device\\HarddiskVolume[0-9]+", device.value):
            raise ArtifactError("Artifact volume is not approved.")
        guid = c.create_unicode_buffer(128)
        if not self.volume_guid(drive, guid, len(guid)) or not _VOLUME.fullmatch(guid.value):
            raise ArtifactError("Artifact volume is not approved.")
        if self.drive_type(guid.value) != 3:
            raise ArtifactError("Artifact volume is not approved.")
        fs = c.create_unicode_buffer(32)
        serial = self.DWORD()
        if (not self.volume_info(guid.value, None, 0, c.byref(serial), None, None, fs, len(fs))
                or fs.value != "NTFS" or not serial.value):
            raise ArtifactError("Artifact volume is not approved.")
        return guid.value, serial.value

    def open_readonly_no_reparse(self, path, directory):
        # OPEN_EXISTING; no WRITE/DELETE sharing for ancestor or leaf.
        # FILE_FLAG_OPEN_REPARSE_POINT opens the final component itself, not a target.
        flags = 0x00200000 | (0x02000000 if directory else 0)
        access = 0x80 if directory else 0x80000000  # READ_ATTRIBUTES / GENERIC_READ
        handle = self.create(path, access, 1, None, 3, flags, None)
        if handle is None or handle == self._invalid:
            raise ArtifactError("Artifact handle could not be opened safely.")
        return handle

    def info(self, handle):
        c = self.c
        value = self.INFO()
        if self.file_type(handle) != 1 or not self.file_info(handle, c.byref(value)):
            raise ArtifactError("Artifact file metadata unavailable.")
        combine = lambda high, low: (high << 32) | low
        return HandleInfo(value.volume, combine(value.id_high, value.id_low), value.attrs,
                          combine(value.size_high, value.size_low), value.links,
                          combine(value.created.high, value.created.low),
                          combine(value.modified.high, value.modified.low), True)

    def final_path(self, handle):
        buffer = self.c.create_unicode_buffer(2048)
        length = self.final_name(handle, buffer, len(buffer), 1)  # normalized GUID path
        if not 0 < length < len(buffer):
            raise ArtifactError("Artifact final path unavailable.")
        return buffer.value

    def read(self, handle, count):
        if not 0 < count <= CHUNK_BYTES:
            raise ArtifactError("Artifact read exceeds the bounded buffer.")
        received = self.DWORD()
        if (not self.read_file(handle, self.buffer, count, self.c.byref(received), None)
                or received.value > count):
            raise ArtifactError("Artifact could not be safely read.")
        return self.buffer[:received.value]

    def close(self, handle):
        if not self.close_handle(handle):
            raise ArtifactError("Artifact handle could not be released.")


def verify_windows(output_dir, name, deadline):
    # Second independent guard: directly importing the private module cannot
    # enable unverified Win32 runtime operations.
    from .artifacts import WINDOWS_DEVICE_VERIFIED
    if sys.platform != "win32" or not WINDOWS_DEVICE_VERIFIED:
        raise ArtifactError("Secure artifact verification is unavailable on this platform.")
    try:
        return _verify_with_api(output_dir, name, deadline, _Win32API())
    except ArtifactError:
        raise
    except (OSError, ValueError, TypeError, AttributeError, OverflowError):
        raise ArtifactError("Artifact could not be safely verified.") from None
