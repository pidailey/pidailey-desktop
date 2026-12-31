import importlib.util
import pathlib
import subprocess
import tempfile
import unittest

HELPER = pathlib.Path(__file__).resolve().parents[1] / "scripts" / "verify-smoke-source.py"
spec = importlib.util.spec_from_file_location("smoke_source", HELPER)
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

class ExactSmokeSource(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = pathlib.Path(self.temp.name) / "repo"
        self.root.mkdir()
        self.git("init", "-q")
        self.git("config", "user.name", "Synthetic Smoke Test")
        self.git("config", "user.email", "synthetic@example.invalid")
        self.write("scripts/verify-bundled-resources.py", "original resource verifier\n")
        self.write("frontend/workflow-local.html", "original application\n")
        self.write("scripts/linux-package-smoke.sh", "original smoke\n")
        self.built = self.commit()
    def git(self, *args):
        return subprocess.run(["git", "-C", str(self.root), *args], check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True).stdout.strip()
    def write(self, name, text):
        f = self.root / name
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text(text, encoding="utf-8")
    def commit(self):
        self.git("add", ".")
        self.git("commit", "-qm", "synthetic fixture")
        return self.git("rev-parse", "HEAD")
    def test_exact_source(self):
        self.assertFalse(m.verify_revision(self.root, self.built, self.built))
        self.assertEqual(m.select(self.root, self.temp.name, self.built, self.built), self.root)
    def test_direct_smoke_only_successor_uses_original_resource_tree(self):
        self.write("scripts/linux-package-smoke.sh", "corrected smoke\n")
        self.write(".github/workflows/desktop-preview-smoke.yml", "corrected smoke workflow\n")
        current = self.commit()
        self.assertTrue(m.verify_revision(self.root, current, self.built))
        selected = m.select(self.root, self.temp.name, current, self.built)
        self.assertNotEqual(selected, self.root)
        self.assertEqual((selected/"scripts/linux-package-smoke.sh").read_text(), "original smoke\n")
        self.assertEqual((selected/"scripts/verify-bundled-resources.py").read_text(), "original resource verifier\n")
    def test_shallow_depth_two_checkout_selects_built_source(self):
        self.write("scripts/linux-package-smoke.sh", "corrected smoke\n")
        current = self.commit()
        clone = pathlib.Path(self.temp.name) / "shallow"
        subprocess.run(["git", "clone", "-q", "--depth", "2", self.root.as_uri(), str(clone)], check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        selected = m.select(clone, self.temp.name, current, self.built)
        self.assertEqual((selected/"scripts/linux-package-smoke.sh").read_text(), "original smoke\n")
        self.assertEqual(m.git(selected, "rev-parse", "HEAD").decode("ascii").strip(), self.built)
    def test_application_difference_denied(self):
        self.write("frontend/workflow-local.html", "modified application\n")
        current = self.commit()
        with self.assertRaisesRegex(RuntimeError, "Non-smoke"):
            m.verify_revision(self.root, current, self.built)
    def test_resource_verifier_difference_denied(self):
        self.write("scripts/verify-bundled-resources.py", "modified verifier\n")
        current = self.commit()
        with self.assertRaisesRegex(RuntimeError, "Non-smoke"):
            m.verify_revision(self.root, current, self.built)
    def test_two_linear_smoke_only_successors(self):
        self.write("scripts/linux-package-smoke.sh", "first correction\n")
        self.commit()
        self.write("scripts/linux-package-smoke.sh", "second correction\n")
        current = self.commit()
        clone = pathlib.Path(self.temp.name) / "shallow-three"
        subprocess.run(["git", "clone", "-q", "--depth", "3", self.root.as_uri(), str(clone)], check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        selected = m.select(clone, self.temp.name, current, self.built)
        self.assertEqual(m.git(selected, "rev-parse", "HEAD").decode("ascii").strip(), self.built)
    def test_three_successors_denied(self):
        for i in range(3):
            self.write("scripts/linux-package-smoke.sh", f"correction {i}\n")
            current = self.commit()
        with self.assertRaisesRegex(RuntimeError, "bounded smoke-only"):
            m.verify_revision(self.root, current, self.built)
    def test_exact_named_third_hop_exception_only(self):
        chain=[]
        for i in range(3):
            self.write("scripts/linux-package-smoke.sh", f"correction {i}\n")
            chain.append(self.commit())
        exact={self.built:(chain[1],chain[0])}
        self.assertTrue(m.verify_revision(self.root, chain[2], self.built, reviewed_extra_chain=exact))
        reversed_chain={self.built:(chain[0],chain[1])}
        with self.assertRaisesRegex(RuntimeError, "Unexpected reviewed smoke-only"):
            m.verify_revision(self.root, chain[2], self.built, reviewed_extra_chain=reversed_chain)
        with self.assertRaisesRegex(RuntimeError, "bounded smoke-only"):
            m.verify_revision(self.root, chain[2], self.built, reviewed_extra_chain={})
    def test_intermediate_reverted_app_change_denied(self):
        self.write("frontend/workflow-local.html", "intermediate application change\n")
        self.commit()
        self.write("frontend/workflow-local.html", "original application\n")
        self.write("scripts/linux-package-smoke.sh", "corrected smoke\n")
        current = self.commit()
        with self.assertRaisesRegex(RuntimeError, "Non-smoke"):
            m.verify_revision(self.root, current, self.built)
    def test_dirty_or_mismatched_checkout_denied(self):
        self.write("scripts/linux-package-smoke.sh", "dirty\n")
        with self.assertRaisesRegex(RuntimeError, "modified"):
            m.verify_revision(self.root, self.built, self.built)
        with self.assertRaisesRegex(RuntimeError, "checkout mismatch"):
            m.verify_revision(self.root, "a"*40, self.built)
    def test_deleting_smoke_file_denied(self):
        (self.root/"scripts/linux-package-smoke.sh").unlink()
        current = self.commit()
        with self.assertRaisesRegex(RuntimeError, "Non-smoke"):
            m.verify_revision(self.root, current, self.built)
if __name__ == "__main__":
    unittest.main()
