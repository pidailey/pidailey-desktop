"""Pinned local workflow graph; manual actions only, no cloud or publication."""
from __future__ import annotations
import contextlib,hashlib,json,os,sqlite3
from pathlib import Path
from .store import _root,_no_link,_valid,_text,RUN,IDENT,StoreError,SCOPE
from .artifacts import verify_artifact,valid_artifact_name,ArtifactError
DEFS=Path(__file__).with_name('definitions')
PINNED={'workflow.json':'12ef31b75d5d58410d82b4f56102d4a9f6b19e650e35bf00917fef4960d95d09','catalog.json':'a5e62a0d5e77e1e24613d34bf82693050478af23d6293d6d828abd11dca158a3'}
DB='pidailey-workflow-engine.sqlite3';LIMIT_RUNS=100;LIMIT_EVENTS=10000;LIMIT_ATTEMPTS=8;LIMIT_FILES=16;LIMIT_BYTES=4*1024**3
SCHEMA='''PRAGMA user_version=2;
CREATE TABLE runs(id TEXT PRIMARY KEY,graph TEXT NOT NULL,title TEXT NOT NULL,definition_sha TEXT NOT NULL);
CREATE TABLE stages(run_id TEXT NOT NULL REFERENCES runs(id),id TEXT NOT NULL,agent TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN ('assigned','claimed','in_progress','awaiting_review','approved_local','rejected_local')),attempt INTEGER NOT NULL DEFAULT 1 CHECK(attempt BETWEEN 1 AND 8),progress INTEGER NOT NULL DEFAULT 0 CHECK(progress BETWEEN 0 AND 100),PRIMARY KEY(run_id,id));
CREATE TABLE artifacts(run_id TEXT NOT NULL,stage_id TEXT NOT NULL,attempt INTEGER NOT NULL,role TEXT NOT NULL,name TEXT NOT NULL,sha TEXT NOT NULL,size INTEGER NOT NULL,PRIMARY KEY(run_id,stage_id,attempt,name),FOREIGN KEY(run_id,stage_id) REFERENCES stages(run_id,id));
CREATE TABLE gates(run_id TEXT NOT NULL,stage_id TEXT NOT NULL,attempt INTEGER NOT NULL,gate TEXT NOT NULL,evidence TEXT NOT NULL,evidence_kind TEXT NOT NULL CHECK(evidence_kind IN ('local_operator_preclaim','local_operator_review')),manifest_sha TEXT NOT NULL,PRIMARY KEY(run_id,stage_id,attempt,gate),FOREIGN KEY(run_id,stage_id) REFERENCES stages(run_id,id));
CREATE TABLE events(seq INTEGER PRIMARY KEY AUTOINCREMENT,run_id TEXT NOT NULL REFERENCES runs(id),stage_id TEXT,attempt INTEGER,kind TEXT NOT NULL,at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP);'''
def _data(name):
    try:b=(DEFS/name).read_bytes()
    except OSError:raise StoreError('workflow definition unavailable') from None
    if hashlib.sha256(b).hexdigest()!=PINNED[name]:raise StoreError('workflow definition verification failed')
    return json.loads(b)
def definitions():
    w=_data('workflow.json');c=_data('catalog.json')
    g={'short-v7':w['short_cycle']['steps'],'video-v8-topic':w['video_cycle']['routes']['topic']['steps'],'video-v8-reference':w['video_cycle']['routes']['reference']['steps'],'clip-v9':w['clip_cycle']['steps']}
    for steps in g.values():
        seen=set()
        for s in steps:
            if s['id'] in seen or not set(s.get('deps',[]))<=seen or any(x.split(':',1)[0] not in seen for x in s.get('inputs',[])):raise StoreError('workflow graph invalid')
            seen.add(s['id'])
    return w,c,g
