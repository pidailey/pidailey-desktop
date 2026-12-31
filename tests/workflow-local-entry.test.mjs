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
   const beforeExpiry=calls.length;await new Promise(resolve=>setTimeout(resolve,1100));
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
