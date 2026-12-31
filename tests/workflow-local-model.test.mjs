import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {
 CATALOG,GRAPHS,DEFINITION_SHA256,graphFor,isYouTubeReference,buildCreateRequest,
 buildDeleteRequest,normalizeState,normalizeServerRuns,normalizeMcpState,buildMcpDecision,pendingPairing,createTransport,buildReviewTarget,normalizeReviewDetails,buildReviewDecision,reviewReceiptMatches,buildAgentTarget,normalizeAgentPair,buildAgentPairDecision,isGenericFramework,normalizeServerFrameworkRuns,buildRetryTarget,buildRetryRequest,retryReceiptMatches,retryReadbackMatches,normalizeCliWriteReply,serverGenericDefinition,buildServerLifecycleIntent,normalizeServerLifecycleReview,buildServerLifecycleConfirmation,normalizeServerLifecycleReceipt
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
test('exact interrupted-local database indication disables every Local capability and preserves Server availability',()=>{
 const reason='The selected local database needs recovery after an interrupted transaction. Local actions are unavailable; existing files and the journal are preserved.';
 const state=normalizeState({...signed,localAvailable:false,localReason:reason,serverLifecycleAvailable:true,cliAvailable:true,cliWriteAvailable:true,mcpAvailable:true,agentMcpAvailable:true,retryAvailable:true});
 assert.equal(state.authenticated,true);assert.equal(state.localReason,reason);
 for(const key of ['localAvailable','canCreate','cliAvailable','cliWriteAvailable','mcpAvailable','agentMcpAvailable','retryAvailable'])assert.equal(state[key],false);
 assert.equal(state.serverLifecycleAvailable,true);assert.deepEqual(state.runs,[]);
 assert.notEqual(normalizeState({...signed,localAvailable:false,localReason:'/private/raw/error'}).localReason,'/private/raw/error');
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
test('only the explicitly fixed scoped native operations are called; no request body on auth/state',async()=>{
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
test('saved session flags are exact booleans and pending sign-in or unverified identity never enables vault actions',()=>{
 const out=normalizeState({authenticated:false,savedSessionAvailable:true,sessionRemembered:true,sessionVaultAvailable:true});
 assert.equal(out.savedSessionAvailable,true);assert.equal(out.sessionRemembered,false);assert.equal(out.sessionVaultAvailable,false);
 assert.equal(normalizeState({authenticated:false,savedSessionAvailable:'true'}).savedSessionAvailable,false);
 assert.equal(normalizeState({authenticated:false,authPending:true,savedSessionAvailable:true}).savedSessionAvailable,false);
 assert.equal(normalizeState({...signed,sessionRemembered:true,sessionVaultAvailable:false}).sessionRemembered,false);
 const pending=normalizeState({...signed,workspaceAccess:false,account:{displayName:'Waiting',role:'No access',status:'pending'},sessionRemembered:true,sessionVaultAvailable:true,savedSessionAvailable:true});
 assert.equal(pending.savedSessionAvailable,false);assert.equal(pending.sessionRemembered,true);assert.equal(pending.sessionVaultAvailable,true);assert.equal(pending.workspaceAccess,false);
 for(const bad of [null,{...signed,sessionGeneration:null,sessionVaultAvailable:true,sessionRemembered:true}])assert.equal(normalizeState(bad).sessionVaultAvailable,false);
});
test('session persistence commands accept no renderer credentials or account selection',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return {};}});
 for(const op of ['resume','remember','forget'])await transport.call('native_session_'+op,{token:'never-forward',account:'untrusted'});
 assert.deepEqual(calls,[['native_session_resume',{}],['native_session_remember',{}],['native_session_forget',{}]]);
 await assert.rejects(()=>transport.call('native_session_export'));
});
const reviewAction={stageId:'02-storyboard',expectedAttempt:1,kind:'review'};
const reviewRun={...run,canReview:true,reviewActions:[reviewAction]};
const reviewTarget={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision,stageId:reviewAction.stageId,expectedAttempt:reviewAction.expectedAttempt};
const details={scope:'local_only',mode:'local',runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:run.revision,stageId:reviewAction.stageId,attempt:1,
 state:'awaiting_review',agent:'chatgpt',kind:'review',reviewSha:'a'.repeat(64),requiredGate:'topic',requiredReviewGates:['storyline'],gateApproved:true,manifestIntegrity:'verified',
 artifacts:[{source:'submitted',stageId:reviewAction.stageId,attempt:1,role:'storyboard',artifactName:'storyboard.md',sha256:'b'.repeat(64),sizeBytes:12}],canApprove:true,canReject:true,
 approvalScope:'local_operator_metadata_only',canonicalOwnerAuthorized:false,cloudCompleted:false,publicationAuthorized:false};
test('review targets require actual full access and explicit native owner action, not mere pending stage',()=>{
 const full=normalizeState({...signed,runs:[reviewRun]});
 assert.deepEqual(buildReviewTarget(full.runs[0],reviewAction),reviewTarget);
 assert.deepEqual(normalizeState({...signed,runs:[{...reviewRun,canReview:'true'}]}).runs[0].reviewActions,[]);
 assert.deepEqual(normalizeState({...signed,account:{...signed.account,role:'Read only'},runs:[reviewRun]}).runs[0].reviewActions,[]);
 for(const a of [{...reviewAction,stageId:'unknown'},{...reviewAction,expectedAttempt:9},{...reviewAction,kind:'fake'}])assert.deepEqual(normalizeState({...signed,runs:[{...reviewRun,reviewActions:[a]}]}).runs[0].reviewActions,[]);
});
test('review metadata is exact target-bound and local-only; bad manifest/revision denies approval',()=>{
 const view=normalizeReviewDetails(details,reviewTarget,'review');assert.equal(view.canApprove,true);assert.equal(view.artifacts[0].name,'storyboard.md');
 for(const invalid of [{...details,revision:2},{...details,attempt:2},{...details,runInstance:'wrong'},{...details,publicationAuthorized:true},{...details,approvalScope:'cloud'},{...details,artifacts:[{...details.artifacts[0],artifactName:'../escape'}]}])assert.equal(normalizeReviewDetails(invalid,reviewTarget,'review'),null);
 const invalid=normalizeReviewDetails({...details,manifestIntegrity:'invalid'},reviewTarget,'review');assert.equal(invalid.canApprove,false);assert.equal(invalid.canReject,true);
 assert.equal(normalizeReviewDetails({...details,gateApproved:false},reviewTarget,'review').canApprove,false);
});
test('exact explicit human approval gates and rejection receipts are bound to revision and scope',()=>{
 const view=normalizeReviewDetails(details,reviewTarget,'review');
 assert.equal(buildReviewDecision(view,'approve',false,['storyline']),null);
 assert.equal(buildReviewDecision(view,'approve',true,[]),null);
 assert.equal(buildReviewDecision(view,'approve',true,['storyline','storyline']),null);
 const op=buildReviewDecision(view,'approve',true,['storyline']);assert.deepEqual(op,{command:'local_review_stage',request:{...reviewTarget,reviewSha:details.reviewSha,confirmed:true,decision:'approve',confirmedGates:['storyline']}});
 assert.equal(buildReviewDecision(view,'reject',true,['storyline']),null);
 assert.deepEqual(buildReviewDecision(view,'reject',true,[]).request.confirmedGates,[]);
 const receipt={...details,revision:2,state:'approved_local'};assert.equal(reviewReceiptMatches(receipt,op),true);assert.equal(reviewReceiptMatches({...receipt,cloudCompleted:true},op),false);assert.equal(reviewReceiptMatches({...receipt,reviewSha:'b'.repeat(64)},op),false);
 const pre=normalizeReviewDetails({...details,kind:'preclaim',state:'assigned',requiredGate:'topic',requiredReviewGates:[],gateApproved:false,artifacts:[],canReject:false},reviewTarget,'preclaim');
 assert.equal(buildReviewDecision(pre,'reject',true),null);
 assert.deepEqual(buildReviewDecision(pre,'approve',true),{command:'local_approve_gate',request:{...reviewTarget,reviewSha:details.reviewSha,confirmed:true,gate:'topic'}});
});
const agentAction={stageId:'01-research',agentId:'gemini',attempt:1};
const agentRun={...run,agentActions:[agentAction]};
const agentTarget={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision,...agentAction};
const prepared={confirmationId:'c'.repeat(32),expiresIn:60,runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:run.revision,...agentAction,scope:'assigned_local_agent',
 canReadTask:true,canClaim:true,canUpdateProgress:true,canSubmitManifest:true,canApprove:false,canPublish:false};
const pairScope={mode:'assigned_agent',runId:run.runId,graph:run.graph,runInstance:run.runInstance,revision:run.revision,...agentAction,expiresAt:2000000000};
const agentWaiting={phase:'waiting',attemptId:'d'.repeat(32),scope:pairScope,socketPath:'/run/user/1000/pidailey/agent.sock',expiresIn:90,peer:null,decisionPending:false};
test('agent pairing is exact native Full-access projection, assigned actor cannot be selected or invented',()=>{
 const full=normalizeState({...signed,agentMcpAvailable:true,runs:[agentRun]});
 assert.equal(full.agentMcpAvailable,true);assert.deepEqual(buildAgentTarget(full.runs[0],agentAction),agentTarget);
 assert.equal(buildAgentTarget(full.runs[0],{...agentAction,agentId:'claude'}),null);
 assert.equal(normalizeState({...signed,agentMcpAvailable:'true',runs:[agentRun]}).agentMcpAvailable,false);
 const read=normalizeState({...signed,account:{...signed.account,role:'Read only'},agentMcpAvailable:true,runs:[agentRun]});
 assert.equal(read.agentMcpAvailable,false);assert.deepEqual(read.runs[0].agentActions,[]);
});
test('assigned agent scope confirmation and peer approval are independent exact phases',()=>{
 const p=normalizeAgentPair(prepared,agentTarget);assert.equal(p.phase,'confirmScope');
 assert.deepEqual(buildAgentPairDecision(p,true),{command:'native_agent_mcp_confirm',request:{confirmationId:prepared.confirmationId,approve:true}});
 assert.equal(normalizeAgentPair({...prepared,canApprove:true},agentTarget),null);assert.equal(normalizeAgentPair({...prepared,agentId:'claude'},agentTarget),null);
 const w=normalizeAgentPair(agentWaiting,agentTarget);assert.equal(w.command,'pidailey-local-agent-mcp --socket /run/user/1000/pidailey/agent.sock');assert.equal(buildAgentPairDecision(w,true),null);
 const peer=normalizeAgentPair({...agentWaiting,phase:'approvePeer',expiresIn:30,peer:{pid:123,executable:'/usr/bin/agent',parentPid:321,parentExecutable:'/usr/bin/client'}},agentTarget);
 assert.equal(peer.command,null);assert.deepEqual(buildAgentPairDecision(peer,true),{command:'native_agent_mcp_decide',request:{attemptId:agentWaiting.attemptId,approve:true}});
 assert.equal(buildAgentPairDecision({...peer,decisionPending:true},true),null);
 assert.equal(normalizeAgentPair({...agentWaiting,scope:{...pairScope,revision:2}},agentTarget),null);
 assert.equal(normalizeAgentPair({...agentWaiting,socketPath:'/tmp/../agent.sock'},agentTarget),null);
 assert.equal(normalizeAgentPair({...agentWaiting,phase:'active',expiresIn:900},agentTarget).command,null);
});
const genericList={schema:1,mode:'server',pipeline:'research',runs:[{run_id:'first-research',title:'must not render',can_delete:true}],freshness:{observed_at:'2026-12-31T10:00:00.000Z',stale:false},detail_available:false};
test('generic Server list availability is native explicit and independent of local runtime availability',()=>{
 assert.equal(normalizeState(signed).serverFrameworkListAvailable,false);
 assert.equal(normalizeState({...signed,serverFrameworkListAvailable:'true'}).serverFrameworkListAvailable,false);
 assert.equal(normalizeState({...signed,serverFrameworkListAvailable:true,localAvailable:false}).serverFrameworkListAvailable,true);
 assert.equal(normalizeState({...signed,workspaceAccess:false,serverFrameworkListAvailable:true}).serverFrameworkListAvailable,false);
 assert.equal(normalizeState({authenticated:false,serverFrameworkListAvailable:true}).serverFrameworkListAvailable,false);
 assert.deepEqual(CATALOG.filter(x=>isGenericFramework(x.id)).map(x=>x.id),['builder','software','research','projects','orchestration','data-analysis','security','design','marketing','documents','game-development','support','audio','education','e-commerce']);
});
test('generic Server metadata is exact pipeline-bound list-only, no guessed detail/action or stale fallback',()=>{
 const result=normalizeServerFrameworkRuns(genericList,'research');
 assert.deepEqual(result,{pipeline:'research',runs:[{runId:'first-research'}],freshness:{observedAt:genericList.freshness.observed_at,stale:false},detailAvailable:false});
 for(const malformed of [{...genericList,pipeline:'software'},{...genericList,mode:'local'},{...genericList,detail_available:true},{...genericList,freshness:{observed_at:null,stale:false}},
    {...genericList,freshness:{...genericList.freshness,stale:true}},{...genericList,runs:[{run_id:'../escape'}]},{...genericList,runs:[{run_id:'constructor'}]},
    {...genericList,runs:[{run_id:'same'},{run_id:'same'}]},{...genericList,runs:Array.from({length:101},(_,i)=>({run_id:'run-'+i}))}])assert.equal(normalizeServerFrameworkRuns(malformed,'research'),null);
 assert.equal(normalizeServerFrameworkRuns(genericList,'video'),null);assert.equal(normalizeServerFrameworkRuns(genericList,'research/extra'),null);
 assert.deepEqual(normalizeServerFrameworkRuns({...genericList,runs:[]},'research').runs,[]);
});
test('native generic Server command has one fixed flat catalog argument, not an arbitrary route or wrapper',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return {};}});
 await transport.call('native_server_framework_runs',{pipeline:'research'});
 assert.deepEqual(calls,[['native_server_framework_runs',{pipeline:'research'}]]);
 for(const request of [undefined,{pipeline:'video'},{pipeline:'unknown'},{pipeline:'security',token:'forbidden'},{pipeline:'https://example.test'}])await assert.rejects(()=>transport.call('native_server_framework_runs',request));
 assert.equal(calls.length,1);
});
const retryAction={stageId:'02-storyboard',expectedAttempt:2};
const retryRaw={...run,revision:5,retryActions:[retryAction]};
const retryTarget={runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:5,...retryAction};
const retryReceipt={scope:'local_only',mode:'local',runId:run.runId,graph:run.graph,runInstance:run.runInstance,stageId:retryAction.stageId,attempt:3,revision:6,status:'assigned',artifactsRetained:true};
test('retry requires verified Full-access projection and bounded rejected attempt, never inferred from run status',()=>{
 const full=normalizeState({...signed,retryAvailable:true,runs:[retryRaw]});
 assert.equal(full.retryAvailable,true);assert.deepEqual(buildRetryTarget(full.runs[0],retryAction),retryTarget);
 for(const changed of [{...signed,retryAvailable:'true',runs:[retryRaw]},{...signed,retryAvailable:true,localAvailable:false,runs:[retryRaw]},
    {...signed,retryAvailable:true,account:{...signed.account,role:'Read only'},runs:[retryRaw]}]){
   const state=normalizeState(changed);assert.equal(state.retryAvailable,false);assert.equal(state.runs[0]?.retryActions.length??0,0);
 }
 for(const malformed of [{...retryRaw,retryActions:undefined},{...retryRaw,retryActions:[{...retryAction,expectedAttempt:8}]},{...retryRaw,retryActions:[{...retryAction,stageId:'unknown'}]},
    {...retryRaw,retryActions:[retryAction,retryAction]},{...retryRaw,stages:[]}])assert.equal(buildRetryTarget(normalizeState({...signed,retryAvailable:true,runs:[malformed]}).runs[0],retryAction),null);
});
test('retry request requires explicit confirmation and exact run identity, revision and rejected attempt',()=>{
 const row=normalizeState({...signed,retryAvailable:true,runs:[retryRaw]}).runs[0];
 assert.equal(buildRetryRequest(row,retryTarget,false),null);
 assert.equal(buildRetryRequest(row,{...retryTarget,expectedRevision:4},true),null);
 assert.equal(buildRetryRequest(row,{...retryTarget,expectedAttempt:1},true),null);
 assert.equal(buildRetryRequest(row,{...retryTarget,runInstance:'other'},true),null);
 assert.deepEqual(buildRetryRequest(row,retryTarget,true),{...retryTarget,confirmed:true});
});
test('retry success demands exact next-attempt receipt, preserved evidence and authoritative next-revision readback',()=>{
 assert.equal(retryReceiptMatches(retryReceipt,retryTarget),true);
 for(const wrong of [{...retryReceipt,artifactsRetained:false},{...retryReceipt,attempt:2},{...retryReceipt,revision:5},{...retryReceipt,mode:'server'},{...retryReceipt,status:'approved_local'}])assert.equal(retryReceiptMatches(wrong,retryTarget),false);
 const after=normalizeState({...signed,retryAvailable:true,runs:[{...retryRaw,revision:6,retryActions:[]}]}).runs[0];
 assert.equal(retryReadbackMatches(after,retryTarget),true);
 for(const wrong of [{...retryRaw,revision:6,retryActions:undefined},{...retryRaw,revision:7,retryActions:[]},{...retryRaw,revision:6,stages:[],retryActions:[]},{...retryRaw,revision:6,retryActions:[{...retryAction,expectedAttempt:3}]}]){
   assert.equal(retryReadbackMatches(normalizeState({...signed,retryAvailable:true,runs:[wrong]}).runs[0],retryTarget),false);
 }
 const stages=GRAPHS[run.graph].map(s=>({id:s.id,state:'assigned',attempt:s.id===retryAction.stageId?3:1}));
 assert.equal(retryReadbackMatches(normalizeState({...signed,retryAvailable:true,runs:[{...retryRaw,revision:6,retryActions:[],stages}]}).runs[0],retryTarget),true);
 assert.equal(retryReadbackMatches(normalizeState({...signed,retryAvailable:true,runs:[{...retryRaw,revision:6,retryActions:[],stages:stages.map(s=>({...s,attempt:1}))}]}).runs[0],retryTarget),false);
});
test('retry uses only fixed typed native command and explicit request wrapper',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return {};}});
 const req={...retryTarget,confirmed:true};
 await transport.call('local_retry_rejected',req);
 assert.deepEqual(calls,[['local_retry_rejected',{request:req}]]);
 await assert.rejects(()=>transport.call('local_retry_rejected'));
});
test('SDK write mode is separate exact native capability only for verified Full Local workspace',()=>{
 assert.equal(normalizeState(signed).cliWriteAvailable,false);
 assert.equal(normalizeState({...signed,cliWriteAvailable:'true'}).cliWriteAvailable,false);
 assert.equal(normalizeState({...signed,cliWriteAvailable:true,localAvailable:false}).cliWriteAvailable,false);
 assert.equal(normalizeState({...signed,account:{...signed.account,role:'Read only'},cliWriteAvailable:true}).cliWriteAvailable,false);
 assert.equal(normalizeState({...signed,workspaceAccess:false,cliWriteAvailable:true}).cliWriteAvailable,false);
 assert.equal(normalizeState({authenticated:false,cliWriteAvailable:true}).cliWriteAvailable,false);
 assert.equal(normalizeState({...signed,cliWriteAvailable:true}).cliWriteAvailable,true);
});
test('native SDK write response distinguishes exact successful opened and declined OS consent, never guesses',()=>{
 assert.equal(normalizeCliWriteReply({opened:true,scope:'local_write'}),'opened');
 assert.equal(normalizeCliWriteReply({opened:false,scope:'local_write',cancelled:true}),'cancelled');
 for(const raw of [null,{opened:true,scope:'local_read'},{opened:'true',scope:'local_write'},{opened:false,scope:'local_write'},{opened:true,scope:'local_write',cancelled:true}])assert.equal(normalizeCliWriteReply(raw),null);
});
test('native SDK write request accepts no renderer approval, role, credentials or path',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return {};}});
 await transport.call('native_cli');await transport.call('native_cli_write_request',{approve:true,token:'ignored',path:'/private',scope:'server'});
 assert.deepEqual(calls,[['native_cli',{}],['native_cli_write_request',{}]]);
 await assert.rejects(()=>transport.call('native_cli_write'));
});
test('Server lifecycle capability requires explicit verified Full and does not depend on Local support',()=>{
 assert.equal(normalizeState(signed).serverLifecycleAvailable,false);
 assert.equal(normalizeState({...signed,serverLifecycleAvailable:'true'}).serverLifecycleAvailable,false);
 assert.equal(normalizeState({...signed,serverLifecycleAvailable:true,localAvailable:false}).serverLifecycleAvailable,true);
 assert.equal(normalizeState({...signed,account:{...signed.account,role:'Read only'},serverLifecycleAvailable:true}).serverLifecycleAvailable,false);
 assert.equal(normalizeState({...signed,workspaceAccess:false,serverLifecycleAvailable:true}).serverLifecycleAvailable,false);
 assert.equal(normalizeState({authenticated:false,serverLifecycleAvailable:true}).serverLifecycleAvailable,false);
});
test('canonical Server create intent supports five Video routes and all 15 pinned generic definitions; no invented fields',()=>{
 for(const [format,runType] of [['short','original'],['short','reference'],['video','original'],['video','reference'],['clip','reference']]){
   const built=buildServerLifecycleIntent({action:'create',pipeline:'video',run:'Run_01',format,runType,topic:'Original public story',referenceUrl:'https://youtu.be/ABCDEFGHIJK',effort:'medium'});
   assert.equal(built.ok,true);assert.equal(built.intent.format,format);
   assert.equal(built.intent.topic,runType==='reference'?'':'Original public story');
   assert.equal(built.intent.reference,runType==='reference'?'https://www.youtube.com/watch?v=ABCDEFGHIJK':undefined);
   assert.equal(built.intent.direction,format==='clip'?undefined:runType);
   assert.equal(built.intent.route,format==='video'?(runType==='reference'?'reference':'topic'):undefined);
   assert.equal(built.intent.visual_quality?.level,format==='clip'?undefined:'medium');
 }
 for(const pipeline of CATALOG.filter(f=>f.id!=='video').map(f=>f.id)){
   const spec=serverGenericDefinition(pipeline);assert(spec.objectiveLabel);assert(spec.inputFields.some(f=>f.id==='brief'&&f.required));
   const built=buildServerLifecycleIntent({action:'create',pipeline,run:'public-run',objective:'Public goal',inputs:{brief:'Public brief',constraints:'Public constraints',...(pipeline==='e-commerce'?{'shopify-store':'public-store'}:{})}});
   assert.equal(built.ok,true);assert.equal(built.intent.inputs.brief,'Public brief');assert.equal(built.intent.definition,undefined);
 }
 assert.equal(buildServerLifecycleIntent({action:'create',pipeline:'video',run:'draft-reserved',format:'short',runType:'original',topic:'Story'}).ok,false);
 assert.equal(buildServerLifecycleIntent({action:'create',pipeline:'video',run:'run',format:'clip',runType:'original',topic:'Story'}).ok,false);
 assert.equal(buildServerLifecycleIntent({action:'create',pipeline:'video',run:'run',format:'short',runType:'reference',referenceUrl:'https://youtube.com.evil.invalid/watch?v=ABCDEFGHIJK'}).ok,false);
 assert.equal(buildServerLifecycleIntent({action:'create',pipeline:'research',run:'run',objective:'Goal',inputs:{brief:'x',constraints:'y',owner:'forbidden'}}).ok,false);
 assert.deepEqual(buildServerLifecycleIntent({action:'delete',pipeline:'research',run:'run',creator:'ignored'}).intent,{action:'delete',pipeline:'research',run:'run'});
});
const serverIntent={action:'delete',pipeline:'research',run:'public-run'};
const serverReviewRaw={schema:1,reviewId:'a'.repeat(21)+'A',review:{action:'delete',pipeline:'research',run:'public-run',expected_head:'a'.repeat(40),expected_revision:4,creation_instance:'b'.repeat(32)},intent:{...serverIntent},quote:'Delete research/public-run',expiresIn:120,executionAuthorized:false};
test('opaque native review must echo exact intent, bounded expiry, canonical scope, run instance, source and confirmation quote',()=>{
 const review=normalizeServerLifecycleReview(serverReviewRaw,serverIntent);assert.equal(review.review.creationInstance,'b'.repeat(32));
 for(const raw of [{...serverReviewRaw,reviewId:'invalid'},{...serverReviewRaw,reviewId:'a'.repeat(22)},{...serverReviewRaw,executionAuthorized:true},{...serverReviewRaw,quote:'Delete another'},
    {...serverReviewRaw,expiresIn:121},{...serverReviewRaw,intent:{...serverIntent,owner:'untrusted'}},{...serverReviewRaw,review:{...serverReviewRaw.review,expected_revision:0}},{...serverReviewRaw,review:{...serverReviewRaw.review,creation_instance:null}}])assert.equal(normalizeServerLifecycleReview(raw,serverIntent),null);
 assert.equal(buildServerLifecycleConfirmation(review,'Delete research/public-run ',true,true),null);
 assert.equal(buildServerLifecycleConfirmation(review,review.quote,false,true),null);assert.equal(buildServerLifecycleConfirmation(review,review.quote,true,false),null);
 assert.deepEqual(buildServerLifecycleConfirmation(review,review.quote,true,true),{reviewId:review.reviewId,quote:review.quote,confirmed:true,publicSafe:true});
 const receipt={schema:1,action:'delete',pipeline:'research',run:'public-run',creation_instance:'b'.repeat(32),revision:4,source_head:'c'.repeat(40),publication:'committed',execution_authorized:false,drive_pending:true};
 assert.equal(normalizeServerLifecycleReceipt(receipt,review).drivePending,true);
 for(const raw of [{...receipt,creation_instance:'d'.repeat(32)},{...receipt,source_head:'a'.repeat(40)},{...receipt,execution_authorized:true},{...receipt,publication:'pending'},{...receipt,drive_pending:undefined}])assert.equal(normalizeServerLifecycleReceipt(raw,review),null);
});
test('Server lifecycle native commands are only fixed typed prepare, confirm and local cancel',async()=>{
 const calls=[];const transport=createTransport({invoke:(...args)=>{calls.push(args);return {};}});
 const confirm={reviewId:serverReviewRaw.reviewId,quote:serverReviewRaw.quote,confirmed:true,publicSafe:true};
 await transport.call('native_server_lifecycle_prepare',serverIntent);
 await transport.call('native_server_lifecycle_confirm',confirm);
 await transport.call('native_server_lifecycle_cancel',{reviewId:confirm.reviewId});
 assert.deepEqual(calls,[['native_server_lifecycle_prepare',{request:serverIntent}],['native_server_lifecycle_confirm',{request:confirm}],['native_server_lifecycle_cancel',{reviewId:confirm.reviewId}]]);
 await assert.rejects(()=>transport.call('native_server_lifecycle_cancel',{reviewId:confirm.reviewId,token:'bad'}));
 await assert.rejects(()=>transport.call('native_server_lifecycle_execute',{action:'delete'}));
});
const winPipe=String.raw`\\.\pipe\Pidailey.MCP.`+'a'.repeat(32);
const winPeer={pid:200,executable:String.raw`C:\Program Files\Trusted Agent\agent.exe`,parentPid:80,parentExecutable:String.raw`C:\Program Files\Trusted Agent\client.exe`};
const winWait={phase:'waiting',attemptId:'native-win-pair',transport:'windows_pipe',platform:'windows',pipeName:winPipe,expiresIn:90};
test('Windows MCP capability never inferred from platform or local runtime, only explicit verified native flags/transport',()=>{
 const off=normalizeState({...signed,mcpTransport:'windows_pipe',mcpAvailable:false,agentMcpAvailable:false});
 assert.equal(off.mcpAvailable,false);assert.equal(off.agentMcpAvailable,false);
 const on=normalizeState({...signed,mcpTransport:'windows_pipe',mcpAvailable:true,agentMcpAvailable:true});
 assert.equal(on.mcpAvailable,true);assert.equal(on.agentMcpAvailable,true);assert.equal(on.mcpTransport,'windows_pipe');
 for(const value of [null,'windows','pipe','tcp','unknown']){
   const x=normalizeState({...signed,mcpTransport:value,mcpAvailable:true,agentMcpAvailable:true});
   assert.equal(x.mcpAvailable,false);assert.equal(x.agentMcpAvailable,false);
 }
 const legacy=normalizeState({...signed,mcpAvailable:true});assert.equal(legacy.mcpTransport,'unix_socket');
 const reader=normalizeState({...signed,account:{...signed.account,role:'Read only'},mcpTransport:'windows_pipe',mcpAvailable:true,agentMcpAvailable:true});
 assert.equal(reader.mcpAvailable,true);assert.equal(reader.agentMcpAvailable,false);
});
test('Windows pipe config uses exact case and local namespace JSON only, rejects mixing and arbitrary pipe/UNC paths',()=>{
 const w=normalizeMcpState(winWait,'windows_pipe');
 assert.equal(w.commandKind,'config');assert.deepEqual(JSON.parse(w.command),{command:'pidailey-local-mcp',args:['--pipe',winPipe]});
 assert.equal(normalizeMcpState(winWait,'unix_socket'),null);
 assert.equal(normalizeMcpState({...winWait,platform:undefined},'windows_pipe'),null);
 assert.equal(normalizeMcpState({...winWait,transport:'unix_socket'},'windows_pipe'),null);
 for(const bad of [String.raw`\\server\pipe\Pidailey.MCP.`+'a'.repeat(32),String.raw`\\.\pipe\Other.`+'a'.repeat(32),
     winPipe+'x',winPipe.toUpperCase(),winPipe+'\n',winPipe+' --help',winPipe.replace('Pidailey','pidailey')]){
   assert.equal(normalizeMcpState({...winWait,pipeName:bad},'windows_pipe'),null);
 }
 assert.equal(normalizeMcpState({...winWait,socketPath:'/tmp/mcp.sock'},'windows_pipe'),null);
 assert.equal(normalizeMcpState({...mcpWaiting,pipeName:winPipe},'unix_socket'),null);
});
test('Windows peer approval uses actual local absolute process/parent display only; no command after peer acceptance',()=>{
 const active=normalizeMcpState({...winWait,phase:'approve',expiresIn:30,peer:winPeer},'windows_pipe');
 assert.equal(active.command,null);assert.deepEqual(active.peer,winPeer);
 assert.deepEqual(buildMcpDecision(active,true),{attemptId:winWait.attemptId,approve:true});
 for(const executable of ['agent.exe','..\\agent.exe',String.raw`\\host\share\agent.exe`,String.raw`C:\dir\..\agent.exe`,String.raw`C:\dir\agent.exe|argument`]){
   assert.equal(normalizeMcpState({...winWait,phase:'approve',expiresIn:30,peer:{...winPeer,executable}},'windows_pipe'),null);
 }
 const extended={...winPeer,parentExecutable:String.raw`\\?\C:\Program Files\Client\client.exe`};
 assert.deepEqual(normalizeMcpState({...winWait,phase:'approve',expiresIn:30,peer:extended},'windows_pipe').peer,extended);
 assert.equal(normalizeMcpState({...winWait,phase:'active',expiresIn:900,peer:null},'windows_pipe').command,null);
});
test('assigned Windows agent scope confirmation remains independent of pipe and external peer approval',()=>{
 const prepare=normalizeAgentPair(prepared,agentTarget,'windows_pipe');
 assert.equal(prepare.phase,'confirmScope');assert.equal(prepare.command,undefined);
 assert.equal(normalizeAgentPair({...prepared,pipeName:winPipe},agentTarget,'windows_pipe'),null);
 assert.equal(normalizeAgentPair({...prepared,platform:'linux',transport:'unix_socket'},agentTarget,'windows_pipe'),null);
 const raw={...agentWaiting,platform:'windows',transport:'windows_pipe',pipeName:winPipe};delete raw.socketPath;
 const w=normalizeAgentPair(raw,agentTarget,'windows_pipe');
 assert.deepEqual(JSON.parse(w.command),{command:'pidailey-local-agent-mcp',args:['--pipe',winPipe]});
 assert.equal(buildAgentPairDecision(w,true),null);
 const approve=normalizeAgentPair({...raw,phase:'approvePeer',expiresIn:30,peer:winPeer},agentTarget,'windows_pipe');
 assert.equal(approve.command,null);assert.deepEqual(buildAgentPairDecision(approve,true),{command:'native_agent_mcp_decide',request:{attemptId:raw.attemptId,approve:true}});
 assert.equal(normalizeAgentPair(raw,agentTarget,'unix_socket'),null);
});

test('contradictory recovery and verified authority is rejected; retained session hides saved identity and runs',()=>{
 const contradiction=normalizeState({...signed,sessionRecoveryPending:true});
 assert.equal(contradiction.authenticated,false);assert.equal(contradiction.workspaceAccess,false);assert.deepEqual(contradiction.runs,[]);
 const pending=normalizeState({authenticated:false,authPending:true,pairingCode:'ABCD-1234',expiresIn:300,sessionRecoveryPending:true,savedSessionAvailable:true,runs:[run]});
 assert.equal(pending.sessionRecoveryPending,true);assert.equal(pending.authPending,false);assert.equal(pending.savedSessionAvailable,false);assert.equal(pending.account,null);assert.deepEqual(pending.runs,[]);
});
