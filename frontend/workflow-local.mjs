import {
  CATALOG, GRAPHS, AGENTS, AGENT_LABELS, GRAPH_LABELS,
  graphFor, graphLabel, buildCreateRequest, buildDeleteRequest, unavailableState,
  normalizeState, normalizeServerRuns, normalizeServerFrameworkRuns, isGenericFramework, normalizeMcpState, buildMcpDecision, pendingPairing, createTransport,
  buildReviewTarget, normalizeReviewDetails, buildReviewDecision, reviewReceiptMatches,
  buildAgentTarget, normalizeAgentPair, buildAgentPairDecision,
  buildRetryTarget, buildRetryRequest, retryReceiptMatches, retryReadbackMatches, normalizeCliWriteReply,
  serverGenericDefinition, buildServerLifecycleIntent, normalizeServerLifecycleReview, buildServerLifecycleConfirmation, normalizeServerLifecycleReceipt
} from './workflow-local-model.mjs';

const $=id=>document.getElementById(id);
const dom=Object.fromEntries([
  'auth','auth-heading','auth-detail','pairing-display','pairing-code','pairing-countdown',
  'sign-in','auth-settings','workspace-settings','session-resume','auth-vault','auth-vault-detail','auth-session-action','auth-vault-status','workspace-vault','workspace-vault-detail','workspace-session-action','workspace-vault-status','auth-refresh','auth-sign-out','workspace','frameworks','account-name','account-role','sign-out',
  'context-name','workspace-heading','workspace-subtitle','refresh','native-cli','native-cli-write','server-indicator','mcp-open','create-run','mode-local',
  'mode-server','workspace-notice','runs-section','runs-heading','run-count','run-search','run-list','run-empty',
  'create-dialog','create-form','run-id','format','run-type','topic-field','topic','reference-field',
  'reference-url','assignments','create-error','submit-create','delete-dialog','delete-description',
  'delete-error','cancel-delete','confirm-delete',
  'agent-mcp-open','agent-transport-description','agent-pair-dialog','agent-pair-close','agent-pair-status','agent-pair-scope','agent-pair-run','agent-pair-stage','agent-pair-agent','agent-pair-attempt','agent-pair-command-panel','agent-pair-command-label','agent-pair-command','agent-pair-select','agent-pair-peer','agent-pair-executable','agent-pair-pid','agent-pair-parent','agent-pair-parent-pid','agent-pair-error','agent-pair-refresh','agent-pair-reject','agent-pair-approve','agent-pair-cancel',
  'server-lifecycle-dialog','server-lifecycle-heading','server-lifecycle-close','server-lifecycle-context','server-lifecycle-status','server-lifecycle-inputs','server-run-id','server-video-fields','server-format','server-run-type','server-topic-field','server-topic','server-reference-field','server-reference','server-brief','server-effort-field','server-effort','server-generic-fields','server-input-safe','server-lifecycle-review','server-review-run','server-review-head','server-review-revision','server-review-instance','server-reviewed-fields','server-review-consequence','server-confirm-check','server-confirm-label','server-quote','server-confirm-quote','server-review-expiry','server-lifecycle-error','server-lifecycle-cancel','server-lifecycle-prepare','server-lifecycle-confirm',
  'retry-dialog','retry-close','retry-context','retry-attempt','retry-confirm','retry-error','retry-cancel','retry-submit',
  'review-dialog','review-heading','review-close','review-cancel','review-context','review-status','review-info','review-agent','review-attempt','review-digest','review-artifacts','review-gate-field','review-gate-label','review-gates','review-confirm','review-error','review-reject','review-approve',
  'mcp-transport-description','mcp-dialog','mcp-close','mcp-status','mcp-command-panel','mcp-command-label','mcp-command','mcp-select','mcp-peer',
  'mcp-peer-executable','mcp-peer-pid','mcp-parent-executable','mcp-parent-pid','mcp-error','mcp-refresh','mcp-start','mcp-deny','mcp-approve','mcp-cancel'
].map(id=>[id,$(id)]));
const transport=createTransport(globalThis.__TAURI_INTERNALS__);
const statusLabels=Object.freeze({local_pending:'Waiting',local_review_complete:'Reviewed locally',assigned:'Waiting',in_progress:'In progress',awaiting_review:'Awaiting review',approved_local:'Reviewed locally',rejected_local:'Review rejected'});
let state=unavailableState(),mode='local',framework='video',busy=false,reading=false;
let sessionMarker=null,opNotice='',deleteTarget=null,vaultNotice='';
let serverSnapshot=null,serverReading=false,serverEpoch=0;
let freshUntil=0,freshTimer=null,sessionNeedsRefresh=false,lastForegroundCheck=0,initialReadAttempted=false;
let firstConnectionObserved=false,firstDisplayRetryUsed=false,firstDisplayRetryQueued=false;
let authDeadline=0,authCode=null,pollTimer=null,lastPoll=0,pollCount=0;
let agentPairView=null,agentPairTarget=null,agentPairBusy=false,agentPairEpoch=0,agentPairDeadline=0,agentPairTimer=null,agentPairLastStatus=0,agentPairPollCount=0,agentPairDecision=null,agentPairError="";
let serverLifecycleReview=null,serverLifecycleScope=null,serverLifecycleBusy=false,serverLifecycleEpoch=0,serverLifecycleDeadline=0,serverLifecycleTimer=null,serverLifecycleBlocked=false,serverGenericInputs={};
let retryTarget=null,retryEpoch=0,retryBusy=false;
let reviewTarget=null,reviewKind=null,reviewDetails=null,reviewEpoch=0,reviewBusy=false;
let mcpView=null,mcpBusy=false,mcpEpoch=0,mcpTimer=null,mcpDeadline=0,mcpError='',mcpLastStatus=0,mcpPollCount=0,mcpLocalDecision=null;

