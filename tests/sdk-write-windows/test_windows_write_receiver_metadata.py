"""Source-only pure Python Windows v2 metadata/marker checks; not native test."""
import ast
from importlib.util import module_from_spec,spec_from_file_location
from pathlib import Path
import subprocess
import unittest

ROOT=Path(__file__).resolve().parents[2]/"src-tauri/src"
WINDOWS=ROOT/"sdk_handoff_write_windows_receiver.py"
spec=spec_from_file_location("write_windows",WINDOWS)
module=module_from_spec(spec);spec.loader.exec_module(module)

class Metadata(unittest.TestCase):
    def test_one_bounded_bootstrap(self):
        valid=b'{"v":1,"pid":7,"read":80,"write":81}\n'
        self.assertEqual(module._windows_bootstrap_metadata(valid,7,10,2**64-1),(80,81))
        for bad in (valid+valid,valid[:-1],b'{"v":1,"pid":8,"read":80,"write":81}\n',
                    b'{"v":1,"pid":7,"read":80,"write":80}\n',b'{"v":1,"pid":7,"read":10,"write":81}\n',
                    b'{"v":1,"pid":7,"read":true,"write":81}\n',b'{"v":1,"v":1,"pid":7,"read":80,"write":81}\n',
                    b'{"v":1,"pid":7,"read":80,"write":81,"account":"no"}\n'):
            with self.subTest(bad=bad),self.assertRaises(module.Denied):
                module._windows_bootstrap_metadata(bad,7,10,2**64-1)
    def test_numeric_arguments_only_and_commandline_bound(self):
        self.assertEqual(module._windows_metadata(["10","123","133123456789012345"]), (10,123,133123456789012345))
        for bad in (["1","123","1"],["10","4294967296","1"],["10","123","../path"],["10","123","1","token"]):
            with self.assertRaises(module.Denied):module._windows_metadata(bad)
        source=WINDOWS.read_text()
        command=[r"C:\Program Files\Pidailey\windows-python\python.exe","-I","-B","-c",source,
                 "--desktop-handoff-windows-write-bootstrap-v2",str(2**64-2),str(2**32-1),str(2**64-1)]
        units=len(subprocess.list2cmdline(command).encode("utf-16-le"))//2+2*len(command)+1
        self.assertLess(units,32767)
    def test_common_protocol_and_distinct_native_marker(self):
        # Linux receiver remains exact in future overlay. Compare all common
        # UI/typed protocol function syntax, excluding accept/main OS adapter.
        linux=ROOT/"sdk_handoff_write_receiver.py"
        def nodes(path):
            return {n.name:ast.dump(n,include_attributes=False) for n in ast.parse(path.read_text()).body
                    if isinstance(n,(ast.FunctionDef,ast.ClassDef)) and n.name not in ("accept",)}
        a=nodes(linux);b=nodes(WINDOWS)
        for name,body in a.items():self.assertEqual(b[name],body,name)
        native=(ROOT/"sdk_handoff_windows.rs").read_text()
        self.assertIn('Self::Read=>"--desktop-handoff-windows-bootstrap"',native)
        self.assertIn('Self::Write=>"--desktop-handoff-windows-write-bootstrap-v2"',native)
        self.assertIn('include_str!("sdk_handoff_write_windows_receiver.py")',native)
        self.assertIn("actual_bundled_windows_write_child_hello",(ROOT/"sdk_handoff_write_windows_transport.rs").read_text())
if __name__=="__main__":unittest.main()
