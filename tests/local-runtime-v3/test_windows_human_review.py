"""Real opt-in disposable Windows HumanReview/NTFS fixture; synthetic bytes only."""
import dataclasses
import os
from pathlib import Path
import secrets
import shutil
import sys
import time
import unittest

from pidailey_mcp.local_runtime import Principal,LocalWorkspace,initialize_runtime
from pidailey_mcp.human_review import HumanReview
from pidailey_mcp.store import StoreError
from pidailey_mcp.windows_local import API,native_workspace_path,workspace_exists,guard_path

@unittest.skipUnless(sys.platform=="win32" and os.environ.get("PIDAILEY_DISPOSABLE_WINDOWS_RUNTIME_TEST")=="1",
                     "actual Windows disposable human review requires explicit opt-in")
class WindowsHumanReview(unittest.TestCase):
    def test_real_windows_manifest_review_and_revision_fence(self):
        account=secrets.token_urlsafe(16)
        root=Path(native_workspace_path(account))
        parent=root.parent
        parent_existed=parent.exists()
        api=API()
        created=False
        actor=Principal(account,1,1,int(time.time())+1800,"full")
        try:
            self.assertFalse(workspace_exists(root))
            initialize_runtime(root,lambda:actor);created=True
            owner=LocalWorkspace(root,lambda:actor)
            review=HumanReview(root,lambda:actor)
            r=owner.create("local-clip","clip-v9","Synthetic review",
                {"01-autoclip":"muse","02-upload":"claude"},run_type="reference",reference_url="https://youtu.be/abcDEF12345")
            def identity(sid):
                current=owner.status(r["run_id"])
                stage=next(s for s in current["stages"] if s["id"]==sid)
                return dict(run_id=r["run_id"],graph=r["graph"],run_instance=r["run_instance"],
                            expected_revision=current["revision"],stage_id=sid,expected_attempt=stage["attempt"])
            i=identity("01-autoclip")
            detail=review.review_details(**i)
            self.assertEqual(detail["kind"],"preclaim")
            self.assertEqual(detail["manifestIntegrity"],"verified")
            review.approve_reviewed_gate(**i,gate="topic",review_sha=detail["reviewSha"],confirmed=True)
            with self.assertRaises(StoreError):
                review.approve_reviewed_gate(**i,gate="topic",review_sha=detail["reviewSha"],confirmed=True)
            agent=LocalWorkspace(root,lambda:dataclasses.replace(actor,agent_id="muse")).agent()
            agent.claim(r["run_id"],"01-autoclip")
            folder=agent.output_dir(r["run_id"],"01-autoclip")
            for name in ("01-autoclip.md","result.mp4"):
                target=folder/name
                api.make_private_file(str(target),api.user_sid())
                target.write_bytes(b"synthetic local metadata")
            agent.submit(r["run_id"],"01-autoclip",{"final_video":["result.mp4"]},expected_attempt=1,
                         expected_graph=r["graph"],expected_run_instance=r["run_instance"])
            i=identity("01-autoclip");d=review.review_details(**i)
            self.assertEqual(d["manifestIntegrity"],"verified")
            self.assertTrue(d["canApprove"])
            (folder/"result.mp4").write_bytes(b"modified synthetic bytes")
            with self.assertRaises(StoreError):
                review.review_stage(**i,decision="approve",confirmed_gates=[],review_sha=d["reviewSha"],confirmed=True)
            bad=review.review_details(**i)
            self.assertEqual(bad["manifestIntegrity"],"invalid")
            self.assertTrue(bad["canReject"]);self.assertFalse(bad["canApprove"])
            receipt=review.review_stage(**i,decision="reject",confirmed_gates=[],review_sha=bad["reviewSha"],confirmed=True)
            self.assertEqual(receipt["state"],"rejected_local")
            self.assertFalse(receipt["publicationAuthorized"])
        finally:
            # Only exact random test account's verified disposable workspace.
            if created:
                with guard_path(root,directory=True,private=True,protected=True):
                    pass
                shutil.rmtree(root)
            if not parent_existed and parent.exists():
                try:parent.rmdir()
                except OSError:pass
