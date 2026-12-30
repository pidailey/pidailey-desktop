import datetime as dt
import hashlib
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

spec=importlib.util.spec_from_file_location("verify_native_update",Path(__file__).resolve().parent.parent/"scripts"/"verify-native-update.py")
m=importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
NOW=dt.datetime(2027,1,1,tzinfo=dt.timezone.utc)

def manifest():
    return {"schema":1,"repository":m.REPOSITORY,"channel":"stable","version":"1.2.3","tag":"v1.2.3","commit":"a"*40,
            "issued_at":"2026-12-31T01:00:00Z","expires_at":"2027-01-03T00:00:00Z",
            "artifact":{"target":"windows-x64","name":"Pidailey-windows-x64-1.2.3.exe","sha256":hashlib.sha256(b"fixture").hexdigest(),"bytes":7}}
def raw(obj):
    return json.dumps(obj,separators=(",",":")).encode()

class NativeUpdateTests(unittest.TestCase):
    def test_stable_metadata(self):
        self.assertEqual(m.validate_manifest(raw(manifest()),"1.2.2",NOW)["version"],"1.2.3")
        self.assertEqual(m.artifact_url("1.2.3"),"https://github.com/pidailey/pidailey-desktop/releases/download/v1.2.3/Pidailey-windows-x64-1.2.3.exe")

    def test_fail_closed(self):
        policy=(m.ROOT/"native-updates"/"trust.json").read_bytes()
        with self.assertRaises(m.Rejected): m.load_policy(policy)
        for version in ("1.2.3","1.2.4"):
            with self.assertRaises(m.Rejected): m.validate_manifest(raw(manifest()),version,NOW)
        for field,value in (("channel","preview"),("repository","other/repo"),("tag","v1.2.2"),("version","01.2.3"),
                            ("commit","a"*39),("schema",True),("issued_at","2027-02-01T00:00:00Z"),("expires_at","2026-12-31T01:01:00Z")):
            obj=manifest(); obj[field]=value
            with self.subTest(field=field),self.assertRaises(m.Rejected): m.validate_manifest(raw(obj),"1.2.2",NOW)
        for field,value in (("name","../payload.exe"),("target","linux-x64"),("bytes",True),("sha256","x"*64),("bytes",m.MAX_BYTES+1),("url","https://untrusted.invalid/")):
            obj=manifest(); obj["artifact"][field]=value
            with self.subTest(field=field),self.assertRaises(m.Rejected): m.validate_manifest(raw(obj),"1.2.2",NOW)
        with self.assertRaises(m.Rejected): m.strict_json(b'{"schema":1,"schema":2}')

    def test_binary_verification(self):
        with tempfile.TemporaryDirectory() as t:
            root=Path(t); record=manifest()["artifact"]; a=root/record["name"]; a.write_bytes(b"fixture")
            m.copy_verified_artifact(a,root/"copy",record)
            self.assertEqual((root/"copy").read_bytes(),b"fixture")
            a.write_bytes(b"TAMPER!")
            with self.assertRaises(m.Rejected): m.copy_verified_artifact(a,root/"bad",record)

    def test_ed25519_trust_and_signature(self):
        self.assertIsNotNone(shutil.which("openssl"),"OpenSSL required for signature tests")
        with tempfile.TemporaryDirectory() as t:
            p=Path(t)
            def cmd(*args):
                subprocess.run(["openssl",*map(str,args)],check=True,capture_output=True)
            cmd("genpkey","-algorithm","ED25519","-out",p/"fixture.key")
            cmd("pkey","-in",p/"fixture.key","-pubout","-out",p/"fixture.pub")
            data=raw(manifest()); (p/"m.json").write_bytes(data)
            cmd("pkeyutl","-sign","-inkey",p/"fixture.key","-rawin","-in",p/"m.json","-out",p/"m.sig")
            pub=(p/"fixture.pub").read_bytes(); sig=(p/"m.sig").read_bytes()
            policy={"manifest_public_key_sha256":hashlib.sha256(pub).hexdigest()}
            m.verified_manifest(data,sig,pub,policy,"1.2.2",NOW)
            with self.assertRaises(m.Rejected): m.verified_manifest(data+b" ",sig,pub,policy,"1.2.2",NOW)
            with self.assertRaises(m.Rejected): m.verified_manifest(data,bytes(64),pub,policy,"1.2.2",NOW)
            with self.assertRaises(m.Rejected): m.verified_manifest(data,sig,pub,{"manifest_public_key_sha256":"0"*64},"1.2.2",NOW)

if __name__=="__main__": unittest.main()
