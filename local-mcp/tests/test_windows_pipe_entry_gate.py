"""Platform/entrypoint fail-closed checks; does NOT open or mock native pipe."""
import contextlib
import io
import sys
import unittest
from unittest.mock import patch
from pidailey_local_mcp import __main__ as metadata_main, agent_main
from pidailey_local_mcp import windows_pipe_candidate as candidate
class EntryGate(unittest.TestCase):
    def test_default_empty_release_pin_cannot_open_windows_pipe(self):
        for app in (metadata_main,agent_main):
            with patch.object(sys,"platform","win32"),patch.object(sys,"argv",["pidailey","--pipe",candidate.PIPE_PREFIX+"a"*32]),patch.object(candidate,"_Api",side_effect=AssertionError("must never open unpinned pipe")),contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(app.main(),2)
    def test_unix_does_not_accept_windows_pipe(self):
        for app in (metadata_main,agent_main):
            with patch.object(sys,"platform","linux"),patch.object(sys,"argv",["pidailey","--pipe",candidate.PIPE_PREFIX+"a"*32]),patch.object(candidate,"connect_approved_pipe",side_effect=AssertionError("must never use Windows pipe on Unix")),contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(app.main(),2)
    def test_no_unknown_transport_fallback(self):
        for app in (metadata_main,agent_main):
            with patch.object(sys,"argv",["pidailey","--connect","invalid"]),contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(app.main(),2)
