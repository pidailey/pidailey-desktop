import importlib.util
from pathlib import Path
from unittest import TestCase, main
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET

spec = importlib.util.spec_from_file_location("store_manifest", Path(__file__).resolve().parents[1] / "scripts" / "store-manifest.py")
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)

# Synthetic values only. Never submit this as a real publisher identity.
FIXTURE = {
    "MS_STORE_PACKAGE_NAME": "Example.TestApp",
    "MS_STORE_PUBLISHER": "CN=Synthetic Test Publisher",
    "MS_STORE_DISPLAY_NAME": "Synthetic & Test",
    "MS_STORE_PACKAGE_FAMILY": "Example.TestApp_0123456789abc",
}

class StoreManifest(TestCase):
    def test_manifest_exact_identity_and_minimal_capability(self):
        xml = ET.fromstring(mod.manifest(mod.identity(FIXTURE), mod.version("1.0.0.0")))
        ns = {"f": mod.BASE, "u": mod.UAP, "r": mod.RESCAP}
        identity = xml.find("f:Identity", ns)
        self.assertEqual(identity.attrib, {
            "Name": "Example.TestApp", "Publisher": "CN=Synthetic Test Publisher",
            "Version": "1.0.0.0", "ProcessorArchitecture": "x64",
        })
        self.assertEqual(xml.find("f:Properties/f:PublisherDisplayName", ns).text, "Synthetic & Test")
        app = xml.find("f:Applications/f:Application", ns)
        self.assertEqual(app.attrib, {"Id":"Pidailey","Executable":"Pidailey.exe","EntryPoint":"Windows.FullTrustApplication"})
        self.assertEqual(xml.find("f:Dependencies/f:TargetDeviceFamily",ns).get("MinVersion"), "10.0.22000.0")
        self.assertEqual([c.get("Name") for c in xml.find("f:Capabilities",ns)], ["runFullTrust"])
    def test_refuses_missing_or_mismatched_fields(self):
        for key in FIXTURE:
            with self.subTest(key=key), self.assertRaises(ValueError):
                mod.identity({k:v for k,v in FIXTURE.items() if k != key})
        with self.assertRaises(ValueError):
            mod.identity({**FIXTURE, "MS_STORE_PACKAGE_FAMILY": "Other.App_0123456789abc"})
        with self.assertRaises(ValueError):
            mod.identity({**FIXTURE, "MS_STORE_PUBLISHER":"CN=example\nCN=bad"})
    def test_readback_verifies_semantic_identity_and_rejects_changes(self):
        with TemporaryDirectory() as directory:
            output=Path(directory)/"AppxManifest.xml"
            values=mod.identity(FIXTURE)
            output.write_bytes(mod.manifest(values,"1.0.0.0"))
            self.assertTrue(mod.equivalent_manifest(output,values,"1.0.0.0"))
            text=output.read_text()
            output.write_text(text.replace('ProcessorArchitecture="x64"', 'ProcessorArchitecture="arm64"'))
            self.assertFalse(mod.equivalent_manifest(output,values,"1.0.0.0"))
    def test_version_not_preview_number_or_overflow(self):
        for version in ("0.1.1.0","1.0.0","1.0.0.1","01.0.0.0","1.65536.0.0","1.00.0.0"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                mod.version(version)
        self.assertEqual(mod.version("1.2.3.0"), "1.2.3.0")

if __name__ == "__main__":
    main()