def list_definitions():
    w,c,g=definitions()
    return {'scope':SCOPE,'native':[{'id':k,'stages':[s['id'] for s in ss],'manual_only':True} for k,ss in g.items()],'other_frameworks':[{'id':p['id'],'label':p['label'],'stages':[s['id'] for s in p['stages']],'status':'local_engine_not_enabled'} for p in c['pipelines']]}
def initialize_engine(root):
    base=_root(root)
    try:
        (base/'workflow-runs').mkdir(mode=0o700,exist_ok=False)
        fd=os.open(base/DB,os.O_CREAT|os.O_EXCL|os.O_WRONLY,0o600);os.close(fd)
        con=sqlite3.connect(base/DB)
        try:con.execute('PRAGMA journal_mode=WAL');con.executescript(SCHEMA);con.commit()
        finally:con.close()
    except (OSError,sqlite3.Error):raise StoreError('workflow engine setup failed') from None
    return {'scope':SCOPE,'initialized':True}
# Required exact private draft package from the pinned Short/Video role documents.
# Files are hashed metadata only, not validated scripts or media.
DRAFT_COMMON={'draft_script':'script.md','draft_voice_direction':'voice-direction.md','draft_beat_sheet':'beat-sheet.json','draft_gemini_prompt':'gemini-prompt.md'}
DRAFT_LONG={**DRAFT_COMMON,'draft_chapters':'chapters.json'}
LOCAL_REVIEW_SCOPE='local_operator_metadata_only'

