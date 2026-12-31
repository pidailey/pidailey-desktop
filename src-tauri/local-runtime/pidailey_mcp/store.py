"""Owner-local SQLite records. Never cloud authority or agent execution."""
from __future__ import annotations
import contextlib, os, re, sqlite3, stat
from pathlib import Path
from .artifacts import verify_artifact, ArtifactError

SCOPE='local_only'; MAX_RUNS=200; MAX_ASSIGNMENTS=1000; MAX_PER_RUN=64
DB_NAME='pidailey-local.sqlite3'; MAX_ARTIFACT_BYTES=64*1024*1024
RUN=re.compile(r'local-[a-z0-9][a-z0-9_-]{0,54}\Z')
IDENT=re.compile(r'[a-z0-9][a-z0-9_-]{0,62}\Z')
BASENAME=re.compile(r'[A-Za-z0-9][A-Za-z0-9._-]{0,127}\Z')
HASH=re.compile(r'[a-f0-9]{64}\Z')
RESERVED={'CON','PRN','AUX','NUL',*(f'COM{i}' for i in range(1,10)),*(f'LPT{i}' for i in range(1,10))}
class StoreError(ValueError):
    """Fixed client-safe error; never contains paths, SQL or secret details."""
SCHEMA='''
PRAGMA user_version=1;
CREATE TABLE runs(id TEXT PRIMARY KEY,title TEXT NOT NULL);
CREATE TABLE assignments(
run_id TEXT NOT NULL REFERENCES runs(id),id TEXT NOT NULL,agent_id TEXT NOT NULL,
instructions TEXT NOT NULL,state TEXT NOT NULL CHECK(state IN ('assigned','claimed','in_progress','awaiting_review','approved_local','rejected_local')),
progress INTEGER NOT NULL DEFAULT 0 CHECK(progress BETWEEN 0 AND 100),note TEXT NOT NULL DEFAULT '',
artifact_name TEXT,artifact_sha256 TEXT,artifact_size INTEGER,
PRIMARY KEY(run_id,id),
CHECK((artifact_name IS NULL AND artifact_sha256 IS NULL AND artifact_size IS NULL) OR (artifact_name IS NOT NULL AND artifact_sha256 IS NOT NULL AND artifact_size IS NOT NULL))
);
CREATE INDEX assignments_agent ON assignments(agent_id,run_id,id);
'''
def _valid(v,pat):
    if not isinstance(v,str) or not pat.fullmatch(v):raise StoreError('invalid local identifier')
    return v
def _text(v,n,empty=False):
    if not isinstance(v,str) or len(v)>n or (not empty and not v.strip()) or any(ord(c)<32 or ord(c)==127 for c in v):raise StoreError('invalid local text')
    return v
def _no_link(p,directory):
    try:s=p.lstat()
    except OSError:raise StoreError('local workspace unavailable') from None
    if stat.S_ISLNK(s.st_mode) or getattr(s,'st_file_attributes',0)&0x400 or not (stat.S_ISDIR(s.st_mode) if directory else stat.S_ISREG(s.st_mode)):raise StoreError('local workspace unavailable')
    if not directory and s.st_nlink!=1:raise StoreError('local workspace unavailable')
    return p
def _root(root):
    p=Path(root).absolute()
    _no_link(p,True)
    for parent in p.parents:_no_link(parent,True)
    if os.name=='posix':
        s=p.stat()
        if s.st_uid!=os.getuid() or s.st_mode&0o077:raise StoreError('local workspace must be private')
    return p
@contextlib.contextmanager
def _connection(root,write=False):
    db=_no_link(_root(root)/DB_NAME,False);con=None
    if os.name=='posix':
        s=db.stat()
        if s.st_uid!=os.getuid() or s.st_mode&0o077:raise StoreError('local workspace must be private')
    try:
        con=sqlite3.connect(db.as_uri()+'?mode=rw',uri=True,timeout=3,isolation_level=None)
        con.row_factory=sqlite3.Row
        con.execute('PRAGMA foreign_keys=ON')
        con.execute('PRAGMA trusted_schema=OFF')
        con.execute('PRAGMA busy_timeout=3000')
        if con.execute('PRAGMA user_version').fetchone()[0]!=1:raise StoreError('local workspace version unsupported')
        con.execute('BEGIN IMMEDIATE' if write else 'BEGIN')
        yield con
        con.execute('COMMIT')
    except StoreError:
        if con is not None and con.in_transaction:con.rollback()
        raise
    except (sqlite3.Error,OSError):
        if con is not None and con.in_transaction:con.rollback()
        raise StoreError('local record conflict or store unavailable') from None
    finally:
        if con is not None:con.close()
