"""Synthetic release consistency tests; not signer or Windows build proof."""
import base64,hashlib,importlib.util,pathlib,tempfile,unittest,zipfile
spec=importlib.util.spec_from_file_location("pincheck",pathlib.Path(__file__).resolve().parent.parent/"scripts"/"verify-windows-mcp-release-pin.py")
m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
class PinCheck(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.root=pathlib.Path(self.temp.name)
        self.native=self.root/"pidailey.exe";self.native.write_bytes(b"synthetic native fixture")
        self.digest=hashlib.sha256(self.native.read_bytes()).hexdigest()
        self.wheel=self.root/"pidailey_local_mcp-0.1.2-py3-none-any.whl"
    def tearDown(self):self.temp.cleanup()
    def wheel_for(self,assignment):
        source=(assignment+"\n").encode()
        record=m.SOURCE+",sha256="+base64.urlsafe_b64encode(hashlib.sha256(source).digest()).decode().rstrip("=")+","+str(len(source))+"\n"
        with zipfile.ZipFile(self.wheel,"w") as z:
            z.writestr(m.SOURCE,source);z.writestr("pidailey_local_mcp-0.1.2.dist-info/RECORD",record)
        return hashlib.sha256(self.wheel.read_bytes()).hexdigest()
    def test_exact_single_literal_pin(self):
        sha=self.wheel_for(m.PIN+': frozenset[str] = frozenset({"'+self.digest+'"})')
        self.assertTrue(m.verify(self.native,self.wheel,self.digest,sha))
    def test_default_empty_dynamic_or_wrong_pin_denied(self):
        for expression in ("frozenset()", "frozenset(os.environ['PIN'])", 'frozenset({"'+"0"*64+'"})','frozenset({"'+self.digest+'","'+"0"*64+'"})'):
            sha=self.wheel_for(m.PIN+": frozenset[str] = "+expression)
            with self.subTest(expression=expression),self.assertRaises(ValueError):m.verify(self.native,self.wheel,self.digest,sha)
    def test_digest_mismatch_denied(self):
        sha=self.wheel_for(m.PIN+': frozenset[str] = frozenset({"'+self.digest+'"})')
        with self.assertRaises(ValueError):m.verify(self.native,self.wheel,self.digest,"0"*64)
        self.native.write_bytes(b"changed")
        with self.assertRaises(ValueError):m.verify(self.native,self.wheel,self.digest,sha)
if __name__=="__main__":unittest.main()