class Engine:
    def __init__(self,root):
        self._root=_root(root);self._w,self._c,self._g=definitions()
        with self._db():pass
    @contextlib.contextmanager
    def _db(self,write=False):
        db=_no_link(self._root/DB,False);con=None
        try:
            if os.name=='posix' and (db.stat().st_uid!=os.getuid() or db.stat().st_mode&0o077):raise StoreError('workflow database must be private')
            con=sqlite3.connect(db.as_uri()+'?mode=rw',uri=True,timeout=5,isolation_level=None);con.row_factory=sqlite3.Row
            con.execute('PRAGMA foreign_keys=ON');con.execute('PRAGMA trusted_schema=OFF');con.execute('PRAGMA busy_timeout=5000')
            if con.execute('PRAGMA user_version').fetchone()[0]!=2:raise StoreError('unsupported workflow database; no automatic migration')
            con.execute('BEGIN IMMEDIATE' if write else 'BEGIN');yield con;con.commit()
        except StoreError:
            if con and con.in_transaction:con.rollback()
            raise
        except (OSError,sqlite3.Error,ArtifactError):
            if con and con.in_transaction:con.rollback()
            raise StoreError('local workflow conflict or artifact unavailable') from None
        finally:
            if con:con.close()
    def _run(self,c,rid):
        row=c.execute('SELECT * FROM runs WHERE id=?',(rid,)).fetchone()
        if row is None or row['graph'] not in self._g or row['definition_sha']!=PINNED['workflow.json']:raise StoreError('local workflow unavailable')
        return row
    def _stage(self,c,rid,sid):
        run=self._run(c,rid);step=next((s for s in self._g[run['graph']] if s['id']==sid),None);row=c.execute('SELECT * FROM stages WHERE run_id=? AND id=?',(rid,sid)).fetchone()
        if step is None or row is None:raise StoreError('local stage unavailable')
        return run,step,row
    def _event(self,c,rid,sid,attempt,kind):
        if c.execute('SELECT COUNT(*) FROM events').fetchone()[0]>=LIMIT_EVENTS:raise StoreError('workflow event limit reached')
        c.execute('INSERT INTO events(run_id,stage_id,attempt,kind) VALUES(?,?,?,?)',(rid,sid,attempt,kind))
    def _folder(self,rid,sid,attempt):
        base=_no_link(self._root/'workflow-runs',True);run=_no_link(base/rid,True);stage=_no_link(run/sid,True)
        return _no_link(stage/f'attempt-{attempt}',True)
    def _agent_stage(self,c,rid,sid,agent):
        # Final privacy correction (uniform missing/foreign error).
        if c.execute('SELECT 1 FROM stages WHERE run_id=? AND id=? AND agent=?',(rid,sid,agent)).fetchone() is None:raise StoreError('local stage unavailable')
        return self._stage(c,rid,sid)
    def create(self,run_id,graph,title,agents):
        rid=_valid(run_id,RUN);title=_text(title,120)
        if type(graph) is not str or graph not in self._g:raise StoreError('local framework is not enabled')
        steps=self._g[graph];allowed={a.lower() for a in self._w['manual_assignment_policy']['agents']}
        if not isinstance(agents,dict) or set(agents)!={s['id'] for s in steps} or any(type(a) is not str or a not in allowed for a in agents.values()):raise StoreError('explicit local agent assignments required')
        if graph=='clip-v9' and agents['01-autoclip']!='muse':raise StoreError('clip requires Muse')
        if agents[steps[-1]['id']]=='muse' or agents[steps[-1]['id']]==agents[steps[-2]['id']]:raise StoreError('independent final reviewer required')
        with self._db(True) as c:
            if c.execute('SELECT COUNT(*) FROM runs').fetchone()[0]>=LIMIT_RUNS:raise StoreError('local workflow run limit reached')
            c.execute('INSERT INTO runs VALUES(?,?,?,?)',(rid,graph,title,PINNED['workflow.json']))
            directory=_no_link(self._root/'workflow-runs',True)/rid;directory.mkdir(mode=0o700)
            for step in steps:
                sid=step['id'];c.execute("INSERT INTO stages(run_id,id,agent,state) VALUES(?,?,?,'assigned')",(rid,sid,agents[sid]));(directory/sid).mkdir(mode=0o700);(directory/sid/'attempt-1').mkdir(mode=0o700)
            self._event(c,rid,None,None,'created_local')
        return {'scope':SCOPE,'run_id':rid,'graph':graph,'cloud_completed':False}
    def _required_gate(self,run,step):
        return 'topic' if run['graph']=='clip-v9' and step['id']=='01-autoclip' else step.get('gate')
    def _review_gates(self,run,step):
        if step['id']=='01-reference' and run['graph'] in ('short-v7','video-v8-reference'):return {'topic','storyline'}
        if step['id']=='02-storyboard' and run['graph']=='video-v8-topic':return {'storyline'}
        return set()
    def _draft_requirements(self,run,step):
        if step['id']=='01-reference':
            if run['graph']=='short-v7':return DRAFT_COMMON
            if run['graph']=='video-v8-reference':return DRAFT_LONG
        if step['id']=='02-storyboard' and run['graph']=='video-v8-topic':return DRAFT_LONG
        return {}
    def _manifest_binding(self,run,step,row,kind,rows):
        # A local operator record binds the exact attempt and metadata manifest;
        # it is not an authenticated server owner decision.
        items=sorted((r['stage_id'],r['attempt'],r['role'],r['name'],r['sha'],r['size']) for r in rows)
        payload={'scope':LOCAL_REVIEW_SCOPE,'run_id':run['id'],'graph':run['graph'],'stage_id':step['id'],'attempt':row['attempt'],'kind':kind,'artifacts':items}
        return hashlib.sha256(json.dumps(payload,sort_keys=True,separators=(',',':')).encode()).hexdigest()
    def _dependency_rows(self,c,rid,run,step):
        deps=set(step.get('deps',[]))|{x.split(':',1)[0] for x in step.get('inputs',[])}
        roles=set(step.get('needs',[]));rows=[]
        for upstream in self._g[run['graph']]:
            if upstream['id']==step['id']:break
            if upstream['id'] not in deps and not roles.intersection(upstream.get('produces',[])):continue
            _,_,prev=self._stage(c,rid,upstream['id'])
            if prev['state']!='approved_local':raise StoreError('workflow dependency not approved')
            rows.extend(c.execute('SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=?',(rid,upstream['id'],prev['attempt'])).fetchall())
        return rows
    def _check_preclaim_gate(self,c,rid,run,step,row):
        gate=self._required_gate(run,step)
        if gate is None:return
        binding=self._manifest_binding(run,step,row,'preclaim',self._dependency_rows(c,rid,run,step))
        if not c.execute("SELECT 1 FROM gates WHERE run_id=? AND stage_id=? AND attempt=? AND gate=? AND evidence_kind='local_operator_preclaim' AND manifest_sha=?",(rid,step['id'],row['attempt'],gate,binding)).fetchone():
            raise StoreError('explicit local operator gate required')
    def _verify_draft_rows(self,run,step,rows):
        expected=self._draft_requirements(run,step)
        actual={r['role']:r['name'] for r in rows if r['role'].startswith('draft_')}
        if actual!=expected:raise StoreError('complete exact local draft evidence required')
    def _verify_rows(self,rid,sid,attempt,rows):
        folder=self._folder(rid,sid,attempt)
        if not rows:raise StoreError('local stage evidence missing')
        for r in rows:
            observed=verify_artifact(folder,r['name'])
            if observed!={'artifact_name':r['name'],'sha256':r['sha'],'size_bytes':r['size']}:raise StoreError('local stage evidence changed')
    def _dependencies(self,c,rid,run,step,verify=True):
        deps=set(step.get('deps',[]))|{x.split(':',1)[0] for x in step.get('inputs',[])};roles=set(step.get('needs',[]));seen=set()
        for upstream in self._g[run['graph']]:
            if upstream['id']==step['id']:break
            if upstream['id'] not in deps and not roles.intersection(upstream.get('produces',[])):continue
            _,_,row=self._stage(c,rid,upstream['id'])
            if row['state']!='approved_local':raise StoreError('workflow dependency not approved')
            art=c.execute('SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=?',(rid,upstream['id'],row['attempt'])).fetchall()
            self._verify_draft_rows(run,upstream,art)
            if verify:self._verify_rows(rid,upstream['id'],row['attempt'],art)
            seen.update(r['role'] for r in art)
        if not roles<=seen:raise StoreError('required local artifact roles missing')
    def approve_gate(self,run_id,stage_id,gate,evidence,*,expected_attempt=None):
        rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT);evidence=_text(evidence,300)
        with self._db(True) as c:
            run,step,row=self._stage(c,rid,sid)
            if expected_attempt is not None and (type(expected_attempt) is not int or expected_attempt!=row['attempt']):raise StoreError('local stage attempt changed; review current state')
            if row['state']!='assigned' or gate!=self._required_gate(run,step) or gate not in self._w['gates']:raise StoreError('local gate unavailable')
            self._dependencies(c,rid,run,step)
            binding=self._manifest_binding(run,step,row,'preclaim',self._dependency_rows(c,rid,run,step))
            c.execute('INSERT INTO gates VALUES(?,?,?,?,?,?,?)',(rid,sid,row['attempt'],gate,evidence,'local_operator_preclaim',binding));self._event(c,rid,sid,row['attempt'],'gate_approved_local')
        return {'scope':SCOPE,'gate':gate,'stage_id':sid,'approval_scope':LOCAL_REVIEW_SCOPE,'canonical_owner_authorized':False}
    def agent(self,agent_id):return ManualAgent(self,_valid(agent_id,IDENT))
    def review(self,run_id,stage_id,decision,confirmed_gates=(),*,expected_attempt=None):
        rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        if decision not in ('approve','reject'):raise StoreError('invalid local review decision')
        with self._db(True) as c:
            run,step,row=self._stage(c,rid,sid)
            if expected_attempt is not None and (type(expected_attempt) is not int or expected_attempt!=row['attempt']):raise StoreError('local stage attempt changed; review current state')
            if row['state']!='awaiting_review':raise StoreError('stage not awaiting local review')
            if decision=='approve':
                if type(confirmed_gates) not in (tuple,list) or any(type(g) is not str for g in confirmed_gates) or len(set(confirmed_gates))!=len(confirmed_gates) or set(confirmed_gates)!=self._review_gates(run,step):raise StoreError('exact topic/storyline approval required')
                self._dependencies(c,rid,run,step)
                self._check_preclaim_gate(c,rid,run,step,row)
                art=c.execute('SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=?',(rid,sid,row['attempt'])).fetchall()
                self._verify_draft_rows(run,step,art);self._verify_rows(rid,sid,row['attempt'],art)
                binding=self._manifest_binding(run,step,row,'review',art)
                for gate in confirmed_gates:c.execute('INSERT INTO gates VALUES(?,?,?,?,?,?,?)',(rid,sid,row['attempt'],gate,'local operator review of exact submitted metadata','local_operator_review',binding))
            target='approved_local' if decision=='approve' else 'rejected_local';c.execute('UPDATE stages SET state=? WHERE run_id=? AND id=?',(target,rid,sid));self._event(c,rid,sid,row['attempt'],target)
        return {'scope':SCOPE,'state':target,'cloud_completed':False,'approval_scope':LOCAL_REVIEW_SCOPE,'canonical_owner_authorized':False}
    def retry_rejected(self,run_id,stage_id):
        rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with self._db(True) as c:
            run,step,row=self._stage(c,rid,sid)
            if row['state']!='rejected_local' or row['attempt']>=LIMIT_ATTEMPTS:raise StoreError('local retry unavailable')
            n=row['attempt']+1;self._folder(rid,sid,row['attempt']).parent.joinpath(f'attempt-{n}').mkdir(mode=0o700);c.execute("UPDATE stages SET state='assigned',attempt=?,progress=0 WHERE run_id=? AND id=?",(n,rid,sid));self._event(c,rid,sid,n,'retry_local')
        return {'scope':SCOPE,'attempt':n}
    def list_runs(self):
        """Owner-local CLI only; bounded read, never registered on agent scope."""
        with self._db() as c:
            rows=c.execute('SELECT id FROM runs ORDER BY id LIMIT ?',(LIMIT_RUNS,)).fetchall()
            result=[]
            for item in rows:
                row=self._run(c,item['id'])
                result.append({'run_id':row['id'],'graph':row['graph'],'title':row['title']})
            return {'scope':SCOPE,'runs':result,'cloud_completed':False}
    def status(self,run_id):
        rid=_valid(run_id,RUN)
        with self._db() as c:
            run=self._run(c,rid);rows=[dict(r) for r in c.execute('SELECT id,agent,state,attempt,progress FROM stages WHERE run_id=? ORDER BY id',(rid,))];state='local_review_complete' if all(r['state']=='approved_local' for r in rows) else 'local_pending';return {'scope':SCOPE,'run_id':rid,'graph':run['graph'],'state':state,'stages':rows,'cloud_completed':False,'publication_authorized':False,'approval_scope':LOCAL_REVIEW_SCOPE,'canonical_owner_authorized':False}
    def events(self,run_id,after=0):
        rid=_valid(run_id,RUN)
        if type(after) is not int or not 0<=after<=LIMIT_EVENTS:raise StoreError('invalid event cursor')
        with self._db() as c:
            self._run(c,rid);return {'scope':SCOPE,'events':[dict(r) for r in c.execute('SELECT seq,stage_id,attempt,kind,at FROM events WHERE run_id=? AND seq>? ORDER BY seq LIMIT 200',(rid,after))]}