def initialize_workspace(root):
    p=Path(root).absolute()
    try:
        for parent in p.parents:_no_link(parent,True)
        p.mkdir(mode=0o700,parents=False,exist_ok=False)
        (p/'runs').mkdir(mode=0o700)
        db=p/DB_NAME
        fd=os.open(db,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600);os.close(fd)
        con=sqlite3.connect(db)
        try:con.executescript(SCHEMA);con.commit()
        finally:con.close()
        if os.name=='posix':db.chmod(0o600)
    except (sqlite3.Error,OSError):raise StoreError('workspace setup failed; choose a new private directory') from None
    return {'scope':SCOPE,'initialized':True}
def create_run(root,run_id,title):
    rid=_valid(run_id,RUN);title=_text(title,120);base=_root(root);runs=_no_link(base/'runs',True)
    with _connection(base,True) as c:
        if c.execute('SELECT COUNT(*) FROM runs').fetchone()[0]>=MAX_RUNS:raise StoreError('local run limit reached')
        if c.execute('SELECT 1 FROM runs WHERE id=?',(rid,)).fetchone():raise StoreError('local run already exists')
        c.execute('INSERT INTO runs VALUES(?,?)',(rid,title))
        (runs/rid).mkdir(mode=0o700,exist_ok=False)
        (runs/rid/'outputs').mkdir(mode=0o700,exist_ok=False)
    return {'scope':SCOPE,'run_id':rid,'title':title}
def _output_base(root,rid):
    runs=_no_link(_root(root)/'runs',True);run=_no_link(runs/rid,True)
    return _no_link(run/'outputs',True)
def assign_agent(root,run_id,assignment_id,agent_id,instructions='Complete the assigned local task and submit a result for review.'):
    rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT);agent=_valid(agent_id,IDENT);instructions=_text(instructions,2000)
    with _connection(root,True) as c:
        if c.execute('SELECT COUNT(*) FROM assignments').fetchone()[0]>=MAX_ASSIGNMENTS or c.execute('SELECT COUNT(*) FROM assignments WHERE run_id=?',(rid,)).fetchone()[0]>=MAX_PER_RUN:raise StoreError('local assignment limit reached')
        if not c.execute('SELECT 1 FROM runs WHERE id=?',(rid,)).fetchone():raise StoreError('local run unavailable')
        c.execute("INSERT INTO assignments(run_id,id,agent_id,instructions,state) VALUES(?,?,?,?,'assigned')",(rid,aid,agent,instructions))
        (_output_base(root,rid)/aid).mkdir(mode=0o700,exist_ok=False)
    return {'scope':SCOPE,'run_id':rid,'assignment_id':aid,'agent_id':agent,'state':'assigned'}
def _manifest(row):
    return {'artifact_name':row['artifact_name'],'sha256':row['artifact_sha256'],'size_bytes':row['artifact_size']}
def review_assignment(root,run_id,assignment_id,decision):
    """Explicit operator-only. Rehash exact file before approval; never cloud completion."""
    rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT)
    if decision not in ('approve','reject'):raise StoreError('invalid local review decision')
    target='approved_local' if decision=='approve' else 'rejected_local'
    with _connection(root,True) as c:
        row=c.execute('SELECT * FROM assignments WHERE run_id=? AND id=?',(rid,aid)).fetchone()
        if row is None or row['state']!='awaiting_review':raise StoreError('local assignment not awaiting review')
        if decision=='approve':
            try:observed=verify_artifact(_no_link(_output_base(root,rid)/aid,True),row['artifact_name'])
            except ArtifactError:raise StoreError('local artifact unavailable or changed') from None
            if observed!=_manifest(row):raise StoreError('local artifact unavailable or changed')
        c.execute('UPDATE assignments SET state=? WHERE run_id=? AND id=? AND state=?',(target,rid,aid,'awaiting_review'))
    return {'scope':SCOPE,'run_id':rid,'assignment_id':aid,'state':target,'cloud_completed':False}
def _artifact(row):
    return {**_manifest(row),'relative_path':f"runs/{row['run_id']}/outputs/{row['id']}/{row['artifact_name']}"}
def _assignment(row):
    r={'scope':SCOPE,'run_id':row['run_id'],'assignment_id':row['id'],'agent_id':row['agent_id'],'instructions':row['instructions'],'state':row['state'],'progress':row['progress'],'note':row['note']}
    if row['artifact_name'] is not None:r['artifact']=_artifact(row)
    return r
