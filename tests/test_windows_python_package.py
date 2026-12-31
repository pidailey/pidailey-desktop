"""Build-stage verifier tests. No download or Windows interpreter required."""
import importlib.util
import io
import pathlib
import tempfile
import unittest
import zipfile
from unittest.mock import patch

SCRIPT = pathlib.Path(__file__).resolve().parent.parent / "scripts" / "prepare-windows-python.py"
SPEC = importlib.util.spec_from_file_location("prepare_python", SCRIPT)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


class WindowsPythonPackageTests(unittest.TestCase):
    def test_real_pins_are_complete(self):
        pin, digests, sizes = mod.pinned_members()
        self.assertEqual(len(digests), 34)
        self.assertEqual(sum(sizes.values()), 22640861)
        self.assertTrue(pin.endswith(b"\n") and b"\r" not in pin)
        for name in ("python.exe", "python313.zip", "python313._pth", "sqlite3.dll", "_sqlite3.pyd", "_ctypes.pyd", "libffi-8.dll", "LICENSE.txt"):
            self.assertIn(name, digests)

    def test_wrong_archive_denied(self):
        with tempfile.TemporaryDirectory() as root:
            source = pathlib.Path(root) / "bad.zip"
            source.write_bytes(b"bad")
            with self.assertRaisesRegex(ValueError, "archive SHA-256 mismatch"):
                mod.archive_bytes(source)

    def test_rejects_unexpected_archive_and_existing_destination(self):
        memory = io.BytesIO()
        with zipfile.ZipFile(memory, "w") as archive:
            archive.writestr("unexpected.txt", "x")
        with tempfile.TemporaryDirectory() as root:
            target = pathlib.Path(root) / "python"
            with self.assertRaisesRegex(ValueError, "member set mismatch"):
                mod.extract_runtime(memory.getvalue(), target)
            self.assertFalse(target.exists())
            target.mkdir()
            with self.assertRaisesRegex(ValueError, "already exist"):
                mod.extract_runtime(memory.getvalue(), target)


if __name__ == "__main__":
    unittest.main()
