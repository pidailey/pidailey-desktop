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
 return {connected:false,authenticated:false,workspaceAccess:false,authPending:false,pairing:null,sessionGeneration:null,freshForSeconds:null,account:null,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,localReason:'The native workspace connection is unavailable. Reopen Pidailey or refresh.',serverStatus:'unknown',serverRuns:null,runs:[]};
}
export function normalizeState(raw) {
  if(!raw||typeof raw!=='object'||typeof raw.authenticated!=='boolean')return unavailableState();
  if(raw.authenticated!==true)return {connected:true,authenticated:false,workspaceAccess:false,authPending:raw.authPending===true,pairing:raw.authPending===true?pendingPairing(raw):null,sessionGeneration:null,freshForSeconds:null,account:null,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,localReason:'Sign in to access your local workspace.',serverStatus:'unknown',serverRuns:null,runs:[]};
  const displayName=cleanText(raw.account?.displayName,254);
  const role=cleanText(raw.account?.role,40);
  const status=raw.account?.status;
  const sessionGeneration=Number.isSafeInteger(raw.sessionGeneration)&&raw.sessionGeneration>0?raw.sessionGeneration:null;
  const freshForSeconds=Number.isSafeInteger(raw.freshForSeconds)&&raw.freshForSeconds>0&&raw.freshForSeconds<=60?raw.freshForSeconds:null;
  if(!displayName||!role||!['approved','pending'].includes(status)||sessionGeneration===null||freshForSeconds===null||typeof raw.workspaceAccess!=='boolean')return unavailableState();
  const workspaceAccess=raw.workspaceAccess===true&&status==='approved'&&['Full access','Read only'].includes(role);
  const account={displayName,role,status};
  const common={connected:true,authenticated:true,workspaceAccess,authPending:false,pairing:null,sessionGeneration,freshForSeconds,account};
  if(!workspaceAccess)return {...common,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,localReason:'Workflow access is not available for this account.',serverStatus:'unknown',serverRuns:null,runs:[]};
  const full=role==='Full access';
  const localAvailable=raw.localAvailable===true;
  const serverStatus=['online','offline','unknown'].includes(raw.serverStatus)?raw.serverStatus:'unknown';
  const knownReasons=['Local execution is unavailable on this OS until its workspace isolation is verified.','The private local runtime or workspace is unavailable.'];
  const noLocal={...common,localAvailable:false,canCreate:false,cliAvailable:false,mcpAvailable:false,localReason:knownReasons.includes(raw.localReason)?raw.localReason:'Local execution is not available for this session.',serverStatus,serverRuns:null,runs:[]};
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
    runs.push({runId:item.runId,graph:item.graph,runType:item.runType,title:item.title,status:item.status,runInstance:item.runInstance,revision:item.revision,canDelete:full&&item.canDelete===true});
  }
  return {...common,localAvailable:true,canCreate:full&&raw.canCreate===true,cliAvailable:raw.cliAvailable===true,mcpAvailable:raw.mcpAvailable===true,localReason:'',serverStatus,serverRuns:null,runs};
}
export function buildDeleteRequest(run){
 if(!run?.canDelete||typeof run.runId!=='string'||!localId.test(run.runId)||!Object.hasOwn(GRAPHS,run.graph)||typeof run.runInstance!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(run.runInstance)||!Number.isSafeInteger(run.revision)||run.revision<1)return null;
 return {runId:run.runId,graph:run.graph,runInstance:run.runInstance,expectedRevision:run.revision};
}
export function normalizeMcpState(raw){
 if(!raw||typeof raw!=='object'||!['waiting','approve','active','ended'].includes(raw.phase))return null;
 const phase=raw.phase;
 const attemptId=typeof raw.attemptId==='string'&&/^[a-zA-Z0-9_-]{1,128}$/.test(raw.attemptId)?raw.attemptId:null;
 if(phase!=='ended'&&!attemptId)return null;
 const maxExpiry=phase==='waiting'?90:phase==='approve'?30:phase==='active'?900:0;
 const expiresIn=Number.isSafeInteger(raw.expiresIn)&&raw.expiresIn>0&&raw.expiresIn<=maxExpiry?raw.expiresIn:null;
 if((phase==='waiting'||phase==='approve')&&expiresIn===null)return null;
 // This string only prints a fixed command. Permit an exact safe POSIX
 // socket pathname; never form a copyable shell command from arbitrary text.
 const path=typeof raw.socketPath==='string'&&new TextEncoder().encode(raw.socketPath).length<=107&&raw.socketPath.startsWith('/')&&cleanText(raw.socketPath,107)&&!raw.socketPath.split('/').slice(1).some(p=>!p||p==='.'||p==='..')?raw.socketPath:null;
 const shellSafe=path&&/^\/[a-zA-Z0-9_./-]+$/.test(path);
 // Native unlinks the one-shot listening pathname as soon as a peer connects.
 const showConfig=path&&phase==='waiting';
 const p=raw.peer;
 const peer=p&&Number.isSafeInteger(p.pid)&&p.pid>0&&p.pid<=2147483647&&Number.isSafeInteger(p.parentPid)&&p.parentPid>0&&p.parentPid<=2147483647&&cleanText(p.executable,1024)&&cleanText(p.parentExecutable,1024)
   ?{pid:p.pid,executable:p.executable,parentPid:p.parentPid,parentExecutable:p.parentExecutable}:null;
 if(phase==='approve'&&!peer)return null;
 return {phase,attemptId,expiresIn,decisionPending:phase==='approve'&&raw.decisionPending===true,peer:phase==='approve'||phase==='active'?peer:null,command:showConfig?(shellSafe?'pidailey-local-mcp --socket '+path:JSON.stringify({command:'pidailey-local-mcp',args:['--socket',path]})):null,commandKind:showConfig?(shellSafe?'command':'config'):null};
}
export function buildMcpDecision(view,approve){
 if(view?.phase!=='approve'||view.decisionPending||!view.peer||typeof view.attemptId!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(view.attemptId)||typeof approve!=='boolean')return null;
 return {attemptId:view.attemptId,approve};
}
const COMMANDS = Object.freeze(['local_workspace_state','native_login','native_logout','local_create_run','local_delete_run','native_cli','native_server_runs','native_mcp_start','native_mcp_status','native_mcp_decide','native_mcp_cancel']);
// The renderer is not an authority. Native runtime MUST check local window origin/label
// and verified principal on each operation; browser and unknown command calls are refused.
export function createTransport(tauri) {
 const invoke=typeof tauri?.invoke==='function'?tauri.invoke.bind(tauri):null;
 return Object.freeze({
  available:!!invoke,
  call(command,request){
    if(!invoke||!COMMANDS.includes(command))return Promise.reject(new Error('Native command unavailable'));
    const mutation=command==='local_create_run'||command==='local_delete_run'||command==='native_mcp_decide';
    if(mutation&&(!request||typeof request!=='object'))return Promise.reject(new Error('Invalid request'));
    return Promise.resolve().then(()=>invoke(command,mutation?{request}:{}));
  }
 });
}
