// Execute the shipped entrypoint against a deliberately small DOM/IPC fixture.
// This checks event routing and presentation state, not Chromium/WebView pixels.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {GRAPHS} from '../frontend/workflow-local-model.mjs';
class FakeNode{
 constructor(tag='div',id=''){this.tagName=tag.toUpperCase();this.id=id;this.children=[];this.attrs={};this.listeners={};this.dataset={};this.hidden=false;this.disabled=false;this.open=false;this._text='';this._value='';}
 set textContent(v){this._text=String(v);this.children=[];}get textContent(){return this._text+this.children.map(x=>x.textContent).join('');}
 set value(v){this._value=String(v);}get value(){return this._value;}
 append(...nodes){for(const n of nodes){if(n.tagName==='#FRAGMENT')this.children.push(...n.children);else this.children.push(n);}}
 replaceChildren(...nodes){this.children=[];this._text='';this.append(...nodes);}
 querySelectorAll(selector){
    const result=[];const match=n=>selector==='button'?n.tagName==='BUTTON':selector==='select'?n.tagName==='SELECT':selector==='input'?n.tagName==='INPUT':selector==='[value="original"]'?n.value==='original':false;
    for(const child of this.children){if(match(child))result.push(child);result.push(...child.querySelectorAll(selector));}return result;
 }
 querySelector(selector){return this.querySelectorAll(selector)[0]??null;}
 addEventListener(type,fn){(this.listeners[type]??=[]).push(fn);}
 async emit(type){const event={preventDefault(){this.defaultPrevented=true;}};for(const fn of this.listeners[type]??[])await fn(event);return event;}
 setAttribute(k,v){this.attrs[k]=String(v);}
 removeAttribute(k){delete this.attrs[k];}
 focus(){}
 showModal(){this.open=true;}
 close(){this.open=false;void this.emit('close');}
 reset(){}
}
function createDocument(){
 const html=readFileSync(new URL('../frontend/workflow-local.html',import.meta.url),'utf8');
 const ids=Object.fromEntries([...html.matchAll(/<([a-z0-9]+)\b[^>]*\bid="([^"]+)"/g)].map(m=>[m[2],new FakeNode(m[1],m[2])]));
 ids.format.value='video';ids['run-type'].value='original';
 const opt=new FakeNode('option');opt.value='original';ids['run-type'].append(opt);
 const doc={visibilityState:'hidden',listeners:{},getElementById:id=>ids[id],createElement:t=>new FakeNode(t),createDocumentFragment:()=>new FakeNode('#fragment'),querySelectorAll:()=>[new FakeNode('button')],addEventListener(type,fn){this.listeners[type]=fn;}};
 ids['create-form'].reset=()=>{ids['run-id'].value='';ids.topic.value='';ids['reference-url'].value='';};
 return {doc,ids};
}
const base={authenticated:true,workspaceAccess:true,account:{displayName:'Fixture owner',role:'Full access',status:'approved'},sessionGeneration:1,freshForSeconds:60,localAvailable:true,canCreate:true,cliAvailable:true,serverStatus:'online',runs:[]};
const turn=()=>new Promise(resolve=>setImmediate(resolve));
test('interrupted database stays Local, disables actions and never implicitly queries Server',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const reason='The selected local database needs recovery after an interrupted transaction. Local actions are unavailable; existing files and the journal are preserved.';
 const state={...base,localAvailable:false,localReason:reason,serverLifecycleAvailable:true,cliAvailable:true,cliWriteAvailable:true,mcpAvailable:true,agentMcpAvailable:true,retryAvailable:true};
 const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
    calls.push([command,structuredClone(args)]);
    if(command==='local_workspace_state')return structuredClone(state);
    if(command==='native_server_runs')return {schema:1,mode:'server',pipeline:'video',runs:[],freshness:{observed_at:null,stale:true}};
    throw Error('unexpected action');
 }};
 try{
    await import('../frontend/workflow-local.mjs?local-recovery-indication');
    await turn();await turn();
    assert.equal(ids['mode-local'].attrs['aria-pressed'],'true');
    assert.equal(ids['workspace-notice'].textContent,reason);
    assert.equal(ids['create-run'].disabled,true);assert.equal(ids['runs-section'].hidden,true);
    for(const key of ['native-cli','native-cli-write','mcp-open','agent-mcp-open'])assert.equal(ids[key].hidden,true);
    assert.equal(calls.filter(([name])=>name==='native_server_runs').length,0);
    await ids['mode-server'].emit('click');await turn();
    assert.equal(calls.filter(([name])=>name==='native_server_runs').length,1);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('shipped desktop entry never auto-falls back, creates via exact command and shows read-only server projection',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state=structuredClone(base);state.serverRuns={schema:1,mode:'server',pipeline:'video',runs:[],freshness:{observed_at:null,stale:true}};const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
    calls.push([command,structuredClone(args)]);
    if(command==='local_workspace_state')return structuredClone(state);
    if(command==='native_server_runs'){assert.deepEqual(args,{});return structuredClone(state.serverRuns??null);}
    if(command==='local_create_run'){
      const r=args.request;state.runs.push({scope:'local_only',mode:'local',runId:r.runId,graph:r.graph,runType:r.runType,title:r.title,status:'local_pending',runInstance:'instance_1',revision:1,canDelete:true});return {};
    }
    if(command==='local_delete_run'){const r=args.request;assert.equal(r.runInstance,'instance_1');assert.equal(r.expectedRevision,1);state.runs=[];return {};}
    if(command==='native_cli'){assert.deepEqual(args,{});return {};}
    if(command==='native_logout'){state={authenticated:false};return {};}
    throw Error('fixture unexpected command');
 }};
 try{
   await import('../frontend/workflow-local.mjs?entry-fixture');
   await turn();await turn();
   assert.equal(ids.workspace.hidden,false);assert.equal(ids.auth.hidden,true);assert.equal(ids['create-run'].disabled,false);
   assert.equal(ids.frameworks.children.length,16);
   assert.equal(ids['native-cli'].hidden,false);await ids['native-cli'].emit('click');assert.deepEqual(calls.find(([name])=>name==='native_cli'),['native_cli',{}]);
   await ids['mode-server'].emit('click');await turn();
   assert.equal(ids['create-run'].disabled,true);assert.match(ids['workspace-notice'].textContent,/Stale server snapshot/);assert.equal(calls.length,4);
   state.serverRuns={schema:1,mode:'server',pipeline:'video',freshness:{observed_at:'2026-12-31T05:00:00Z',stale:false},runs:[{run_id:'server_01',graph:'short-v7',revision:2,steps:GRAPHS['short-v7'].map(s=>({id:s.id,state:'pending',agent:'ChatGPT'}))}]};
   await ids.refresh.emit('click');await turn();
   assert.equal(ids['runs-heading'].textContent,'Server runs');
   assert.match(ids['run-list'].textContent,/server_01/);assert.match(ids['workspace-notice'].textContent,/Read-only/);assert.equal(ids['run-list'].querySelectorAll('button').length,0);
   await ids['mode-local'].emit('click');
   assert.equal(ids['runs-heading'].textContent,'Local runs');assert.equal(ids['create-run'].disabled,false);const serverCallCount=calls.filter(([name])=>name==='native_server_runs').length;await ids.refresh.emit('click');assert.equal(calls.filter(([name])=>name==='native_server_runs').length,serverCallCount);
   await ids['create-run'].emit('click');assert.equal(ids['create-dialog'].open,true);
   ids['run-id'].value='local-run';ids.topic.value='Original story';
   await ids['create-form'].emit('submit');
   assert.equal(ids['create-dialog'].open,false);
   assert.match(ids['run-list'].textContent,/local-run/);
   const create=calls.find(([name])=>name==='local_create_run')[1].request;
   assert.equal(create.runType,'original');assert.equal(create.graph,'video-v8-topic');assert.equal(create.topic,'Original story');
   const del=ids['run-list'].querySelectorAll('button')[0];await del.emit('click');
   assert.equal(ids['delete-dialog'].open,true);
   // Concurrent authoritative revision change: refresh closes no same-session dialog but the action refuses stale request.
   state.runs[0].revision=2;
   await ids.refresh.emit('click');await turn();
   const before=calls.filter(([name])=>name==='local_delete_run').length;
   await ids['confirm-delete'].emit('click');
   assert.equal(calls.filter(([name])=>name==='local_delete_run').length,before);
   assert.match(ids['delete-error'].textContent,/changed/);
   await ids['cancel-delete'].emit('click');
   state.runs[0].revision=1;await ids.refresh.emit('click');await turn();
   await ids['run-list'].querySelectorAll('button')[0].emit('click');await ids['confirm-delete'].emit('click');
   assert.equal(ids['delete-dialog'].open,false);assert.match(ids['run-empty'].textContent,/No local/);
   await ids['sign-out'].emit('click');
   assert.equal(ids.workspace.hidden,true);assert.equal(ids.auth.hidden,false);assert.equal(ids['native-cli'].hidden,true);assert.equal(ids['sign-in'].hidden,false);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('signed-out browser pairing renders a code and no workspace before native verified login',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const calls=[];let state={authenticated:false};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
  calls.push([command,args]);
  if(command==='local_workspace_state')return structuredClone(state);
  if(command==='native_login'){state={authenticated:false,authPending:true,pairingCode:'ABCD-1234',expiresIn:300};return {pairingCode:'ABCD-1234',expiresIn:300};}
  throw Error('unexpected');
 }};
 try{
   await import('../frontend/workflow-local.mjs?auth-fixture');await turn();await turn();
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['sign-in'].hidden,false);
   await ids['sign-in'].emit('click');
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['pairing-code'].textContent,'ABCD-1234');assert.equal(ids['pairing-display'].hidden,false);
   assert.equal(ids['sign-in'].hidden,true);doc.visibilityState='hidden';doc.listeners.visibilitychange();
   state=structuredClone(base);doc.visibilityState='visible';
   await ids['auth-refresh'].emit('click');await turn();
   assert.equal(ids.workspace.hidden,false);assert.equal(ids['pairing-code'].textContent,'');assert.equal(ids['pairing-display'].hidden,true);
   assert.deepEqual(calls.map(x=>x[0]),['local_workspace_state','native_login','local_workspace_state','local_workspace_state']);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('verified none and read-only roles gate the workspace; generation change closes stale forms',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const row={scope:'local_only',mode:'local',runId:'local-previous',graph:'video-v8-topic',runType:'original',title:'Private run title',status:'local_pending',runInstance:'previous-instance',revision:1,canDelete:true};
 let state={...base,workspaceAccess:false,account:{displayName:'Awaiting user',role:'No access',status:'pending'},runs:[row]};
 const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
  calls.push(command);
  if(command==='local_workspace_state')return structuredClone(state);
  if(command==='native_logout'){state={authenticated:false};return {};}
  throw Error(command);
 }};
 try{
  await import('../frontend/workflow-local.mjs?role-transition');await turn();
  assert.equal(ids.workspace.hidden,true);assert.equal(ids['auth-sign-out'].hidden,false);
  assert.match(ids['auth-heading'].textContent,/pending/i);assert.equal(ids['run-list'].textContent,'');
  // A verified approved user with read-only access sees local data, not mutation.
  state={...base,sessionGeneration:2,account:{displayName:'Reader',role:'Read only',status:'approved'},runs:[row],canCreate:true};
  await ids['auth-refresh'].emit('click');await turn();
  assert.equal(ids.workspace.hidden,false);assert.equal(ids['create-run'].disabled,true);
  assert.match(ids['run-list'].textContent,/Private run title/);assert.equal(ids['run-list'].querySelectorAll('button').length,0);
  state={...base,sessionGeneration:3,runs:[row]};
  await ids.refresh.emit('click');await turn();
  assert.equal(ids['create-run'].disabled,false);
  await ids['create-run'].emit('click');ids.topic.value='private draft';assert.equal(ids['create-dialog'].open,true);
  // Same visible account label but new generation: no stale form or account data.
  state={...base,sessionGeneration:4,runs:[]};
  await ids.refresh.emit('click');await turn();
  assert.equal(ids['create-dialog'].open,false);assert.equal(ids.topic.value,'');assert.equal(ids['run-list'].textContent,'');
  // Approved none account retains the option to sign out and no workspace.
  state={...base,sessionGeneration:5,workspaceAccess:false,account:{displayName:'Blocked user',role:'No access',status:'approved'},runs:[row]};
  await ids.refresh.emit('click');await turn();
  assert.equal(ids.workspace.hidden,true);assert.equal(ids['auth-sign-out'].hidden,false);assert.equal(ids['run-list'].textContent,'');
  await ids['auth-sign-out'].emit('click');await turn();
  assert.equal(ids['auth-sign-out'].hidden,true);assert.ok(calls.includes('native_logout'));
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('late server response is ignored after Local switch; active server failure scrubs auth and local data',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const row={scope:'local_only',mode:'local',runId:'local-private',graph:'short-v7',runType:'reference',title:'Private local row',status:'local_pending',runInstance:'r1',revision:1,canDelete:true};
 const state={...base,runs:[row]};const calls=[];
 let release,reject;
 globalThis.__TAURI_INTERNALS__={async invoke(command){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_runs')return new Promise((res,rej)=>{release=res;reject=rej;});
   throw Error(command);
 }};
 const server={schema:1,mode:'server',pipeline:'video',freshness:{observed_at:'2026-12-31T05:00:00Z',stale:false},runs:[{run_id:'server_01',graph:'short-v7',revision:null,steps:GRAPHS['short-v7'].map(s=>({id:s.id,state:'pending',agent:null}))}]};
 try{
  await import('../frontend/workflow-local.mjs?late-server');await turn();
  await ids['mode-server'].emit('click');await turn();assert.equal(typeof release,'function');
  await ids['mode-local'].emit('click');release(server);await turn();
  assert.equal(ids['runs-heading'].textContent,'Local runs');assert.match(ids['run-list'].textContent,/Private local row/);assert.doesNotMatch(ids['run-list'].textContent,/server_01/);
  await ids['mode-server'].emit('click');await turn();release(server);await turn();
  assert.match(ids['run-list'].textContent,/Revision unavailable/);assert.match(ids['run-list'].textContent,/Unassigned/);
  await ids['mode-local'].emit('click');await ids['mode-server'].emit('click');await turn();
  reject(Error('revoked'));await turn();
  assert.equal(ids.workspace.hidden,true);assert.equal(ids['account-name'].textContent,'');assert.equal(ids['run-list'].textContent,'');assert.match(ids['auth-heading'].textContent,/Verify your session/);
  await ids['auth-refresh'].emit('click');await turn();assert.equal(ids.workspace.hidden,false);
  assert.equal(calls.filter(x=>x==='native_server_runs').length,3);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('verified view expires without network polling; hidden refresh is blocked',async()=>{
 const {doc,ids}=createDocument();globalThis.document=doc;
 const row={scope:'local_only',mode:'local',runId:'local-private',graph:'short-v7',runType:'reference',title:'Private local row',status:'local_pending',runInstance:'r1',revision:1,canDelete:true};
 let calls=0;const state={...base,freshForSeconds:1,runs:[row]};
 globalThis.__TAURI_INTERNALS__={async invoke(command){assert.equal(command,'local_workspace_state');calls++;return structuredClone(state);}};
 try{
   await import('../frontend/workflow-local.mjs?freshness');await turn();
   assert.equal(calls,0);doc.visibilityState='visible';doc.listeners.visibilitychange();await turn();
   assert.equal(calls,1);assert.match(ids['run-list'].textContent,/Private local row/);
   await new Promise(resolve=>setTimeout(resolve,1100));
   assert.equal(calls,1);assert.equal(ids.workspace.hidden,true);assert.equal(ids['run-list'].textContent,'');assert.match(ids['auth-heading'].textContent,/Verify your session/);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();
   await ids['auth-refresh'].emit('click');await turn();assert.equal(calls,1);
   // Expired view is throttled on a very quick return. Explicit visible refresh always works.
   doc.visibilityState='visible';doc.listeners.visibilitychange();doc.listeners.visibilitychange();await turn();
   assert.equal(calls,1);
   await ids['auth-refresh'].emit('click');await turn();assert.equal(calls,2);
   assert.equal(ids.workspace.hidden,false);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('foreground return after hidden freshness expiry makes one bounded state request, not a background poll',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const realNow=Date.now;let offset=0;Date.now=()=>realNow()+offset;
 const state={...base,freshForSeconds:60};let calls=0;
 globalThis.__TAURI_INTERNALS__={async invoke(command){assert.equal(command,'local_workspace_state');calls++;return structuredClone(state);}};
 try{
  await import('../frontend/workflow-local.mjs?foreground-return');await turn();
  assert.equal(calls,1);
  doc.visibilityState='hidden';doc.listeners.visibilitychange();offset=61000;
  await turn();assert.equal(calls,1);
  doc.visibilityState='visible';doc.listeners.visibilitychange();doc.listeners.visibilitychange();await turn();
  assert.equal(calls,2);assert.equal(ids.workspace.hidden,false);
  doc.listeners.visibilitychange();await turn();assert.equal(calls,2);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();Date.now=realNow;delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('pairing never polls hidden; foreground return after five seconds resumes one scoped state check',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const realNow=Date.now;let offset=0;Date.now=()=>realNow()+offset;
 const calls=[];let raw={authenticated:false};
 globalThis.__TAURI_INTERNALS__={async invoke(command){
  calls.push(command);
  if(command==='native_login'){raw={authenticated:false,authPending:true,pairingCode:'A1B2C3D4',expiresIn:300};return {pairingCode:'A1B2C3D4',expiresIn:300};}
  if(command==='local_workspace_state')return structuredClone(raw);
  throw Error(command);
 }};
 try{
  await import('../frontend/workflow-local.mjs?pairing-return');await turn();
  await ids['sign-in'].emit('click');await turn();
  assert.equal(calls.filter(c=>c==='local_workspace_state').length,2);
  doc.visibilityState='hidden';doc.listeners.visibilitychange();offset=6000;await turn();
  assert.equal(calls.filter(c=>c==='local_workspace_state').length,2);
  doc.visibilityState='visible';doc.listeners.visibilitychange();doc.listeners.visibilitychange();await turn();
  assert.equal(calls.filter(c=>c==='local_workspace_state').length,3);
  assert.equal(ids['pairing-display'].hidden,false);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();Date.now=realNow;delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('MCP opens only for available Local workspace and waits for explicit native peer approval; no active/background polling',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const realNow=Date.now;let offset=0;Date.now=()=>realNow()+offset;
 let state={...base,mcpAvailable:true};
 let mcp={phase:'ended'};
 const peer={pid:345,executable:'/usr/bin/mcp-client',parentPid:123,parentExecutable:'/usr/bin/desktop-client'};
 const waiting={phase:'waiting',attemptId:'broker-attempt',socketPath:'/run/user/1000/pidailey/mcp.sock',expiresIn:90};
 const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
  calls.push([command,structuredClone(args)]);
  if(command==='local_workspace_state')return structuredClone(state);
  if(command==='native_mcp_status')return structuredClone(mcp);
  if(command==='native_mcp_start'){assert.deepEqual(args,{});mcp=waiting;return structuredClone(mcp);}
  if(command==='native_mcp_decide'){assert.deepEqual(args,{request:{attemptId:'broker-attempt',approve:true}});mcp={...mcp,decisionPending:true};return structuredClone(mcp);}
  if(command==='native_mcp_cancel'){assert.deepEqual(args,{});mcp={phase:'ended'};return structuredClone(mcp);}
  throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?mcp-pairing');await turn();
   assert.equal(ids['mcp-open'].hidden,false);
   await ids['mcp-open'].emit('click');await turn();
   assert.equal(ids['mcp-dialog'].open,true);assert.equal(ids['mcp-start'].hidden,false);
   assert.equal(calls.filter(([c])=>c==='native_mcp_start').length,0);
   await ids['mcp-start'].emit('click');await turn();
   assert.equal(ids['mcp-command'].value,'pidailey-local-mcp --socket /run/user/1000/pidailey/mcp.sock');
   assert.equal(ids['mcp-approve'].hidden,true);assert.equal(ids['mcp-peer'].hidden,true);
   // The external peer appears; a hidden window never polls.
   doc.visibilityState='hidden';doc.listeners.visibilitychange();offset=4500;
   mcp={...waiting,phase:'approve',expiresIn:30,peer};
   assert.equal(calls.filter(([c])=>c==='native_mcp_status').length,1);
   doc.visibilityState='visible';doc.listeners.visibilitychange();doc.listeners.visibilitychange();await turn();
   assert.equal(calls.filter(([c])=>c==='native_mcp_status').length,2);
   assert.equal(ids['mcp-approve'].hidden,false);assert.equal(ids['mcp-command'].value,'');assert.match(ids['mcp-peer-executable'].textContent,/mcp-client/);
   assert.equal(ids['mcp-parent-executable'].textContent,peer.parentExecutable);
   assert.equal(calls.filter(([c])=>c==='native_mcp_decide').length,0);
   await ids['mcp-approve'].emit('click');await turn();
   assert.match(ids['mcp-status'].textContent,/Approval submitted/);assert.equal(ids['mcp-approve'].hidden,true);
   await ids['mcp-approve'].emit('click');await turn();
   assert.equal(calls.filter(([c])=>c==='native_mcp_decide').length,1);
   // Native approval is asynchronous. A closed/reopened view observes the
   // native decisionPending state instead of offering duplicate approval.
   await ids['mcp-close'].emit('click');await ids['mcp-open'].emit('click');await turn();
   assert.equal(ids['mcp-approve'].hidden,true);
   assert.equal(calls.filter(([c])=>c==='native_mcp_status').length,3);
   mcp={phase:'active',attemptId:'broker-attempt',peer,expiresIn:900};
   doc.visibilityState='hidden';doc.listeners.visibilitychange();offset=9000;doc.visibilityState='visible';doc.listeners.visibilitychange();await turn();
   assert.match(ids['mcp-status'].textContent,/Connected/);assert.equal(ids['mcp-command'].value,'');
   assert.equal(calls.filter(([c])=>c==='native_mcp_status').length,4);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();offset=18000;doc.visibilityState='visible';doc.listeners.visibilitychange();await turn();
   assert.equal(calls.filter(([c])=>c==='native_mcp_status').length,4);
   await ids['mcp-cancel'].emit('click');await turn();assert.match(ids['mcp-status'].textContent,/No active/);
   // Session replacement or availability loss closes modal and scrubs command and peer data.
   state={...base,sessionGeneration:2,mcpAvailable:false};await ids.refresh.emit('click');await turn();
   assert.equal(ids['mcp-dialog'].open,false);assert.equal(ids['mcp-open'].hidden,true);
   assert.equal(ids['mcp-command'].value,'');assert.equal(ids['mcp-peer-executable'].textContent,'');
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();Date.now=realNow;delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('durable session only resumes and remembers or forgets on explicit user click, native readback controls presentation',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={authenticated:false,savedSessionAvailable:true};
 const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);assert.deepEqual(args,{});
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_session_resume'){state={...base,sessionVaultAvailable:true,sessionRemembered:true};return {ignored:'never render'};}
   if(command==='native_session_forget'){state={...state,sessionRemembered:false,savedSessionAvailable:false};return {};}
   if(command==='native_session_remember'){state={...state,sessionRemembered:true};return {};}
   if(command==='native_logout'){state={authenticated:false,savedSessionAvailable:false};return {};}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?vault-explicit');await turn();
   assert.deepEqual(calls,['local_workspace_state']);assert.equal(ids['session-resume'].hidden,false);assert.equal(ids['auth-session-action'].textContent,'Forget saved session');
   doc.visibilityState='hidden';doc.listeners.visibilitychange();await ids['session-resume'].emit('click');await turn();
   assert.deepEqual(calls,['local_workspace_state']);
   doc.visibilityState='visible';await ids['session-resume'].emit('click');
   assert.equal(ids.workspace.hidden,false);assert.equal(ids['workspace-session-action'].textContent,'Forget saved session');
   assert.deepEqual(calls,['local_workspace_state','native_session_resume','local_workspace_state']);
   await ids['workspace-session-action'].emit('click');
   assert.equal(ids['workspace-session-action'].textContent,'Remember this device');
   assert.match(ids['workspace-vault-status'].textContent,/no longer available/);
   await ids['workspace-session-action'].emit('click');assert.equal(ids['workspace-session-action'].textContent,'Forget saved session');
   assert.match(ids['workspace-vault-status'].textContent,/Session saved/);
   await ids['sign-out'].emit('click');
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['session-resume'].hidden,true);
   assert.equal(ids['workspace-vault-detail'].textContent,'');assert.equal(ids['workspace-vault-status'].textContent,'');
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('saved session marker alone never opens workspace; failed verification and unsupported vault stay fail closed',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={authenticated:false,savedSessionAvailable:true};const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_session_resume')throw Error('private credential details');
   if(command==='native_session_forget'){state={authenticated:false,savedSessionAvailable:false};return {};}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?vault-unavailable');await turn();
   await ids['session-resume'].emit('click');
   assert.equal(ids.workspace.hidden,true);assert.match(ids['auth-vault-status'].textContent,/could not be verified/);assert.doesNotMatch(ids['auth-vault-status'].textContent,/private credential/);
   await ids['auth-session-action'].emit('click');
   assert.equal(ids['session-resume'].hidden,true);assert.equal(ids['auth-session-action'].hidden,true);
   state={...base,workspaceAccess:false,account:{displayName:'Pending',role:'No access',status:'pending'},sessionVaultAvailable:true,sessionRemembered:false};
   await ids['auth-refresh'].emit('click');assert.equal(ids.workspace.hidden,true);assert.equal(ids['auth-session-action'].textContent,'Remember this device');
   state={...state,sessionVaultAvailable:false,sessionRemembered:true};await ids['auth-refresh'].emit('click');
   assert.equal(ids['auth-session-action'].hidden,true);
   await ids['auth-session-action'].emit('click');assert.equal(calls.includes('native_session_remember'),false);
   state={authenticated:false,authPending:true,savedSessionAvailable:true,pairingCode:'PAIR1234',expiresIn:300};await ids['auth-refresh'].emit('click');
   assert.equal(ids['session-resume'].hidden,true);assert.equal(ids['auth-session-action'].hidden,true);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('native startup first-display visibility races trigger at most one foreground retry and no hidden poll',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let firstReject;const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);assert.equal(command,'local_workspace_state');assert.deepEqual(args,{});
   if(calls.length===1)return new Promise((_,reject)=>{firstReject=reject;});
   throw Error('native unavailable');
 }};
 try{
   await import('../frontend/workflow-local.mjs?startup-first-display');await turn();
   assert.equal(calls.length,1);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();
   doc.visibilityState='visible';doc.listeners.visibilitychange();doc.listeners.visibilitychange();
   firstReject(Error('native hidden'));await turn();await turn();
   assert.equal(calls.length,2);assert.equal(ids.workspace.hidden,true);
   doc.listeners.visibilitychange();doc.listeners.visibilitychange();await turn();assert.equal(calls.length,2);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();await turn();assert.equal(calls.length,2);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('actual bundled local review requires explicit matching gate checks and confirmation; stale identity scrubs review',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const stageId='02-storyboard',reviewSha='e'.repeat(64),run={scope:'local_only',mode:'local',runId:'local-review',graph:'video-v8-topic',runType:'original',title:'Pending human review',status:'local_pending',runInstance:'exact-instance',revision:5,canDelete:false,canReview:true,reviewActions:[{stageId,expectedAttempt:1,kind:'review'}]};
 let state={...base,runs:[run]},release;
 const target={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:5,stageId,expectedAttempt:1};
 const details={scope:'local_only',mode:'local',runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:5,stageId,attempt:1,
 state:'awaiting_review',agent:'chatgpt',kind:'review',reviewSha,requiredGate:'topic',requiredReviewGates:['storyline'],gateApproved:true,manifestIntegrity:'verified',
 artifacts:[{source:'submitted',stageId,attempt:1,role:'storyboard',artifactName:'storyboard.md',sha256:'b'.repeat(64),sizeBytes:12}],canApprove:true,canReject:true,
 approvalScope:'local_operator_metadata_only',canonicalOwnerAuthorized:false,cloudCompleted:false,publicationAuthorized:false};
 const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='local_review_details'){assert.deepEqual(args,{request:target});return release?new Promise(res=>{release=res;}):structuredClone(details);}
   if(command==='local_review_stage'){
     assert.deepEqual(args,{request:{...target,reviewSha,confirmed:true,decision:'approve',confirmedGates:['storyline']}});
     state={...state,runs:[{...run,revision:6,reviewActions:[]}]};return {...details,revision:6,state:'approved_local'};
   }
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?review-explicit');await turn();
   const open=()=>ids['run-list'].querySelectorAll('button')[0].emit('click');
   await open();await turn();assert.equal(ids['review-dialog'].open,true);assert.match(ids['review-artifacts'].textContent,/storyboard.md/);
   assert.equal(ids['review-approve'].disabled,true);
   await ids['review-approve'].emit('click');assert.equal(calls.filter(([name])=>name==='local_review_stage').length,0);
   ids['review-confirm'].checked=true;await ids['review-confirm'].emit('change');
   const gate=ids['review-gates'].querySelectorAll('input')[0];gate.checked=true;await gate.emit('change');
   assert.equal(ids['review-approve'].disabled,false);
   await ids['review-approve'].emit('click');assert.equal(ids['review-dialog'].open,false);assert.equal(ids['review-artifacts'].textContent,'');
   assert.match(ids['workspace-notice'].textContent,/Local approval confirmed/);
   // Reopen with a new fixture, then hide before delayed details arrive.
   state={...base,sessionGeneration:2,runs:[run]};await ids.refresh.emit('click');await turn();
   release=true;const pending=open();await turn();assert.equal(typeof release,'function');
   doc.visibilityState='hidden';doc.listeners.visibilitychange();release(details);await pending;await turn();
   assert.equal(ids['review-dialog'].open,false);assert.equal(ids['review-artifacts'].textContent,'');assert.equal(ids['review-digest'].textContent,'');
   await ids['review-approve'].emit('click');assert.equal(calls.filter(([name])=>name==='local_review_stage').length,1);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('assigned agent pairing requires user scope confirmation and separate explicit peer approval; active never auto polls',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const action={stageId:'01-research',agentId:'gemini',attempt:1};
 const run={scope:'local_only',mode:'local',runId:'local-agent',graph:'video-v8-topic',runType:'original',title:'Assigned task',status:'local_pending',runInstance:'agent-instance',revision:3,canDelete:false,agentActions:[action]};
 let state={...base,agentMcpAvailable:true,runs:[run]},pair={phase:'ended'};
 const target={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision,...action};
 const prepared={confirmationId:'c'.repeat(32),expiresIn:60,runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:3,...action,scope:'assigned_local_agent',
 canReadTask:true,canClaim:true,canUpdateProgress:true,canSubmitManifest:true,canApprove:false,canPublish:false};
 const waiting={phase:'waiting',attemptId:'d'.repeat(32),scope:{mode:'assigned_agent',runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:3,...action,expiresAt:2000000000},socketPath:'/run/user/1000/pidailey/agent.sock',expiresIn:90,peer:null,decisionPending:false};
 const peer={...waiting,phase:'approvePeer',expiresIn:30,peer:{pid:12,executable:'/usr/bin/agent',parentPid:23,parentExecutable:'/usr/bin/client'}};
 const calls=[],realNow=Date.now;let offset=0;Date.now=()=>realNow()+offset;
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_agent_mcp_prepare'){assert.deepEqual(args,{request:target});pair={phase:'confirmScope',selection:prepared};return prepared;}
   if(command==='native_agent_mcp_status'){assert.deepEqual(args,{});return pair;}
   if(command==='native_agent_mcp_confirm'){assert.deepEqual(args,{request:{confirmationId:prepared.confirmationId,approve:true}});pair=waiting;return waiting;}
   if(command==='native_agent_mcp_decide'){assert.deepEqual(args,{request:{attemptId:waiting.attemptId,approve:true}});pair={...waiting,phase:'active',expiresIn:800};return pair;}
   if(command==='native_agent_mcp_cancel'){pair={phase:'ended'};return pair;}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?agent-pair-explicit');await turn();
   assert.equal(ids['agent-mcp-open'].hidden,false);
   await ids['run-list'].querySelectorAll('button')[0].emit('click');await turn();
   assert.equal(ids['agent-pair-approve'].textContent,'Confirm scope');assert.equal(ids['agent-pair-command'].value,'');
   assert.equal(calls.some(([c])=>c==='native_agent_mcp_confirm'),false);
   await ids['agent-pair-approve'].emit('click');await turn();
   assert.match(ids['agent-pair-command'].value,/^pidailey-local-agent-mcp --socket /);
   assert.equal(ids['agent-pair-approve'].hidden,true);
   pair=peer;
   await ids['agent-pair-refresh'].emit('click');await turn();
   assert.equal(ids['agent-pair-command'].value,'');assert.equal(ids['agent-pair-approve'].textContent,'Approve connection');
   assert.match(ids['agent-pair-parent'].textContent,/\/usr\/bin\/client/);
   assert.equal(calls.some(([c])=>c==='native_agent_mcp_decide'),false);
   await ids['agent-pair-approve'].emit('click');await turn();assert.match(ids['agent-pair-status'].textContent,/Connected/);
   const count=calls.length;offset+=5000;await new Promise(res=>setTimeout(res,1100));assert.equal(calls.length,count);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();assert.equal(ids['agent-pair-dialog'].open,false);assert.equal(ids['agent-pair-command'].value,'');
   await ids['agent-pair-approve'].emit('click');await turn();assert.equal(calls.length,count);
   doc.visibilityState='visible';await ids['agent-mcp-open'].emit('click');await turn();
   assert.match(ids['agent-pair-status'].textContent,/Connected/);await ids['agent-pair-cancel'].emit('click');await turn();
   assert.match(ids['agent-pair-status'].textContent,/No active/);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();Date.now=realNow;delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('generic Server framework is opt-in native capability, selected visible read-only list with exact flat command',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={...base,localAvailable:false};const calls=[];let release;
 const list=pipeline=>({schema:1,mode:'server',pipeline,runs:[{run_id:pipeline+'-first',title:'UNTRUSTED_TITLE',can_delete:true}],freshness:{observed_at:'2026-12-31T05:00:00Z',stale:false},detail_available:false});
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_runs')return {schema:1,mode:'server',pipeline:'video',runs:[],freshness:{observed_at:null,stale:true}};
   if(command==='native_server_framework_runs'){
      assert.deepEqual(Object.keys(args),['pipeline']);
      if(args.pipeline==='projects')return new Promise(res=>{release=res;});
      return list(args.pipeline);
   }
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?generic-server');await turn();
   const select=id=>ids.frameworks.children.find(x=>x.dataset.framework===id).emit('click');
   await select('research');assert.match(ids['workspace-notice'].textContent,/Local execution is not enabled/);
   assert.equal(calls.some(([name])=>name==='native_server_framework_runs'),false);
   await ids['mode-server'].emit('click');await turn();
   assert.match(ids['workspace-notice'].textContent,/Native server view is not enabled/);
   assert.equal(calls.some(([name])=>name==='native_server_framework_runs'),false);
   state={...state,serverFrameworkListAvailable:true};await ids.refresh.emit('click');await turn();
   assert.deepEqual(calls.at(-1),['native_server_framework_runs',{pipeline:'research'}]);
   assert.match(ids['run-list'].textContent,/research-first/);assert.doesNotMatch(ids['run-list'].textContent,/UNTRUSTED_TITLE|Revision|steps/);
   assert.match(ids['workspace-notice'].textContent,/Read-only list. Run details and server actions are not available/);
   assert.equal(ids['run-list'].querySelectorAll('button').length,0);assert.equal(ids['create-run'].disabled,true);
   // Switching pipeline or mode never merges a delayed result into another view.
   await select('projects');await turn();assert.equal(typeof release,'function');
   await select('software');await turn();assert.match(ids['run-list'].textContent,/software-first/);
   release(list('projects'));await turn();assert.doesNotMatch(ids['run-list'].textContent,/projects-first/);
   await ids['mode-local'].emit('click');assert.equal(ids['run-list'].textContent,'');
   const count=calls.filter(([name])=>name==='native_server_framework_runs').length;
   await ids.refresh.emit('click');await turn();assert.equal(calls.filter(([name])=>name==='native_server_framework_runs').length,count);
   await ids['mode-server'].emit('click');await turn();assert.match(ids['run-list'].textContent,/software-first/);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();assert.equal(ids['run-list'].textContent,'');
   const hiddenCount=calls.length;await ids.refresh.emit('click');await turn();assert.equal(calls.length,hiddenCount);
   doc.visibilityState='visible';await select('video');await turn();assert.equal(calls.at(-1)[0],'native_server_runs');
   assert.match(ids['workspace-notice'].textContent,/Stale server snapshot/);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('generic active denial and invalid pipeline response scrub prior private list and leave auth verification required',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const row={scope:'local_only',mode:'local',runId:'local-private',graph:'video-v8-topic',runType:'original',title:'Private run',status:'local_pending',runInstance:'one',revision:1,canDelete:false};
 const state={...base,serverFrameworkListAvailable:true,runs:[row]};let response='valid';const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_framework_runs'){
     if(response==='deny')throw Error('private backend detail');
     return {schema:1,mode:'server',pipeline:response==='valid'?args.pipeline:'other',runs:[{run_id:'private-server'}],freshness:{observed_at:'2026-12-31T05:00:00Z',stale:false},detail_available:false};
   }
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?generic-denials');await turn();
   const select=()=>ids.frameworks.children.find(x=>x.dataset.framework==='research').emit('click');
   await select();await ids['mode-server'].emit('click');await turn();assert.match(ids['run-list'].textContent,/private-server/);
   response='deny';await ids.refresh.emit('click');await turn();
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['run-list'].textContent,'');assert.equal(ids['account-name'].textContent,'');
   assert.doesNotMatch(ids['auth-detail'].textContent,/private backend detail/);
   await ids['auth-refresh'].emit('click');await turn();assert.equal(ids.workspace.hidden,false);assert.match(ids['run-list'].textContent,/Private run/);
   response='wrong';await select();await ids['mode-server'].emit('click');await turn();
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['run-list'].textContent,'');assert.equal(calls.filter(x=>x==='native_server_framework_runs').length,3);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('bundled rejected-stage retry is explicit, preserves exact identity and cannot retry stale or hidden attempt',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const action={stageId:'02-storyboard',expectedAttempt:2};
 const run={scope:'local_only',mode:'local',runId:'local-rejected',graph:'video-v8-topic',runType:'original',title:'Rejected stage',status:'local_pending',runInstance:'retry-instance',revision:5,canDelete:false,retryActions:[action]};
 let state={...base,retryAvailable:true,runs:[run]},fail=false;const calls=[];
 const target={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:5,...action,confirmed:true};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
    calls.push([command,structuredClone(args)]);
    if(command==='local_workspace_state')return structuredClone(state);
    if(command==='local_retry_rejected'){
      assert.deepEqual(args,{request:target});
      if(fail)throw Error('private worker error');
      state={...state,runs:[{...run,revision:6,retryActions:[]}]};
      return {scope:'local_only',mode:'local',runId:run.runId,graph:run.graph,runInstance:run.runInstance,stageId:action.stageId,attempt:3,revision:6,status:'assigned',artifactsRetained:true};
    }
    throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?retry-explicit');await turn();
   const open=()=>ids['run-list'].querySelectorAll('button')[0].emit('click');
   await open();assert.equal(ids['retry-dialog'].open,true);assert.match(ids['retry-attempt'].textContent,/attempt 2.*attempt 3/);
   assert.equal(ids['retry-submit'].disabled,true);await ids['retry-submit'].emit('click');
   assert.equal(calls.some(([name])=>name==='local_retry_rejected'),false);
   ids['retry-confirm'].checked=true;await ids['retry-confirm'].emit('change');assert.equal(ids['retry-submit'].disabled,false);
   await ids['retry-submit'].emit('click');assert.equal(ids['retry-dialog'].open,false);
   assert.match(ids['workspace-notice'].textContent,/Local attempt 3 confirmed. Previous evidence retained/);
   assert.equal(ids['run-list'].querySelectorAll('button').length,0);
   state={...base,retryAvailable:true,sessionGeneration:2,runs:[run]};await ids.refresh.emit('click');
   await open();ids['retry-confirm'].checked=true;await ids['retry-confirm'].emit('change');
   state={...state,runs:[{...run,revision:7}]};await ids.refresh.emit('click');
   assert.equal(ids['retry-dialog'].open,false);await ids['retry-submit'].emit('click');
   assert.equal(calls.filter(([name])=>name==='local_retry_rejected').length,1);
   state={...state,runs:[run]};await ids.refresh.emit('click');await open();
   ids['retry-confirm'].checked=true;doc.visibilityState='hidden';doc.listeners.visibilitychange();await ids['retry-submit'].emit('click');
   assert.equal(ids['retry-dialog'].open,false);assert.equal(ids['retry-context'].textContent,'');assert.equal(calls.filter(([name])=>name==='local_retry_rejected').length,1);
   doc.visibilityState='visible';await ids.refresh.emit('click');await open();
   fail=true;ids['retry-confirm'].checked=true;await ids['retry-confirm'].emit('change');await ids['retry-submit'].emit('click');
   assert.equal(ids['retry-dialog'].open,true);assert.match(ids['retry-error'].textContent,/could not be verified/);assert.doesNotMatch(ids['retry-error'].textContent,/private worker error/);
   await ids['retry-submit'].emit('click');assert.equal(calls.filter(([name])=>name==='local_retry_rejected').length,2);
   await ids['retry-cancel'].emit('click');state={...state,account:{...state.account,role:'Read only'}};await ids.refresh.emit('click');
   assert.equal(ids['run-list'].querySelectorAll('button').length,0);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('ordinary SDK icon remains read-only; explicit Local Full write button requests native consent only once',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={...base,cliWriteAvailable:true},release;const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);assert.deepEqual(args,{});
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_cli')return {opened:true,scope:'local_read'};
   if(command==='native_cli_write_request')return new Promise(res=>{release=res;});
   if(command==='native_server_runs')return {schema:1,mode:'server',pipeline:'video',runs:[],freshness:{observed_at:null,stale:true}};
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?sdk-write');await turn();
   assert.equal(ids['native-cli'].hidden,false);assert.equal(ids['native-cli-write'].hidden,false);
   await ids['native-cli'].emit('click');assert.equal(calls.some(([name])=>name==='native_cli_write_request'),false);
   assert.match(ids['workspace-notice'].textContent,/Read-only Local SDK/);
   // A click is merely a native permission request. The modal response, not
   // a renderer flag, controls whether a temporary write session exists.
   const pending=ids['native-cli-write'].emit('click');await turn();
   assert.match(ids['workspace-notice'].textContent,/native dialog/);
   await ids['native-cli-write'].emit('click');assert.equal(calls.filter(([name])=>name==='native_cli_write_request').length,1);
   release({opened:false,scope:'local_write',cancelled:true});await pending;await turn();
   assert.match(ids['workspace-notice'].textContent,/cancelled. No write session/);
   await ids['mode-server'].emit('click');await turn();assert.equal(ids['native-cli-write'].hidden,true);
   await ids['native-cli-write'].emit('click');assert.equal(calls.filter(([name])=>name==='native_cli_write_request').length,1);
   await ids['mode-local'].emit('click');await ids.frameworks.children.find(x=>x.dataset.framework==='research').emit('click');
   assert.equal(ids['native-cli-write'].hidden,true);
   await ids.frameworks.children.find(x=>x.dataset.framework==='video').emit('click');
   const allowed=ids['native-cli-write'].emit('click');await turn();
   state={...state,cliWriteAvailable:false};release({opened:true,scope:'local_write'});await allowed;await turn();
   assert.match(ids['workspace-notice'].textContent,/Temporary Local SDK write session opened/);
   assert.equal(ids['native-cli-write'].hidden,true);assert.equal(ids['native-cli'].hidden,false);
   state={...state,cliWriteAvailable:true,account:{...state.account,role:'Read only'}};await ids.refresh.emit('click');
   assert.equal(ids['native-cli-write'].hidden,true);await ids['native-cli-write'].emit('click');
   assert.equal(calls.filter(([name])=>name==='native_cli_write_request').length,2);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('write consent result arriving while hidden never causes hidden readback or stale success',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const state={...base,cliWriteAvailable:true};let release;const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_cli_write_request')return new Promise(res=>{release=res;});
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?sdk-write-hidden');await turn();
   const launch=ids['native-cli-write'].emit('click');await turn();assert.equal(typeof release,'function');
   doc.visibilityState='hidden';doc.listeners.visibilitychange();release({opened:true,scope:'local_write'});await launch;await turn();
   assert.deepEqual(calls,['local_workspace_state','native_cli_write_request']);
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['native-cli-write'].hidden,true);
   assert.equal(ids['workspace-notice'].textContent,'');
   await ids['native-cli-write'].emit('click');assert.equal(calls.length,2);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('Server Video creation has explicit public-safe prepare, exact reviewed intent and typed quote before single commit',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={...base,serverLifecycleAvailable:true},rows=[];const calls=[];
 const intent={action:'create',pipeline:'video',run:'new-video',format:'short',topic:'A public story',brief:'',direction:'original'};
 const reviewId='a'.repeat(21)+'A',head='b'.repeat(40),instance='c'.repeat(32),quote='Create video/new-video';
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_runs')return {schema:1,mode:'server',pipeline:'video',runs:rows,freshness:{observed_at:'2026-12-31T10:00:00Z',stale:false}};
   if(command==='native_server_lifecycle_prepare'){
     assert.deepEqual(args,{request:intent});return {schema:1,reviewId,review:{action:'create',pipeline:'video',run:'new-video',expected_head:head,expected_revision:0,creation_instance:null},intent,quote,expiresIn:120,executionAuthorized:false};
   }
   if(command==='native_server_lifecycle_confirm'){
     assert.deepEqual(args,{request:{reviewId,quote,confirmed:true,publicSafe:true}});
     rows=[{run_id:'new-video',graph:'short-v7',revision:1,steps:GRAPHS['short-v7'].map(s=>({id:s.id,state:'pending',agent:null}))}];
     return {schema:1,action:'create',pipeline:'video',run:'new-video',creation_instance:instance,revision:1,source_head:'d'.repeat(40),publication:'committed',execution_authorized:false,drive_pending:true};
   }
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?server-create');await turn();
   // Local create retains its path. Server create is enabled only on fresh selected list.
   await ids['mode-server'].emit('click');await turn();assert.equal(ids['create-run'].disabled,false);
   await ids['create-run'].emit('click');assert.equal(ids['server-lifecycle-dialog'].open,true);assert.equal(ids['create-dialog'].open,false);
   ids['server-run-id'].value='new-video';ids['server-topic'].value='A public story';await ids['server-topic'].emit('input');
   await ids['server-lifecycle-prepare'].emit('click');assert.equal(calls.some(([n])=>n==='native_server_lifecycle_prepare'),false);
   ids['server-input-safe'].checked=true;await ids['server-input-safe'].emit('change');await ids['server-lifecycle-prepare'].emit('click');
   assert.equal(ids['server-lifecycle-review'].hidden,false);assert.equal(ids['server-quote'].textContent,quote);assert.match(ids['server-reviewed-fields'].textContent,/A public story/);
   assert.equal(ids['server-review-head'].textContent,head);assert.equal(ids['server-lifecycle-confirm'].disabled,true);
   ids['server-confirm-check'].checked=true;ids['server-confirm-quote'].value=quote+' ';await ids['server-lifecycle-confirm'].emit('click');
   assert.equal(calls.some(([n])=>n==='native_server_lifecycle_confirm'),false);
   ids['server-confirm-quote'].value=quote;await ids['server-confirm-quote'].emit('input');assert.equal(ids['server-lifecycle-confirm'].disabled,false);
   await ids['server-lifecycle-confirm'].emit('click');assert.equal(ids['server-lifecycle-dialog'].open,false);assert.match(ids['run-list'].textContent,/new-video/);
   assert.match(ids['workspace-notice'].textContent,/Server run created. Storage setup pending. No agent dispatched/);
   assert.equal(calls.filter(([n])=>n==='native_server_lifecycle_confirm').length,1);assert.equal(ids['server-quote'].textContent,'');
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('generic Server deletion is only eligibility check until native creator review; denial and exact typed cancel never commit',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={...base,serverFrameworkListAvailable:true,serverLifecycleAvailable:true},rows=[{run_id:'research-one'}],deny=true;const calls=[];
 const intent={action:'delete',pipeline:'research',run:'research-one'},quote='Delete research/research-one',reviewId='d'.repeat(21)+'A',head='a'.repeat(40),instance='c'.repeat(32);
 const reviewed={schema:1,reviewId,review:{action:'delete',pipeline:'research',run:'research-one',expected_head:head,expected_revision:4,creation_instance:instance},intent,quote,expiresIn:120,executionAuthorized:false};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_framework_runs')return {schema:1,mode:'server',pipeline:'research',runs:rows,freshness:{observed_at:'2026-12-31T10:00:00Z',stale:false},detail_available:false};
   if(command==='native_server_lifecycle_prepare'){assert.deepEqual(args,{request:intent});if(deny)throw Error('private creator evidence');return reviewed;}
   if(command==='native_server_lifecycle_cancel'){assert.deepEqual(args,{reviewId});return {cancelled:true};}
   if(command==='native_server_lifecycle_confirm'){assert.deepEqual(args,{request:{reviewId,quote,confirmed:true,publicSafe:true}});rows=[];return {schema:1,action:'delete',pipeline:'research',run:'research-one',creation_instance:instance,revision:4,source_head:'e'.repeat(40),publication:'committed',execution_authorized:false,drive_pending:true};}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?server-delete');await turn();
   await ids.frameworks.children.find(x=>x.dataset.framework==='research').emit('click');await ids['mode-server'].emit('click');await turn();
   const reviewButton=()=>ids['run-list'].querySelectorAll('button')[0];
   assert.equal(reviewButton().textContent,'Review deletion');await reviewButton().emit('click');
   assert.equal(ids['server-lifecycle-confirm'].hidden,true);assert.match(ids['server-lifecycle-status'].textContent,/eligibility could not be verified/);
   assert.doesNotMatch(ids['server-lifecycle-status'].textContent,/private creator evidence/);
   await ids['server-lifecycle-confirm'].emit('click');assert.equal(calls.some(([n])=>n==='native_server_lifecycle_confirm'),false);
   await ids['server-lifecycle-cancel'].emit('click');deny=false;
   await reviewButton().emit('click');
   assert.match(ids['server-lifecycle-status'].textContent,/creator eligibility.*verified/);assert.equal(ids['server-review-instance'].textContent,instance);
   await ids['server-lifecycle-cancel'].emit('click');await turn();assert.equal(calls.filter(([n])=>n==='native_server_lifecycle_cancel').length,1);
   assert.equal(calls.some(([n])=>n==='native_server_lifecycle_confirm'),false);
   await reviewButton().emit('click');ids['server-confirm-check'].checked=true;ids['server-confirm-quote'].value=quote;
   await ids['server-lifecycle-confirm'].emit('click');
   assert.equal(ids['server-lifecycle-dialog'].open,false);assert.match(ids['workspace-notice'].textContent,/Server run deleted. Managed storage cleanup pending/);
   assert.equal(ids['run-list'].querySelectorAll('button').length,0);assert.equal(calls.filter(([n])=>n==='native_server_lifecycle_confirm').length,1);
   state={...state,account:{...state.account,role:'Read only'}};rows=[{run_id:'research-one'}];await ids.refresh.emit('click');await turn();
   // Role generation changes reset mode; re-select Server with read-only capability.
   await ids.frameworks.children.find(x=>x.dataset.framework==='research').emit('click');await ids['mode-server'].emit('click');await turn();
   assert.equal(ids['create-run'].disabled,true);assert.equal(ids['run-list'].querySelectorAll('button').length,0);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('generic Server creation sends exact pinned inputs and never retries unconfirmed commit outcome',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const state={...base,serverFrameworkListAvailable:true,serverLifecycleAvailable:true,localAvailable:false};let rows=[];const calls=[];
 const intent={action:'create',pipeline:'e-commerce',run:'public-store',objective:'Public objective',inputs:{brief:'Public brief',constraints:'Public constraints','shopify-store':'store.example'}};
 const quote='Create e-commerce/public-store',reviewId='e'.repeat(21)+'A';
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_framework_runs')return {schema:1,mode:'server',pipeline:'e-commerce',runs:rows,freshness:{observed_at:'2026-12-31T10:00:00Z',stale:false},detail_available:false};
   if(command==='native_server_lifecycle_prepare'){assert.deepEqual(args,{request:intent});return {schema:1,reviewId,review:{action:'create',pipeline:'e-commerce',run:'public-store',expected_head:'a'.repeat(40),expected_revision:0,creation_instance:null},intent,quote,expiresIn:120,executionAuthorized:false};}
   if(command==='native_server_lifecycle_confirm'){rows=[{run_id:'public-store'}];throw Error('uncertain provider result');}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?generic-server-create');await turn();
   await ids.frameworks.children.find(x=>x.dataset.framework==='e-commerce').emit('click');await ids['mode-server'].emit('click');await turn();
   await ids['create-run'].emit('click');assert.equal(ids['server-video-fields'].hidden,true);
   ids['server-run-id'].value='public-store';
   for(const wrapper of ids['server-generic-fields'].children){const input=wrapper.children[1];const values={'server-generic-objective':'Public objective','server-generic-brief':'Public brief','server-generic-constraints':'Public constraints','server-generic-shopify-store':'store.example'};input.value=values[input.id];await input.emit('input');}
   ids['server-input-safe'].checked=true;await ids['server-input-safe'].emit('change');await ids['server-lifecycle-prepare'].emit('click');
   assert.match(ids['server-reviewed-fields'].textContent,/store.example/);
   ids['server-confirm-check'].checked=true;ids['server-confirm-quote'].value=quote;await ids['server-lifecycle-confirm'].emit('click');
   assert.equal(ids['server-lifecycle-dialog'].open,false);assert.match(ids['run-list'].textContent,/public-store/);
   assert.match(ids['workspace-notice'].textContent,/could not be verified/);assert.doesNotMatch(ids['workspace-notice'].textContent,/Server run created/);
   assert.equal(ids['create-run'].disabled,true);await ids['create-run'].emit('click');await ids['server-lifecycle-confirm'].emit('click');
   assert.equal(calls.filter(([n])=>n==='native_server_lifecycle_confirm').length,1);
   await ids.refresh.emit('click');await turn();assert.equal(ids['create-run'].disabled,false);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('late native delete review after hidden view is scrubbed and cannot be confirmed or cancelled in background',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const state={...base,serverFrameworkListAvailable:true,serverLifecycleAvailable:true};let release;const calls=[];
 const intent={action:'delete',pipeline:'research',run:'selected-run'};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_server_framework_runs')return {schema:1,mode:'server',pipeline:'research',runs:[{run_id:'selected-run'}],freshness:{observed_at:'2026-12-31T10:00:00Z',stale:false},detail_available:false};
   if(command==='native_server_lifecycle_prepare')return new Promise(res=>{release=res;});
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?server-lifecycle-hidden');await turn();
   await ids.frameworks.children.find(x=>x.dataset.framework==='research').emit('click');await ids['mode-server'].emit('click');await turn();
   const pending=ids['run-list'].querySelectorAll('button')[0].emit('click');await turn();assert.equal(typeof release,'function');
   doc.visibilityState='hidden';doc.listeners.visibilitychange();
   release({schema:1,reviewId:'a'.repeat(21)+'A',review:{...intent,expected_head:'b'.repeat(40),expected_revision:4,creation_instance:'c'.repeat(32)},intent,quote:'Delete research/selected-run',expiresIn:120,executionAuthorized:false});await pending;await turn();
   assert.equal(ids['server-lifecycle-dialog'].open,false);assert.equal(ids['server-quote'].textContent,'');assert.equal(ids['server-review-instance'].textContent,'');
   await ids['server-lifecycle-confirm'].emit('click');await ids['server-lifecycle-cancel'].emit('click');await turn();
   assert.equal(calls.filter(n=>n==='native_server_lifecycle_confirm'||n==='native_server_lifecycle_cancel').length,0);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('Windows read-only MCP uses exact native verified transport and two explicit steps, copyable JSON only',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let state={...base,mcpTransport:'windows_pipe',mcpAvailable:false},pair={phase:'ended'};const calls=[];
 const pipeName=String.raw`\\.\pipe\Pidailey.MCP.`+'a'.repeat(32);
 const waiting={phase:'waiting',attemptId:'windows-read-pair',platform:'windows',transport:'windows_pipe',pipeName,expiresIn:90};
 const peer={...waiting,phase:'approve',expiresIn:30,peer:{pid:321,executable:String.raw`C:\Program Files\Client\agent.exe`,parentPid:123,parentExecutable:String.raw`C:\Program Files\Client\host.exe`}};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_mcp_status')return pair;
   if(command==='native_mcp_start'){pair=waiting;return pair;}
   if(command==='native_mcp_decide'){assert.deepEqual(args,{request:{attemptId:waiting.attemptId,approve:true}});pair={...waiting,phase:'active',expiresIn:1};return pair;}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?windows-mcp-read');await turn();
   assert.equal(ids['mcp-open'].hidden,true);await ids['mcp-open'].emit('click');assert.equal(calls.length,1);
   state={...state,mcpAvailable:true};await ids.refresh.emit('click');await turn();assert.equal(ids['mcp-open'].hidden,false);
   await ids['mcp-open'].emit('click');await turn();assert.match(ids['mcp-transport-description'].textContent,/Windows · Local named pipe/);
   assert.equal(ids['mcp-start'].hidden,false);assert.equal(calls.some(([name])=>name==='native_mcp_start'),false);
   await ids['mcp-start'].emit('click');await turn();assert.equal(ids['mcp-command-label'].textContent,'MCP client configuration');
   assert.deepEqual(JSON.parse(ids['mcp-command'].value),{command:'pidailey-local-mcp',args:['--pipe',pipeName]});
   assert.equal(ids['mcp-approve'].hidden,true);
   pair=peer;await ids['mcp-refresh'].emit('click');await turn();
   assert.equal(ids['mcp-command'].value,'');assert.equal(ids['mcp-command-panel'].hidden,true);assert.match(ids['mcp-parent-executable'].textContent,/host.exe/);
   assert.equal(calls.some(([name])=>name==='native_mcp_decide'),false);
   await ids['mcp-approve'].emit('click');await turn();
   assert.match(ids['mcp-status'].textContent,/Connected/);assert.equal(ids['mcp-command'].value,'');
   const beforeExpiry=calls.length;const expiryWait=Date.now()+5000;while(!/expired/.test(ids['mcp-status'].textContent)&&Date.now()<expiryWait){await new Promise(resolve=>setTimeout(resolve,50));}
   assert.equal(calls.length,beforeExpiry);assert.match(ids['mcp-status'].textContent,/expired/);
   // A same-account transport change is a new native capability boundary.
   state={...state,mcpTransport:'unix_socket'};await ids.refresh.emit('click');await turn();
   assert.equal(ids['mcp-dialog'].open,false);assert.equal(ids['mcp-peer-executable'].textContent,'');assert.equal(ids['mcp-command'].value,'');
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('Windows assigned-agent handshake displays named pipe JSON only after explicit scope confirmation and peer approval',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const action={stageId:'01-research',agentId:'gemini',attempt:1};
 const run={scope:'local_only',mode:'local',runId:'local-win-agent',graph:'video-v8-topic',runType:'original',title:'Assigned task',status:'local_pending',runInstance:'win-instance',revision:1,canDelete:false,agentActions:[action]};
 const state={...base,agentMcpAvailable:true,mcpTransport:'windows_pipe',runs:[run]};let pair={phase:'ended'};const calls=[];
 const prepared={confirmationId:'b'.repeat(32),expiresIn:60,runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:1,...action,scope:'assigned_local_agent',
   canReadTask:true,canClaim:true,canUpdateProgress:true,canSubmitManifest:true,canApprove:false,canPublish:false};
 const pipeName=String.raw`\\.\pipe\Pidailey.MCP.`+'c'.repeat(32);
 const waiting={phase:'waiting',attemptId:'d'.repeat(32),platform:'windows',transport:'windows_pipe',scope:{mode:'assigned_agent',runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:1,...action,expiresAt:2000000000},pipeName,expiresIn:90};
 const peer={...waiting,phase:'approvePeer',expiresIn:30,peer:{pid:222,executable:String.raw`C:\Agent\agent.exe`,parentPid:123,parentExecutable:String.raw`C:\Agent\host.exe`}};
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push([command,structuredClone(args)]);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_agent_mcp_prepare'){assert.deepEqual(args,{request:{runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:1,...action}});pair={phase:'confirmScope',selection:prepared};return prepared;}
   if(command==='native_agent_mcp_status')return pair;
   if(command==='native_agent_mcp_confirm'){assert.deepEqual(args,{request:{confirmationId:prepared.confirmationId,approve:true}});pair=waiting;return pair;}
   if(command==='native_agent_mcp_decide'){assert.deepEqual(args,{request:{attemptId:waiting.attemptId,approve:true}});pair={...waiting,phase:'active',expiresIn:800};return pair;}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?windows-mcp-agent');await turn();
   assert.equal(ids['agent-mcp-open'].hidden,false);
   await ids['run-list'].querySelectorAll('button')[0].emit('click');await turn();
   assert.match(ids['agent-transport-description'].textContent,/Windows · Local named pipe/);
   assert.equal(ids['agent-pair-approve'].textContent,'Confirm scope');assert.equal(ids['agent-pair-command'].value,'');
   assert.equal(calls.some(([name])=>name==='native_agent_mcp_confirm'),false);
   await ids['agent-pair-approve'].emit('click');await turn();
   assert.deepEqual(JSON.parse(ids['agent-pair-command'].value),{command:'pidailey-local-agent-mcp',args:['--pipe',pipeName]});
   pair={...peer,transport:'unix_socket'};await ids['agent-pair-refresh'].emit('click');await turn();
   assert.equal(ids['agent-pair-command'].value,'');assert.equal(ids['agent-pair-approve'].hidden,true);assert.match(ids['agent-pair-error'].textContent,/could not be verified/);
   await ids['agent-pair-approve'].emit('click');assert.equal(calls.some(([name])=>name==='native_agent_mcp_decide'),false);
   pair=peer;await ids['agent-pair-refresh'].emit('click');await turn();
   assert.equal(ids['agent-pair-command'].value,'');assert.equal(ids['agent-pair-approve'].textContent,'Approve connection');assert.match(ids['agent-pair-parent'].textContent,/host.exe/);
   await ids['agent-pair-approve'].emit('click');await turn();assert.match(ids['agent-pair-status'].textContent,/Connected/);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();assert.equal(ids['agent-pair-dialog'].open,false);assert.equal(ids['agent-pair-command'].value,'');
   const count=calls.length;await ids['agent-pair-approve'].emit('click');await turn();assert.equal(calls.length,count);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
test('hidden Windows read-only pending pipe display is scrubbed and no native background status call follows',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const state={...base,mcpTransport:'windows_pipe',mcpAvailable:true};const calls=[];
 const pipeName=String.raw`\\.\pipe\Pidailey.MCP.`+'f'.repeat(32);
 globalThis.__TAURI_INTERNALS__={async invoke(command,args){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(state);
   if(command==='native_mcp_status')return {phase:'ended'};
   if(command==='native_mcp_start')return {phase:'waiting',attemptId:'one',platform:'windows',transport:'windows_pipe',pipeName,expiresIn:90};
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?windows-mcp-hidden');await turn();
   await ids['mcp-open'].emit('click');await turn();await ids['mcp-start'].emit('click');await turn();
   assert.deepEqual(JSON.parse(ids['mcp-command'].value).args,['--pipe',pipeName]);
   doc.visibilityState='hidden';doc.listeners.visibilitychange();const count=calls.length;
   assert.equal(ids['mcp-dialog'].open,false);assert.equal(ids['mcp-command'].value,'');
   await ids['mcp-refresh'].emit('click');await ids['mcp-approve'].emit('click');await turn();assert.equal(calls.length,count);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});

test('fresh hidden-start signed-out reply does not block sign-in on foreground',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let release,reads=0;const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command){
  calls.push(command);
  if(command==='local_workspace_state'){
    reads++;if(reads===1)return new Promise(resolve=>{release=resolve;});
    return {authenticated:false,authPending:false,sessionRecoveryPending:false};
  }
  throw Error('unexpected command');
 }};
 try{
  await import('../frontend/workflow-local.mjs?auth-hidden-signedout-regression');await turn();
  assert.equal(typeof release,'function');
  doc.visibilityState='hidden';doc.listeners.visibilitychange?.();
  release({authenticated:false,authPending:false,sessionRecoveryPending:false});await turn();
  doc.visibilityState='visible';doc.listeners.visibilitychange?.();await turn();await turn();
  assert.equal(reads,2);assert.equal(ids.workspace.hidden,true);
  assert.equal(ids['sign-in'].hidden,false);assert.equal(ids['auth-sign-out'].hidden,true);
  assert.match(ids['auth-heading'].textContent,/Sign in to Pidailey/);
  assert.deepEqual(calls,['local_workspace_state','local_workspace_state']);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});

test('retained unverified native session offers only recovery or sign-out, then explicit authoritative logout permits login',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let raw={authenticated:false,sessionRecoveryPending:true};const calls=[];
 globalThis.__TAURI_INTERNALS__={async invoke(command){
   calls.push(command);
   if(command==='local_workspace_state')return structuredClone(raw);
   if(command==='native_logout'){raw={authenticated:false,sessionRecoveryPending:false};return {};}
   throw Error(command);
 }};
 try{
   await import('../frontend/workflow-local.mjs?native-recovery-guard');await turn();
   assert.equal(ids.workspace.hidden,true);assert.equal(ids['sign-in'].hidden,true);
   assert.equal(ids['auth-sign-out'].hidden,false);assert.match(ids['auth-heading'].textContent,/Verify/);
   await ids['auth-refresh'].emit('click');await turn();
   assert.equal(ids['sign-in'].hidden,true);
   await ids['auth-sign-out'].emit('click');await turn();
   assert.equal(ids['sign-in'].hidden,false);assert.equal(ids['auth-sign-out'].hidden,true);
   assert.equal(calls.filter(x=>x==='native_logout').length,1);
 }finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});

test('Settings opens from the visible signed-out and signed-in workspace without supplying account authority',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 const calls=[];globalThis.__TAURI_INTERNALS__={async invoke(command,args){calls.push([command,args]);if(command==='local_workspace_state')return {authenticated:false,authPending:false};if(command==='native_settings')return {requested:true};throw Error(command);}};
 try{await import('../frontend/workflow-local.mjs?settings-entry');await turn();await ids['auth-settings'].emit('click');assert.deepEqual(calls.at(-1),['native_settings',{}]);doc.visibilityState='hidden';doc.listeners.visibilitychange?.();const count=calls.length;await ids['workspace-settings'].emit('click');assert.equal(calls.length,count);}finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});

test('native pairing rejection remains visible rather than silently resetting to generic sign-in',async()=>{
 const {doc,ids}=createDocument();doc.visibilityState='visible';globalThis.document=doc;
 let reply={authenticated:false,authPending:false,sessionRecoveryPending:false,authFailure:'The sign-in response is invalid. Start again.'};
 globalThis.__TAURI_INTERNALS__={async invoke(command){if(command==='local_workspace_state')return structuredClone(reply);throw Error(command);}};
 try{await import('../frontend/workflow-local.mjs?visible-auth-failure');await turn();assert.equal(ids['auth-detail'].textContent,'The sign-in response is invalid. Start again.');assert.equal(ids.workspace.hidden,true);assert.equal(ids['sign-in'].hidden,false);reply={...reply,authFailure:'untrusted secret-shaped text'};await ids['auth-refresh'].emit('click');await turn();assert.match(ids['auth-detail'].textContent,/Authenticate securely/);assert.doesNotMatch(ids['auth-detail'].textContent,/untrusted/);}finally{doc.visibilityState='hidden';doc.listeners.visibilitychange?.();delete globalThis.__TAURI_INTERNALS__;delete globalThis.document;}
});
