"""TEST ONLY actual recovered local runtime, with synthetic native principal."""
import tempfile
from pathlib import Path
import time
from pidailey_mcp.local_runtime import Principal, LocalWorkspace, initialize_runtime

class RealWorkspace:
    def __init__(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.principal = Principal("A"*22, 1, 1, int(time.time())+600, "full")
        self.root = Path(self.tmp.name)/"workspace"
        initialize_runtime(self.root, lambda: self.principal)
        self.workspace = LocalWorkspace(self.root, lambda: self.principal)
        self.workspace.create("local-test", "short-v7", "PRIVATE TITLE", {
            "01-reference":"chatgpt", "02-voiceover":"gemini",
            "03-production":"chatgpt", "04-upload":"claude",
        }, run_type="reference", reference_url="https://www.youtube.com/watch?v=AAAAAAAAAAA")
    def close(self):
        self.tmp.cleanup()
