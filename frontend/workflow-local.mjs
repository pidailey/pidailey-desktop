import {
  CATALOG, GRAPHS, AGENTS, AGENT_LABELS, GRAPH_LABELS,
  graphFor, graphLabel, buildCreateRequest, buildDeleteRequest, unavailableState,
  normalizeState, normalizeServerRuns, normalizeMcpState, buildMcpDecision, pendingPairing, createTransport
} from './workflow-local-model.mjs';

const $=id=>document.getElementById(id);
const dom=Object.fromEntries([
  'auth','auth-heading','auth-detail','pairing-display','pairing-code','pairing-countdown',
  'sign-in','auth-refresh','auth-sign-out','workspace','frameworks','account-name','account-role','sign-out',
  'context-name','workspace-heading','workspace-subtitle','refresh','native-cli','server-indicator','mcp-open','create-run','mode-local',
  'mode-server','workspace-notice','runs-section','runs-heading','run-count','run-search','run-list','run-empty',
  'create-dialog','create-form','run-id','format','run-type','topic-field','topic','reference-field',
  'reference-url','assignments','create-error','submit-create','delete-dialog','delete-description',
  'delete-error','cancel-delete','confirm-delete',
  'mcp-dialog','mcp-close','mcp-status','mcp-command-panel','mcp-command-label','mcp-command','mcp-select','mcp-peer',
  'mcp-peer-executable','mcp-peer-pid','mcp-parent-executable','mcp-parent-pid','mcp-error','mcp-refresh','mcp-start','mcp-deny','mcp-approve','mcp-cancel'
].map(id=>[id,$(id)]));
const transport=createTransport(globalThis.__TAURI_INTERNALS__);
const statusLabels=Object.freeze({local_pending:'Waiting',local_review_complete:'Reviewed locally',assigned:'Waiting',in_progress:'In progress',awaiting_review:'Awaiting review',approved_local:'Reviewed locally',rejected_local:'Review rejected'});
let state=unavailableState(),mode='local',framework='video',busy=false,reading=false;
let sessionMarker=null,opNotice='',deleteTarget=null;
let serverSnapshot=null,serverReading=false,serverEpoch=0;
let freshUntil=0,freshTimer=null,sessionNeedsRefresh=false,lastForegroundCheck=0,initialReadAttempted=false;
let authDeadline=0,authCode=null,pollTimer=null,lastPoll=0,pollCount=0;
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
function renderAuth(){
 const allowed=state.authenticated&&state.workspaceAccess;
 dom.auth.hidden=allowed;dom.workspace.hidden=!allowed;
 if(!allowed){dom['native-cli'].hidden=true;dom['mcp-open'].hidden=true;}
 if(state.authenticated){clearPending();dom['pairing-display'].hidden=true;dom['pairing-code'].textContent='';dom['pairing-countdown'].textContent='';}
 if(allowed){dom['auth-sign-out'].hidden=true;dom['auth-detail'].textContent='';return;}
 const waiting=!state.authenticated&&state.authPending&&authDeadline>Date.now()&&authCode!==null&&pollCount<120;
 let heading,detail;
 if(state.authenticated&&!state.workspaceAccess){
   heading=state.account.status==='pending'?'Access pending':'Workflow access unavailable';
   detail=`Signed in as ${state.account.displayName}. This account does not currently have approved Workflow access.`;
 }else if(sessionNeedsRefresh){
   heading='Verify your session';
   detail='Your previous workspace is hidden until Pidailey verifies your account. Refresh to continue.';
 }else if(!transport.available||!state.connected){
   heading='Workspace unavailable';
   detail='Open the installed Pidailey application to access your workspace. No account or run data has been loaded.';
 }else if(waiting){
   heading='Continue in your browser';
   detail='Sign in using your existing account. Compare the displayed pairing code before approving access, then return to Pidailey.';
 }else if(state.authPending){
   heading='Sign-in not completed';
   detail='The pairing session expired or could not be verified. Refresh or start a new sign-in.';
 }else{
   heading='Sign in to Pidailey';
   detail='Authenticate securely in your browser to open your private workspace.';
 }
 dom['auth-heading'].textContent=heading;
 dom['auth-detail'].textContent=detail;
 dom['sign-in'].hidden=!transport.available||waiting||!state.connected||state.authenticated||sessionNeedsRefresh;
 dom['sign-in'].disabled=busy||reading;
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
function setFramework(id){if(!CATALOG.some(f=>f.id===id)||framework===id)return;framework=id;clearServer();dom['run-search'].value='';opNotice='';renderWorkspace();if(mode==='server'&&framework==='video')void refreshServer();}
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
   card.append(info,side);f.append(card);
 }
 dom['run-list'].replaceChildren(f);
 dom['run-empty'].hidden=rows.length!==0;
 dom['run-empty'].textContent=search?'No matching runs.':'No local runs yet.';
}
function renderServerRuns(){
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
 dom['mcp-open'].hidden=!(state.mcpAvailable&&state.localAvailable&&mode==='local');
 dom['mcp-open'].disabled=busy||reading;
 dom['sign-out'].disabled=busy||reading;
 const localReady=mode==='local'&&selected.available&&state.localAvailable;
 const serverReady=mode==='server'&&selected.available&&serverSnapshot!==null;
 dom['create-run'].disabled=!localReady||!state.canCreate||busy||reading;
 dom['runs-section'].hidden=!localReady&&!serverReady;
 dom['runs-heading'].textContent=mode==='server'?'Server runs':'Local runs';
 if(mode==='server'){
   if(!selected.available)dom['workspace-notice'].textContent='This framework is retained in the catalog. Native server view is not enabled for it yet.';
   else if(serverReading)dom['workspace-notice'].textContent='Checking authenticated server workspace…';
   else if(!serverSnapshot)dom['workspace-notice'].textContent='Authenticated server metadata is unavailable. No local or cached run data substitutes for it.';
   else {
     const observed=serverSnapshot.freshness.observedAt;
     const label=serverSnapshot.freshness.stale?'Stale server snapshot':'Verified server snapshot';
     dom['workspace-notice'].textContent=label+(observed?` · Observed ${observed}`:'')+' · Read-only. Server actions are not enabled here.';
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
 // Never retain prior account/run data through disconnection or sign-out.
 const marker=next.authenticated?JSON.stringify([next.account,next.sessionGeneration,next.workspaceAccess]):null;
 if(next.authenticated){
   sessionNeedsRefresh=false;
   freshUntil=Date.now()+next.freshForSeconds*1000;lastForegroundCheck=Date.now();
 }else{
   if(state.authenticated)sessionNeedsRefresh=true;
   // Native explicitly signed-out state is authoritative. If transport failed
   // after a known login, retain only the ability to revoke/refresh, not data.
   // A signed-out response may also reflect temporary revalidation failure.
   // After a known login keep only the explicit refresh/revoke path until
   // native login is verified again or native logout has completed.
   freshUntil=0;
   clearFreshTimer();
 }
 if(marker!==sessionMarker){
   mode='local';framework='video';opNotice='';dom['run-search'].value='';deleteTarget=null;clearServer();clearMcp(true);
   if(dom['create-dialog'].open)dom['create-dialog'].close();
   if(dom['delete-dialog'].open)dom['delete-dialog'].close();
 }
 if(!next.mcpAvailable||!next.localAvailable||!next.workspaceAccess)clearMcp(true);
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
 renderAuth();renderWorkspace();schedulePending();scheduleFreshExpiry();
}
async function refreshState(showError=true){
 if(reading||document.visibilityState!=='visible')return false;
 initialReadAttempted=true;
 if(mode==='server')clearServer();
 reading=true;renderAuth();renderWorkspace();
 try{
   const reply=await transport.call('local_workspace_state');
   if(document.visibilityState!=='visible'){
     sessionNeedsRefresh=true;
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
 }finally{reading=false;renderAuth();renderWorkspace();}
}
async function refreshServer(){
 if(!freshWorkspace()||framework!=='video'||mode!=='server'||serverReading||document.visibilityState!=='visible')return;
 const epoch=++serverEpoch, marker=sessionMarker;
 serverReading=true;serverSnapshot=null;renderWorkspace();
 try{
   const reply=await transport.call('native_server_runs');
   if(serverEpoch===epoch&&sessionMarker===marker&&freshWorkspace()&&framework==='video'&&mode==='server'&&document.visibilityState==='visible'){
      const projection=normalizeServerRuns(reply);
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
 opNotice='';
 const confirmed=await refreshState();
 if(confirmed&&mode==='server')await refreshServer();
}
async function signIn(){
 if(busy||reading||state.authenticated||sessionNeedsRefresh||!transport.available||document.visibilityState!=='visible')return;
 busy=true;renderAuth();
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
 busy=true;clearPending();applyState(null);
 try{await transport.call('native_logout');sessionNeedsRefresh=false;}
 catch{ /* do not restore or leak previous cached data */ }
 finally{busy=false;await refreshState();if(state.authenticated)setNotice('Sign-out was not confirmed. Please try again.');}
}
async function openCli(){
 if(busy||reading||!freshWorkspace()||!state.localAvailable||!state.cliAvailable||document.visibilityState!=='visible')return;
 busy=true;renderWorkspace();
 try{
   await transport.call('native_cli');
   // Native command is responsible for authenticated fixed terminal launch.
   // Do not claim an OS window exists merely from command acceptance.
   await refreshState(false);
   if(state.authenticated)setNotice('Terminal launch requested.');
 }catch{await refreshState(false);if(state.authenticated)setNotice('The native SDK terminal could not be opened.');}
 finally{busy=false;renderAuth();renderWorkspace();}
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
 const phase=mcpView?.phase;
 const pending=phase==='waiting'||phase==='approve';
 const expired=pending&&mcpDeadline<=Date.now();
 const seconds=expired?0:Math.max(0,Math.ceil((mcpDeadline-Date.now())/1000));
 const decisionPending=phase==='approve'&&(mcpView.decisionPending||mcpLocalDecision===mcpView.attemptId);
 const validApproval=phase==='approve'&&mcpView.peer&&!expired&&!decisionPending;
 dom['mcp-status'].textContent=mcpBusy&&!mcpView?'Checking local companion…':
    phase==='waiting'?(expired?'Pairing expired. Refresh to check current status.':`Waiting for your trusted MCP client · ${seconds}s`):
    phase==='approve'?(expired?'Approval expired. Refresh to check current status.':decisionPending?'Approval submitted; waiting for native verification.':`Connection requests your approval · ${seconds}s`):
    phase==='active'?'Connected · Read-only metadata':phase==='ended'?'No active MCP connection.':'Local MCP status unavailable.';
 dom['mcp-command-panel'].hidden=!mcpView?.command||expired;
 dom['mcp-command-label'].textContent=mcpView?.commandKind==='config'?'MCP client configuration':'Companion command';
 dom['mcp-command'].value=!expired?(mcpView?.command??''):'';
 dom['mcp-peer'].hidden=!(mcpView?.peer&&(phase==='approve'||phase==='active')&&!expired);
 for(const [id,key] of [['mcp-peer-executable','executable'],['mcp-peer-pid','pid'],['mcp-parent-executable','parentExecutable'],['mcp-parent-pid','parentPid']])dom[id].textContent=!expired?(mcpView?.peer?.[key]??''):'';
 dom['mcp-error'].textContent=mcpError;
 dom['mcp-start'].hidden=phase!=='ended';
 dom['mcp-approve'].hidden=!validApproval;
 dom['mcp-deny'].hidden=!validApproval;
 dom['mcp-cancel'].hidden=!['waiting','approve','active'].includes(phase);
 dom['mcp-cancel'].textContent=phase==='active'?'Disconnect':'Stop pairing';
 for(const id of ['mcp-start','mcp-deny','mcp-approve','mcp-cancel','mcp-refresh'])dom[id].disabled=mcpBusy;
}
function setMcpView(raw){
 const next=normalizeMcpState(raw);
 if(!next){mcpView=null;mcpDeadline=0;mcpError='The native MCP response could not be verified.';return false;}
 const changed=mcpView?.attemptId!==next.attemptId||mcpView?.phase!==next.phase;
 if(next.attemptId!==mcpView?.attemptId||next.phase!=='approve')mcpLocalDecision=null;
 if(next.phase==='waiting'||next.phase==='approve'){
   const deadline=Date.now()+next.expiresIn*1000;
   mcpDeadline=changed?deadline:Math.min(mcpDeadline,deadline);
   if(changed)mcpPollCount=0;
 }else mcpDeadline=0;
 mcpView=next;mcpError='';
 return true;
}
function scheduleMcp(){
 clearMcpTimer();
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
 if(!mcpAllowed()||busy||reading)return;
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
function setMode(next){if(busy||!freshWorkspace()||mode===next)return;mode=next;clearServer();clearMcp(true);opNotice='';dom['run-search'].value='';renderWorkspace();if(next==='server'&&framework==='video')void refreshServer();}
rebuildFrameworks();
dom['sign-in'].addEventListener('click',signIn);
dom['auth-refresh'].addEventListener('click',()=>refreshState());
dom['auth-sign-out'].addEventListener('click',signOut);
dom['refresh'].addEventListener('click',refreshView);
dom['native-cli'].addEventListener('click',openCli);
dom['mcp-open'].addEventListener('click',openMcp);
dom['mcp-close'].addEventListener('click',()=>dom['mcp-dialog'].close());
dom['mcp-dialog'].addEventListener('close',()=>clearMcp(false));
dom['mcp-select'].addEventListener('click',()=>{if(mcpAllowed()&&dom['mcp-command'].value)dom['mcp-command'].select();});
dom['mcp-start'].addEventListener('click',()=>{if(mcpView?.phase==='ended')void mcpRequest('native_mcp_start');});
dom['mcp-refresh'].addEventListener('click',()=>{void mcpRequest('native_mcp_status');});
dom['mcp-cancel'].addEventListener('click',()=>{if(['waiting','approve','active'].includes(mcpView?.phase))void mcpRequest('native_mcp_cancel');});
dom['mcp-deny'].addEventListener('click',()=>mcpDecision(false));
dom['mcp-approve'].addEventListener('click',()=>mcpDecision(true));
dom['sign-out'].addEventListener('click',signOut);
dom['mode-local'].addEventListener('click',()=>setMode('local'));
dom['mode-server'].addEventListener('click',()=>setMode('server'));
dom['run-search'].addEventListener('input',renderRuns);
dom['create-run'].addEventListener('click',openCreate);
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
   clearTimeout(pollTimer);pollTimer=null;clearFreshTimer();
   if(serverReading){clearServer();renderWorkspace();}
   clearMcpTimer();
   if(mcpBusy){mcpEpoch++;mcpBusy=false;mcpView=null;mcpDeadline=0;dom['mcp-command'].value='';dom['mcp-peer'].hidden=true;renderMcp();}
 }
});
function foregroundReturn(){
 if(document.visibilityState!=='visible'||busy||reading)return;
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
