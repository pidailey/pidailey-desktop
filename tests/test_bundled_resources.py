import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest

MODULE = Path(__file__).resolve().parent.parent / "scripts" / "verify-bundled-resources.py"
SPEC = importlib.util.spec_from_file_location("verify_resources", MODULE)
mod = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(mod)


def sha(data):
    return hashlib.sha256(data).hexdigest()


class ResourceClosure(unittest.TestCase):
    def fixture(self, root):
        tauri = root / "src-tauri"
        runtime = tauri / "local-runtime"
        runtime.mkdir(parents=True)
        blob = b"fixture-runtime"
        (runtime / "runtime_entry.py").write_bytes(blob)
        (runtime / "RUNTIME-SHA256SUMS").write_text(f"{sha(blob)}  runtime_entry.py\n", encoding="ascii")
        return tauri

    def test_exact_closure_and_recopy_denied(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tauri = self.fixture(root)
            target = root / "installed"
            target.mkdir()
            self.assertEqual(mod.verify(root, tauri, "linux", target), 2)
            self.assertEqual(mod.verify(root, target, "linux"), 2)
            with self.assertRaisesRegex(ValueError, "already exists"):
                mod.verify(root, tauri, "linux", target)

    def test_missing_added_corrupt_resource(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tauri = self.fixture(root)
            runner = tauri / "local-runtime" / "runtime_entry.py"
            runner.write_bytes(b"changed")
            with self.assertRaisesRegex(ValueError, "hash or length"):
                mod.verify(root, tauri, "linux")
            runner.write_bytes(b"fixture-runtime")
            added = runner.parent / "extra.py"
            added.write_bytes(b"x")
            with self.assertRaisesRegex(ValueError, "Unexpected resource file"):
                mod.verify(root, tauri, "linux")
            added.unlink()
            runner.unlink()
            with self.assertRaisesRegex(ValueError, "Incomplete resource"):
                mod.verify(root, tauri, "linux")

    def test_retired_website_assets_are_rejected(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tauri = self.fixture(root)
            (tauri / "local-workflow-static").mkdir()
            with self.assertRaisesRegex(ValueError, "Retired website resources"):
                mod.verify(root, tauri, "linux")

    def test_symlink_denied_if_supported(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tauri = self.fixture(root)
            runner = tauri / "local-runtime" / "runtime_entry.py"
            outside = root / "outside"
            outside.write_bytes(runner.read_bytes())
            runner.unlink()
            try:
                runner.symlink_to(outside)
            except OSError:
                self.skipTest("symbolic link creation not supported by test user")
            with self.assertRaisesRegex(ValueError, "Nonregular resource|Resource reparse"):
                mod.verify(root, tauri, "linux")


if __name__ == "__main__":
    unittest.main()
