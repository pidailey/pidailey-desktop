"""Synthetic SQLite/manifest metadata tests only; no real media or owner auth."""
import os,pathlib,sqlite3,tempfile,unittest
from pidailey_mcp.store import StoreError,initialize_workspace
from pidailey_mcp.workflow_engine import initialize_engine,Engine,DB,DRAFT_COMMON,DRAFT_LONG,list_definitions,LOCAL_REVIEW_SCOPE

@unittest.skipUnless(os.name=='posix','unchanged reviewed artifact helper platform')
class DraftMetadata(unittest.TestCase):
 def setUp(self):
  self.tmp=tempfile.TemporaryDirectory();self.root=pathlib.Path(self.tmp.name).resolve()/'local';initialize_workspace(self.root);initialize_engine(self.root);self.e=Engine(self.root)
 def tearDown(self):self.tmp.cleanup()
 def make_run(self,graph):
  steps=next(x['stages'] for x in list_definitions()['native'] if x['id']==graph)
  people={s:'chatgpt' for s in steps};people[steps[-1]]='claude'
  if graph=='clip-v9':people[steps[0]]='muse'
  self.e.create('local-run',graph,'Synthetic metadata only',people)
 def file(self,folder,name):
  (folder/name).write_bytes(b'{"synthetic_test_only":true}\n')
 def first_draft(self,graph):
  self.make_run(graph);a=self.e.agent('chatgpt')
  if graph=='video-v8-topic':
   a.claim('local-run','01-research');f=a.output_dir('local-run','01-research');self.file(f,'01-research.md')
   a.submit('local-run','01-research',{});self.e.review('local-run','01-research','approve')
   with self.assertRaises(StoreError):a.claim('local-run','02-storyboard')
   receipt=self.e.approve_gate('local-run','02-storyboard','topic','synthetic local operator topic record')
   self.assertFalse(receipt['canonical_owner_authorized']);sid='02-storyboard';gates=['storyline']
  else:sid='01-reference';gates=['topic','storyline']
  a.claim('local-run',sid);f=a.output_dir('local-run',sid);self.file(f,sid+'.md')
  return a,sid,f,gates
 def validate_draft(self,graph,expected):
  a,sid,f,gates=self.first_draft(graph)
  with self.assertRaises(StoreError):a.submit('local-run',sid,{})
  self.assertEqual(a.get_stage('local-run',sid)['state'],'claimed')
  for name in expected.values():self.file(f,name)
  receipt=a.submit('local-run',sid,{})
  self.assertEqual(receipt['validation'],'manifest_only');self.assertFalse(receipt['canonical_owner_authorized'])
  self.assertEqual(receipt['artifact_count'],len(expected)+1)
  for bad in ([],gates+gates,[{'gate':'topic'}],tuple(g for g in gates if g!='storyline')):
   with self.assertRaises(StoreError):self.e.review('local-run',sid,'approve',bad)
  self.assertEqual(a.get_stage('local-run',sid)['state'],'awaiting_review')
  review=self.e.review('local-run',sid,'approve',gates)
  self.assertEqual(review['approval_scope'],LOCAL_REVIEW_SCOPE);self.assertFalse(review['canonical_owner_authorized'])
  self.assertEqual(a.get_stage('local-run',sid)['state'],'approved_local')
  with sqlite3.connect(self.root/DB) as c:
   artifacts=dict(c.execute("SELECT role,name FROM artifacts WHERE run_id='local-run' AND stage_id=?",(sid,)).fetchall())
   self.assertEqual(artifacts,{'report':sid+'.md',**expected})
   records=c.execute("SELECT gate,evidence_kind,manifest_sha FROM gates WHERE run_id='local-run' AND stage_id=? AND evidence_kind='local_operator_review'",(sid,)).fetchall()
   self.assertEqual({r[0] for r in records},set(gates));self.assertEqual(len({r[2] for r in records}),1);self.assertEqual(len(records[0][2]),64)
  return a,sid
 def test_short_required_four(self):self.validate_draft('short-v7',DRAFT_COMMON)
 def test_video_reference_required_five(self):self.validate_draft('video-v8-reference',DRAFT_LONG)
 def test_video_topic_storyboard_required_five(self):
  a,sid=self.validate_draft('video-v8-topic',DRAFT_LONG)
  with self.assertRaises(StoreError):a.claim('local-run','03-voiceover')
  with self.assertRaises(StoreError):self.e.approve_gate('local-run','03-voiceover','topic','wrong gate')
  self.e.approve_gate('local-run','03-voiceover','storyline','synthetic local operator gate')
  self.assertTrue(a.claim('local-run','03-voiceover')['owner_gate_approved'])
  roles={i['role'] for i in a.list_inputs('local-run','03-voiceover')['inputs']}
  self.assertEqual(roles,set(DRAFT_LONG)|{'report'})
 def test_clip_retry_requires_new_attempt_gate(self):
  self.make_run('clip-v9');a=self.e.agent('muse');sid='01-autoclip'
  self.e.approve_gate('local-run',sid,'topic','synthetic local operator source record');a.claim('local-run',sid)
  f=a.output_dir('local-run',sid);self.file(f,'01-autoclip.md');self.file(f,'result.mp4')
  a.submit('local-run',sid,{'final_video':['result.mp4']});self.e.review('local-run',sid,'reject')
  self.e.retry_rejected('local-run',sid)
  with self.assertRaises(StoreError):a.claim('local-run',sid)
  self.assertFalse(a.get_stage('local-run',sid)['owner_gate_approved'])
  self.e.approve_gate('local-run',sid,'topic','synthetic retry record')
  self.assertTrue(a.claim('local-run',sid)['owner_gate_approved'])
  with sqlite3.connect(self.root/DB) as c:
   rows=c.execute("SELECT attempt,manifest_sha FROM gates WHERE stage_id=? ORDER BY attempt",(sid,)).fetchall()
   self.assertEqual([r[0] for r in rows],[1,2]);self.assertNotEqual(rows[0][1],rows[1][1])
 def test_old_database_schema_not_migrated(self):
  with sqlite3.connect(self.root/DB) as c:c.execute('PRAGMA user_version=1')
  with self.assertRaisesRegex(StoreError,'no automatic migration'):Engine(self.root)
  with sqlite3.connect(self.root/DB) as c:self.assertEqual(c.execute('PRAGMA user_version').fetchone()[0],1)