class Store:
    def __init__(self,root,agent_id):
        self._root=_root(root);self._agent=_valid(agent_id,IDENT)
        with _connection(self._root):pass
    def _owned(self,c,rid,aid):
        row=c.execute('SELECT * FROM assignments WHERE run_id=? AND id=? AND agent_id=?',(rid,aid,self._agent)).fetchone()
        if row is None:raise StoreError('local assignment unavailable')
        return row
    def _visible(self,c,rid):
        row=c.execute('SELECT id,title FROM runs WHERE id=? AND EXISTS(SELECT 1 FROM assignments WHERE run_id=runs.id AND agent_id=?)',(rid,self._agent)).fetchone()
        if row is None:raise StoreError('local run unavailable')
        return row
    def list_runs(self):
        with _connection(self._root) as c:
            rows=c.execute('SELECT id,title FROM runs WHERE EXISTS(SELECT 1 FROM assignments WHERE run_id=runs.id AND agent_id=?) ORDER BY id LIMIT ?',(self._agent,MAX_RUNS)).fetchall()
            return {'scope':SCOPE,'runs':[{'run_id':r['id'],'title':r['title']} for r in rows]}
    def get_run(self,run_id):
        rid=_valid(run_id,RUN)
        with _connection(self._root) as c:
            row=self._visible(c,rid);return {'scope':SCOPE,'run_id':row['id'],'title':row['title'],'assignments':self._assignments(c,rid)}
    def _assignments(self,c,rid):
        return [_assignment(r) for r in c.execute('SELECT * FROM assignments WHERE run_id=? AND agent_id=? ORDER BY id LIMIT ?',(rid,self._agent,MAX_PER_RUN)).fetchall()]
    def list_assignments(self,run_id):
        rid=_valid(run_id,RUN)
        with _connection(self._root) as c:
            self._visible(c,rid);return {'scope':SCOPE,'assignments':self._assignments(c,rid)}
    def claim_assignment(self,run_id,assignment_id):
        rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT)
        with _connection(self._root,True) as c:
            row=self._owned(c,rid,aid)
            if row['state']=='assigned':c.execute("UPDATE assignments SET state='claimed' WHERE run_id=? AND id=? AND agent_id=?",(rid,aid,self._agent))
            elif row['state']!='claimed':raise StoreError('local assignment cannot be claimed in current state')
            return _assignment(self._owned(c,rid,aid))
    def record_progress(self,run_id,assignment_id,progress,note):
        rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT);note=_text(note,400,True)
        if type(progress) is not int or not 0<=progress<=100:raise StoreError('invalid local progress')
        with _connection(self._root,True) as c:
            row=self._owned(c,rid,aid)
            if row['state'] not in ('claimed','in_progress') or progress<row['progress']:raise StoreError('local progress conflict')
            c.execute("UPDATE assignments SET state='in_progress',progress=?,note=? WHERE run_id=? AND id=? AND agent_id=?",(progress,note,rid,aid,self._agent))
            return _assignment(self._owned(c,rid,aid))
    def output_dir(self,run_id,assignment_id):
        rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT)
        with _connection(self._root) as c:
            if self._owned(c,rid,aid)['state'] not in ('claimed','in_progress','awaiting_review'):raise StoreError('local submission unavailable')
        return _no_link(_output_base(self._root,rid)/aid,True)
    def submit_result(self,run_id,assignment_id,manifest):
        rid=_valid(run_id,RUN);aid=_valid(assignment_id,IDENT)
        if not isinstance(manifest,dict) or set(manifest)!={'artifact_name','sha256','size_bytes'}:raise StoreError('invalid local artifact manifest')
        name=_valid(manifest['artifact_name'],BASENAME);digest=_valid(manifest['sha256'],HASH);size=manifest['size_bytes']
        if '..' in name or name.endswith('.') or name.split('.',1)[0].upper() in RESERVED or type(size) is not int or not 1<=size<=MAX_ARTIFACT_BYTES:raise StoreError('invalid local artifact manifest')
        with _connection(self._root,True) as c:
            row=self._owned(c,rid,aid)
            if row['state']=='awaiting_review':
                if _manifest(row)!=manifest:raise StoreError('local result conflict')
            elif row['state'] in ('claimed','in_progress'):
                c.execute("UPDATE assignments SET state='awaiting_review',artifact_name=?,artifact_sha256=?,artifact_size=? WHERE run_id=? AND id=? AND agent_id=?",(name,digest,size,rid,aid,self._agent))
            else:raise StoreError('local submission unavailable')
            return _assignment(self._owned(c,rid,aid))
    def list_artifacts(self,run_id):
        rid=_valid(run_id,RUN)
        with _connection(self._root) as c:
            self._visible(c,rid)
            rows=c.execute("SELECT * FROM assignments WHERE run_id=? AND (agent_id=? OR state='approved_local') AND artifact_name IS NOT NULL ORDER BY id LIMIT ?",(rid,self._agent,MAX_PER_RUN)).fetchall()
            return {'scope':SCOPE,'artifacts':[{'assignment_id':r['id'],'state':r['state'],**_artifact(r)} for r in rows]}
