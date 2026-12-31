"""Synthetic nonexecuted pin closure fixtures; no actual runtime or credentials."""
import hashlib
from pathlib import Path
import tempfile
import unittest
from verify_staged_python import verified

class ExistingPin(unittest.TestCase):
    def test_complete_and_tampered_closure(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d)
            members={f"part{i}.bin":bytes([i]) for i in range(33)}
            members["python.exe"]=b"synthetic nonexecutable fixture"
            hashes={n:hashlib.sha256(v).hexdigest() for n,v in members.items()}
            sizes={n:len(v) for n,v in members.items()}
            pin="".join(f"{hashes[n]}  {n}\n" for n in sorted(hashes)).encode()
            for n,v in members.items():(root/n).write_bytes(v)
            (root/"RUNTIME-SHA256SUMS").write_bytes(pin)
            verified(root,pin,hashes,sizes)
            (root/"python.exe").write_bytes(b"changed")
            with self.assertRaises(ValueError):verified(root,pin,hashes,sizes)
            (root/"python.exe").write_bytes(members["python.exe"])
            (root/"extra").write_bytes(b"extra")
            with self.assertRaises(ValueError):verified(root,pin,hashes,sizes)
            (root/"extra").unlink()
            (root/"RUNTIME-SHA256SUMS").write_bytes(pin.replace(b"\n",b"\r\n"))
            with self.assertRaises(ValueError):verified(root,pin,hashes,sizes)
