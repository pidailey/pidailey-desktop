import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=p=>readFileSync(new URL('../src-tauri/src/'+p,import.meta.url),'utf8').replace(/\r\n/g,'\n');
test('stale recovery accepts only exact provenance and exited owner plus refused connection',()=>{
 const s=read('desktop_mcp_socket_recovery.rs');
 for(const token of ['PIDAILEY_MCP_LEASE_V2','m.ctime()==self.ctime','m.ctime_nsec()==self.ctime_nsec','m.nlink()==1','previous_owner_gone()?','no_kernel_path(&self.socket)?','!refused(&self.socket)?','ErrorKind::ConnectionRefused','LOCK_EX|LOCK_NB','O_NOFOLLOW'])assert.ok(s.includes(token),token);
 const body=s.slice(s.indexOf('pub fn recover'),s.indexOf('pub fn stamp_bound'));
 assert.match(body,/receipt\.ok_or_else\(denied\)/);
 assert.match(body,/self\.read_receipt\(\)\?\.as_ref\(\)!=Some\(&receipt\)/);
 assert.equal((body.match(/fs::remove_file/g)||[]).length,1);
 assert.doesNotMatch(body.replace(/\/\/[^\n]*/g,""),/remove_dir|fs::symlink\(|hard_link|while |loop\s*\{/g); // metadata only below
});
test('both broker modes hold explicit-activation lease until session completion',()=>{
 const s=read('desktop_mcp_external.rs');
 assert.match(s,/let mut lease=SocketLease::acquire\(&directory\)\?/);
 assert.match(s,/lease.recover\(\)\?/);
 assert.match(s,/lease.stamp_bound\(&socket.path\)\?/);
 assert.equal((s.match(/let \(accepted,_lease\)=self.take_approved/g)||[]).length,2);
 assert.match(s,/listener:UnixListener,socket:SocketIdentity,lease:SocketLease/);
 assert.match(s,/drop\(listener\);let removed=socket.unlink\(\);drop\(socket\);removed\?;lease.clear_absent/);
});
test('old asynchronous scope and listener starts cannot survive cancel epoch',()=>{
 const human=read('local_agent_pair.rs'),meta=read('local_mcp_pair.rs'),bridge=read('local_workspace_bridge.rs');
 for(const s of [human,meta]){assert.match(s,/cancel_epoch:Arc<AtomicU64>/);assert.match(s,/fetch_update\(Ordering::AcqRel,Ordering::Acquire,\|epoch\|Some\(epoch.saturating_add\(1\)\)\)/)}
 assert.match(human,/!self.current\(ticket\)\|\|state.starting/);
 assert.match(human,/bridge.prepare_agent_scope\(&app,request,ticket\)/);
 assert.match(bridge,/self.agent_mcp.prepare\(ticket,selection,&current,&status\)/);
 assert.match(meta,/if !pair_state.current\(ticket\)\{return Err/g);
 assert.match(meta,/\|\| !pair_state.current\(ticket\)\|\| cancel.load/);
});

test('queued agent request rechecks cancel under auth lock and immediately before starting native worker',()=>{
 const s=read('local_workspace_bridge.rs'),start=s.indexOf('pub(crate) fn agent_mcp_request'),end=s.indexOf('\n}\n',start),body=s.slice(start,end);
 assert.match(body,/self.inner.lock\(/);
 assert.equal((body.match(/cancel.load\(Ordering::Acquire\)/g)||[]).length,4);
 assert.match(body,/if cancel.load\(Ordering::Acquire\)\|\|!grant.matches_principal\(&p\)/);
 assert.ok(body.indexOf('cancel.load(Ordering::Acquire)')<body.indexOf('auth.verify_principal()'));
 assert.match(read('local_agent_pair.rs'),/call\(&grant_call,req,&call_cancel\)/);
});
