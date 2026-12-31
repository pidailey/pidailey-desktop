// UI-only graph metadata projected from exact pinned local workflow definitions.
// Native runtime validates all identity, graph, role and revision values independently.
export const DEFINITION_SHA256 = Object.freeze({
  "workflow.json": "12ef31b75d5d58410d82b4f56102d4a9f6b19e650e35bf00917fef4960d95d09",
  "catalog.json": "a5e62a0d5e77e1e24613d34bf82693050478af23d6293d6d828abd11dca158a3"
});
const rawCatalog = [
  {
    "id": "video",
    "label": "Video",
    "available": true
  },
  {
    "id": "builder",
    "label": "Universal Workflow Builder",
    "available": false
  },
  {
    "id": "software",
    "label": "Software Engineering",
    "available": false
  },
  {
    "id": "research",
    "label": "Deep Research",
    "available": false
  },
  {
    "id": "projects",
    "label": "Project Management",
    "available": false
  },
  {
    "id": "orchestration",
    "label": "Agent Orchestration",
    "available": false
  },
  {
    "id": "data-analysis",
    "label": "Data Analysis",
    "available": false
  },
  {
    "id": "security",
    "label": "Defensive Security Audit",
    "available": false
  },
  {
    "id": "design",
    "label": "UI/UX Design",
    "available": false
  },
  {
    "id": "marketing",
    "label": "Marketing Campaigns",
    "available": false
  },
  {
    "id": "documents",
    "label": "Document Generation",
    "available": false
  },
  {
    "id": "game-development",
    "label": "Game Development",
    "available": false
  },
  {
    "id": "support",
    "label": "Customer Support",
    "available": false
  },
  {
    "id": "audio",
    "label": "Audio Production",
    "available": false
  },
  {
    "id": "education",
    "label": "Education",
    "available": false
  },
  {
    "id": "e-commerce",
    "label": "E-commerce",
    "available": false
  }
];
const rawGraphs = {
  "short-v7": [
    {
      "id": "01-reference",
      "label": "Reference & Production Brief",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "02-voiceover",
      "label": "Voiceover",
      "suggestedAgent": "gemini"
    },
    {
      "id": "03-production",
      "label": "Production",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "04-upload",
      "label": "Final Review",
      "suggestedAgent": "claude"
    }
  ],
  "video-v8-topic": [
    {
      "id": "01-research",
      "label": "Research & Chaptered Story",
      "suggestedAgent": "gemini"
    },
    {
      "id": "02-storyboard",
      "label": "Storyboard & Voice Brief",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "03-voiceover",
      "label": "Chapter Voiceover",
      "suggestedAgent": "gemini"
    },
    {
      "id": "04-assembly",
      "label": "Narration Review & Assembly",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "05-render",
      "label": "Render & QA",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "06-upload",
      "label": "Final Review",
      "suggestedAgent": "claude"
    }
  ],
  "video-v8-reference": [
    {
      "id": "01-reference",
      "label": "Reference & Chaptered Production Brief",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "02-voiceover",
      "label": "Chapter Voiceover",
      "suggestedAgent": "gemini"
    },
    {
      "id": "03-production",
      "label": "Narration Review, Assembly & Render",
      "suggestedAgent": "chatgpt"
    },
    {
      "id": "04-upload",
      "label": "Final Review",
      "suggestedAgent": "claude"
    }
  ],
  "clip-v9": [
    {
      "id": "01-autoclip",
      "label": "Autoclip",
      "suggestedAgent": "muse"
    },
    {
      "id": "02-upload",
      "label": "Final Review",
      "suggestedAgent": "claude"
    }
  ]
};
export const CATALOG = Object.freeze(rawCatalog.map(x=>Object.freeze(x)));
export const GRAPHS = Object.freeze(Object.fromEntries(Object.entries(rawGraphs).map(([key,value])=>[key,Object.freeze(value.map(x=>Object.freeze(x)))])));
export const AGENTS = Object.freeze(['chatgpt','gemini','claude','muse']);
export const AGENT_LABELS = Object.freeze({chatgpt:'ChatGPT',gemini:'Gemini',claude:'Claude',muse:'Muse'});
export const GRAPH_LABELS = Object.freeze({'short-v7':'Short','video-v8-topic':'Video / Original','video-v8-reference':'Video / Reference','clip-v9':'Clip / Reference'});
export function graphFor(format, runType) {
  if(format==='video'&&runType==='original')return 'video-v8-topic';
  if(format==='video'&&runType==='reference')return 'video-v8-reference';
  if(format==='short'&&['original','reference'].includes(runType))return 'short-v7';
  if(format==='clip'&&runType==='reference')return 'clip-v9';
  return null;
}
const localId = /^local-[a-z0-9][a-z0-9_-]{0,54}$/;
function cleanText(v,max){return typeof v==='string'&&v.length<=max&&!/[\x00-\x1f\x7f]/.test(v)?v:null;}
export function isYouTubeReference(value) {
  if(typeof value!=='string'||value.length>2048||value.trim()!==value)return false;
  try{
    const u=new URL(value);
    if(u.protocol!=='https:'||u.username||u.password||u.port||u.hash)return false;
    const host=u.hostname;
    if(host==='youtu.be')return /^\/[a-zA-Z0-9_-]{11}$/.test(u.pathname);
    if(!['youtube.com','www.youtube.com','m.youtube.com'].includes(host))return false;
    return (u.pathname==='/watch'&&u.searchParams.getAll('v').length===1&&/^[a-zA-Z0-9_-]{11}$/.test(u.searchParams.get('v')??''))||/^\/(shorts|live)\/[a-zA-Z0-9_-]{11}$/.test(u.pathname);
  }catch{return false;}
}
export function buildCreateRequest(input) {
  const graph=graphFor(input.format,input.runType);
  if(!graph)return {ok:false,message:'Choose a supported format and run type.'};
  if(typeof input.runId!=='string'||!localId.test(input.runId))return {ok:false,message:'Use local- followed by lowercase letters, numbers, dashes or underscores (up to 55 characters after the prefix).'};
  let topic=null,referenceUrl=null,title=input.runId;
  if(input.runType==='original'){
    topic=typeof input.topic==='string'?cleanText(input.topic.trim(),120):null;
    if(!topic)return {ok:false,message:'Enter a short topic (up to 120 characters).'};
    title=topic;
  }else{
    referenceUrl=typeof input.referenceUrl==='string'?input.referenceUrl.trim():null;
    if(!isYouTubeReference(referenceUrl))return {ok:false,message:'Enter a valid HTTPS YouTube reference URL.'};
  }
  const steps=GRAPHS[graph];
  if(!input.agents||Object.keys(input.agents).length!==steps.length||steps.some(s=>!Object.hasOwn(input.agents,s.id)||!AGENTS.includes(input.agents[s.id])))return {ok:false,message:'Choose an agent for every stage.'};
  if(graph==='clip-v9'&&input.agents['01-autoclip']!=='muse')return {ok:false,message:'Autoclip requires Muse.'};
  const final=input.agents[steps.at(-1).id],prev=input.agents[steps.at(-2).id];
  if(final==='muse'||final===prev)return {ok:false,message:'Choose a different, independent final reviewer.'};
  return {ok:true,request:{runId:input.runId,graph,title,runType:input.runType,agents:Object.fromEntries(steps.map(s=>[s.id,input.agents[s.id]])),topic,referenceUrl}};
}
export function graphLabel(graph,runType) {
  if(graph==='short-v7'&&['original','reference'].includes(runType))return 'Short / '+(runType==='original'?'Original':'Reference');
  return GRAPH_LABELS[graph]??'';
}
export function normalizeServerRuns(raw) {
 if(!raw||raw.schema!==1||raw.mode!=='server'||raw.pipeline!=='video'||!Array.isArray(raw.runs)||raw.runs.length>100||typeof raw.freshness?.stale!=='boolean')return null;
 const observedAt=raw.freshness.observed_at;
 if(observedAt!==null&&!(typeof observedAt==='string'&&observedAt.length<=32&&/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?(?:Z|[+-]\d{2}:\d{2})$/.test(observedAt)&&Number.isFinite(Date.parse(observedAt))))return null;
 if(observedAt===null&&!raw.freshness.stale)return null;
 const seen=new Set(),runs=[];
 for(const item of raw.runs){
   if(!item||typeof item.run_id!=='string'||!/^[a-zA-Z0-9_-]{1,100}$/.test(item.run_id)||seen.has(item.run_id)||!Object.hasOwn(GRAPHS,item.graph)||!(item.revision===null||(Number.isSafeInteger(item.revision)&&item.revision>0))||!Array.isArray(item.steps)||item.steps.length!==GRAPHS[item.graph].length)return null;
   seen.add(item.run_id);
   const steps=[];
   for(const [index,step] of item.steps.entries()){
     if(step?.id!==GRAPHS[item.graph][index].id||!['pending','claimed','done','blocked'].includes(step.state)||!(step.agent===null||['ChatGPT','Gemini','Claude','Muse'].includes(step.agent)))return null;
     steps.push({id:step.id,state:step.state,agent:step.agent});
   }
   runs.push({runId:item.run_id,graph:item.graph,revision:item.revision,steps});
 }
 return {runs,freshness:{observedAt,stale:raw.freshness.stale}};
}
export function pendingPairing(raw) {
 const code=typeof raw?.pairingCode==='string'&&/^[a-zA-Z0-9-]{4,24}$/.test(raw.pairingCode)?raw.pairingCode:null;
 const expiresIn=Number.isSafeInteger(raw?.expiresIn)&&raw.expiresIn>0&&raw.expiresIn<=600?raw.expiresIn:null;
 return code&&expiresIn?{code,expiresIn}:null;
}
export function unavailableState(){
 return {connected:false,authenticated:false,workspaceAccess:false,authPending:false,pairing:null,savedSessionAvailable:false,sessionRemembered:false,sessionVaultAvailable:false,sessionGeneration:null,freshForSeconds:null,account:null,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,agentMcpAvailable:false,mcpTransport:null,localReason:'The native workspace connection is unavailable. Reopen Pidailey or refresh.',serverStatus:'unknown',serverRuns:null,runs:[]};
}
export function normalizeState(raw) {
  if(!raw||typeof raw!=='object'||typeof raw.authenticated!=='boolean')return unavailableState();
  if(raw.authenticated!==true)return {connected:true,authenticated:false,workspaceAccess:false,authPending:raw.authPending===true,pairing:raw.authPending===true?pendingPairing(raw):null,savedSessionAvailable:raw.authPending!==true&&raw.savedSessionAvailable===true,sessionRemembered:false,sessionVaultAvailable:false,sessionGeneration:null,freshForSeconds:null,account:null,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,agentMcpAvailable:false,mcpTransport:null,localReason:'Sign in to access your local workspace.',serverStatus:'unknown',serverRuns:null,runs:[]};
  const displayName=cleanText(raw.account?.displayName,254);
  const role=cleanText(raw.account?.role,40);
  const status=raw.account?.status;
  const sessionGeneration=Number.isSafeInteger(raw.sessionGeneration)&&raw.sessionGeneration>0?raw.sessionGeneration:null;
  const freshForSeconds=Number.isSafeInteger(raw.freshForSeconds)&&raw.freshForSeconds>0&&raw.freshForSeconds<=60?raw.freshForSeconds:null;
  if(!displayName||!role||!['approved','pending'].includes(status)||sessionGeneration===null||freshForSeconds===null||typeof raw.workspaceAccess!=='boolean')return unavailableState();
  const workspaceAccess=raw.workspaceAccess===true&&status==='approved'&&['Full access','Read only'].includes(role);
  const account={displayName,role,status};
  const common={connected:true,authenticated:true,workspaceAccess,authPending:false,pairing:null,savedSessionAvailable:false,sessionVaultAvailable:raw.sessionVaultAvailable===true,sessionRemembered:raw.sessionVaultAvailable===true&&raw.sessionRemembered===true,sessionGeneration,freshForSeconds,account};
  if(!workspaceAccess)return {...common,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,agentMcpAvailable:false,mcpTransport:null,localReason:'Workflow access is not available for this account.',serverStatus:'unknown',serverRuns:null,runs:[]};
  const full=role==='Full access';
  // Older verified Linux bridge only supplied the capability booleans.
  // Windows never inherits that compatibility route: it requires its own
  // exact transport projection and explicit native capability.
  const mcpTransport=raw.mcpTransport===undefined?(raw.mcpAvailable===true||raw.agentMcpAvailable===true?'unix_socket':null):
     ['unix_socket','windows_pipe'].includes(raw.mcpTransport)?raw.mcpTransport:null;

  const localAvailable=raw.localAvailable===true;
  const serverStatus=['online','offline','unknown'].includes(raw.serverStatus)?raw.serverStatus:'unknown';
  const knownReasons=['Local execution is unavailable on this OS until its workspace isolation is verified.','The private local runtime or workspace is unavailable.'];
  const noLocal={...common,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,agentMcpAvailable:false,mcpTransport:null,localReason:knownReasons.includes(raw.localReason)?raw.localReason:'Local execution is not available for this session.',serverStatus,serverRuns:null,runs:[]};
  const invalidLocal={...noLocal,localReason:'The local run data could not be verified.'};
  const seen=new Set(),runs=[];
  if(!localAvailable)return noLocal;
  if(!Array.isArray(raw.runs)||raw.runs.length>100)return invalidLocal;
  for(const item of raw.runs){
    if(!item||item.scope!=='local_only'||item.mode!=='local'||typeof item.runId!=='string'||!localId.test(item.runId)||!Object.hasOwn(GRAPHS,item.graph)||seen.has(item.runId)||!cleanText(item.title,120)||!cleanText(item.status,60))return invalidLocal;
    const format=item.graph==='short-v7'?'short':item.graph==='clip-v9'?'clip':'video';
    if(graphFor(format,item.runType)!==item.graph)return invalidLocal;
    seen.add(item.runId);
    const validInstance=typeof item.runInstance==='string'&&/^[a-zA-Z0-9_-]{1,128}$/.test(item.runInstance);
    const validRevision=Number.isSafeInteger(item.revision)&&item.revision>0;
    if(!validInstance||!validRevision)return invalidLocal;
    const reviewActions=full&&item.canReview===true?normalizeReviewActions(item.reviewActions,item.graph):[];
    const agentActions=full&&mcpTransport!==null&&raw.agentMcpAvailable===true?normalizeAgentActions(item.agentActions,item.graph):[];
    runs.push({runId:item.runId,graph:item.graph,runType:item.runType,title:item.title,status:item.status,runInstance:item.runInstance,revision:item.revision,canDelete:full&&item.canDelete===true,reviewActions,agentActions});
  }
  return {...common,localAvailable:true,canCreate:full&&raw.canCreate===true,cliAvailable:raw.cliAvailable===true,mcpAvailable:mcpTransport!==null&&raw.mcpAvailable===true,agentMcpAvailable:full&&mcpTransport!==null&&raw.agentMcpAvailable===true,mcpTransport,localReason:'',serverStatus,serverRuns:null,runs};
}
export function buildDeleteRequest(run){
 if(!run?.canDelete||typeof run.runId!=='string'||!localId.test(run.runId)||!Object.hasOwn(GRAPHS,run.graph)||typeof run.runInstance!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(run.runInstance)||!Number.isSafeInteger(run.revision)||run.revision<1)return null;
 return {runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision};
}
const WINDOWS_PIPE_PREFIX=String.raw`\\.\pipe\Pidailey.MCP.`;
function validWindowsPipe(value){
 return typeof value==='string'&&value.startsWith(WINDOWS_PIPE_PREFIX)&&/^[0-9a-f]{32}$/.test(value.slice(WINDOWS_PIPE_PREFIX.length));
}
function windowsExecutablePath(value){
 if(!cleanText(value,1024))return false;
 // Permit the normal local drive spelling and its extended-length form.
 // Remote UNC, relative names, traversal and executable arguments are not
 // a valid display identity for this local transport.
 const local=value.startsWith('\\\\?\\')?value.slice(4):value;
 if(!/^[A-Za-z]:\\/.test(local))return false;
 const parts=local.slice(3).split('\\');
 return parts.length>0&&parts.every(p=>p&&p!=='.'&&p!=='..'&&!/[\x00-\x1f\x7f<>:"/|?*]/.test(p));
}
function transportMatches(raw,transport,legacyAllowed=false){
 if(transport==='windows_pipe')return raw?.platform==='windows'&&raw.transport==='windows_pipe';
 if(transport!=='unix_socket')return false;
 return raw?.platform==='linux'&&raw.transport==='unix_socket'||
   legacyAllowed&&raw?.platform===undefined&&raw?.transport===undefined;
}
export function normalizeMcpState(raw,expectedTransport='unix_socket',companion='read'){
 if(!raw||typeof raw!=='object'||!['waiting','approve','active','ended'].includes(raw.phase)||!['read','agent'].includes(companion)||
    !['unix_socket','windows_pipe'].includes(expectedTransport))return null;
 const phase=raw.phase;
 const attemptId=typeof raw.attemptId==='string'&&/^[a-zA-Z0-9_-]{1,128}$/.test(raw.attemptId)?raw.attemptId:null;
 if(phase!=='ended'&&(!attemptId||!transportMatches(raw,expectedTransport,true)))return null;
 const windows=expectedTransport==='windows_pipe';
 const maxExpiry=phase==='waiting'?90:phase==='approve'?30:phase==='active'?900:0;
 const expiresIn=Number.isSafeInteger(raw.expiresIn)&&raw.expiresIn>0&&raw.expiresIn<=maxExpiry?raw.expiresIn:null;
 if((phase==='waiting'||phase==='approve'||windows&&phase==='active')&&expiresIn===null)return null;
 const executable=companion==='agent'?'pidailey-local-agent-mcp':'pidailey-local-mcp';
 // Windows pipe names are one fixed local namespace only. No UNC endpoints,
 // arbitrary command interpolation, pipe search or discovery. Never display
 // a shell command on Windows; a JSON client config safely escapes slashes.
 let command=null,commandKind=null;
 if(phase!=='ended'){
   if(windows){
     if(raw.socketPath!==undefined&&raw.socketPath!==null)return null;
     if(raw.pipeName!==undefined&&raw.pipeName!==null&&!validWindowsPipe(raw.pipeName))return null;
     if(phase==='waiting'){
       if(!validWindowsPipe(raw.pipeName))return null;
       command=JSON.stringify({command:executable,args:['--pipe',raw.pipeName]});commandKind='config';
     }
   }else{
     if(raw.pipeName!==undefined&&raw.pipeName!==null)return null;
     // Preserve the old Unix fixed companion command/config behavior.
     const path=typeof raw.socketPath==='string'&&new TextEncoder().encode(raw.socketPath).length<=107&&raw.socketPath.startsWith('/')&&cleanText(raw.socketPath,107)&&!raw.socketPath.split('/').slice(1).some(p=>!p||p==='.'||p==='..')?raw.socketPath:null;
     const shellSafe=path&&/^\/[a-zA-Z0-9_./-]+$/.test(path);
     if(path&&phase==='waiting'){command=shellSafe?executable+' --socket '+path:JSON.stringify({command:executable,args:['--socket',path]});commandKind=shellSafe?'command':'config';}
   }
 }
 const p=raw.peer;
 const maxPid=windows?4294967295:2147483647;
 const peer=p&&Number.isSafeInteger(p.pid)&&p.pid>0&&p.pid<=maxPid&&Number.isSafeInteger(p.parentPid)&&p.parentPid>0&&p.parentPid<=maxPid&&cleanText(p.executable,1024)&&cleanText(p.parentExecutable,1024)&&
   (!windows||windowsExecutablePath(p.executable)&&windowsExecutablePath(p.parentExecutable))
   ?{pid:p.pid,executable:p.executable,parentPid:p.parentPid,parentExecutable:p.parentExecutable}:null;
 if(phase==='approve'&&!peer)return null;
 return {phase,attemptId,expiresIn,transport:expectedTransport,decisionPending:phase==='approve'&&raw.decisionPending===true,peer:phase==='approve'||phase==='active'?peer:null,command,commandKind};
}
export function buildMcpDecision(view,approve){
 if(view?.phase!=='approve'||view.decisionPending||!view.peer||typeof view.attemptId!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(view.attemptId)||typeof approve!=='boolean')return null;
 return {attemptId:view.attemptId,approve};
}
const REVIEW_GATES=Object.freeze(['topic','storyline','render','final']);
function normalizeReviewActions(raw,graph){
 if(!Array.isArray(raw)||raw.length>GRAPHS[graph].length)return [];
 const seen=new Set(),actions=[];
 for(const a of raw){
   if(!a||!GRAPHS[graph].some(s=>s.id===a.stageId)||seen.has(a.stageId)||!Number.isSafeInteger(a.expectedAttempt)||a.expectedAttempt<1||a.expectedAttempt>8||!['preclaim','review'].includes(a.kind))return [];
   seen.add(a.stageId);actions.push({stageId:a.stageId,expectedAttempt:a.expectedAttempt,kind:a.kind});
 }
 return actions;
}
export function buildReviewTarget(run,action){
 if(!run||!action||!localId.test(run.runId)||!Object.hasOwn(GRAPHS,run.graph)||!Number.isSafeInteger(run.revision)||run.revision<1||
    typeof run.runInstance!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(run.runInstance)||
    !run.reviewActions?.some(a=>a.stageId===action.stageId&&a.kind===action.kind&&a.expectedAttempt===action.expectedAttempt))return null;
 return {runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision,stageId:action.stageId,expectedAttempt:action.expectedAttempt};
}
function reviewIdentity(raw,target,revision=target.expectedRevision){
 return raw?.scope==='local_only'&&raw.mode==='local'&&raw.runId===target.runId&&raw.graph===target.graph&&
    raw.runInstance===target.runInstance&&raw.revision===revision&&raw.stageId===target.stageId&&raw.attempt===target.expectedAttempt&&
    raw.approvalScope==='local_operator_metadata_only'&&raw.canonicalOwnerAuthorized===false&&raw.cloudCompleted===false&&raw.publicationAuthorized===false;
}
export function normalizeReviewDetails(raw,target,kind){
 if(!raw||!target||!['preclaim','review'].includes(kind)||raw.kind!==kind||!reviewIdentity(raw,target)||
    raw.state!==(kind==='preclaim'?'assigned':'awaiting_review')||!AGENTS.includes(raw.agent)||
    typeof raw.reviewSha!=='string'||!/^[a-f0-9]{64}$/.test(raw.reviewSha)||raw.reviewSha==='0'.repeat(64)||
    typeof raw.canApprove!=='boolean'||typeof raw.canReject!=='boolean'||typeof raw.gateApproved!=='boolean'||
    !['verified','invalid'].includes(raw.manifestIntegrity)||!Array.isArray(raw.requiredReviewGates)||
    raw.requiredReviewGates.length>REVIEW_GATES.length||new Set(raw.requiredReviewGates).size!==raw.requiredReviewGates.length||
    raw.requiredReviewGates.some(g=>!REVIEW_GATES.includes(g))||
    !Array.isArray(raw.artifacts)||raw.artifacts.length>96)return null;
 if(raw.requiredGate!==null&&!REVIEW_GATES.includes(raw.requiredGate))return null;
 if(kind==='preclaim'&&(!REVIEW_GATES.includes(raw.requiredGate)||raw.requiredReviewGates.length!==0||raw.canReject))return null;
 const artifacts=[],seen=new Set();
 for(const a of raw.artifacts){
   if(!a||!['dependency','submitted'].includes(a.source)||!GRAPHS[target.graph]?.some(s=>s.id===a.stageId)||
      !Number.isSafeInteger(a.attempt)||a.attempt<1||a.attempt>8||
      (a.source==='submitted'&&(kind!=='review'||a.stageId!==target.stageId||a.attempt!==target.expectedAttempt))||
      (a.source==='dependency'&&a.stageId===target.stageId)||
      !cleanText(a.role,64)||!cleanText(a.artifactName,128)||!/^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,127}$/.test(a.artifactName)||a.artifactName.endsWith('.')||
      typeof a.sha256!=='string'||!/^[a-f0-9]{64}$/.test(a.sha256)||a.sha256==='0'.repeat(64)||
      !Number.isSafeInteger(a.sizeBytes)||a.sizeBytes<1||a.sizeBytes>2147483648)return null;
   const key=JSON.stringify([a.stageId,a.attempt,a.artifactName]);
   if(seen.has(key))return null;seen.add(key);
   artifacts.push({source:a.source,stageId:a.stageId,attempt:a.attempt,role:a.role,name:a.artifactName,sha256:a.sha256,sizeBytes:a.sizeBytes});
 }
 if(kind==='review'&&!artifacts.some(a=>a.source==='submitted'))return null;
 const gateConsistent=kind==='preclaim'?!raw.gateApproved:!raw.requiredGate||raw.gateApproved;
 return {kind,target:{...target},reviewSha:raw.reviewSha,agent:raw.agent,manifestIntegrity:raw.manifestIntegrity,requiredGate:raw.requiredGate,requiredReviewGates:[...raw.requiredReviewGates],artifacts,
   canApprove:raw.canApprove&&raw.manifestIntegrity==='verified'&&gateConsistent,canReject:raw.canReject&&kind==='review'};
}
export function reviewReceiptMatches(raw,operation){
 if(!operation?.request)return false;
 const r=operation.request;
 if(!reviewIdentity(raw,r,r.expectedRevision+1)||raw.reviewSha!==r.reviewSha)return false;
 return operation.command==='local_approve_gate'?raw.state==='assigned'&&raw.gateApproved===true:
    operation.command==='local_review_stage'&&raw.state===(r.decision==='approve'?'approved_local':'rejected_local');
}
export function buildReviewDecision(details,decision,confirmed,confirmedGates=[]){
 if(!details||confirmed!==true||!['approve','reject'].includes(decision)||
    (decision==='approve'?!details.canApprove:!details.canReject)||!Array.isArray(confirmedGates))return null;
 const common={...details.target,reviewSha:details.reviewSha,confirmed:true};
 if(details.kind==='preclaim')return decision==='approve'&&confirmedGates.length===0?{command:'local_approve_gate',request:{...common,gate:details.requiredGate}}:null;
 const expected=decision==='approve'?details.requiredReviewGates:[];
 if(confirmedGates.length!==expected.length||new Set(confirmedGates).size!==expected.length||confirmedGates.some(g=>!expected.includes(g)))return null;
 return {command:'local_review_stage',request:{...common,decision,confirmedGates:[...confirmedGates]}};
}
function normalizeAgentActions(raw,graph){
 if(!Array.isArray(raw)||raw.length>GRAPHS[graph].length)return [];
 const seen=new Set(),actions=[];
 for(const a of raw){
   if(!a||!GRAPHS[graph].some(s=>s.id===a.stageId)||seen.has(a.stageId)||!AGENTS.includes(a.agentId)||
      !Number.isSafeInteger(a.attempt)||a.attempt<1||a.attempt>8)return [];
   seen.add(a.stageId);actions.push({stageId:a.stageId,agentId:a.agentId,attempt:a.attempt});
 }
 return actions;
}
export function buildAgentTarget(run,action){
 if(!run||!action||typeof run.runId!=='string'||!localId.test(run.runId)||!Object.hasOwn(GRAPHS,run.graph)||
    !Number.isSafeInteger(run.revision)||run.revision<1||typeof run.runInstance!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(run.runInstance)||
    !run.agentActions?.some(a=>a.stageId===action.stageId&&a.agentId===action.agentId&&a.attempt===action.attempt))return null;
 return {runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision,stageId:action.stageId,agentId:action.agentId,attempt:action.attempt};
}
function agentTargetFrom(raw){
 if(!raw||typeof raw.runId!=='string'||!localId.test(raw.runId)||!Object.hasOwn(GRAPHS,raw.graph)||
    typeof raw.runInstance!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(raw.runInstance)||
    !Number.isSafeInteger(raw.revision)||raw.revision<1||!GRAPHS[raw.graph].some(s=>s.id===raw.stageId)||
    !AGENTS.includes(raw.agentId)||!Number.isSafeInteger(raw.attempt)||raw.attempt<1||raw.attempt>8)return null;
 return {runId:raw.runId,graph:raw.graph,runInstance:raw.runInstance,expectedRevision:raw.revision,stageId:raw.stageId,agentId:raw.agentId,attempt:raw.attempt};
}
function agentMatch(target,expected){return !expected||!!target&&Object.entries(expected).every(([k,v])=>target[k]===v);}
export function normalizeAgentPair(raw,expected=null,expectedTransport='unix_socket'){
 if(!raw||typeof raw!=='object'||!['unix_socket','windows_pipe'].includes(expectedTransport))return null;
 const phase=raw.phase??'confirmScope';
 if(phase==='ended')return {phase,attemptId:null,target:null};
 if(phase==='confirmScope'){
   const s=raw.phase?raw.selection:raw;
   if(raw.pipeName!==undefined||raw.socketPath!==undefined)return null;
   // Scope review can be transport-neutral. If native echoes transport on
   // this phase it must agree with the fresh verified workspace capability.
   if(raw.platform!==undefined||raw.transport!==undefined){if(!transportMatches(raw,expectedTransport))return null;}
   if(s?.platform!==undefined||s?.transport!==undefined){if(!transportMatches(s,expectedTransport))return null;}
   if(s?.pipeName!==undefined||s?.socketPath!==undefined)return null;
   const target=agentTargetFrom(s);
   if(!target||!agentMatch(target,expected)||s.scope!=='assigned_local_agent'||s.canReadTask!==true||s.canClaim!==true||s.canUpdateProgress!==true||
      s.canSubmitManifest!==true||s.canApprove!==false||s.canPublish!==false||typeof s.confirmationId!=='string'||!/^[a-f0-9]{32}$/.test(s.confirmationId)||
      !Number.isSafeInteger(s.expiresIn)||s.expiresIn<1||s.expiresIn>60)return null;
   return {phase,target,confirmationId:s.confirmationId,expiresIn:s.expiresIn,attemptId:null,transport:expectedTransport};
 }
 if(!['waiting','approvePeer','active'].includes(phase)||raw.scope?.mode!=='assigned_agent')return null;
 const target=agentTargetFrom(raw.scope);
 if(!target||!agentMatch(target,expected)||!Number.isSafeInteger(raw.scope.expiresAt)||raw.scope.expiresAt<1||
    typeof raw.attemptId!=='string'||!/^[a-f0-9]{32}$/.test(raw.attemptId)||
    !Number.isSafeInteger(raw.expiresIn)||raw.expiresIn<1||raw.expiresIn>(phase==='waiting'?90:phase==='approvePeer'?30:900))return null;
 // Reuse the independent read-only MCP path/peer validation. Only the
 // dedicated fixed companion executable differs; never execute either.
 const view=normalizeMcpState({...raw,phase:phase==='approvePeer'?'approve':phase},expectedTransport,'agent');
 if(!view||(phase==='waiting'&&!view.command))return null;
 return {phase,target,attemptId:raw.attemptId,confirmationId:null,expiresIn:raw.expiresIn,transport:expectedTransport,peer:view.peer,decisionPending:view.decisionPending,command:view.command,commandKind:view.commandKind};
}
export function buildAgentPairDecision(view,approve){
 if(!view||typeof approve!=='boolean')return null;
 if(view.phase==='confirmScope'&&/^[a-f0-9]{32}$/.test(view.confirmationId??''))return {command:'native_agent_mcp_confirm',request:{confirmationId:view.confirmationId,approve}};
 if(view.phase==='approvePeer'&&!view.decisionPending&&view.peer&&/^[a-f0-9]{32}$/.test(view.attemptId??''))return {command:'native_agent_mcp_decide',request:{attemptId:view.attemptId,approve}};
 return null;
}
const COMMANDS = Object.freeze(['local_workspace_state','native_login','native_logout','local_create_run','local_delete_run','native_cli','native_server_runs','native_mcp_start','native_mcp_status','native_mcp_decide','native_mcp_cancel','native_session_resume','native_session_remember','native_session_forget','local_review_details','local_approve_gate','local_review_stage','native_agent_mcp_prepare','native_agent_mcp_confirm','native_agent_mcp_status','native_agent_mcp_decide','native_agent_mcp_cancel']);
// The renderer is not an authority. Native runtime MUST check local window origin/label
// and verified principal on each operation; browser and unknown command calls are refused.
export function createTransport(tauri) {
 const invoke=typeof tauri?.invoke==='function'?tauri.invoke.bind(tauri):null;
 return Object.freeze({
  available:!!invoke,
  call(command,request){
    if(!invoke||!COMMANDS.includes(command))return Promise.reject(new Error('Native command unavailable'));
    const mutation=command==='local_create_run'||command==='local_delete_run'||command==='native_mcp_decide'||command==='local_review_details'||command==='local_approve_gate'||command==='local_review_stage'||command==='native_agent_mcp_prepare'||command==='native_agent_mcp_confirm'||command==='native_agent_mcp_decide';
    if(mutation&&(!request||typeof request!=='object'))return Promise.reject(new Error('Invalid request'));
    return Promise.resolve().then(()=>invoke(command,mutation?{request}:{}));
  }
 });
}