class ManualAgent:
    def __init__(self,engine,agent):self._e=engine;self._agent=agent
    def _result(self,step,row):return {'scope':SCOPE,'stage_id':row['id'],'role':step['role'],'instructions':step['done'],'attempt':row['attempt'],'state':row['state'],'progress':row['progress'],'required_roles':step.get('produces',[]),'report':step['report'],'signed_cloud_capability':False}
    def _projection(self,c,run,step,row):
        result=self._result(step,row);result['run_id']=run['id']
        gate=self._e._required_gate(run,step);result['required_owner_gate']=gate
        result['approval_scope']=LOCAL_REVIEW_SCOPE;result['canonical_owner_authorized']=False
        result['owner_gate_approved']=False
        if gate:
            try:self._e._check_preclaim_gate(c,run['id'],run,step,row)
            except StoreError:pass
            else:result['owner_gate_approved']=True
        if row['state'] in ('claimed','in_progress'):
            self._e._folder(run['id'],row['id'],row['attempt'])
            result['relative_output_dir']=f"workflow-runs/{run['id']}/{row['id']}/attempt-{row['attempt']}"
        return result
    def list_runs(self):
        e=self._e
        with e._db() as c:
            rows=c.execute('SELECT r.id,r.graph,r.title FROM runs r WHERE EXISTS(SELECT 1 FROM stages s WHERE s.run_id=r.id AND s.agent=?) ORDER BY r.id LIMIT ?',(self._agent,LIMIT_RUNS)).fetchall()
            return {'scope':SCOPE,'runs':[{'run_id':r['id'],'graph':r['graph'],'title':r['title']} for r in rows]}
    def get_run(self,run_id):
        e=self._e;rid=_valid(run_id,RUN)
        with e._db() as c:
            owned=c.execute('SELECT * FROM stages WHERE run_id=? AND agent=?',(rid,self._agent)).fetchall()
            if not owned:raise StoreError('local workflow unavailable')
            run=e._run(c,rid);by_id={r['id']:r for r in owned}
            items=[self._projection(c,run,s,by_id[s['id']]) for s in e._g[run['graph']] if s['id'] in by_id]
            return {'scope':SCOPE,'run_id':rid,'graph':run['graph'],'title':run['title'],'stages':items,'cloud_completed':False}
    def list_stages(self,run_id):
        result=self.get_run(run_id);return {'scope':SCOPE,'run_id':result['run_id'],'stages':result['stages']}
    def get_stage(self,run_id,stage_id):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db() as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent);return self._projection(c,run,step,row)
    def relative_output_dir(self,run_id,stage_id):
        result=self.get_stage(run_id,stage_id)
        if 'relative_output_dir' not in result:raise StoreError('local output unavailable')
        return {'scope':SCOPE,'run_id':result['run_id'],'stage_id':result['stage_id'],'relative_output_dir':result['relative_output_dir']}
    def list_inputs(self,run_id,stage_id):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db() as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('claimed','in_progress','awaiting_review'):raise StoreError('local stage inputs unavailable')
            e._check_preclaim_gate(c,rid,run,step,row)
            e._dependencies(c,rid,run,step,False);full=set()
            for declaration in step.get('inputs',[]):
                dep,separator,mode=declaration.partition(':')
                if separator!=':' or mode!='full':raise StoreError('unsupported local input declaration')
                full.add(dep)
            needed=set(step.get('needs',[]));items=[];total=0
            for upstream in e._g[run['graph']]:
                uid=upstream['id']
                if uid==sid:break
                wanted_roles=needed.intersection(upstream.get('produces',[]))
                if uid not in full and not wanted_roles:continue
                _,_,approved=e._stage(c,rid,uid)
                if approved['state']!='approved_local':raise StoreError('workflow dependency not approved')
                rows=c.execute('SELECT * FROM artifacts WHERE run_id=? AND stage_id=? AND attempt=? ORDER BY role,name',(rid,uid,approved['attempt'])).fetchall()
                selected=[a for a in rows if uid in full or a['role'] in wanted_roles]
                if not selected or len(selected)>LIMIT_FILES or sum(a['size'] for a in selected)>LIMIT_BYTES:raise StoreError('local dependency artifact limit')
                total+=sum(a['size'] for a in selected)
                if total>LIMIT_BYTES*len(e._g[run['graph']]):raise StoreError('local dependency artifact limit')
                e._verify_rows(rid,uid,approved['attempt'],selected)
                for a in selected:items.append({'stage_id':uid,'attempt':approved['attempt'],'role':a['role'],'artifact_name':a['name'],'sha256':a['sha'],'size_bytes':a['size'],'relative_path':f"workflow-runs/{rid}/{uid}/attempt-{approved['attempt']}/{a['name']}"})
            return {'scope':SCOPE,'run_id':rid,'stage_id':sid,'inputs':items,'verification':'verified_at_read','cloud_completed':False}
    def claim(self,run_id,stage_id):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db(True) as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('assigned','claimed'):raise StoreError('local stage claim unavailable')
            e._dependencies(c,rid,run,step);e._check_preclaim_gate(c,rid,run,step,row)
            if row['state']=='assigned':c.execute("UPDATE stages SET state='claimed' WHERE run_id=? AND id=?",(rid,sid));e._event(c,rid,sid,row['attempt'],'claimed_local')
            return self._projection(c,run,step,e._agent_stage(c,rid,sid,self._agent)[2])
    def resume(self,run_id,stage_id):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db() as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('claimed','in_progress','awaiting_review'):raise StoreError('local stage resume unavailable')
            e._dependencies(c,rid,run,step,False);e._check_preclaim_gate(c,rid,run,step,row);return self._projection(c,run,step,row)
    def progress(self,run_id,stage_id,value):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        if type(value) is not int or not 0<=value<=100:raise StoreError('invalid local progress')
        with e._db(True) as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('claimed','in_progress') or value<row['progress']:raise StoreError('local progress conflict')
            e._dependencies(c,rid,run,step,False);e._check_preclaim_gate(c,rid,run,step,row);c.execute("UPDATE stages SET state='in_progress',progress=? WHERE run_id=? AND id=?",(value,rid,sid));e._event(c,rid,sid,row['attempt'],'progress_local')
        return {'scope':SCOPE,'progress':value}
    def output_dir(self,run_id,stage_id):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db() as c:
            _,_,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('claimed','in_progress'):raise StoreError('local output unavailable')
            return e._folder(rid,sid,row['attempt'])
    def submit(self,run_id,stage_id,role_files):
        e=self._e;rid=_valid(run_id,RUN);sid=_valid(stage_id,IDENT)
        with e._db(True) as c:
            run,step,row=e._agent_stage(c,rid,sid,self._agent)
            if row['state'] not in ('claimed','in_progress'):raise StoreError('local stage submission unavailable')
            e._dependencies(c,rid,run,step);e._check_preclaim_gate(c,rid,run,step,row)
            if not isinstance(role_files,dict) or set(role_files)!=set(step.get('produces',[])):raise StoreError('all exact artifact roles required')
            pairs=[('report',step['report']),*e._draft_requirements(run,step).items()]
            if step['id']==e._g[run['graph']][-1]['id']:pairs.append(('review_metadata','upload-metadata.json'))
            for role,names in role_files.items():
                if not isinstance(names,list) or not 1<=len(names)<=LIMIT_FILES or any(not valid_artifact_name(n) for n in names):raise StoreError('invalid stage artifact list')
                pairs.extend((role,n) for n in names)
            if len(pairs)>LIMIT_FILES or len({n for _,n in pairs})!=len(pairs):raise StoreError('stage file limit or duplicate artifact')
            folder=e._folder(rid,sid,row['attempt']);total=0
            for role,name in pairs:
                m=verify_artifact(folder,name);total+=m['size_bytes']
                if total>LIMIT_BYTES:raise StoreError('local stage artifact size limit')
                c.execute('INSERT INTO artifacts VALUES(?,?,?,?,?,?,?)',(rid,sid,row['attempt'],role,name,m['sha256'],m['size_bytes']))
            c.execute("UPDATE stages SET state='awaiting_review' WHERE run_id=? AND id=?",(rid,sid));e._event(c,rid,sid,row['attempt'],'submitted_local')
        return {'scope':SCOPE,'state':'awaiting_review','cloud_completed':False,'artifact_count':len(pairs),'validation':'manifest_only','canonical_owner_authorized':False}