function clearFreshTimer(){clearTimeout(freshTimer);freshTimer=null;}
function expireVerified(){
 if(!state.authenticated)return;
 sessionNeedsRefresh=true;
 applyState(null);
}
function scheduleFreshExpiry(){
 clearFreshTimer();
 if(!state.authenticated||document.visibilityState!=='visible')return;
 const delay=freshUntil-Date.now();
 if(delay<=0){expireVerified();return;}
 freshTimer=setTimeout(()=>{freshTimer=null;if(!state.authenticated)return;if(Date.now()>=freshUntil)expireVerified();else scheduleFreshExpiry();},Math.max(1,delay));
}
function freshAccount(){
 if(!state.authenticated)return false;
 if(Date.now()>=freshUntil){expireVerified();return false;}
 return true;
}
function freshWorkspace(){return freshAccount()&&state.workspaceAccess;}
function setNotice(text){opNotice=text;renderWorkspace();}
function setAuthDeadline(pairing){
 if(!pairing)return;
 const now=Date.now(), proposed=now+pairing.expiresIn*1000;
 if(pairing.code!==authCode){authCode=pairing.code;authDeadline=proposed;pollCount=0;lastPoll=now;}
 else authDeadline=Math.min(authDeadline,proposed);
}
function clearPending(){authDeadline=0;authCode=null;pollCount=0;lastPoll=0;clearTimeout(pollTimer);pollTimer=null;}
function schedulePending(){
 clearTimeout(pollTimer);pollTimer=null;
 if(document.visibilityState!=='visible'||state.authenticated||!state.authPending||!authDeadline||Date.now()>=authDeadline||pollCount>=120)return;
 pollTimer=setTimeout(async ()=>{
   pollTimer=null;
   if(document.visibilityState!=='visible'||state.authenticated||!state.authPending)return;
   if(Date.now()>=authDeadline){renderAuth();return;}
   renderAuth();
   if(Date.now()-lastPoll>=5000&&!busy&&!reading){
      lastPoll=Date.now();pollCount++;
      await refreshState(false);
   }
   schedulePending();
 },1000);
}
function availableSavedSession(){return state.connected&&!state.authenticated&&!state.authPending&&!sessionNeedsRefresh&&state.savedSessionAvailable;}
function renderVault(){
 const saved=availableSavedSession();
 const available=state.authenticated&&state.sessionVaultAvailable;
 const workspace=available&&state.workspaceAccess;
 const auth=available&&!state.workspaceAccess||saved;
 dom['session-resume'].hidden=!saved;
 dom['session-resume'].disabled=busy||reading;
 for(const [prefix,visible] of [['auth',auth],['workspace',workspace]]){
   dom[prefix+'-vault'].hidden=!visible;
   dom[prefix+'-session-action'].hidden=!visible;
   dom[prefix+'-session-action'].disabled=busy||reading;
   dom[prefix+'-vault-detail'].textContent=visible?(saved?'A saved session is available on this device. It must be verified before access.':state.sessionRemembered?'Session saved on this device.':'Optional: save your session securely on this device. Only use this on a trusted device.'):'';
   dom[prefix+'-session-action'].textContent=saved||state.sessionRemembered?'Forget saved session':'Remember this device';
   dom[prefix+'-vault-status'].textContent=(prefix==='workspace')===(state.authenticated&&state.workspaceAccess)?vaultNotice:'';
 }
}
function renderAuth(){
 renderVault();
 const allowed=state.authenticated&&state.workspaceAccess;
 dom.auth.hidden=allowed;dom.workspace.hidden=!allowed;
 if(!allowed){dom['native-cli'].hidden=true;dom['native-cli-write'].hidden=true;dom['mcp-open'].hidden=true;dom['agent-mcp-open'].hidden=true;}
 if(state.authenticated){clearPending();dom['pairing-display'].hidden=true;dom['pairing-code'].textContent='';dom['pairing-countdown'].textContent='';}
 if(allowed){dom['auth-sign-out'].hidden=true;dom['auth-detail'].textContent='';return;}
 const waiting=!state.authenticated&&state.authPending&&authDeadline>Date.now()&&authCode!==null&&pollCount<120;
 let heading,detail;
 if(state.authenticated&&!state.workspaceAccess){
   heading=state.account.status==='pending'?'Access pending':'Workflow access unavailable';
   detail=`Signed in as ${state.account.displayName}. This account does not currently have approved Workflow access.`;
 }else if(sessionNeedsRefresh){
   heading='Verify your session';
   detail=state.authFailure||'Your previous workspace is hidden until Pidailey verifies your account. Refresh to continue.';
 }else if(!transport.available||!state.connected){
   heading='Workspace unavailable';
   detail='Open the installed Pidailey application to access your workspace. No account or run data has been loaded.';
 }else if(waiting){
   heading='Continue in your browser';
   detail='Sign in using your existing account. Compare the displayed pairing code before approving access, then return to Pidailey.';
 }else if(state.authPending){
   heading='Sign-in not completed';
   detail=state.authFailure||'The pairing session expired or could not be verified. Refresh or start a new sign-in.';
 }else{
   heading='Sign in to Pidailey';
   detail=state.authFailure||'Authenticate securely in your browser to open your private workspace.';
 }
 dom['auth-heading'].textContent=heading;
 dom['auth-detail'].textContent=detail;
 dom['sign-in'].hidden=!transport.available||waiting||!state.connected||state.authenticated||sessionNeedsRefresh;
 dom['sign-in'].disabled=busy||reading;
 dom['sign-in'].className=availableSavedSession()?'':'primary';
 dom['auth-refresh'].hidden=!transport.available;
 dom['auth-refresh'].disabled=busy||reading;
 dom['auth-sign-out'].hidden=!transport.available||!(state.authenticated||state.authPending||sessionNeedsRefresh);
 dom['auth-sign-out'].disabled=busy||reading;
 dom['auth-sign-out'].textContent=waiting?'Cancel sign-in':'Sign out';
 dom['pairing-display'].hidden=!waiting;
 dom['pairing-code'].textContent=waiting?authCode:'';
 if(waiting){const seconds=Math.max(0,Math.ceil((authDeadline-Date.now())/1000));dom['pairing-countdown'].textContent=`Expires in ${Math.floor(seconds/60)}:${String(seconds%60).padStart(2,'0')}`;}
 else dom['pairing-countdown'].textContent='';
}
function node(tag,cls,text){
 const el=document.createElement(tag);if(cls)el.className=cls;if(text!==undefined)el.textContent=String(text);return el;
}
function clearServer(){serverEpoch++;serverSnapshot=null;serverReading=false;}
function serverFrameworkAvailable(id){return id==='video'||(state.serverFrameworkListAvailable&&isGenericFramework(id));}
function setFramework(id){if(busy||!CATALOG.some(f=>f.id===id)||framework===id)return;framework=id;clearServer();clearServerLifecycle(true);serverLifecycleBlocked=false;clearReview(true);clearAgentPair(true);clearRetry(true);dom['run-search'].value='';opNotice='';renderWorkspace();if(mode==='server'&&serverFrameworkAvailable(framework))void refreshServer();}
function rebuildFrameworks(){
 const fragment=document.createDocumentFragment();
 for(const f of CATALOG){
   const b=node('button','',f.label);b.type='button';b.dataset.framework=f.id;
   b.addEventListener('click',()=>setFramework(f.id));
   fragment.append(b);
 }
 dom.frameworks.replaceChildren(fragment);
}
function renderLocalRuns(){
 const search=dom['run-search'].value.toLocaleLowerCase().trim();
 const rows=state.runs.filter(run=>!search||[run.runId,run.title,graphLabel(run.graph,run.runType)].some(t=>t.toLocaleLowerCase().includes(search)));
 dom['run-count'].textContent=String(rows.length);
 const f=document.createDocumentFragment();
 for(const run of rows){
   const card=node('article','run-card');
   const info=node('div','run-info');
   info.append(node('div','run-title',run.title));
   const meta=node('div','run-meta');
   meta.append(node('span','',run.runId),node('span','','·'),node('span','',graphLabel(run.graph,run.runType)),node('span','','·'),node('span','','Local'));
   info.append(meta);
   const side=node('div','run-side');
   side.append(node('span','badge',statusLabels[run.status]??run.status));
   if(run.canDelete){
      const del=node('button','danger','Delete');del.type='button';del.disabled=busy||reading;
      del.setAttribute('aria-label',`Delete ${run.runId}`);
      del.addEventListener('click',()=>openDelete(run));side.append(del);
   }
   card.append(info,side);
   if(run.reviewActions.length){
      const actions=node('div','review-actions');
      for(const action of run.reviewActions){
        const row=node('div','review-action');
        row.append(node('span','muted',GRAPHS[run.graph].find(s=>s.id===action.stageId).label));
        const b=node('button',action.kind==='preclaim'?'':'primary',action.kind==='preclaim'?'Review gate':'Review stage');
        b.type='button';b.disabled=busy||reading||reviewBusy;b.addEventListener('click',()=>openReview(run,action));
        row.append(b);actions.append(row);
      }
      card.append(actions);
   }
   if(state.agentMcpAvailable&&run.agentActions.length){
      const actions=node('div','review-actions');
      for(const action of run.agentActions){
        const row=node('div','review-action');
        row.append(node('span','muted',GRAPHS[run.graph].find(s=>s.id===action.stageId).label+' · '+AGENT_LABELS[action.agentId]));
        const b=node('button','','Pair agent');b.type='button';b.disabled=busy||reading;
        b.addEventListener('click',()=>openAgentPair(run,action));row.append(b);actions.append(row);
      }
      card.append(actions);
   }
   if(state.retryAvailable&&run.retryActions.length){
      const actions=node('div','review-actions');
      for(const action of run.retryActions){
        const row=node('div','review-action');
        row.append(node('span','muted',GRAPHS[run.graph].find(s=>s.id===action.stageId).label+' · Rejected, attempt '+action.expectedAttempt));
        const b=node('button','','Retry stage');b.type='button';b.disabled=busy||reading||retryBusy;
        b.addEventListener('click',()=>openRetry(run,action));row.append(b);actions.append(row);
      }
      card.append(actions);
   }
   f.append(card);
 }
 dom['run-list'].replaceChildren(f);
 dom['run-empty'].hidden=rows.length!==0;
 dom['run-empty'].textContent=search?'No matching runs.':'No local runs yet.';
}
function renderGenericServerRuns(){
 const search=dom['run-search'].value.toLocaleLowerCase().trim();
 const rows=(serverSnapshot?.runs??[]).filter(run=>!search||run.runId.toLocaleLowerCase().includes(search));
 dom['run-count'].textContent=String(rows.length);
 const f=document.createDocumentFragment();
 for(const run of rows){
   const card=node('article','run-card server-card');
   const info=node('div','run-info');
   info.append(node('div','run-title',run.runId));
   const meta=node('div','run-meta');
   meta.append(node('span','',CATALOG.find(x=>x.id===framework)?.label??''),node('span','','·'),node('span','','Server'));
   info.append(meta);
   const side=node('div','run-side');
   side.append(node('span','badge','Read-only list'));
   appendServerDeleteReview(side,run);
   card.append(info,side);f.append(card);
 }
 dom['run-list'].replaceChildren(f);
 dom['run-empty'].hidden=rows.length!==0;
 dom['run-empty'].textContent=search?'No matching server runs.':'No runs in the current server list.';
}
function renderServerRuns(){
 if(isGenericFramework(framework)){renderGenericServerRuns();return;}
 const projection=serverSnapshot;
 const search=dom['run-search'].value.toLocaleLowerCase().trim();
 const rows=(projection?.runs??[]).filter(run=>!search||[run.runId,graphLabel(run.graph)].some(t=>t.toLocaleLowerCase().includes(search)));
 dom['run-count'].textContent=String(rows.length);
 const f=document.createDocumentFragment();
 for(const run of rows){
   const card=node('article','run-card server-card');
   const info=node('div','run-info');
   info.append(node('div','run-title',run.runId));
   const meta=node('div','run-meta');
   meta.append(node('span','',graphLabel(run.graph)),node('span','','·'),node('span','','Server'),node('span','','·'),node('span','',run.revision===null?'Revision unavailable':`Revision ${run.revision}`));
   info.append(meta);
   const side=node('div','run-side');
   side.append(node('span','badge',`${run.steps.filter(x=>x.state==='done').length}/${run.steps.length} steps`));
   appendServerDeleteReview(side,run);
   const stages=node('div','server-stage-list');
   for(const [index,step] of run.steps.entries()){
      const row=node('div','server-stage');
      row.append(node('span','',GRAPHS[run.graph][index].label),node('span','muted',step.agent??'Unassigned'),node('span','badge',step.state==='done'?'Done':step.state==='claimed'?'Claimed':step.state==='blocked'?'Blocked':'Pending'));
      stages.append(row);
   }
   card.append(info,side,stages);f.append(card);
 }
 dom['run-list'].replaceChildren(f);
 dom['run-empty'].hidden=rows.length!==0;
 dom['run-empty'].textContent=search?'No matching server runs.':'No run metadata in this server snapshot.';
}
function renderRuns(){if(mode==='server')renderServerRuns();else renderLocalRuns();}
function renderWorkspace(){
 if(!state.authenticated||!state.workspaceAccess)return;
 const selected=CATALOG.find(f=>f.id===framework)??CATALOG[0];
 dom['account-name'].textContent=state.account.displayName;
 dom['account-role'].textContent=state.account.role;
 dom['server-indicator'].dataset.status=state.serverStatus;
 dom['server-indicator'].setAttribute('aria-label',`Server status: ${state.serverStatus}`);
 dom['context-name'].textContent=selected.label;
 dom['workspace-heading'].textContent=selected.label;
 dom['workspace-subtitle'].textContent=mode==='local'?'Local workspace':'Server workspace';
 for(const button of dom.frameworks.querySelectorAll('button')){
    if(button.dataset.framework===framework)button.setAttribute('aria-current','page');else button.removeAttribute('aria-current');
 }
 dom['mode-local'].setAttribute('aria-pressed',String(mode==='local'));
 dom['mode-server'].setAttribute('aria-pressed',String(mode==='server'));
 dom['refresh'].disabled=busy||reading||serverReading;
 dom['native-cli'].hidden=!state.cliAvailable;
 dom['native-cli'].disabled=busy||reading;
 dom['native-cli-write'].hidden=!(state.cliWriteAvailable&&state.localAvailable&&mode==='local'&&framework==='video');
 dom['native-cli-write'].disabled=busy||reading;
 dom['mcp-open'].hidden=!(state.mcpAvailable&&state.localAvailable&&mode==='local');
 dom['mcp-open'].disabled=busy||reading;
 dom['agent-mcp-open'].hidden=!(state.agentMcpAvailable&&state.localAvailable&&mode==='local');
 dom['agent-mcp-open'].disabled=busy||reading;
 dom['sign-out'].disabled=busy||reading;
 const localReady=mode==='local'&&selected.available&&state.localAvailable;
 const serverReady=mode==='server'&&serverFrameworkAvailable(framework)&&serverSnapshot!==null;
 dom['create-run'].disabled=!(localReady&&state.canCreate||serverReady&&serverLifecycleReady())||busy||reading;
 dom['runs-section'].hidden=!localReady&&!serverReady;
 dom['runs-heading'].textContent=mode==='server'?'Server runs':'Local runs';
 if(mode==='server'){
   if(!serverFrameworkAvailable(framework))dom['workspace-notice'].textContent='This framework is retained in the catalog. Native server view is not enabled for it yet.';
   else if(serverReading)dom['workspace-notice'].textContent='Checking authenticated server workspace…';
   else if(!serverSnapshot)dom['workspace-notice'].textContent='Authenticated server metadata is unavailable. No local or cached run data substitutes for it.';
   else {
     const observed=serverSnapshot.freshness.observedAt;
     const label=serverSnapshot.freshness.stale?'Stale server snapshot':'Verified server snapshot';
     const lifecycleText=state.serverLifecycleAvailable?' · Lifecycle actions require an exact native review.':'';
     const listText=isGenericFramework(framework)?(state.serverLifecycleAvailable?' · Read-only list. Run details are not available.':' · Read-only list. Run details and server actions are not available.'):(state.serverLifecycleAvailable?' · Read-only run status.':' · Read-only. Server actions are not enabled here.');
     dom['workspace-notice'].textContent=label+(observed?` · Observed ${observed}`:'')+listText+lifecycleText+(opNotice?' · '+opNotice:'');
   }
 }
 else if(!selected.available)dom['workspace-notice'].textContent='This framework is retained in the catalog. Local execution is not enabled for it yet.';
 else if(!state.localAvailable)dom['workspace-notice'].textContent=state.localReason;
 else if(opNotice)dom['workspace-notice'].textContent=opNotice;
 else dom['workspace-notice'].textContent='Runs and artifacts stay on this device. No automatic cloud synchronization.';
 if(localReady||serverReady)renderRuns();
 else{dom['run-list'].replaceChildren();dom['run-count'].textContent='';dom['run-empty'].textContent='';dom['run-empty'].hidden=true;}
}
function applyState(raw){
 const next=normalizeState(raw);
 if(next.connected)firstConnectionObserved=true;
 // Never retain prior account/run data through disconnection or sign-out.
 const marker=next.authenticated?JSON.stringify([next.account,next.sessionGeneration,next.workspaceAccess]):null;
 if(next.authenticated){
   sessionNeedsRefresh=false;
   freshUntil=Date.now()+next.freshForSeconds*1000;lastForegroundCheck=Date.now();
 }else{
   // New native responses distinguish a retained, unverified session from
   // an authoritative signed-out state. Older/malformed responses retain the
   // conservative refresh/revoke path after previously verified access.
   if(next.sessionRecoveryPending===true)sessionNeedsRefresh=true;
   else if(next.connected&&next.sessionRecoveryPending===false)sessionNeedsRefresh=false;
   else if(state.authenticated)sessionNeedsRefresh=true;
   freshUntil=0;
   clearFreshTimer();
 }
 if(marker!==sessionMarker){
   vaultNotice='';
   mode='local';framework='video';opNotice='';dom['run-search'].value='';deleteTarget=null;clearServer();clearMcp(true);clearReview(true);clearAgentPair(true);clearRetry(true);clearServerLifecycle(true);serverLifecycleBlocked=false;
   if(dom['create-dialog'].open)dom['create-dialog'].close();
   if(dom['delete-dialog'].open)dom['delete-dialog'].close();
 }
 if(next.mcpTransport!==state.mcpTransport){clearMcp(true);clearAgentPair(true);}
 if(!next.mcpAvailable||!next.localAvailable||!next.workspaceAccess)clearMcp(true);
 if(!next.agentMcpAvailable||!next.localAvailable||!next.workspaceAccess)clearAgentPair(true);
 if(reviewTarget&&!reviewTargetCurrent(next))clearReview(true);
 if(retryTarget&&!retryTargetCurrent(next))clearRetry(true);
 if(!next.serverLifecycleAvailable||!next.workspaceAccess)clearServerLifecycle(true);
 if(marker!==sessionMarker||!next.authenticated||!next.workspaceAccess){
   dom['run-list'].replaceChildren();dom['run-count'].textContent='';dom['run-empty'].textContent='';
   dom['account-name'].textContent='';dom['account-role'].textContent='';dom['server-indicator'].dataset.status='unknown';dom['server-indicator'].setAttribute('aria-label','Server status unknown');
   dom['workspace-notice'].textContent='';dom['delete-description'].textContent='';
   dom['delete-error'].textContent='';dom['create-error'].textContent='';
   dom['run-id'].value='';dom.topic.value='';dom['reference-url'].value='';
   dom['assignments'].replaceChildren();
 }
 sessionMarker=marker;state=next;
 if(next.authPending&&next.pairing)setAuthDeadline(next.pairing);
 else if(!next.authPending)clearPending();
 renderAuth();renderWorkspace();if(dom['agent-pair-dialog'].open)renderAgentPair();schedulePending();scheduleFreshExpiry();
}
async function refreshState(showError=true){
 if(reading||document.visibilityState!=='visible')return false;
 initialReadAttempted=true;
 if(mode==='server')clearServer();
 reading=true;renderAuth();renderWorkspace();
 try{
   const reply=await transport.call('local_workspace_state');
   if(document.visibilityState!=='visible'){
     // An initial authoritative signed-out response may arrive before the
     // startup window is shown. Do not turn that into a phantom session.
     const hidden=normalizeState(reply);
     sessionNeedsRefresh=sessionNeedsRefresh||state.authenticated||state.authPending||hidden.authenticated||hidden.authPending||hidden.sessionRecoveryPending===true;
     applyState(null);return false;
   }
   applyState(reply);
   return state.connected;
 }catch{
   // Drop account data; do not show raw transport error or retain stale access.
   // If browser pairing was in flight, polling stops; user may retry refresh.
   clearPending();
   applyState(null);
   if(showError)dom['auth-detail'].textContent='The native workspace did not respond. Refresh or reopen Pidailey.';
   return false;
 }finally{
   reading=false;renderAuth();renderWorkspace();
   // The native preview is initially hidden while its bundled page loads.
   // Some WebViews signal visibility before the first IPC settles; consume
   // at most one explicit foreground event if that first call failed.
   if(firstDisplayRetryQueued){
     firstDisplayRetryQueued=false;
     if(!firstConnectionObserved&&!firstDisplayRetryUsed&&document.visibilityState==='visible'&&!busy)foregroundReturn();
   }
 }
}
async function refreshServer(){
 if(!freshWorkspace()||!serverFrameworkAvailable(framework)||mode!=='server'||serverReading||document.visibilityState!=='visible')return;
 const epoch=++serverEpoch, marker=sessionMarker, requested=framework;
 serverReading=true;serverSnapshot=null;renderWorkspace();
 try{
   const reply=requested==='video'?await transport.call('native_server_runs'):await transport.call('native_server_framework_runs',{pipeline:requested});
   if(serverEpoch===epoch&&sessionMarker===marker&&freshWorkspace()&&framework===requested&&serverFrameworkAvailable(requested)&&mode==='server'&&document.visibilityState==='visible'){
      const projection=requested==='video'?normalizeServerRuns(reply):normalizeServerFrameworkRuns(reply,requested);
      if(projection)serverSnapshot=projection;
      else{sessionNeedsRefresh=true;applyState(null);}
   }
 }catch{
   if(serverEpoch===epoch&&sessionMarker===marker){
      // An auth/transport failure may mean revocation. Never reveal locally
      // cached account/run records while guessing the prior session still holds.
      sessionNeedsRefresh=true;applyState(null);
   }
 }finally{
   if(serverEpoch===epoch){serverReading=false;renderWorkspace();}
 }
}
async function refreshView(){
 opNotice='';serverLifecycleBlocked=false;
 const confirmed=await refreshState();
 if(confirmed&&mode==='server')await refreshServer();
}
async function sessionAction(action){
 if(busy||reading||document.visibilityState!=='visible'||!transport.available)return;
 const signedOut=availableSavedSession();
 const verified=!signedOut&&freshAccount()&&state.sessionVaultAvailable;
 if(action==='resume'?!signedOut:action==='remember'?(!verified||state.sessionRemembered):action==='forget'?(!signedOut&&(!verified||!state.sessionRemembered)):true)return;
 const marker=sessionMarker;
 vaultNotice='';busy=true;renderAuth();renderWorkspace();
 let commandOk=false;
 try{await transport.call('native_session_'+action);commandOk=true;}
 catch{/* native readback is authoritative; errors are not exposed */}
 finally{
   // Always read the native state after the user command. No tokens, implied
   // restoration or retry loop. A hidden return must not reveal account data.
   const visible=document.visibilityState==='visible';
   if(!visible){sessionNeedsRefresh=true;applyState(null);}
   const confirmed=visible&&await refreshState(false);
   if(action==='resume'){
     if(!confirmed||!state.authenticated)vaultNotice='Saved session could not be verified. Refresh or sign in again.';
   }else if(action==='remember'){
     if(marker===sessionMarker&&confirmed&&state.sessionRemembered&&commandOk)vaultNotice='Session saved on this device.';
     else if(marker===sessionMarker||!state.authenticated)vaultNotice='Session storage could not be confirmed.';
   }else{
     const sameAccount=marker===sessionMarker||!state.authenticated;
     if(sameAccount&&confirmed&&commandOk&&(!state.authenticated||state.sessionVaultAvailable)&&!state.sessionRemembered&&!state.savedSessionAvailable)vaultNotice='Saved session is no longer available.';
     else if(sameAccount)vaultNotice='Forgetting the saved session could not be confirmed.';
   }
   busy=false;renderAuth();renderWorkspace();
 }
}
async function signIn(){
 if(busy||reading||state.authenticated||sessionNeedsRefresh||!transport.available||document.visibilityState!=='visible')return;
 busy=true;vaultNotice='';renderAuth();
 try{
   const reply=await transport.call('native_login');
   const pairing=pendingPairing(reply);
   if(pairing){
      state={...state,connected:true,authenticated:false,authPending:true,pairing};
      setAuthDeadline(pairing);
      renderAuth();schedulePending();
   }
   await refreshState();
 }catch{clearPending();applyState(null);}
 finally{busy=false;renderAuth();renderWorkspace();}
}
async function signOut(){
 if(busy||reading||!(state.authenticated||state.authPending||sessionNeedsRefresh)||document.visibilityState!=='visible')return;
 busy=true;vaultNotice='';clearPending();applyState(null);
 let confirmed=false;
 try{await transport.call('native_logout');sessionNeedsRefresh=false;confirmed=true;}
 catch{ /* do not restore or leak previous cached data */ }
 finally{busy=false;await refreshState();if(state.authenticated)setNotice('Sign-out was not confirmed. Please try again.');else if(!confirmed){dom['auth-detail'].textContent='Local workspace access is hidden. Server or saved-session revocation could not be confirmed.';}}
}
async function openCli(){
 if(busy||reading||!freshWorkspace()||!state.localAvailable||!state.cliAvailable||document.visibilityState!=='visible')return;
 busy=true;renderWorkspace();
 try{
   await transport.call('native_cli');
   // Native command is responsible for authenticated fixed terminal launch.
   // Do not claim an OS window exists merely from command acceptance.
   await refreshState(false);
   if(state.authenticated)setNotice('Read-only Local SDK terminal launch requested.');
 }catch{await refreshState(false);if(state.authenticated)setNotice('The native SDK terminal could not be opened.');}
 finally{busy=false;renderAuth();renderWorkspace();}
}
async function openCliWrite(){
 if(busy||reading||!freshWorkspace()||!state.localAvailable||!state.cliWriteAvailable||
    mode!=='local'||framework!=='video'||document.visibilityState!=='visible')return;
 const marker=sessionMarker,selected=framework;
 busy=true;setNotice('Confirm temporary Local SDK write access in the native dialog.');
 let result=null;
 try{
   // No renderer approval, credentials, account, path or permission field.
   // The native OS consent modal and child authentication are authoritative.
   result=normalizeCliWriteReply(await transport.call('native_cli_write_request'));
 }catch{/* No alternate launch path or authority fallback. */}
 finally{
   if(document.visibilityState!=='visible'){
      sessionNeedsRefresh=true;applyState(null);
   }else{
      const checked=await refreshState(false);
      if(checked&&state.authenticated&&sessionMarker===marker&&mode==='local'&&framework===selected){
         if(result==='opened')setNotice('Temporary Local SDK write session opened.');
         else if(result==='cancelled')setNotice('Local SDK write request cancelled. No write session was opened.');
         else setNotice('The native Local SDK write session could not be confirmed.');
      }
   }
   busy=false;renderAuth();renderWorkspace();
 }
}
function serverLifecycleReady(){
 return state.authenticated&&state.workspaceAccess&&state.serverLifecycleAvailable&&mode==='server'&&serverFrameworkAvailable(framework)&&
   !!serverSnapshot&&serverSnapshot.freshness.stale===false&&!serverLifecycleBlocked;
}
function appendServerDeleteReview(side,row){
 if(!serverLifecycleReady())return;
 const b=node('button','','Review deletion');b.type='button';b.disabled=busy||reading||serverLifecycleBusy;
 b.setAttribute('aria-label','Review deletion eligibility for '+row.runId);
 b.addEventListener('click',()=>openServerDelete(row));side.append(b);
}
function serverLifecycleAllowed(){
 return freshWorkspace()&&state.serverLifecycleAvailable&&mode==='server'&&serverFrameworkAvailable(framework)&&
   document.visibilityState==='visible'&&serverLifecycleScope?.marker===sessionMarker&&serverLifecycleScope?.pipeline===framework;
}
function clearServerLifecycleTimer(){clearTimeout(serverLifecycleTimer);serverLifecycleTimer=null;}
function scrubServerReview(){
 clearServerLifecycleTimer();serverLifecycleReview=null;serverLifecycleDeadline=0;
 dom['server-lifecycle-review'].hidden=true;
 for(const id of ['server-review-run','server-review-head','server-review-revision','server-review-instance','server-review-consequence','server-confirm-label','server-quote','server-review-expiry'])dom[id].textContent='';
 dom['server-reviewed-fields'].replaceChildren();dom['server-confirm-check'].checked=false;dom['server-confirm-quote'].value='';
 dom['server-lifecycle-confirm'].hidden=true;dom['server-lifecycle-confirm'].disabled=true;
}
function clearServerLifecycle(close=false){
 serverLifecycleEpoch++;serverLifecycleScope=null;serverLifecycleBusy=false;scrubServerReview();
 dom['server-lifecycle-inputs'].hidden=true;dom['server-lifecycle-prepare'].hidden=true;dom['server-input-safe'].checked=false;
 for(const id of ['server-run-id','server-topic','server-reference','server-brief','server-effort'])dom[id].value='';
 for(const id of ['server-lifecycle-context','server-lifecycle-status','server-lifecycle-error'])dom[id].textContent='';
 for(const input of Object.values(serverGenericInputs))input.value='';
 serverGenericInputs={};dom['server-generic-fields'].replaceChildren();dom['server-generic-fields'].hidden=true;dom['server-video-fields'].hidden=true;
 if(close&&dom['server-lifecycle-dialog'].open)dom['server-lifecycle-dialog'].close();
}
function renderServerIntakeFields(){
 const format=dom['server-format'].value;
 const originalOption=dom['server-run-type'].querySelector('[value="original"]');
 if(originalOption)originalOption.disabled=format==='clip';
 if(format==='clip')dom['server-run-type'].value='reference';
 const reference=dom['server-run-type'].value==='reference';
 dom['server-topic-field'].hidden=reference;dom['server-reference-field'].hidden=!reference;
 dom['server-effort-field'].hidden=format==='clip';
 if(format==='clip')dom['server-effort'].value='';
}
function selectedServerCreateIntent(){
 if(!serverLifecycleScope||serverLifecycleScope.action!=='create')return {ok:false,message:'Select a Server framework.'};
 return buildServerLifecycleIntent({action:'create',pipeline:framework,run:dom['server-run-id'].value.trim(),
   format:dom['server-format'].value,runType:dom['server-run-type'].value,topic:dom['server-topic'].value,
   referenceUrl:dom['server-reference'].value,brief:dom['server-brief'].value,effort:dom['server-effort'].value,
   objective:serverGenericInputs.objective?.value,inputs:Object.fromEntries(Object.entries(serverGenericInputs).filter(([k])=>k!=='objective').map(([k,v])=>[k,v.value]))});
}
function renderServerLifecycle(){
 if(!dom['server-lifecycle-dialog'].open)return;
 const blocked=serverLifecycleBusy||busy||reading;
 const intent=selectedServerCreateIntent();
 const alreadyExists=intent.ok&&serverSnapshot?.runs.some(r=>r.runId===intent.intent.run);
 dom['server-lifecycle-prepare'].disabled=blocked||!intent.ok||!!alreadyExists||dom['server-input-safe'].checked!==true||!serverLifecycleReady();
 const current=serverLifecycleReview;
 const expired=!!current&&serverLifecycleDeadline<=Date.now();
 const confirm=buildServerLifecycleConfirmation(current,dom['server-confirm-quote'].value,dom['server-confirm-check'].checked===true,dom['server-confirm-check'].checked===true);
 dom['server-lifecycle-confirm'].hidden=!current;
 dom['server-lifecycle-confirm'].disabled=blocked||expired||!confirm;
 dom['server-lifecycle-close'].disabled=blocked;dom['server-lifecycle-cancel'].disabled=blocked;
}
function scheduleServerLifecycleExpiry(){
 clearServerLifecycleTimer();
 if(!serverLifecycleReview||!dom['server-lifecycle-dialog'].open||document.visibilityState!=='visible')return;
 const seconds=Math.max(0,Math.ceil((serverLifecycleDeadline-Date.now())/1000));
 if(seconds===0){
   if(!serverLifecycleBusy){scrubServerReview();dom['server-lifecycle-status'].textContent='The exact review expired. Close and refresh.';renderServerLifecycle();}
   return;
 }
 dom['server-review-expiry'].textContent=`Review expires in ${Math.floor(seconds/60)}:${String(seconds%60).padStart(2,'0')}`;
 serverLifecycleTimer=setTimeout(scheduleServerLifecycleExpiry,Math.min(1000,Math.max(1,serverLifecycleDeadline-Date.now())));
}
function openServerCreate(){
 if(busy||reading||!freshWorkspace()||!serverLifecycleReady()||document.visibilityState!=='visible')return;
 clearServerLifecycle(false);serverLifecycleScope={marker:sessionMarker,pipeline:framework,action:'create'};
 dom['server-lifecycle-heading'].textContent='Create Server run';
 dom['server-lifecycle-context'].textContent=CATALOG.find(f=>f.id===framework).label+' · Server';
 dom['server-lifecycle-status'].textContent='Enter public-safe inputs. Review them before committing anything.';
 dom['server-lifecycle-inputs'].hidden=false;dom['server-lifecycle-prepare'].hidden=false;
 dom['server-run-id'].maxLength=framework==='video'?100:64;
 dom['server-format'].value='short';dom['server-run-type'].value='original';
 if(framework==='video'){dom['server-video-fields'].hidden=false;renderServerIntakeFields();}
 else{
   const spec=serverGenericDefinition(framework),fragment=document.createDocumentFragment();
   if(!spec){clearServerLifecycle(false);return;}
   for(const field of [{id:'objective',label:spec.objectiveLabel,type:'textarea',required:true},...spec.inputFields]){
     const wrapper=node('div'),label=node('label','',field.label+(field.required?'':' (optional)'));
     const input=node(field.type==='textarea'?'textarea':'input');input.id='server-generic-'+field.id;label.htmlFor=input.id;
     input.maxLength=12000;input.required=field.required;if(field.type==='textarea')input.rows=3;
     input.addEventListener('input',renderServerLifecycle);input.addEventListener('change',renderServerLifecycle);serverGenericInputs[field.id]=input;
     wrapper.append(label,input);fragment.append(wrapper);
   }
   dom['server-generic-fields'].replaceChildren(fragment);dom['server-generic-fields'].hidden=false;
 }
 dom['server-lifecycle-dialog'].showModal();renderServerLifecycle();dom['server-run-id'].focus();
}
async function openServerDelete(row){
 if(busy||reading||!freshWorkspace()||!serverLifecycleReady()||document.visibilityState!=='visible'||
    !serverSnapshot.runs.some(r=>r.runId===row.runId))return;
 const built=buildServerLifecycleIntent({action:'delete',pipeline:framework,run:row.runId});
 if(!built.ok)return;
 clearServerLifecycle(false);serverLifecycleScope={marker:sessionMarker,pipeline:framework,action:'delete'};
 dom['server-lifecycle-heading'].textContent='Review deletion eligibility';
 dom['server-lifecycle-context'].textContent=CATALOG.find(f=>f.id===framework).label+' · '+row.runId;
 dom['server-lifecycle-status'].textContent='Checking the selected run and creator eligibility. Nothing has been deleted.';
 dom['server-lifecycle-dialog'].showModal();await prepareServerLifecycle(built.intent);
}
function showServerLifecycleReview(review){
 serverLifecycleReview=review;serverLifecycleDeadline=Date.now()+review.expiresIn*1000;
 const r=review.review,i=review.intent;
 dom['server-lifecycle-heading'].textContent=r.action==='delete'?'Delete reviewed Server run':'Review Server creation';
 dom['server-lifecycle-status'].textContent=r.action==='delete'?'Native creator eligibility and exact run identity verified.':'Native review of this exact creation intent is ready.';
 dom['server-lifecycle-review'].hidden=false;
 dom['server-review-run'].textContent=r.pipeline+'/'+r.run;
 dom['server-review-head'].textContent=r.expectedHead;
 dom['server-review-revision'].textContent=r.expectedRevision===0?'New run (revision 0)':String(r.expectedRevision);
 dom['server-review-instance'].textContent=r.creationInstance??'New instance will be assigned';
 const fields=[];
 if(r.action==='create'){
   if(r.pipeline==='video'){
     fields.push(['Format',i.format],['Run type',i.reference?'Reference':'Original'],['Topic',i.topic],['YouTube reference',i.reference],['Brief',i.brief],['Route',i.route],['Visual quality',i.visual_quality?.level]);
   }else{
     const spec=serverGenericDefinition(r.pipeline);
     fields.push([spec.objectiveLabel,i.objective],...spec.inputFields.map(f=>[f.label,i.inputs[f.id]]));
   }
 }
 const fragment=document.createDocumentFragment();
 for(const [label,value] of fields){
   if(value===undefined||value===null||value==='')continue;
   const entry=node('div','server-reviewed-field');entry.append(node('p','muted tiny',label),node('p','',value));fragment.append(entry);
 }
 dom['server-reviewed-fields'].replaceChildren(fragment);
 dom['server-review-consequence'].textContent=r.action==='delete'?'This permanently deletes the exact selected canonical run and its managed run-folder assets where supported. No other run or account is selected.':'This creates canonical Server records with the reviewed public-safe inputs. Storage setup is limited to this run. No agent will be assigned or dispatched.';
 dom['server-confirm-label'].textContent=r.action==='delete'?'I understand this exact run will be deleted.':'I confirm these exact reviewed inputs may be published publicly.';
 dom['server-quote'].textContent=review.quote;
 dom['server-confirm-quote'].value='';dom['server-confirm-check'].checked=false;
 dom['server-lifecycle-confirm'].textContent=r.action==='delete'?'Delete run':'Create run';
 dom['server-lifecycle-confirm'].className=r.action==='delete'?'danger':'primary';
 renderServerLifecycle();scheduleServerLifecycleExpiry();dom['server-confirm-quote'].focus();
}
async function prepareServerLifecycle(intent=null){
 if(serverLifecycleBusy||busy||reading||!serverLifecycleAllowed()||!serverLifecycleReady()||!dom['server-lifecycle-dialog'].open)return;
 if(!intent){
   const built=selectedServerCreateIntent();
   if(!built.ok||dom['server-input-safe'].checked!==true||serverSnapshot.runs.some(r=>r.runId===built.intent.run)){
     dom['server-lifecycle-error'].textContent=built.ok?'Review public-safe inputs and choose a new run ID.':built.message;return;
   }
   intent=built.intent;
 }
 if(intent.action!==serverLifecycleScope.action||intent.pipeline!==framework)return;
 const marker=sessionMarker,epoch=serverLifecycleEpoch;
 serverLifecycleBusy=true;busy=true;
 dom['server-lifecycle-inputs'].hidden=true;dom['server-lifecycle-prepare'].hidden=true;
 for(const id of ['server-run-id','server-topic','server-reference','server-brief','server-effort'])dom[id].value='';
 for(const input of Object.values(serverGenericInputs))input.value='';dom['server-input-safe'].checked=false;
 dom['server-lifecycle-status'].textContent=intent.action==='delete'?'Checking exact creator eligibility…':'Preparing the exact Server creation review…';
 dom['server-lifecycle-error'].textContent='';renderServerLifecycle();renderWorkspace();
 try{
   const raw=await transport.call('native_server_lifecycle_prepare',intent);
   if(epoch!==serverLifecycleEpoch||marker!==sessionMarker||!serverLifecycleAllowed()||!dom['server-lifecycle-dialog'].open)return;
   const reviewed=normalizeServerLifecycleReview(raw,intent);
   if(reviewed)showServerLifecycleReview(reviewed);
   else{scrubServerReview();dom['server-lifecycle-status'].textContent='Exact review unavailable. Close and refresh.';}
 }catch{
   if(epoch===serverLifecycleEpoch&&marker===sessionMarker){
     scrubServerReview();dom['server-lifecycle-status'].textContent=intent.action==='delete'?'Deletion eligibility could not be verified. No deletion was requested.':'Creation review unavailable. No creation was requested.';
   }
 }finally{
   busy=false;if(epoch===serverLifecycleEpoch){serverLifecycleBusy=false;renderServerLifecycle();}renderAuth();renderWorkspace();
 }
}
function cancelServerLifecycle(){
 if(serverLifecycleBusy||busy)return;
 const review=serverLifecycleReview;
 // Explicit visible cancellation discards the native local review only;
 // hidden/session changes instead scrub renderer state and native expiry
 // remains authoritative. No network or automatic mutation on close.
 if(review&&serverLifecycleAllowed())void transport.call('native_server_lifecycle_cancel',{reviewId:review.reviewId}).catch(()=>{});
 clearServerLifecycle(true);
}
async function confirmServerLifecycle(){
 if(serverLifecycleBusy||busy||reading||!serverLifecycleAllowed()||!serverLifecycleReview||serverLifecycleDeadline<=Date.now()||!dom['server-lifecycle-dialog'].open)return;
 const reviewed=serverLifecycleReview;
 const choice=dom['server-confirm-check'].checked===true;
 const request=buildServerLifecycleConfirmation(reviewed,dom['server-confirm-quote'].value,choice,choice);
 if(!request)return;
 const marker=sessionMarker,pipeline=framework;
 busy=true;serverLifecycleBusy=true;clearServerLifecycleTimer();
 dom['server-lifecycle-status'].textContent='Submitting the exact reviewed operation. No automatic retry.';
 renderServerLifecycle();renderWorkspace();
 let receipt=null;
 try{receipt=normalizeServerLifecycleReceipt(await transport.call('native_server_lifecycle_confirm',request),reviewed);}
 catch{/* native consumes this review; never issue another confirm */}
 finally{
   // Do not retain the reviewed public data or typed phrase once sent.
   clearServerLifecycle(true);
   let confirmed=false;
   if(document.visibilityState==='visible'&&marker===sessionMarker&&mode==='server'&&pipeline===framework){
     confirmed=await refreshState(false);
     if(confirmed&&marker===sessionMarker&&mode==='server'&&pipeline===framework)await refreshServer();
   }
   const row=serverSnapshot?.runs.find(x=>x.runId===reviewed.review.run);
   const readback=receipt&&confirmed&&marker===sessionMarker&&mode==='server'&&pipeline===framework&&serverSnapshot?.freshness.stale===false&&
      (receipt.action==='create'?!!row&&(pipeline!=='video'||row.revision===receipt.revision):!row);
   if(readback){
     const text=receipt.action==='create'?(receipt.drivePending?'Server run created. Storage setup pending. No agent dispatched.':'Server run created. No agent dispatched.'):
        (receipt.drivePending?'Server run deleted. Managed storage cleanup pending.':'Server run deletion verified.');
     setNotice(text);
   }else if(confirmed&&marker===sessionMarker&&mode==='server'&&pipeline===framework){
     serverLifecycleBlocked=true;setNotice('Server operation could not be verified. Refresh before another review.');
   }
   busy=false;renderAuth();renderWorkspace();
 }
}
function retryTargetCurrent(candidate=state){
 if(!retryTarget||!candidate.workspaceAccess||!candidate.localAvailable||!candidate.retryAvailable)return false;
 const row=candidate.runs.find(r=>r.runId===retryTarget.runId);
 return !!buildRetryRequest(row,retryTarget,true);
}
function clearRetry(close=false){
 retryEpoch++;retryTarget=null;retryBusy=false;
 dom['retry-context'].textContent='';dom['retry-attempt'].textContent='';dom['retry-error'].textContent='';
 dom['retry-confirm'].checked=false;dom['retry-submit'].disabled=true;
 if(close&&dom['retry-dialog'].open)dom['retry-dialog'].close();
}
function retryAllowed(){return freshWorkspace()&&state.localAvailable&&state.retryAvailable&&mode==='local'&&framework==='video'&&document.visibilityState==='visible'&&retryTargetCurrent();}
function renderRetry(){
 dom['retry-submit'].disabled=retryBusy||busy||reading||!retryTarget||!retryTargetCurrent()||dom['retry-confirm'].checked!==true;
 dom['retry-cancel'].disabled=retryBusy||busy;dom['retry-close'].disabled=retryBusy||busy;
}
function openRetry(run,action){
 if(busy||reading||retryBusy||!freshWorkspace()||!state.retryAvailable||!state.localAvailable||mode!=='local'||framework!=='video'||document.visibilityState!=='visible')return;
 const target=buildRetryTarget(run,action);if(!target)return;
 clearRetry(false);retryTarget=target;
 if(!retryAllowed()){clearRetry(false);return;}
 dom['retry-context'].textContent=target.runId+' · '+GRAPHS[target.graph].find(s=>s.id===target.stageId).label;
 dom['retry-attempt'].textContent=`Rejected attempt ${target.expectedAttempt} → new attempt ${target.expectedAttempt+1}`;
 dom['retry-dialog'].showModal();renderRetry();dom['retry-confirm'].focus();
}
async function submitRetry(){
 if(retryBusy||busy||reading||!retryAllowed()||dom['retry-confirm'].checked!==true)return;
 const row=state.runs.find(r=>r.runId===retryTarget.runId);
 const request=buildRetryRequest(row,retryTarget,true);if(!request)return;
 const marker=sessionMarker,epoch=retryEpoch;let receipt=false;
 busy=true;retryBusy=true;dom['retry-error'].textContent='';renderRetry();renderWorkspace();
 try{
   receipt=retryReceiptMatches(await transport.call('local_retry_rejected',request),request);
 }catch{/* no retry; state readback is authoritative */}
 finally{
   const confirmed=document.visibilityState==='visible'&&await refreshState(false);
   const after=state.runs.find(r=>r.runId===request.runId);
   const exact=receipt&&confirmed&&marker===sessionMarker&&state.retryAvailable&&retryReadbackMatches(after,request);
   if(exact){clearRetry(true);setNotice(`Local attempt ${request.expectedAttempt+1} confirmed. Previous evidence retained.`);}
   else if(epoch===retryEpoch&&marker===sessionMarker&&dom['retry-dialog'].open){
     // Block a second click, including if native accepted but the receipt
     // or state readback could not prove it. Open a fresh review to retry.
     retryTarget=null;dom['retry-confirm'].checked=false;
     dom['retry-error'].textContent='Retry could not be verified. Close and refresh before another retry.';
   }else if(confirmed&&marker===sessionMarker)setNotice('Retry could not be verified. Review the current run before retrying.');
   busy=false;if(epoch===retryEpoch){retryBusy=false;renderRetry();}renderAuth();renderWorkspace();
 }
}
const gateLabel=gate=>({topic:'Topic',storyline:'Storyline',render:'Render',final:'Final review'})[gate]??'Local gate';
function reviewTargetCurrent(candidate=state){
 if(!reviewTarget||!candidate.workspaceAccess||!candidate.localAvailable)return false;
 const run=candidate.runs.find(r=>r.runId===reviewTarget.runId);
 const action=run?.reviewActions.find(a=>a.stageId===reviewTarget.stageId&&a.kind===reviewKind&&a.expectedAttempt===reviewTarget.expectedAttempt);
 const exact=buildReviewTarget(run,action);
 return !!exact&&JSON.stringify(exact)===JSON.stringify(reviewTarget);
}
function clearReview(close=false){
 reviewEpoch++;reviewTarget=null;reviewKind=null;reviewDetails=null;reviewBusy=false;
 dom['review-info'].hidden=true;dom['review-confirm'].checked=false;
 for(const id of ['review-context','review-status','review-agent','review-attempt','review-digest','review-gate-label','review-error'])dom[id].textContent='';
 dom['review-artifacts'].replaceChildren();dom['review-gates'].replaceChildren();
 dom['review-approve'].hidden=true;dom['review-reject'].hidden=true;dom['review-gate-field'].hidden=true;
 if(close&&dom['review-dialog'].open)dom['review-dialog'].close();
}
function reviewAllowed(){return freshWorkspace()&&state.localAvailable&&mode==='local'&&framework==='video'&&document.visibilityState==='visible'&&reviewTargetCurrent();}
function updateReviewButtons(){
 const gates=[...dom['review-gates'].querySelectorAll('input')].filter(i=>i.checked).map(i=>i.value);
 const confirmed=dom['review-confirm'].checked===true;
 dom['review-approve'].hidden=!reviewDetails?.canApprove;
 dom['review-reject'].hidden=!reviewDetails?.canReject;
 dom['review-approve'].disabled=reviewBusy||busy||!buildReviewDecision(reviewDetails,'approve',confirmed,gates);
 dom['review-reject'].disabled=reviewBusy||busy||!buildReviewDecision(reviewDetails,'reject',confirmed,[]);
 dom['review-close'].disabled=reviewBusy||busy;dom['review-cancel'].disabled=reviewBusy||busy;
}
function showReviewDetails(details){
 reviewDetails=details;
 dom['review-status'].textContent=details.manifestIntegrity==='verified'?'Native artifact metadata verified.':'Artifact integrity could not be verified. Approval is unavailable.';
 dom['review-info'].hidden=false;
 dom['review-agent'].textContent=AGENT_LABELS[details.agent];
 dom['review-attempt'].textContent=String(details.target.expectedAttempt);
 dom['review-digest'].textContent=details.reviewSha;
 const files=document.createDocumentFragment();
 for(const a of details.artifacts){
   const item=node('div','review-artifact');
   const title=node('strong','',a.name);
   const stage=GRAPHS[details.target.graph].find(s=>s.id===a.stageId)?.label??a.stageId;
   item.append(title,node('p','muted tiny',a.role+' · '+stage+' · '+a.source+' · '+a.sizeBytes.toLocaleString()+' bytes'),node('code','',a.sha256));
   files.append(item);
 }
 if(!details.artifacts.length)files.append(node('p','muted tiny','No dependency artifact metadata for this gate.'));
 dom['review-artifacts'].replaceChildren(files);
 const gateField=details.kind==='preclaim'||details.requiredReviewGates.length>0;
 dom['review-gate-field'].hidden=!gateField;
 dom['review-gate-label'].textContent=details.kind==='preclaim'?gateLabel(details.requiredGate)+' approval':'Confirm required review gates';
 const checks=document.createDocumentFragment();
 if(details.kind==='review')for(const gate of details.requiredReviewGates){
   const label=node('label','review-check'),check=node('input');
   check.type='checkbox';check.value=gate;check.checked=false;check.addEventListener('change',updateReviewButtons);
   label.append(check,node('span','',gateLabel(gate)));checks.append(label);
 }
 dom['review-gates'].replaceChildren(checks);dom['review-confirm'].checked=false;
 updateReviewButtons();
}
async function openReview(run,action){
 if(busy||reading||reviewBusy||!freshWorkspace()||mode!=='local'||framework!=='video'||document.visibilityState!=='visible')return;
 const target=buildReviewTarget(run,action);if(!target)return;
 clearReview(false);reviewTarget=target;reviewKind=action.kind;
 if(!reviewAllowed()){clearReview(false);return;}
 const marker=sessionMarker,epoch=reviewEpoch;
 dom['review-heading'].textContent=action.kind==='preclaim'?'Approve local gate':'Review local stage';
 dom['review-context'].textContent=run.runId+' · '+GRAPHS[run.graph].find(s=>s.id===target.stageId).label;
 dom['review-status'].textContent='Checking the exact local attempt…';
 reviewBusy=true;dom['review-dialog'].showModal();updateReviewButtons();
 try{
   const raw=await transport.call('local_review_details',target);
   if(epoch!==reviewEpoch||marker!==sessionMarker||!reviewAllowed())return;
   const details=normalizeReviewDetails(raw,target,action.kind);
   if(details)showReviewDetails(details);
   else dom['review-status'].textContent='The exact review details could not be verified. Close and refresh.';
 }catch{
   if(epoch===reviewEpoch&&marker===sessionMarker){
     dom['review-status'].textContent='Review unavailable or changed. Close and refresh.';
   }
 }finally{if(epoch===reviewEpoch){reviewBusy=false;updateReviewButtons();}}
}
async function submitReview(decision){
 if(!reviewDetails||reviewBusy||busy||reading||!reviewAllowed())return;
 const gates=decision==='approve'?[...dom['review-gates'].querySelectorAll('input')].filter(i=>i.checked).map(i=>i.value):[];
 const op=buildReviewDecision(reviewDetails,decision,dom['review-confirm'].checked===true,gates);
 if(!op)return;
 const marker=sessionMarker,epoch=reviewEpoch;
 busy=true;reviewBusy=true;dom['review-error'].textContent='';updateReviewButtons();renderWorkspace();
 let receipt=false;
 try{receipt=reviewReceiptMatches(await transport.call(op.command,op.request),op);}
 catch{/* no retry or acceptance from unverified command */}
 finally{
   const confirmed=document.visibilityState==='visible'&&await refreshState(false);
   const row=state.runs.find(r=>r.runId===op.request.runId&&r.graph===op.request.graph&&r.runInstance===op.request.runInstance);
   const exact=receipt&&confirmed&&marker===sessionMarker&&row?.revision===op.request.expectedRevision+1;
   if(exact){clearReview(true);setNotice(decision==='approve'?'Local approval confirmed.':'Local rejection confirmed.');}
   else if(epoch===reviewEpoch&&marker===sessionMarker&&dom['review-dialog'].open){
     reviewDetails=null;dom['review-info'].hidden=true;dom['review-confirm'].checked=false;
     dom['review-error'].textContent='Decision could not be verified. Close and refresh before another review.';
   }else if(confirmed&&marker===sessionMarker)setNotice('Decision could not be verified. Review the current run before retrying.');
   busy=false;if(epoch===reviewEpoch){reviewBusy=false;updateReviewButtons();}renderAuth();renderWorkspace();
 }
}
function clearAgentPairTimer(){clearTimeout(agentPairTimer);agentPairTimer=null;}
function clearAgentPair(close=false){
 clearAgentPairTimer();agentPairEpoch++;agentPairView=null;agentPairTarget=null;agentPairBusy=false;
 agentPairDeadline=0;agentPairLastStatus=0;agentPairPollCount=0;agentPairDecision=null;agentPairError='';
 dom['agent-pair-command'].value='';dom['agent-pair-command-panel'].hidden=true;dom['agent-pair-scope'].hidden=true;dom['agent-pair-peer'].hidden=true;
 for(const id of ['agent-pair-status','agent-pair-run','agent-pair-stage','agent-pair-agent','agent-pair-attempt','agent-pair-executable','agent-pair-pid','agent-pair-parent','agent-pair-parent-pid','agent-pair-error'])dom[id].textContent='';
 for(const id of ['agent-pair-approve','agent-pair-reject','agent-pair-cancel'])dom[id].hidden=true;
 if(close&&dom['agent-pair-dialog'].open)dom['agent-pair-dialog'].close();
}
function agentPairAllowed(){return freshWorkspace()&&state.localAvailable&&state.agentMcpAvailable&&mode==='local'&&framework==='video'&&document.visibilityState==='visible';}
function agentTargetCurrent(candidate,phase){
 if(!candidate)return false;
 const run=state.runs.find(r=>r.runId===candidate.runId&&r.graph===candidate.graph&&r.runInstance===candidate.runInstance);
 if(!run)return false;
 if(phase==='active')return run.revision>=candidate.expectedRevision;
 const action=run.agentActions.find(a=>a.stageId===candidate.stageId&&a.agentId===candidate.agentId&&a.attempt===candidate.attempt);
 const target=buildAgentTarget(run,action);
 return !!target&&JSON.stringify(target)===JSON.stringify(candidate);
}
function mcpTransportLabel(){return state.mcpTransport==='windows_pipe'?'Windows · Local named pipe':state.mcpTransport==='unix_socket'?'Linux · Local Unix socket':'Local transport unavailable';}
function renderAgentPair(){
 if(!dom['agent-pair-dialog'].open)return;
 dom['agent-transport-description'].textContent=mcpTransportLabel()+' · One assigned local stage. Separate from read-only MCP.';
 const v=agentPairView,phase=v?.phase,expired=!!v&&phase!=='ended'&&agentPairDeadline<=Date.now();
 const current=v?.target&&agentTargetCurrent(v.target,phase);
 const seconds=Math.max(0,Math.ceil((agentPairDeadline-Date.now())/1000));
 const confirm=phase==='confirmScope',peer=phase==='approvePeer';
 const decision=confirm?v?.confirmationId:peer?v?.attemptId:null;
 const pending=!!decision&&(agentPairDecision===decision||v.decisionPending);
 const actionable=(confirm||peer)&&!expired&&current&&!pending;
 const unavailableTarget=v?.target&&!current;
 dom['agent-pair-status'].textContent=agentPairBusy&&!v?'Checking local agent pairing…':expired?'Pairing status expired. Refresh to check.':
   unavailableTarget?'The selected task has changed. Cancel or refresh pairing.':
   confirm?`Confirm this exact local task scope · ${seconds}s`:phase==='waiting'?`Waiting for the selected external client · ${seconds}s`:
   peer?(pending?'Peer decision submitted; waiting for native verification.':`Client identity requests approval · ${seconds}s`):
   phase==='active'?'Connected · Assigned local agent':phase==='ended'?'No active assigned-agent connection.':'Agent pairing unavailable. Refresh or cancel to check.';
 const show=!!v?.target&&current&&!expired;
 dom['agent-pair-scope'].hidden=!show;
 dom['agent-pair-run'].textContent=show?v.target.runId:'';
 dom['agent-pair-stage'].textContent=show?GRAPHS[v.target.graph].find(s=>s.id===v.target.stageId).label:'';
 dom['agent-pair-agent'].textContent=show?AGENT_LABELS[v.target.agentId]:'';
 dom['agent-pair-attempt'].textContent=show?String(v.target.attempt):'';
 const command=show&&phase==='waiting'?v.command:null;
 dom['agent-pair-command-panel'].hidden=!command;dom['agent-pair-command'].value=command??'';
 dom['agent-pair-command-label'].textContent=v?.commandKind==='config'?'MCP client configuration':'Companion command';
 const showPeer=show&&peer&&v.peer;
 dom['agent-pair-peer'].hidden=!showPeer;
 for(const [id,key] of [['agent-pair-executable','executable'],['agent-pair-pid','pid'],['agent-pair-parent','parentExecutable'],['agent-pair-parent-pid','parentPid']])dom[id].textContent=showPeer?(v.peer[key]??''):'';
 dom['agent-pair-approve'].hidden=!actionable;dom['agent-pair-reject'].hidden=!actionable;
 dom['agent-pair-approve'].textContent=confirm?'Confirm scope':'Approve connection';
 dom['agent-pair-reject'].textContent=confirm?'Reject scope':'Reject connection';
 dom['agent-pair-cancel'].hidden=phase==='ended';
 dom['agent-pair-cancel'].textContent=phase==='active'?'Disconnect':'Cancel pairing';
 dom['agent-pair-error'].textContent=agentPairError;
 for(const id of ['agent-pair-approve','agent-pair-reject','agent-pair-cancel','agent-pair-refresh'])dom[id].disabled=agentPairBusy;
}
function setAgentPair(raw){
 const next=normalizeAgentPair(raw,agentPairTarget,state.mcpTransport);
 if(!next){agentPairView=null;agentPairDeadline=0;agentPairError='Native pairing response could not be verified.';return false;}
 if(next.target&&!agentTargetCurrent(next.target,next.phase)){agentPairView=next;agentPairError='The selected task has changed.';agentPairDeadline=Date.now();return false;}
 const changed=next.phase!==agentPairView?.phase||next.attemptId!==agentPairView?.attemptId||next.confirmationId!==agentPairView?.confirmationId;
 if(changed){agentPairDecision=null;agentPairPollCount=0;}
 if(next.target)agentPairTarget=next.target;else agentPairTarget=null;
 if(next.phase!=='ended'){
   const deadline=Date.now()+next.expiresIn*1000;
   agentPairDeadline=changed?deadline:Math.min(agentPairDeadline,deadline);
 }else agentPairDeadline=0;
 agentPairView=next;agentPairError='';return true;
}
function scheduleAgentPair(){
 clearAgentPairTimer();
 // Windows active expiry is a local display deadline, not a status poll.
 if(document.visibilityState==='visible'&&dom['agent-pair-dialog'].open&&agentPairView?.phase==='active'&&agentPairView.transport==='windows_pipe'){
   if(agentPairDeadline>Date.now())agentPairTimer=setTimeout(()=>{agentPairTimer=null;if(document.visibilityState==='visible'&&dom['agent-pair-dialog'].open){renderAgentPair();if(agentPairDeadline>Date.now())scheduleAgentPair();}},Math.max(1,agentPairDeadline-Date.now()));
   return;
 }
 if(document.visibilityState!=='visible'||!dom['agent-pair-dialog'].open||!agentPairView||
    !['confirmScope','waiting','approvePeer'].includes(agentPairView.phase)||agentPairDeadline<=Date.now()||agentPairPollCount>=32)return;
 agentPairTimer=setTimeout(()=>{
    agentPairTimer=null;
    if(!dom['agent-pair-dialog'].open||!agentPairAllowed())return;
    renderAgentPair();
    if(agentPairDeadline<=Date.now())return;
    if(!agentPairBusy&&Date.now()-agentPairLastStatus>=4000){agentPairPollCount++;void agentPairRequest('native_agent_mcp_status');}
    else scheduleAgentPair();
 },1000);
}
async function agentPairRequest(command,request){
 if(!dom['agent-pair-dialog'].open||agentPairBusy||!agentPairAllowed())return;
 const marker=sessionMarker,epoch=agentPairEpoch;agentPairBusy=true;renderAgentPair();
 if(command==='native_agent_mcp_status')agentPairLastStatus=Date.now();
 try{
   const raw=await transport.call(command,request);
   if(epoch!==agentPairEpoch||marker!==sessionMarker||!dom['agent-pair-dialog'].open||!agentPairAllowed())return;
   setAgentPair(raw);agentPairLastStatus=Date.now();
 }catch{
   if(epoch===agentPairEpoch&&marker===sessionMarker){
      agentPairView=null;agentPairDeadline=0;agentPairError='Native agent pairing could not be verified. Refresh or cancel pairing.';
   }
 }finally{if(epoch===agentPairEpoch){agentPairBusy=false;renderAgentPair();scheduleAgentPair();}}
}
async function openAgentPair(run=null,action=null){
 if(busy||reading||!agentPairAllowed()||dom['mcp-dialog'].open)return;
 const target=run?buildAgentTarget(run,action):null;
 if(run&&!target)return;
 clearAgentPair(false);agentPairTarget=target;
 dom['agent-pair-dialog'].showModal();
 await agentPairRequest(target?'native_agent_mcp_prepare':'native_agent_mcp_status',target??undefined);
}
function agentPairDecisionClick(approve){
 const v=agentPairView,id=v?.phase==='confirmScope'?v.confirmationId:v?.attemptId;
 if(agentPairBusy||!agentPairAllowed()||agentPairDeadline<=Date.now()||!agentTargetCurrent(v?.target,v?.phase)||agentPairDecision===id)return;
 const op=buildAgentPairDecision(v,approve);
 if(op){agentPairDecision=id;renderAgentPair();void agentPairRequest(op.command,op.request);}
}
function clearMcpTimer(){clearTimeout(mcpTimer);mcpTimer=null;}
function clearMcp(closeDialog=false){
 clearMcpTimer();mcpEpoch++;mcpView=null;mcpBusy=false;mcpDeadline=0;mcpError='';mcpLastStatus=0;mcpPollCount=0;mcpLocalDecision=null;
 dom['mcp-command'].value='';dom['mcp-command-panel'].hidden=true;
 dom['mcp-peer'].hidden=true;
 for(const id of ['mcp-peer-executable','mcp-peer-pid','mcp-parent-executable','mcp-parent-pid','mcp-error','mcp-status'])dom[id].textContent='';
 dom['mcp-start'].hidden=true;dom['mcp-deny'].hidden=true;dom['mcp-approve'].hidden=true;dom['mcp-cancel'].hidden=true;
 if(closeDialog&&dom['mcp-dialog'].open)dom['mcp-dialog'].close();
}
function mcpAllowed(){return freshWorkspace()&&state.localAvailable&&state.mcpAvailable&&mode==='local'&&document.visibilityState==='visible';}
function renderMcp(){
 if(!dom['mcp-dialog'].open)return;
 dom['mcp-transport-description'].textContent=mcpTransportLabel()+' · Read-only local metadata. No agent execution, file uploads or server access.';
 const phase=mcpView?.phase;
 const pending=phase==='waiting'||phase==='approve';
 const expired=(pending||phase==='active'&&mcpView?.transport==='windows_pipe')&&mcpDeadline<=Date.now();
 const seconds=expired?0:Math.max(0,Math.ceil((mcpDeadline-Date.now())/1000));
 const decisionPending=phase==='approve'&&(mcpView.decisionPending||mcpLocalDecision===mcpView.attemptId);
 const validApproval=phase==='approve'&&mcpView.peer&&!expired&&!decisionPending;
 dom['mcp-status'].textContent=mcpBusy&&!mcpView?'Checking local companion…':
    phase==='waiting'?(expired?'Pairing expired. Refresh to check current status.':`Waiting for your trusted MCP client · ${seconds}s`):
    phase==='approve'?(expired?'Approval expired. Refresh to check current status.':decisionPending?'Approval submitted; waiting for native verification.':`Connection requests your approval · ${seconds}s`):
    phase==='active'?(expired?'Connection status expired. Refresh to check.':'Connected · Read-only metadata'):phase==='ended'?'No active MCP connection.':'Local MCP status unavailable.';
 dom['mcp-command-panel'].hidden=!mcpView?.command||expired;
 dom['mcp-command-label'].textContent=mcpView?.commandKind==='config'?'MCP client configuration':'Companion command';
 dom['mcp-command'].value=!expired?(mcpView?.command??''):'';
 dom['mcp-peer'].hidden=!(mcpView?.peer&&(phase==='approve'||phase==='active')&&!expired);
 for(const [id,key] of [['mcp-peer-executable','executable'],['mcp-peer-pid','pid'],['mcp-parent-executable','parentExecutable'],['mcp-parent-pid','parentPid']])dom[id].textContent=!expired?(mcpView?.peer?.[key]??''):'';
 dom['mcp-error'].textContent=mcpError;
 dom['mcp-start'].hidden=phase!=='ended';
 dom['mcp-approve'].hidden=!validApproval;
 dom['mcp-deny'].hidden=!validApproval;
 dom['mcp-cancel'].hidden=!['waiting','approve','active'].includes(phase)&&!(!mcpView&&mcpError);
 dom['mcp-cancel'].textContent=phase==='active'?'Disconnect':'Stop pairing';
 for(const id of ['mcp-start','mcp-deny','mcp-approve','mcp-cancel','mcp-refresh'])dom[id].disabled=mcpBusy;
}
function setMcpView(raw){
 const next=normalizeMcpState(raw,state.mcpTransport);
 if(!next){mcpView=null;mcpDeadline=0;mcpError='The native MCP response could not be verified.';return false;}
 const changed=mcpView?.attemptId!==next.attemptId||mcpView?.phase!==next.phase;
 if(next.attemptId!==mcpView?.attemptId||next.phase!=='approve')mcpLocalDecision=null;
 if(next.phase==='waiting'||next.phase==='approve'||next.phase==='active'&&next.transport==='windows_pipe'){
   const deadline=Date.now()+next.expiresIn*1000;
   mcpDeadline=changed?deadline:Math.min(mcpDeadline,deadline);
   if(changed)mcpPollCount=0;
 }else mcpDeadline=0;
 mcpView=next;mcpError='';
 return true;
}
function scheduleMcp(){
 clearMcpTimer();
 if(document.visibilityState==='visible'&&dom['mcp-dialog'].open&&mcpView?.phase==='active'&&mcpView.transport==='windows_pipe'){
   if(mcpDeadline>Date.now())mcpTimer=setTimeout(()=>{mcpTimer=null;if(document.visibilityState==='visible'&&dom['mcp-dialog'].open){renderMcp();if(mcpDeadline>Date.now())scheduleMcp();}},Math.max(1,mcpDeadline-Date.now()));
   return;
 }
 if(document.visibilityState!=='visible'||!dom['mcp-dialog'].open||!mcpView||!['waiting','approve'].includes(mcpView.phase)||mcpDeadline<=Date.now()||mcpPollCount>=32)return;
 mcpTimer=setTimeout(()=>{
   mcpTimer=null;if(!dom['mcp-dialog'].open||document.visibilityState!=='visible'||!mcpAllowed())return;
   renderMcp();
   if(mcpDeadline<=Date.now())return;
   if(!mcpBusy&&Date.now()-mcpLastStatus>=4000){mcpPollCount++;void mcpRequest('native_mcp_status');}
   else scheduleMcp();
 },1000);
}
async function mcpRequest(command,request){
 if(!dom['mcp-dialog'].open||mcpBusy||!mcpAllowed())return;
 const epoch=mcpEpoch,marker=sessionMarker;
 mcpBusy=true;
 if(command==='native_mcp_status')mcpLastStatus=Date.now();
 renderMcp();
 try{
   const raw=await transport.call(command,request);
   if(epoch!==mcpEpoch||marker!==sessionMarker||!dom['mcp-dialog'].open||document.visibilityState!=='visible'||!mcpAllowed())return;
   setMcpView(raw);mcpLastStatus=Date.now();
 }catch{
   if(epoch===mcpEpoch&&marker===sessionMarker){
     // A native failure may be a revoked identity. Never keep displaying
     // a pairing code, socket, peer approval, or previous private run data.
     sessionNeedsRefresh=true;applyState(null);
   }
 }finally{
   if(epoch===mcpEpoch){mcpBusy=false;renderMcp();scheduleMcp();}
 }
}
function openMcp(){
 if(!mcpAllowed()||busy||reading||dom['agent-pair-dialog'].open)return;
 clearMcp(false);dom['mcp-dialog'].showModal();void mcpRequest('native_mcp_status');
}
function mcpDecision(approve){
 if(mcpBusy||!mcpAllowed()||mcpDeadline<=Date.now()||mcpLocalDecision===mcpView?.attemptId)return;
 const request=buildMcpDecision(mcpView,approve);
 if(request){mcpLocalDecision=request.attemptId;renderMcp();void mcpRequest('native_mcp_decide',request);}
}
function runInputs(changed=false){
 const fmt=dom.format.value;const original=fmt==='video'||fmt==='short';
 dom['run-type'].querySelector('[value="original"]').disabled=!original;
 if(!original)dom['run-type'].value='reference';
 const type=dom['run-type'].value, graph=graphFor(fmt,type), oldAgents={};
 if(changed)for(const select of dom.assignments.querySelectorAll('select'))oldAgents[select.dataset.stageId]=select.value;
 dom['topic-field'].hidden=type!=='original';dom.topic.disabled=type!=='original';
 dom['reference-field'].hidden=type!=='reference';dom['reference-url'].disabled=type!=='reference';
 dom['create-error'].textContent='';
 const rows=document.createDocumentFragment();
 for(const step of GRAPHS[graph]??[]){
    const row=node('div','assignment-row');
    const label=node('label','',step.label);label.htmlFor=`agent-${step.id}`;
    const select=node('select');select.id=label.htmlFor;select.dataset.stageId=step.id;
    for(const agent of AGENTS){const option=node('option','',AGENT_LABELS[agent]);option.value=agent;select.append(option);}
    select.value=oldAgents[step.id]??step.suggestedAgent;
    if(graph==='clip-v9'&&step.id==='01-autoclip'){select.value='muse';select.disabled=true;}
    row.append(label,select);rows.append(row);
 }
 dom.assignments.replaceChildren(rows);
}
function openCreate(){
 if(!freshWorkspace()||!state.localAvailable||!state.canCreate||mode!=='local'||framework!=='video'||busy||reading||document.visibilityState!=='visible')return;
 dom['create-form'].reset();dom.format.value='video';dom['run-type'].value='original';dom['create-error'].textContent='';runInputs();
 dom['create-dialog'].showModal();dom['run-id'].focus();
}
async function createRun(event){
 event.preventDefault();
 if(!freshWorkspace()||!state.localAvailable||!state.canCreate||mode!=='local'||framework!=='video'||busy||reading||document.visibilityState!=='visible')return;
 const agents=Object.fromEntries([...dom.assignments.querySelectorAll('select')].map(s=>[s.dataset.stageId,s.value]));
 const result=buildCreateRequest({format:dom.format.value,runType:dom['run-type'].value,runId:dom['run-id'].value,topic:dom.topic.value,referenceUrl:dom['reference-url'].value,agents});
 if(!result.ok){dom['create-error'].textContent=result.message;return;}
 const initiatingSession=sessionMarker;busy=true;dom['submit-create'].disabled=true;renderWorkspace();
 try{
   await transport.call('local_create_run',result.request);
   const connected=await refreshState();
   if(connected&&state.authenticated&&sessionMarker===initiatingSession&&state.runs.some(r=>r.runId===result.request.runId&&r.graph===result.request.graph&&r.runType===result.request.runType)){
     dom['create-dialog'].close();setNotice('Local run is ready in your workspace.');
   }else if(dom['create-dialog'].open)dom['create-error'].textContent='Run creation could not be verified. Refresh before retrying.';
 }catch{
   await refreshState(false);
   if(dom['create-dialog'].open)dom['create-error'].textContent='The native workspace did not confirm creation. Review existing runs before trying again.';
 }finally{busy=false;dom['submit-create'].disabled=false;renderAuth();renderWorkspace();}
}
function openDelete(run){
 if(busy||reading||!freshWorkspace()||!state.localAvailable||mode!=='local'||document.visibilityState!=='visible')return;
 const request=buildDeleteRequest(run);if(!request)return;
 deleteTarget=request;
 dom['delete-description'].textContent=`Delete ${request.runId} from this local workspace?`;
 dom['delete-error'].textContent='';
 dom['delete-dialog'].showModal();dom['cancel-delete'].focus();
}
async function deleteRun(){
 if(!deleteTarget||busy||reading||!freshWorkspace()||!state.localAvailable||mode!=='local'||document.visibilityState!=='visible')return;
 const current=state.runs.find(r=>r.runId===deleteTarget.runId);
 const request=buildDeleteRequest(current);
 if(!request||JSON.stringify(request)!==JSON.stringify(deleteTarget)){
   dom['delete-error'].textContent='The run changed. Close this dialog and refresh before deleting.';return;
 }
 const initiatingSession=sessionMarker;busy=true;dom['confirm-delete'].disabled=true;dom['cancel-delete'].disabled=true;renderWorkspace();
 try{
   await transport.call('local_delete_run',request);
   const connected=await refreshState();
   if(connected&&state.authenticated&&sessionMarker===initiatingSession&&!state.runs.some(r=>r.runId===request.runId)){
      dom['delete-dialog'].close();setNotice('Run is no longer listed in the local workspace.');
   }else if(dom['delete-dialog'].open)dom['delete-error'].textContent='Deletion could not be verified. Refresh before retrying.';
 }catch{
   await refreshState(false);
   if(dom['delete-dialog'].open)dom['delete-error'].textContent='Native workspace did not confirm deletion. No retry was sent.';
 }finally{busy=false;dom['confirm-delete'].disabled=false;dom['cancel-delete'].disabled=false;renderAuth();renderWorkspace();}
}
function setMode(next){if(busy||!freshWorkspace()||mode===next)return;mode=next;clearServer();clearMcp(true);clearReview(true);clearAgentPair(true);clearRetry(true);clearServerLifecycle(true);serverLifecycleBlocked=false;opNotice='';dom['run-search'].value='';renderWorkspace();if(next==='server'&&serverFrameworkAvailable(framework))void refreshServer();}
rebuildFrameworks();
async function openNativeSettings(){
 if(document.visibilityState!=='visible'||!transport.available)return;
 try{await transport.call('native_settings');}catch{if(document.visibilityState==='visible'){const target=state.authenticated?dom['workspace-notice']:dom['auth-detail'];target.textContent='Settings unavailable.';}}
}
dom['auth-settings'].addEventListener('click',openNativeSettings);
dom['workspace-settings'].addEventListener('click',openNativeSettings);
dom['sign-in'].addEventListener('click',signIn);
dom['session-resume'].addEventListener('click',()=>sessionAction('resume'));
dom['auth-session-action'].addEventListener('click',()=>sessionAction(availableSavedSession()||state.sessionRemembered?'forget':'remember'));
dom['workspace-session-action'].addEventListener('click',()=>sessionAction(state.sessionRemembered?'forget':'remember'));
dom['auth-refresh'].addEventListener('click',()=>refreshState());
dom['auth-sign-out'].addEventListener('click',signOut);
dom['refresh'].addEventListener('click',refreshView);
dom['native-cli'].addEventListener('click',openCli);
dom['native-cli-write'].addEventListener('click',openCliWrite);
dom['mcp-open'].addEventListener('click',openMcp);
dom['agent-mcp-open'].addEventListener('click',()=>openAgentPair());
dom['agent-pair-close'].addEventListener('click',()=>dom['agent-pair-dialog'].close());
dom['agent-pair-dialog'].addEventListener('close',()=>clearAgentPair(false));
dom['agent-pair-refresh'].addEventListener('click',()=>{void agentPairRequest('native_agent_mcp_status');});
dom['agent-pair-reject'].addEventListener('click',()=>agentPairDecisionClick(false));
dom['agent-pair-approve'].addEventListener('click',()=>agentPairDecisionClick(true));
dom['agent-pair-cancel'].addEventListener('click',()=>{void agentPairRequest('native_agent_mcp_cancel');});
dom['agent-pair-select'].addEventListener('click',()=>{if(agentPairAllowed()&&dom['agent-pair-command'].value)dom['agent-pair-command'].select();});
dom['server-lifecycle-prepare'].addEventListener('click',()=>prepareServerLifecycle());
dom['server-lifecycle-confirm'].addEventListener('click',confirmServerLifecycle);
dom['server-lifecycle-close'].addEventListener('click',cancelServerLifecycle);
dom['server-lifecycle-cancel'].addEventListener('click',cancelServerLifecycle);
dom['server-lifecycle-dialog'].addEventListener('cancel',event=>{event.preventDefault();if(!serverLifecycleBusy&&!busy)cancelServerLifecycle();});
dom['server-lifecycle-dialog'].addEventListener('close',()=>clearServerLifecycle(false));
for(const id of ['server-run-id','server-topic','server-reference','server-brief','server-effort','server-input-safe','server-confirm-check','server-confirm-quote']){
 dom[id].addEventListener('input',renderServerLifecycle);dom[id].addEventListener('change',renderServerLifecycle);
}
for(const id of ['server-format','server-run-type'])dom[id].addEventListener('change',()=>{renderServerIntakeFields();renderServerLifecycle();});
dom['retry-confirm'].addEventListener('change',renderRetry);
dom['retry-close'].addEventListener('click',()=>{if(!retryBusy&&!busy)dom['retry-dialog'].close();});
dom['retry-cancel'].addEventListener('click',()=>{if(!retryBusy&&!busy)dom['retry-dialog'].close();});
dom['retry-dialog'].addEventListener('cancel',event=>{if(retryBusy||busy)event.preventDefault();});
dom['retry-dialog'].addEventListener('close',()=>clearRetry(false));
dom['retry-submit'].addEventListener('click',submitRetry);
dom['review-confirm'].addEventListener('change',updateReviewButtons);
dom['review-close'].addEventListener('click',()=>{if(!reviewBusy&&!busy)dom['review-dialog'].close();});
dom['review-cancel'].addEventListener('click',()=>{if(!reviewBusy&&!busy)dom['review-dialog'].close();});
dom['review-dialog'].addEventListener('cancel',event=>{if(reviewBusy||busy)event.preventDefault();});
dom['review-dialog'].addEventListener('close',()=>clearReview(false));
dom['review-approve'].addEventListener('click',()=>submitReview('approve'));
dom['review-reject'].addEventListener('click',()=>submitReview('reject'));
dom['mcp-close'].addEventListener('click',()=>dom['mcp-dialog'].close());
dom['mcp-dialog'].addEventListener('close',()=>clearMcp(false));
dom['mcp-select'].addEventListener('click',()=>{if(mcpAllowed()&&dom['mcp-command'].value)dom['mcp-command'].select();});
dom['mcp-start'].addEventListener('click',()=>{if(mcpView?.phase==='ended')void mcpRequest('native_mcp_start');});
dom['mcp-refresh'].addEventListener('click',()=>{void mcpRequest('native_mcp_status');});
dom['mcp-cancel'].addEventListener('click',()=>{if(['waiting','approve','active'].includes(mcpView?.phase)||!mcpView&&mcpError)void mcpRequest('native_mcp_cancel');});
dom['mcp-deny'].addEventListener('click',()=>mcpDecision(false));
dom['mcp-approve'].addEventListener('click',()=>mcpDecision(true));
dom['sign-out'].addEventListener('click',signOut);
dom['mode-local'].addEventListener('click',()=>setMode('local'));
dom['mode-server'].addEventListener('click',()=>setMode('server'));
dom['run-search'].addEventListener('input',renderRuns);
dom['create-run'].addEventListener('click',()=>{if(mode==='server')openServerCreate();else openCreate();});
dom['create-form'].addEventListener('submit',createRun);
dom.format.addEventListener('change',()=>runInputs(true));
dom['run-type'].addEventListener('change',()=>runInputs(true));
for(const close of document.querySelectorAll('.close-create'))close.addEventListener('click',()=>{if(!busy)dom['create-dialog'].close();});
dom['cancel-delete'].addEventListener('click',()=>{if(!busy)dom['delete-dialog'].close();});
dom['confirm-delete'].addEventListener('click',deleteRun);
dom['delete-dialog'].addEventListener('close',()=>{deleteTarget=null;});
for(const dialog of [dom['create-dialog'],dom['delete-dialog']])dialog.addEventListener('cancel',event=>{if(busy)event.preventDefault();});
document.addEventListener('visibilitychange',()=>{
 if(document.visibilityState==='visible'){
   foregroundReturn();
 }else{
   firstDisplayRetryQueued=false;
   clearReview(true);clearAgentPair(true);clearRetry(true);clearServerLifecycle(true);
   clearTimeout(pollTimer);pollTimer=null;clearFreshTimer();
   if(serverReading||(mode==='server'&&isGenericFramework(framework))){clearServer();renderWorkspace();}
   clearMcpTimer();
   if(state.mcpTransport==='windows_pipe')clearMcp(true);
   else if(mcpBusy){mcpEpoch++;mcpBusy=false;mcpView=null;mcpDeadline=0;dom['mcp-command'].value='';dom['mcp-peer'].hidden=true;renderMcp();}
 }
});
function foregroundReturn(){
 if(document.visibilityState!=='visible'||busy)return;
 if(reading){
   if(!firstConnectionObserved&&!firstDisplayRetryUsed&&initialReadAttempted)firstDisplayRetryQueued=true;
   return;
 }
 if(!firstConnectionObserved&&!firstDisplayRetryUsed&&initialReadAttempted&&!state.connected){
   firstDisplayRetryUsed=true;lastForegroundCheck=Date.now();void refreshState(false);return;
 }
 if(state.authenticated&&Date.now()>=freshUntil)expireVerified();
 if(dom['mcp-dialog'].open&&mcpView?.phase!=='active'&&mcpAllowed()){
   if(!mcpBusy&&Date.now()-mcpLastStatus>=4000){void mcpRequest('native_mcp_status');}
   else scheduleMcp();
 }
 if(Date.now()-lastForegroundCheck<5000){scheduleFreshExpiry();schedulePending();return;}
 if(sessionNeedsRefresh||!initialReadAttempted){lastForegroundCheck=Date.now();void refreshState(false);return;}
 if(state.authPending){
   renderAuth();
   if(!busy&&!reading&&authDeadline>Date.now()&&Date.now()-lastPoll>=5000&&pollCount<120){lastPoll=Date.now();pollCount++;refreshState(false);}
   schedulePending();
 }else if(state.authenticated){lastForegroundCheck=Date.now();void refreshState(false);}
 else scheduleFreshExpiry();
}
globalThis.addEventListener?.('focus',foregroundReturn);
renderAuth();
if(transport.available)refreshState();
