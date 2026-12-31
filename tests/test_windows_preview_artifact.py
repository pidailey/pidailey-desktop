"""Synthetic archive fixtures; never execute/install any artifact."""
import hashlib
import importlib.util
from pathlib import Path
import tempfile
import unittest
import zipfile

source=Path(__file__).resolve().parents[1]/"scripts"/"verify-windows-preview-artifact.py"
spec=importlib.util.spec_from_file_location("verify_win",source)
verifier=importlib.util.module_from_spec(spec)
spec.loader.exec_module(verifier)
name="Pidailey_0.1.1_x64-setup.exe"

class WindowsArtifact(unittest.TestCase):
    def test_exact_manifest_and_member_digest(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory); archive=root/"fixture.zip"; data=b"synthetic fixture only"
            with zipfile.ZipFile(archive,"w") as bundle:
                bundle.writestr(name,data)
                bundle.writestr("SHA256SUMS.txt",hashlib.sha256(data).hexdigest()+"  "+name+"\n")
            verifier.extract_verified(archive,root/"verified","0.1.1","sha256:"+verifier.digest(archive))
            self.assertEqual((root/"verified"/name).read_bytes(),data)
    def test_invalid_digest_or_archive_members_never_accepted(self):
        for case in ("digest","wrong-platform","extra","bad-manifest"):
            with self.subTest(case=case),tempfile.TemporaryDirectory() as directory:
                root=Path(directory);archive=root/"fixture.zip";data=b"fixture"
                member="Pidailey_0.1.1_amd64.deb" if case=="wrong-platform" else name
                with zipfile.ZipFile(archive,"w") as bundle:
                    bundle.writestr(member,data)
                    bundle.writestr("SHA256SUMS.txt",("0"*64 if case=="bad-manifest" else hashlib.sha256(data).hexdigest())+"  "+member+"\n")
                    if case=="extra":bundle.writestr("../unexpected",b"not allowed")
                digest="0"*64 if case=="digest" else verifier.digest(archive)
                with self.assertRaises(RuntimeError):verifier.extract_verified(archive,root/"rejected","0.1.1","sha256:"+digest)
if __name__=="__main__":unittest.main()
