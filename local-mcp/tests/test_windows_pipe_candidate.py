"""Portable contract/mock checks, not Windows OS verification."""
import ctypes as c
import sys
import unittest
from pathlib import Path

# Direct Windows CI invocation uses exact isolated bundled CPython; Linux
# discovery keeps its existing trusted test PYTHONPATH.
if __name__=="__main__" and sys.platform=="win32":
    if sys.version_info[:3]!=(3,13,17) or not (sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode):
        raise SystemExit("Windows pure fixture requires exact isolated bundled CPython")
    _source=Path(__file__).resolve(strict=True).parent.parent/"src"
    _expected_python=_source.parent.parent/"src-tauri"/"windows-python"/"python.exe"
    if not _source.is_dir() or Path(sys.executable).resolve(strict=True)!=_expected_python.resolve(strict=True):
        raise SystemExit("Windows pure fixture source/interpreter mismatch")
    sys.path.insert(0,str(_source))

from unittest.mock import patch,Mock
from pidailey_local_mcp import windows_pipe_candidate as w
from pidailey_local_mcp.wire import Unavailable,send,recv
from pidailey_local_mcp.client import BrokerClient

class CandidateTest(unittest.TestCase):
    def test_exact_local_pipe_only(self):
        path=w.PIPE_PREFIX+"a"*32
        self.assertTrue(w.valid_displayed_pipe(path))
        for bad in (r"\\host\pipe\Pidailey.MCP."+"a"*32, r"\\.\pipe\other."+"a"*32,
                    path+"\\extra",path+"\n",path.upper(),path[:-1],None,b"path",w.PIPE_PREFIX+"g"*32):
            with self.subTest(bad=bad):self.assertFalse(w.valid_displayed_pipe(bad))
    def test_no_release_pin_no_pipe_creation(self):
        with patch.object(w,"_Api",side_effect=AssertionError("must not initialize Win32")):
            with self.assertRaises(Unavailable):w.connect_approved_pipe(w.PIPE_PREFIX+"a"*32)
            with self.assertRaises(Unavailable):w._connect("remote",frozenset({"a"*64}))
            with self.assertRaises(Unavailable):w._connect(w.PIPE_PREFIX+"a"*32,frozenset({"wrong"}))
    def test_os_observed_image_path_only(self):
        self.assertTrue(w._absolute_image(r"C:\Users\Owner\Programs\Pidailey\pidailey.exe"))
        for bad in (r"\\host\share\x.exe",r"\\?\C:\x.exe",r"C:\..\x.exe",r"C:\x.exe:stream",r"C:\foo.\x.exe","C:\\foo\\x.exe\n"):
            self.assertFalse(w._absolute_image(bad))
    def test_same_response_deadline_and_no_retry(self):
        api=Mock();pipe=w.WindowsPipe(api,101,102,123,w._Identity("u","l",1),103,9,"path",None)
        pipe._alive=Mock()
        deadlines=[]
        payload=b'{"v":1,"seq":1,"ok":true,"data":{"scope":"local_only","runs":[]}}'
        response=bytearray(len(payload).to_bytes(4,"big")+payload)
        def io(buf,size,writing,deadline):
            if writing:return min(size,3)
            deadlines.append(deadline);n=min(size,2);c.memmove(buf,bytes(response[:n]),n);del response[:n];return n
        pipe._io=io
        client=BrokerClient(pipe)
        self.assertEqual(client.call("list_local_runs",{}),{"scope":"local_only","runs":[]})
        self.assertGreater(len(deadlines),2);self.assertEqual(len(set(deadlines)),1)
        pipe._io=Mock(side_effect=Unavailable())
        with self.assertRaises(Unavailable):client.call("list_local_runs",{})
        self.assertTrue(client._closed);self.assertEqual(api.close.call_count,3)
        with self.assertRaises(Unavailable):client.call("list_local_runs",{})
        self.assertEqual(pipe._io.call_count,1)
    def test_receive_before_send_refuses_and_closes(self):
        api=Mock();pipe=w.WindowsPipe(api,101,102,123,w._Identity("u","l",1),103,9,"path",None)
        with self.assertRaises(Unavailable):pipe.recv(1)
        self.assertEqual(api.close.call_count,3)
    def test_unsettled_io_poison_preserves_memory(self):
        api=Mock();api.wait.return_value=w.WAIT_TIMEOUT
        pipe=w.WindowsPipe(api,101,102,123,w._Identity("u","l",1),103,9,"path",None)
        before=len(w._POISONED);event=202;over=w._Overlapped(event=event);buffer=c.create_string_buffer(4)
        try:
            self.assertFalse(pipe._abort(event,over,buffer));self.assertEqual(len(w._POISONED),before+1)
            self.assertIs(w._POISONED[-1][1],over);self.assertIs(w._POISONED[-1][2],buffer)
            api.cancel.assert_called_once()
            with self.assertRaises(Unavailable):w._Api()
        finally:
            # Only mock allocations, no native OS pending I/O in this test.
            del w._POISONED[before:]
            pipe.close()

if __name__=="__main__":unittest.main()
