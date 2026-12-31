import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {
 CATALOG,GRAPHS,DEFINITION_SHA256,graphFor,isYouTubeReference,buildCreateRequest,
 buildDeleteRequest,normalizeState,normalizeServerRuns,normalizeMcpState,buildMcpDecision,pendingPairing,createTransport
} from '../frontend/workflow-local-model.mjs';
const agentMap=graph=>Object.fromEntries(GRAPHS[graph].map(s=>[s.id,s.suggestedAgent]));
const original={format:'video',runType:'original',runId:'local-new',topic:'Original local topic',referenceUrl:'',agents:agentMap('video-v8-topic')};
const ref={format:'short',runType:'reference',runId:'local-short',topic:'',referenceUrl:'https://youtu.be/ABCDEFGHIJK',agents:agentMap('short-v7')};
const run={scope:'local_only',mode:'local',runId:'local-new',graph:'video-v8-topic',runType:'original',title:'My title',status:'local_pending',runInstance:'8f917c92-b6d8-4abc-b10c-a4384ab4434a',revision:1,canDelete:true};
const signed={authenticated:true,workspaceAccess:true,account:{displayName:'Alice',role:'Full access',status:'approved'},sessionGeneration:7,freshForSeconds:60,localAvailable:true,canCreate:true,serverStatus:'online',runs:[run]};
test('exact pinned graph stage IDs and complete catalog, only Video enables native local run intake',()=>{
 assert.equal(DEFINITION_SHA256['workflow.json'],'12ef31b75d5d58410d82b4f56102d4a9f6b19e650e35bf00917fef4960d95d09');
 assert.equal(DEFINITION_SHA256['catalog.json'],'a5e62a0d5e77e1e24613d34bf82693050478af23d6293d6d828abd11dca158a3');
 assert.equal(CATALOG.length,16);assert.deepEqual(CATALOG.filter(x=>x.available).map(x=>x.id),['video']);
 assert.deepEqual(Object.fromEntries(Object.entries(GRAPHS).map(([k,v])=>[k,v.map(x=>x.id)])),{
 'short-v7':['01-reference','02-voiceover','03-production','04-upload'],
 'video-v8-topic':['01-research','02-storyboard','03-voiceover','04-assembly','05-render','06-upload'],
 'video-v8-reference':['01-reference','02-voiceover','03-production','04-upload'],
 'clip-v9':['01-autoclip','02-upload']});
});
test('create sends exactly native request fields, explicit graph, type and assignments',()=>{
 const a=buildCreateRequest(original);assert.equal(a.ok,true);
 assert.deepEqual(a.request,{runId:'local-new',graph:'video-v8-topic',title:'Original local topic',runType:'original',agents:original.agents,topic:'Original local topic',referenceUrl:null});
 const b=buildCreateRequest(ref);assert.equal(b.ok,true);
 assert.equal(b.request.referenceUrl,ref.referenceUrl);assert.equal(b.request.topic,null);
 assert.equal(b.request.runType,'reference');
});
test('unsupported graph, absent topic, invalid IDs, wrong or extra stages all fail closed',()=>{
 for(const input of [{...original,format:'software'},{...original,topic:''},{...original,runId:'server-id'},{...original,runId:'local-../escape'},{...original,agents:{...original.agents,extra:'claude'}},{...original,agents:{}},{...original,agents:{...original.agents,'06-upload':'unknown'}}])assert.equal(buildCreateRequest(input).ok,false);
});
test('final reviewer independence and fixed clip capability are respected',()=>{
 const invalid={...original,agents:{...original.agents,'06-upload':'chatgpt'}};
 assert.equal(buildCreateRequest(invalid).ok,false);
 const clip={...ref,format:'clip',agents:agentMap('clip-v9')};
 assert.equal(buildCreateRequest(clip).ok,true);
 assert.equal(buildCreateRequest({...clip,agents:{...clip.agents,'01-autoclip':'chatgpt'}}).ok,false);
});
test('YouTube URL parsing does not accept credentials, other origins or ambiguous IDs',()=>{
 for(const url of ['https://www.youtube.com/watch?v=ABCDEFGHIJK','https://youtu.be/ABCDEFGHIJK','https://www.youtube.com/shorts/ABCDEFGHIJK'])assert.equal(isYouTubeReference(url),true,url);
 for(const url of ['http://youtu.be/ABCDEFGHIJK','https://youtube.com.example.org/watch?v=ABCDEFGHIJK','https://user:secret@youtube.com/watch?v=ABCDEFGHIJK','https://youtube.com:9443/watch?v=ABCDEFGHIJK','https://youtube.com/watch?v=ABCDEFGHIJK&v=KJIHGFEDCBA','https://youtu.be/not-an-id','javascript:alert(1)'])assert.equal(isYouTubeReference(url),false,url);
});
test('signed out, disconnected, stale and malformed account states drop run data',()=>{
 for(const input of [null,{authenticated:false,runs:[run]},{authenticated:true,runs:[run]},{...signed,sessionGeneration:null}]){
 const state=normalizeState(input);assert.equal(state.authenticated,false);assert.deepEqual(state.runs,[]);}
 const duplicate=normalizeState({...signed,runs:[run,{...run}]});assert.equal(duplicate.authenticated,true);assert.equal(duplicate.localAvailable,false);assert.deepEqual(duplicate.runs,[]);
 const disabled=normalizeState({...signed,localAvailable:false});
 assert.equal(disabled.authenticated,true);assert.equal(disabled.localAvailable,false);assert.equal(disabled.canCreate,false);assert.deepEqual(disabled.runs,[]);
});
test('only exact native booleans authorize create/delete controls and stale delete IDs are withheld',()=>{
 const a=normalizeState(signed);assert.equal(a.canCreate,true);assert.equal(a.sessionGeneration,7);
 assert.deepEqual(buildDeleteRequest(a.runs[0]),{runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:1});
 for(const altered of [{...run,canDelete:false},{...run,runInstance:null},{...run,revision:'1'},{...run,revision:-1},{...run,revision:0}]){
 const b=normalizeState({...signed,runs:[altered]});assert.equal(b.runs[0]?.canDelete??false,false);assert.equal(buildDeleteRequest(b.runs[0]),null);}
 assert.equal(normalizeState({...signed,canCreate:'true'}).canCreate,false);
});
test('pairing code is display-only, bounded, and cleared on successful login',()=>{
 assert.deepEqual(pendingPairing({pairingCode:'ABCD-1234',expiresIn:300}),{code:'ABCD-1234',expiresIn:300});
 for(const x of [{pairingCode:'<img>',expiresIn:60},{pairingCode:'abcd',expiresIn:601},{pairingCode:'abcd',expiresIn:-1},{pairingCode:'abcd',expiresIn:'60'}])assert.equal(pendingPairing(x),null);
 assert.equal(normalizeState({...signed,authPending:true,pairingCode:'ABCD-1234',expiresIn:300}).pairing,null);
});
test('only the eleven fixed scoped native operations are called; no request body on auth/state',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return 'ok';}});
 assert.equal(await transport.call('local_workspace_state'), 'ok');
 await transport.call('native_login',{ignored:'secret'});await transport.call('local_create_run',{runId:'local-foo'});await transport.call('native_cli',{ignored:'secret'});await transport.call('native_server_runs',{ignored:'secret'});await transport.call('native_mcp_start',{ignored:'secret'});await transport.call('native_mcp_decide',{attemptId:'a1',approve:false});await transport.call('native_mcp_status');await transport.call('native_mcp_cancel');
 assert.deepEqual(calls,[['local_workspace_state',{}],['native_login',{}],['local_create_run',{request:{runId:'local-foo'}}],['native_cli',{}],['native_server_runs',{}],['native_mcp_start',{}],['native_mcp_decide',{request:{attemptId:'a1',approve:false}}],['native_mcp_status',{}],['native_mcp_cancel',{}]]);
 await assert.rejects(()=>transport.call('shell_open',{url:'https://example.com'}));await assert.rejects(()=>transport.call('native_login'+'x'));await assert.rejects(()=>createTransport(undefined).call('local_workspace_state'));
 assert.equal(calls.length,9);
});
test('bundled page ships external self scripts and no web login forms/remote URLs',()=>{
 const html=readFileSync(new URL('../frontend/workflow-local.html',import.meta.url),'utf8');
 assert.match(html,/script type="module" src="workflow-local.mjs"/);assert.doesNotMatch(html,/\b(?:src|href)="https?:\/\//);assert.doesNotMatch(html,/type="password"|localStorage|sessionStorage/);
 const js=readFileSync(new URL('../frontend/workflow-local.mjs',import.meta.url),'utf8');
 assert.doesNotMatch(js,/\.innerHTML\b|\bfetch\(|\bXMLHttpRequest\b|document\.cookie|localStorage|sessionStorage|window\.open\(/);
 assert.match(js,/state\.authPending/);assert.match(js,/document\.visibilityState/);
});
test('Short V7 preserves immutable Original vs Reference despite shared graph',()=>{
 const a=buildCreateRequest({...ref,runType:'original',topic:'Short topic',referenceUrl:''});
 assert.equal(a.ok,true);assert.equal(a.request.graph,'short-v7');assert.equal(a.request.runType,'original');assert.equal(a.request.topic,'Short topic');
 assert.equal(graphFor('clip','original'),null);
});
test('read-only server projection accepts exact trusted shape and never exposes arbitrary fields',()=>{
 const steps=GRAPHS['short-v7'].map((s,i)=>({id:s.id,agent:'ChatGPT',state:i===0?'done':'pending',ignoredSecret:'not returned'}));
 const serverRuns={schema:1,mode:'server',pipeline:'video',runs:[{run_id:'server_01',graph:'short-v7',revision:2,steps,canDelete:true}],freshness:{observed_at:'2026-12-31T05:01:10Z',stale:true}};
 const normalized=normalizeServerRuns(serverRuns);
 assert.equal(normalized.runs[0].runId,'server_01');
 assert.equal(normalized.freshness.stale,true);
 assert.equal(normalized.runs[0].canDelete,undefined);
 assert.equal(normalized.runs[0].steps[0].ignoredSecret,undefined);
 assert.equal(normalizeServerRuns({...serverRuns,mode:'local'}),null);
 assert.equal(normalizeServerRuns({...serverRuns,runs:[{...serverRuns.runs[0],steps:[...steps].reverse()}]}),null);
 assert.equal(normalizeState({authenticated:false,serverRuns}).serverRuns,null);assert.equal(normalizeState({...signed,serverRuns}).serverRuns,null);
});
test('native verified pending/no-access gate keeps account revocation usable but no workspace data',()=>{
 for(const status of ['pending','approved']){
  const x=normalizeState({...signed,workspaceAccess:false,account:{displayName:'Alice',role:'No access',status},canCreate:true,cliAvailable:true,runs:[run]});
  assert.equal(x.authenticated,true);assert.equal(x.workspaceAccess,false);assert.equal(x.canCreate,false);assert.equal(x.cliAvailable,false);assert.deepEqual(x.runs,[]);
 }
 const read=normalizeState({...signed,account:{...signed.account,role:'Read only'}});
 assert.equal(read.workspaceAccess,true);assert.equal(read.canCreate,false);assert.equal(read.runs[0].canDelete,false);
 const long='a'.repeat(200)+'@example.test';assert.equal(normalizeState({...signed,account:{...signed.account,displayName:long}}).authenticated,true);
 assert.equal(normalizeState({...signed,freshForSeconds:0}).authenticated,false);
 assert.equal(normalizeState({...signed,workspaceAccess:true,account:{...signed.account,status:'pending'}}).workspaceAccess,false);
});
test('local rows with incorrect scope/mode/runType or nonpositive revision never enter presentation',()=>{
 for(const wrong of [{...run,scope:'server'},{...run,mode:'server'},{...run,runType:'reference'},{...run,revision:0},{...run,runType:null}]){
  const x=normalizeState({...signed,runs:[wrong]});assert.equal(x.authenticated,true);assert.equal(x.localAvailable,false);assert.equal(x.canCreate,false);assert.deepEqual(x.runs,[]);
 }
});
test('actual native optional server fields and RFC3339 offsets are displayed as unavailable, never fake',()=>{
 const steps=GRAPHS['clip-v9'].map(x=>({id:x.id,state:'pending',agent:null}));
 const reply={schema:1,mode:'server',pipeline:'video',runs:[{run_id:'clip_01',graph:'clip-v9',revision:null,steps}],freshness:{observed_at:'2026-12-31T05:30:00+05:30',stale:false}};
 const x=normalizeServerRuns(reply);assert.equal(x.runs[0].revision,null);assert.equal(x.runs[0].steps[0].agent,null);
 assert.equal(x.freshness.observedAt,reply.freshness.observed_at);
});
const mcpPeer={pid:321,executable:'/usr/bin/client',parentPid:123,parentExecutable:'/usr/bin/desktop-client'};
const mcpWaiting={phase:'waiting',attemptId:'native-attempt-1',socketPath:'/run/user/1000/pidailey/mcp.sock',expiresIn:90};
test('MCP enables only from exact native availability + approved local state',()=>{
 assert.equal(normalizeState({...signed,mcpAvailable:true}).mcpAvailable,true);
 assert.equal(normalizeState({...signed,mcpAvailable:'true'}).mcpAvailable,false);
 assert.equal(normalizeState({...signed,mcpAvailable:true,localAvailable:false}).mcpAvailable,false);
 assert.equal(normalizeState({...signed,mcpAvailable:true,workspaceAccess:false}).mcpAvailable,false);
});
test('MCP copyable shell text is fixed and unsafe path receives JSON-safe config only',()=>{
 const a=normalizeMcpState(mcpWaiting);
 assert.equal(a.command,'pidailey-local-mcp --socket /run/user/1000/pidailey/mcp.sock');assert.equal(a.commandKind,'command');
 const path="/tmp/Pidailey space/\u0027;evil.sock";
 const b=normalizeMcpState({...mcpWaiting,socketPath:path});
 assert.equal(b.commandKind,'config');assert.deepEqual(JSON.parse(b.command),{command:'pidailey-local-mcp',args:['--socket',path]});
 for(const bad of ['../socket','/tmp/../socket','/tmp//socket','/tmp/socket\nsecret','/tmp/'+ 'a'.repeat(108)])assert.equal(normalizeMcpState({...mcpWaiting,socketPath:bad}).command,null);
 assert.equal(normalizeMcpState({...mcpWaiting,expiresIn:91}),null);
});
test('MCP approval requires verified peer and exact native phase; no automatic decision',()=>{
 const approval=normalizeMcpState({...mcpWaiting,phase:'approve',expiresIn:30,peer:mcpPeer});
 assert.equal(approval.command,null);assert.deepEqual(buildMcpDecision(approval,true),{attemptId:mcpWaiting.attemptId,approve:true});
 assert.deepEqual(buildMcpDecision(approval,false),{attemptId:mcpWaiting.attemptId,approve:false});
 assert.equal(buildMcpDecision(normalizeMcpState(mcpWaiting),true),null);assert.equal(buildMcpDecision(normalizeMcpState({...mcpWaiting,phase:'approve',expiresIn:30,peer:mcpPeer,decisionPending:true}),true),null);
 assert.equal(normalizeMcpState({...mcpWaiting,phase:'approve',expiresIn:31,peer:mcpPeer}),null);
 assert.equal(normalizeMcpState({...mcpWaiting,phase:'approve',expiresIn:30,peer:{...mcpPeer,parentExecutable:null}}),null);
 const active=normalizeMcpState({phase:'active',attemptId:'a1',expiresIn:900,peer:mcpPeer,socketPath:mcpWaiting.socketPath});
 assert.equal(active.command,null);assert.equal(active.peer.pid,321);assert.equal(buildMcpDecision(active,true),null);
 assert.equal(normalizeMcpState({phase:'ended',attemptId:null}).phase,'ended');
});
