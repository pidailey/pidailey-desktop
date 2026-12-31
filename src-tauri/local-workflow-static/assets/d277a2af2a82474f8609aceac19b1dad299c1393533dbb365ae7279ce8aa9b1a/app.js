/* Pidailey desktop download CTA */;(()=>{if(typeof window==='undefined')return;const n=window.navigator||{};if(window.isTauri===true||window.__PIDAILEY_DESKTOP__===true)return;const ua=String(n.userAgent||"");const p=String(n.userAgentData?.platform||n.platform||"");const hint=p+" "+ua;if(n.userAgentData?.mobile===true||/android|iphone|ipad|ipod|mobile|cros/i.test(hint)||(/mac/i.test(p)&&Number(n.maxTouchPoints)>1))return;const platform=/^win/i.test(p)?"Windows":/^mac/i.test(p)?"macOS":/^linux/i.test(p)?"Linux":/Windows NT/i.test(ua)?"Windows":/Macintosh|Mac OS X/i.test(ua)&&!(Number(n.maxTouchPoints)>1)?"macOS":/Linux/i.test(ua)?"Linux":null;if(!platform||typeof document==='undefined'||typeof document.querySelectorAll!=='function')return;for(const link of document.querySelectorAll("[data-pidailey-desktop-download]")){const label=link.querySelector(".pidailey-desktop-download-label");if(!label)continue;label.textContent="Download the "+platform+" App";link.title=label.textContent+" — choose your installer";for(const icon of link.querySelectorAll("[data-platform-icon]"))icon.toggleAttribute("hidden",icon.getAttribute("data-platform-icon")!==platform);link.hidden=false}})();/* End Pidailey desktop download CTA *//* Pidailey desktop compact chrome */
;(() => {
  if (typeof window === 'undefined' || typeof document === 'undefined') return;
  // Cosmetic marker only. Neither this controller nor its classes grant access.
  if (window.isTauri !== true && window.__PIDAILEY_DESKTOP__ !== true) return;
  function install() {
    const body = document.body;
    const workspace = document.getElementById('workspace');
    const tools = document.getElementById('workspace-tools');
    if (!body || !workspace || !tools || body.classList.contains('pidailey-desktop-compact')) return;
    const controls = ['workflow-select-toggle', 'notifications-toggle', 'account-toggle', 'menu']
      .map(id => document.getElementById(id)).filter(Boolean);
    const panels = ['workflow-select-panel', 'notifications-popover', 'account-popover']
      .map(id => document.getElementById(id)).filter(Boolean);
    const COMPACT = 'pidailey-desktop-compact';
    const HIDDEN = 'pidailey-desktop-controls-hidden';
    const TOP = 16;
    const HYSTERESIS = 12;
    body.classList.add(COMPACT);
    let active = false;
    let lastY = 0;
    let direction = 0;
    let travel = 0;

    const session = () => body.classList.contains('signed-in') && !workspace.hidden && !tools.hidden;
    function position() {
      const value = Number(window.scrollY);
      return Number.isFinite(value) ? Math.max(0, value) : 0;
    }
    const expanded = () => controls.some(control => control.getAttribute('aria-expanded') === 'true')
      || panels.some(panel => !panel.hidden);
    const pinned = () => tools.contains(document.activeElement) || expanded();
    function clearDirection() {
      direction = 0;
      travel = 0;
    }
    function reveal() {
      body.classList.remove(HIDDEN);
    }
    function reset() {
      active = session();
      lastY = position();
      clearDirection();
      reveal();
    }
    function syncSession() {
      if (session() !== active) reset();
      // A programmatically opened popover is never stranded behind fading chrome.
      if (active && pinned()) {
        reveal();
        clearDirection();
      }
    }
    function onScroll() {
      if (session() !== active) {
        reset();
        return;
      }
      const y = position();
      const delta = y - lastY;
      lastY = y;
      if (!active || y <= TOP || pinned()) {
        reveal();
        clearDirection();
        return;
      }
      if (!delta) return;
      const next = delta > 0 ? 1 : -1;
      if (next !== direction) {
        direction = next;
        travel = 0;
      }
      travel += Math.abs(delta);
      if (travel < HYSTERESIS) return;
      body.classList.toggle(HIDDEN, direction === 1);
      travel = HYSTERESIS;
    }

    // Viewport scroll only: scrolling a sidebar/dialog cannot toggle the toolbar.
    window.addEventListener('scroll', onScroll, {passive: true});
    tools.addEventListener('focusin', () => {
      reveal();
      clearDirection();
      lastY = position();
    });
    window.addEventListener('pageshow', reset);
    window.addEventListener('pidailey-desktop-view-restored', reset);
    // Watch the actual existing auth visibility and popover state, not timers or API calls.
    if (typeof MutationObserver !== 'undefined') {
      const observer = new MutationObserver(syncSession);
      observer.observe(workspace, {attributes: true, attributeFilter: ['hidden']});
      observer.observe(tools, {attributes: true, attributeFilter: ['hidden']});
      for (const control of controls) observer.observe(control, {attributes: true, attributeFilter: ['aria-expanded']});
      for (const panel of panels) observer.observe(panel, {attributes: true, attributeFilter: ['hidden']});
    }
    reset();
  }
  if (document.body) install();
  else document.addEventListener('DOMContentLoaded', install, {once: true});
})();
/* End Pidailey desktop compact chrome */
const finalReviewPresentation=function finalReviewPresentation(run,id,state){
 const short=run?.version===7&&run.format==='short',video=run?.version===8&&run.format==='video'&&['topic','reference'].includes(run.route),clip=run?.version===9&&run.format==='clip';
 if(!short&&!video&&!clip)return null;
 const step=clip?'02-upload':video&&run.route==='topic'?'06-upload':'04-upload';
 if(id!==undefined&&id!==step)return null;
 const status=run.final_review,mode=run.publication?.mode==='review'&&Object.keys(run.publication).length===1;
 if(!['pending','verified','unverified'].includes(status)&&!mode)return null;
 const steps=Array.isArray(run.steps)?run.steps:Array.isArray(run.view?.steps)?run.view.steps:[];
 const actual=state??steps.find(x=>x?.id===step)?.state;
 // A done marker without current proof cannot count as completed review.
 const done=['done','completed','approved'].includes(actual);
 const verified=status==='verified'&&done,blocked=status==='unverified'||done&&!verified;
 const message=verified?'Final review recorded · Publishing is separate.':blocked?'Final review unverified · Upload blocked.':status==='pending'?'Metadata, source and summary review · Publishing is separate.':'Final review verification unavailable · Upload blocked.';
 return {id:step,label:'Final Review',message,state:blocked?'blocked':actual==='ready'&&!mode?'pending':actual,verified,blocked};
};const createSocialOAuthUI=function createSocialOAuthUI(deps){
 const doc=deps.document||document,localFetch=deps.fetch||((...args)=>fetch(...args));
 const names={youtube:'YouTube',tiktok:'TikTok',instagram:'Instagram',facebook:'Facebook'};
 const platforms=Object.keys(names);
 const modeNames={private:'Private',unlisted:'Unlisted',public:'Public',draft:'Draft',published:'Publish'};
 const allowedModes={youtube:['private','unlisted','public'],tiktok:['draft'],instagram:['published'],facebook:['draft','published']};
 const phases={reserved:'Reserved · waiting to start',ready:'Ready for upload',writing:'Upload operation in progress',uploading:'Uploading',processing:'Provider processing',uncertain:'Outcome unconfirmed',submitted:'Submitted · provider confirmation pending',draft:'Draft recorded · not published','inbox-delivered':'Draft delivered to TikTok inbox',published:'Publication verified',failed:'Upload failed',cancelled:'Cancelled'};
 const sizeLimit=512*1024*1024;
 const validPlatform=p=>typeof p==='string'&&Object.hasOwn(names,p);
 const validId=s=>typeof s==='string'&&/^[A-Za-z0-9_-]{1,160}$/.test(s);
 const validDigest=s=>typeof s==='string'&&/^[0-9a-f]{64}$/.test(s)&&!/^0+$/.test(s);
 const label=s=>typeof s==='string'&&s===s.trim()&&s.length>0&&s.length<=120&&!/[\u0000-\u001f\u007f]/.test(s)?s:null;
 const boolEmail=(p,v)=>typeof v==='boolean'&&(v||['tiktok','instagram'].includes(p));
 const el=(tag,text,cls)=>{const n=doc.createElement(tag);if(text!==undefined)n.textContent=String(text);if(cls)n.className=cls;return n};
 const unavailable=()=>({state:'unavailable'});
 const disclosureIds=['made_for_kids','altered_synthetic','ai_generated'];
 function normalizeDisclosures(v){
  if(v===undefined)return [];
  if(!Array.isArray(v)||v.length>disclosureIds.length||v.some(d=>!d||typeof d!=='object'||!disclosureIds.includes(d.id)||!label(d.label)||d.required!==true||Object.keys(d).sort().join(',')!=='id,label,required')||new Set(v.map(d=>d.id)).size!==v.length)return null;
  return v.map(d=>({id:d.id,label:d.label}));
 }
 const normalizeProvider=(p,v)=>{
  if(!v||!['unlinked','linked','unavailable'].includes(v.state))return unavailable();
  if(v.state!=='linked')return {state:v.state};
  if(!label(v.label)||!boolEmail(p,v.email_matched))return unavailable();
  const disclosures=normalizeDisclosures(v.disclosures);
  const modes=disclosures!==null&&v.upload_available===true&&Array.isArray(v.modes)&&v.modes.length>0&&v.modes.length<=allowedModes[p].length&&v.modes.every(m=>allowedModes[p].includes(m))&&new Set(v.modes).size===v.modes.length?[...v.modes]:[];
  return {state:'linked',label:v.label,emailMatched:v.email_matched,modes,disclosures:disclosures||[]};
 };
 function normalizeReview(v){
  if(!v||!validPlatform(v.platform)||v.state!=='review')return null;
  if(Object.hasOwn(v,'choices')){
   if(!Array.isArray(v.choices)||v.choices.length<1||v.choices.length>50||v.choices.some(c=>!c||!validId(c.id)||!label(c.label))||new Set(v.choices.map(c=>c.id)).size!==v.choices.length)return null;
   // All target selections must be explicit, even if only one is returned.
   if(v.target!==undefined||v.digest!==undefined)return null;
   return {platform:v.platform,choices:v.choices.map(c=>({id:c.id,label:c.label}))};
  }
  if(!validId(v.target)||!label(v.label)||!validDigest(v.digest)||!boolEmail(v.platform,v.email_matched))return null;
  return {platform:v.platform,target:v.target,label:v.label,digest:v.digest,emailMatched:v.email_matched};
 }
 async function defaultRequest(path,body,signal){
  const init={method:body===undefined?'GET':'POST',credentials:'same-origin',redirect:'error',cache:'no-store',referrerPolicy:'no-referrer',signal,headers:{accept:'application/json',...(body===undefined?{}:{'content-type':'application/json'})},...(body===undefined?{}:{body:JSON.stringify(body)})};
  const r=await localFetch(path,init);let j=null;
  if(/^application\/json(?:\s*;|$)/i.test(r.headers?.get?.('content-type')||'')){try{j=await r.json()}catch{}}
  return {r,j}
 }
 const request=deps.request||defaultRequest;
 let host=null,scope=null,epoch=0,flight=null,flightKind='',providers={},pending=null,confirmStart='',selected='',loaded=false,callbackOnly=false,linkedResult=null,notice='',noticeError=false,redirecting=false;
 let publishSelection=null,publishChoices={},publishDisclosures={},publishReview=null,jobs=new Map(),uncertain=new Set(),confirmingKey=null;
 const live=()=>deps.active()&&deps.canRead()?deps.identity():null;
 const owns=(at,s)=>at===epoch&&scope!==null&&scope===s&&scope===live();
 function selectedOutput(){
  const s=deps.selection?.();
  if(!s||s.review_verified!==true||s.final_approved!==true||s.media_available!==true||typeof s.run!=='string'||!/^[A-Za-z0-9][A-Za-z0-9_-]{0,99}$/.test(s.run)||s.run.startsWith('draft-')||['constructor','prototype','__proto__'].includes(s.run)||typeof s.creation_instance!=='string'||!/^[0-9a-f]{32}$/.test(s.creation_instance)||typeof s.source_head!=='string'||!/^[0-9a-f]{40}$/.test(s.source_head)||!Number.isSafeInteger(s.revision)||s.revision<1)return null;
  return {key:JSON.stringify([s.run,s.creation_instance,s.source_head,s.revision]),body:{run:s.run,creation_instance:s.creation_instance,expected_head:s.source_head,expected_revision:s.revision}}
 }
 function jobKey(platform,key){return platform+'|'+key}
 function syncSelection(){
  const next=callbackOnly?null:selectedOutput();
  if((next?.key??null)===(publishSelection?.key??null))return;
  if(flightKind==='upload'){if(confirmingKey){uncertain.add(confirmingKey);const existing=jobs.get(confirmingKey);if(existing)jobs.set(confirmingKey,{...existing,attention:true,needsRefresh:true})}flight?.abort();flight=null;flightKind='';confirmingKey=null}
  publishSelection=next;publishChoices={};publishDisclosures={};publishReview=null;
 }
 function reset(){epoch++;flight?.abort();flight=null;flightKind='';host?.replaceChildren();host=null;scope=null;providers={};pending=null;confirmStart=selected='';loaded=callbackOnly=redirecting=false;linkedResult=null;notice='';noticeError=false;publishSelection=null;publishChoices={};publishDisclosures={};publishReview=null;jobs.clear();uncertain.clear();confirmingKey=null}
 function sync(){if(live()!==scope)reset();else syncSelection()}
 function info(text,opts={}){const n=el('p',text,'social-oauth-status');n.setAttribute('role','status');if(opts.good)n.dataset.linked='true';if(opts.error)n.dataset.error='true';return n}
 function button(text,action,disabled=false){const b=el('button',text,'btn');b.type='button';b.disabled=disabled;b.onclick=action;return b}
 const identityMessage=matched=>matched?'Verified email match':'Securely linked to your verified Pidailey user';
 function mark(id){
  const head=el('div',undefined,'social-oauth-head'),text=el('div');
  if(typeof deps.logos?.[id]==='string'&&/^[A-Za-z0-9+/=]+$/.test(deps.logos[id])){const img=el('img');img.src='data:image/png;base64,'+deps.logos[id];img.alt='';img.width=28;img.height=28;head.append(img)}
  text.append(el('h3',names[id]));head.append(text);return {head,text}
 }
 function publishAllowed(platform,key,mode){
  return !!publishSelection&&publishSelection.key===key&&selectedOutput()?.key===key&&providers[platform]?.state==='linked'&&providers[platform]?.modes?.length>0&&(mode===undefined||providers[platform].modes.includes(mode))&&!pending&&!redirecting;
 }
 const continuationAllowed=job=>!job.attention&&['reserved','ready','uploading'].includes(job.phase);
 const checkingAllowed=job=>!job.needsRefresh&&(job.attention||['processing','inbox-delivered','uncertain','submitted'].includes(job.phase));
 const sizeText=n=>n>=1024*1024?(n/(1024*1024)).toFixed(1)+' MiB':Math.ceil(n/1024)+' KiB';
 function appendJob(card,platform,key,job){
  const panel=el('div',undefined,'social-publish-job');
  const phase=job.attention||job.phase==='uncertain'?'Outcome unconfirmed · check status':job.phase==='published'&&platform==='youtube'&&['private','unlisted'].includes(job.mode)?'Upload verified · '+modeNames[job.mode]:phases[job.phase];
  panel.append(info(phase,{good:['published','draft','inbox-delivered'].includes(job.phase)&&!job.attention,error:job.attention||job.phase==='failed'}));
  if(['uploading','writing','processing'].includes(job.phase)){const progress=el('progress');progress.max=job.size;progress.value=job.offset;progress.setAttribute('aria-label','Upload bytes transferred');panel.append(progress,el('p',sizeText(job.offset)+' / '+sizeText(job.size),'social-oauth-note'))}
  if(job.phase==='inbox-delivered')panel.append(el('p','Complete the draft in TikTok. It is not published.','social-oauth-note'));
  const at=epoch,s=scope,controls=el('div',undefined,'social-oauth-controls'),current=()=>owns(at,s)&&selectedOutput()?.key===key&&!flight&&jobs.get(jobKey(platform,key))===job;
  if(publishAllowed(platform,key,job.mode)&&continuationAllowed(job))controls.append(button('Continue upload',()=>{if(current())void continueJob(platform,key,job,false)},!!flight));
  if(publishAllowed(platform,key,job.mode)&&checkingAllowed(job))controls.append(button('Check provider status',()=>{if(current())void continueJob(platform,key,job,true)},!!flight));
  controls.append(button('Refresh upload status',()=>{if(current())void readJob(platform,key,job)},!!flight));
  panel.append(controls);card.append(panel)
 }
 function exactAnswers(platform){
  const list=providers[platform]?.disclosures||[],answers=publishDisclosures[platform]||{};
  if(!list.length)return {};
  if(!list.every(d=>typeof answers[d.id]==='boolean')||Object.keys(answers).length!==list.length)return null;
  return Object.fromEntries(list.map(d=>[d.id,answers[d.id]]));
 }
 function appendPublishing(card,platform,v){
  const key=publishSelection?.key;if(!key)return;
  const jKey=jobKey(platform,key),job=jobs.get(jKey);
  if(job){appendJob(card,platform,key,job);return}
  if(!publishAllowed(platform,key))return;
  const at=epoch,s=scope,locked=!!flight||!!publishReview,wrap=el('label',undefined,'social-oauth-target'),select=el('select');select.setAttribute('aria-label','Upload mode for '+names[platform]);wrap.append(el('span','Upload mode','social-oauth-note'));
  const empty=el('option','Select upload mode');empty.value='';select.append(empty);
  for(const mode of v.modes){const opt=el('option',platform==='tiktok'&&mode==='draft'?'Draft in TikTok inbox':modeNames[mode]);opt.value=mode;select.append(opt)}
  select.value=v.modes.includes(publishChoices[platform])?publishChoices[platform]:'';select.disabled=locked;wrap.append(select);card.append(wrap);
  const btn=button('Review upload',()=>{if(owns(at,s)&&!flight&&!publishReview&&publishAllowed(platform,key,publishChoices[platform]))void reviewUpload(platform,publishChoices[platform])},locked||!select.value||exactAnswers(platform)===null);
  const update=()=>{btn.disabled=locked||!publishChoices[platform]||exactAnswers(platform)===null};
  select.onchange=()=>{if(!owns(at,s)||flight||publishReview||!publishAllowed(platform,key))return;publishChoices[platform]=v.modes.includes(select.value)?select.value:'';update()};
  for(const d of v.disclosures||[]){
   const labelNode=el('label',undefined,'social-oauth-target'),choice=el('select');choice.setAttribute('aria-label',d.label+' · '+names[platform]);
   labelNode.append(el('span',d.label,'social-oauth-note'));for(const [text,value] of [['Select an answer',''],['Yes','true'],['No','false']]){const opt=el('option',text);opt.value=value;choice.append(opt)}
   const saved=publishDisclosures[platform]?.[d.id];choice.value=typeof saved==='boolean'?String(saved):'';choice.disabled=locked;
   choice.onchange=()=>{if(!owns(at,s)||flight||publishReview||!publishAllowed(platform,key))return;const answers=publishDisclosures[platform]||(publishDisclosures[platform]={});if(choice.value==='true'||choice.value==='false')answers[d.id]=choice.value==='true';else delete answers[d.id];update()};
   labelNode.append(choice);card.append(labelNode)
  }
  if(uncertain.has(jKey)){card.append(info('The previous request could not be confirmed. Review the existing server record before submitting again.',{error:true}));btn.textContent='Review existing upload'}
  card.append(btn)
 }
 function appendPublishReview(){
  if(!publishReview)return;
  const captured=publishReview,platform=captured.platform,key=captured.key,at=epoch,s=scope,section=el('section',undefined,'social-publish-review'),rows=el('dl');
  section.append(el('h3','Review '+names[platform]+' upload'),el('p',captured.targetLabel,'social-oauth-note'));
  const tiktok=platform==='tiktok',meta=['instagram','facebook'].includes(platform);
  if(tiktok)section.append(el('p','Only the video is sent to TikTok drafts/inbox. Complete the draft in TikTok. Metadata below is copy-ready, not posted automatically.','social-oauth-note'));
  if(meta)section.append(el('p','Tags below are copy-ready, not sent as separate platform tag fields.','social-oauth-note'));
  for(const [title,value] of [['Run',captured.run],['Mode',platform==='tiktok'?'Draft in TikTok inbox':modeNames[captured.mode]],['File size',sizeText(captured.size)],...(captured.categoryLabel?[['Category',captured.categoryLabel]]:[]),[tiktok?'Title · copy-ready':'Title',captured.title],[tiktok?'Description · copy-ready':'Description',captured.description],[tiktok||meta?'Tags · copy-ready':'Tags',captured.tags.join(' · ')||'—'],...captured.disclosureRows]){
   const row=el('div');row.append(el('dt',title),el('dd',value));rows.append(row)
  }
  const expired=captured.expires<=Math.floor((deps.now?.()??Date.now())/1000);
  section.append(rows,el('p',expired?'Review expired. Cancel and review the latest output again.':'Confirm the exact verified video, metadata, destination and upload mode shown above.','social-oauth-note'));
  const controls=el('div',undefined,'social-oauth-controls');
  controls.append(button(flight?'Confirming…':'Confirm upload',()=>{if(owns(at,s)&&!flight&&publishReview===captured&&publishAllowed(platform,key,captured.mode))void confirmUpload(captured)},!!flight||expired),button('Cancel',()=>{if(owns(at,s)&&!flight&&publishReview===captured){publishReview=null;paint()}},!!flight));
  section.append(controls);host.append(section)
 }
 function paint(){
  if(!host||!owns(epoch,scope))return;
  syncSelection();
  host.replaceChildren();host.classList.add('social-oauth');
  host.append(el('h2',callbackOnly?'Connect account':'Publishing accounts'));
  if(notice)host.append(info(notice,{error:noticeError}));
  if(redirecting){host.append(info('Opening the secure connection page…'));return}
  if(linkedResult){const {platform,label:profile,emailMatched}=linkedResult,done=el('section',undefined,'social-oauth-review');done.append(el('h3',names[platform]+' linked'),el('p',profile),info(identityMessage(emailMatched),{good:true}),el('p','No video has been uploaded.','social-oauth-note'));host.append(done)}
  if(pending){
   const review=el('section',undefined,'social-oauth-review'),{head,text}=mark(pending.platform);
   text.append(el('p','Account review','social-oauth-note'));review.append(head);
   const at=epoch,s=scope,captured=pending;
   const stillCurrent=()=>owns(at,s)&&pending===captured&&!flight&&!redirecting;
   if(pending.choices){
    const labelNode=el('label',undefined,'social-oauth-target'),select=el('select');select.setAttribute('aria-label','Select '+names[pending.platform]+' account');labelNode.append(el('span','Choose the account to link.','social-oauth-note'));
    const opt=el('option','Select an account');opt.value='';select.append(opt);
    for(const c of pending.choices){const item=el('option',c.label);item.value=c.id;select.append(item)}
    select.value=pending.choices.some(c=>c.id===selected)?selected:'';
    select.disabled=!!flight;labelNode.append(select);review.append(labelNode);
    const controls=el('div',undefined,'social-oauth-controls'),go=button(flight?'Checking account…':'Review account',()=>{if(stillCurrent()&&captured.choices.some(c=>c.id===selected))void reviewTarget(captured,selected)},!!flight||!select.value);
    select.onchange=()=>{if(!stillCurrent())return;selected=captured.choices.some(c=>c.id===select.value)?select.value:'';go.disabled=!selected};controls.append(go);review.append(controls)
   }else{
    review.append(el('p',pending.label),info(identityMessage(pending.emailMatched),{good:true}),el('p','Link this account to your verified Pidailey user. No video will be published.','social-oauth-note'));
    const controls=el('div',undefined,'social-oauth-controls');controls.append(button(flight?'Confirming…':'Confirm '+names[pending.platform]+' account',()=>{if(stillCurrent())void confirmTarget(captured)},!!flight));review.append(controls)
   }
   host.append(review)
  }
  if(callbackOnly)return;
  if(!loaded&&!notice){host.append(info('Checking account connections…'));return}
  if(loaded){
   const list=el('div',undefined,'social-oauth-list');
   for(const id of platforms){
    const card=el('article',undefined,'social-oauth-card'),v=providers[id]||unavailable(),{head,text}=mark(id);
    text.append(info(v.state==='linked'?'Connected':v.state==='unlinked'?'Not connected':'Unavailable',{good:v.state==='linked'}));card.append(head);
    if(v.state==='linked'){card.append(el('p',v.label),el('p',identityMessage(v.emailMatched),'social-oauth-note'));appendPublishing(card,id,v)}
    else{
     const captured=scope,at=epoch,canStart=()=>owns(at,captured)&&!flight&&!pending&&!redirecting&&providers[id]?.state==='unlinked';
     if(v.state==='unlinked'&&confirmStart===id){
      card.append(el('p','Continue to authorize your '+names[id]+' account. A final account confirmation is required after you return.','social-oauth-note'));
      const controls=el('div',undefined,'social-oauth-controls');
      controls.append(button(flight?'Opening…':'Continue',()=>{if(canStart()&&confirmStart===id)void start(id)},!!flight),button('Cancel',()=>{if(canStart()){confirmStart='';paint()}},!!flight));card.append(controls)
     }else card.append(button('Connect '+names[id],()=>{if(canStart()){confirmStart=id;notice='';noticeError=false;paint()}},!!flight||!!pending||v.state!=='unlinked'));
    }
    list.append(card)
   }
   host.append(list);appendPublishReview()
  }
  const controls=el('div',undefined,'social-oauth-controls'),at=epoch,s=scope;controls.append(button('Refresh connections',()=>{if(owns(at,s)&&!flight){confirmStart='';pending=null;selected='';linkedResult=null;publishReview=null;publishChoices={};publishDisclosures={};void readStatus()}},!!flight));host.append(controls);
 }
 async function operation(path,body,accept,{fallback='Connection could not be verified. Try again.',kind='link',selectionKey=null,confirmKey=null,onFailure}={}){
  if(flight||!owns(epoch,scope))return;
  if(kind==='upload'&&selectedOutput()?.key!==selectionKey)return;
  const at=epoch,s=scope,controller=new AbortController();flight=controller;flightKind=kind;notice='';noticeError=false;paint();let timer;
  const current=()=>owns(at,s)&&flight===controller&&(kind!=='upload'||selectedOutput()?.key===selectionKey);
  const failure=text=>{notice=text;noticeError=true;onFailure?.()};
  try{
   if(!current())return;if(confirmKey)confirmingKey=confirmKey;
   const {r,j}=await Promise.race([request(path,body,controller.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{controller.abort();reject(Error('Connection response unavailable'))},kind==='upload'?30000:20000)})]);
   if(!current())return;
   if(r.status===401){pending=null;providers={};loaded=false;confirmStart='';selected='';publishReview=null;failure('Sign in to Workflow with an eligible verified account.');deps.authLost?.();return}
   if(r.status===403){publishReview=null;failure(kind==='upload'?'Upload access changed. Refresh account status.':'Account connection is unavailable for this verified user. Refresh connections.');return}
   if(!r.ok||!accept(j))failure(r.status===409?(kind==='upload'?'Upload source or review changed. Review the latest output again.':'Connection changed. Refresh and try again.'):fallback);
  }catch{if(current())failure(fallback)}
  finally{
   clearTimeout(timer);
   if(flight===controller&&owns(at,s)){flight=null;flightKind='';confirmingKey=null;syncSelection();paint()}
  }
 }
 function readStatus(){
  loaded=false;providers={};pending=null;confirmStart='';selected='';publishChoices={};publishDisclosures={};publishReview=null;
  return operation('/api/social-link/status',undefined,j=>{
   if(!j||j.available!==true||!j.providers||typeof j.providers!=='object')return false;
   const next=Object.fromEntries(platforms.map(p=>[p,normalizeProvider(p,j.providers[p])]));
   const review=j.pending===undefined||j.pending===null?null:normalizeReview(j.pending);
   if(j.pending&&!review)return false;
   providers=next;pending=review;selected='';loaded=true;return true
  },{fallback:'Account connection status unavailable. Refresh to retry.'});
 }
 function start(platform){
  return operation('/api/social-link/start',{platform,confirmed:true},j=>{
   const now=Math.floor((deps.now?.()??Date.now())/1000);
   if(typeof j?.redirect_url!=='string'||!/^https:\/\/connect\.composio\.dev\/link\/(?:ln_|lk_)[A-Za-z0-9_-]{1,256}$/.test(j.redirect_url)||!Number.isSafeInteger(j.expires_at)||j.expires_at<=now||j.expires_at>now+3600)return false;
   redirecting=true;confirmStart='';try{(deps.navigate||((url)=>window.location.assign(url)))(j.redirect_url);return true}catch{redirecting=false;return false}
  },{fallback:'The secure connection page is unavailable. Try again.'});
 }
 function reviewTarget(captured,target){
  return operation('/api/social-link/review',{target},j=>{
   const next=normalizeReview(j);if(!next||next.choices||next.platform!==captured.platform||next.target!==target)return false;
   pending=next;selected='';return true
  },{fallback:'The selected account could not be verified. Review it again.'});
 }
 function confirmTarget(captured){
  return operation('/api/social-link/confirm',{target:captured.target,digest:captured.digest,confirmed:true},j=>{
   if(j?.state!=='linked'||j.platform!==captured.platform||j.label!==captured.label||j.email_matched!==captured.emailMatched)return false;
   const result={platform:captured.platform,label:captured.label,emailMatched:captured.emailMatched};providers[captured.platform]={state:'linked',label:result.label,emailMatched:result.emailMatched,modes:[]};pending=null;selected='';linkedResult=result;deps.onLinked?.(result);return true
  },{fallback:'Connection confirmation could not be verified. Check account status before trying again.'});
 }
 function normalizeUploadReview(j,platform,mode,output,answers){
  const r=j?.review,now=Math.floor((deps.now?.()??Date.now())/1000),bounded=(v,n)=>typeof v==='string'&&v.length<=n&&!!v.trim()&&!/[\u0000-\u0008\u000b-\u001f\u007f]/.test(v);
  if(j?.available!==true||!r||!validDigest(r.digest)||r.platform!==platform||r.mode!==mode||r.run!==output.body.run||!label(r.target_label)||r.target_label!==providers[platform]?.label||!bounded(r.title,100)||!bounded(r.description,5000)||!Array.isArray(r.tags)||r.tags.length>40||r.tags.some(t=>!bounded(t,100))||new Set(r.tags).size!==r.tags.length||!Number.isSafeInteger(r.size)||r.size<1||r.size>sizeLimit||!Number.isSafeInteger(r.expires)||r.expires<=now||r.expires>now+86400)return null;
  const keys=Object.keys(answers),echo=r.disclosures;
  const categoryLabel=r.category_label===undefined?null:label(r.category_label);
  if((r.category_label!==undefined&&!categoryLabel)||(platform==='youtube'&&keys.length&&!categoryLabel))return null;
  if(keys.length){if(!echo||typeof echo!=='object'||Array.isArray(echo)||Object.keys(echo).length!==keys.length||keys.some(k=>!Object.hasOwn(echo,k)||typeof echo[k]!=='boolean'||echo[k]!==answers[k]))return null}
  else if(echo!==undefined&&(!echo||typeof echo!=='object'||Array.isArray(echo)||Object.keys(echo).length))return null;
  const disclosures=keys.length?{disclosures:{...answers}}:{};
  const disclosureRows=(providers[platform].disclosures||[]).map(d=>[d.label,answers[d.id]?'Yes':'No']);
  return {key:output.key,body:{platform,...output.body,mode,...disclosures},disclosureRows,categoryLabel,platform,mode,digest:r.digest,targetLabel:r.target_label,run:r.run,title:r.title,description:r.description,tags:[...r.tags],size:r.size,expires:r.expires}
 }
 function normalizeJob(j,mode,expectedSize,previous=null){
  if(!j||!validDigest(j.job_id)||typeof j.phase!=='string'||!Object.hasOwn(phases,j.phase)||!Number.isSafeInteger(j.offset)||j.offset<0||!Number.isSafeInteger(j.size)||j.size!==expectedSize||j.offset>j.size||!Number.isSafeInteger(j.updated)||j.updated<1||typeof j.attention!=='boolean'||previous&&(j.job_id!==previous.id||j.updated<previous.updated||j.offset<previous.offset))return null;
  return {id:j.job_id,phase:j.phase,offset:j.offset,size:j.size,updated:j.updated,attention:j.attention,mode}
 }
 function reviewUpload(platform,mode){
  const output=publishSelection;
  const answers=exactAnswers(platform);
  if(!output||!publishAllowed(platform,output.key,mode)||answers===null)return;
  return operation('/api/social-upload/review',{platform,...output.body,mode,...(Object.keys(answers).length?{disclosures:answers}:{})},j=>{
   const next=normalizeUploadReview(j,platform,mode,output,answers);if(!next)return false;publishReview=next;return true
  },{kind:'upload',selectionKey:output.key,fallback:'Direct upload is not available for this verified output and account. Manual download is still available.'});
 }
 function confirmUpload(captured){
  if(publishReview!==captured||captured.expires<=Math.floor((deps.now?.()??Date.now())/1000)||!publishAllowed(captured.platform,captured.key,captured.mode))return;
  const jKey=jobKey(captured.platform,captured.key);
  return operation('/api/social-upload/confirm',{...captured.body,confirmed:true,digest:captured.digest},j=>{
   const job=normalizeJob(j,captured.mode,captured.size);if(!job)return false;
   jobs.set(jKey,job);uncertain.delete(jKey);publishReview=null;return true
  },{kind:'upload',selectionKey:captured.key,confirmKey:jKey,fallback:'Upload request was not confirmed. Review the existing server record before submitting again.',onFailure:()=>{uncertain.add(jKey);publishReview=null}});
 }
 function continueJob(platform,key,previous,checking){
  const jKey=jobKey(platform,key);
  if(selectedOutput()?.key!==key||jobs.get(jKey)!==previous||!publishAllowed(platform,key,previous.mode)||(checking?!checkingAllowed(previous):!continuationAllowed(previous)))return;
  return operation('/api/social-upload/continue',{job_id:previous.id},j=>{
   const job=normalizeJob(j,previous.mode,previous.size,previous);if(!job)return false;jobs.set(jKey,job);return true
  },{kind:'upload',selectionKey:key,confirmKey:jKey,fallback:'Provider outcome could not be verified. Refresh the current upload status before continuing.',onFailure:()=>{jobs.set(jKey,{...previous,attention:true,needsRefresh:true})}});
 }
 function readJob(platform,key,previous){
  if(selectedOutput()?.key!==key)return;
  const jKey=jobKey(platform,key);
  return operation('/api/social-upload/status',{job_id:previous.id},j=>{
   const job=normalizeJob(j,previous.mode,previous.size,previous);if(!job)return false;jobs.set(jKey,job);return true
  },{kind:'upload',selectionKey:key,fallback:'Upload status could not be verified. Refresh status before taking further action.'});
 }
 function mount(node){sync();scope=live();host=node;if(!scope)return;paint();if(!loaded&&!flight&&!notice)void readStatus()}
 function mountReview(node,data){reset();scope=live();host=node;callbackOnly=true;loaded=true;if(!scope)return false;pending=normalizeReview(data);if(!pending){notice='Connection could not be verified. Return to Workflow and start again.';noticeError=true}paint();return !!pending}
 return {mount,mountReview,sync,reset};
};const createUploadUI=function createUploadUI(deps){
 const doc=deps.document||document;
 const el=(tag,text,cls)=>{const n=doc.createElement(tag);if(text!==undefined)n.textContent=String(text);if(cls)n.className=cls;return n};
 const names={youtube:'YouTube',tiktok:'TikTok',instagram:'Instagram',facebook:'Facebook'};
 const reasonLabels={
  verified_media_receipt_missing:'Private video file not yet verified.',
  final_approval_required:'Final approval is required.',
  independent_review_required:'Independent review is required.',
  final_output_missing:'Final video is not registered.',
  already_published:'This run has a completed legacy upload.',
  upload_review_required:'Verified metadata and source review is required.',
  upload_in_progress:'An upload operation is already in progress.',
  review_in_progress:'The final metadata and source review is in progress.',
  approved_review_pending_media:'Approval recorded. Private video file verification is pending.',
 };
 const formats={short:'Short',video:'Video',clip:'Clipped'};
 const clean=(v,max=140)=>typeof v==='string'&&v.length>0&&v.length<=max&&!/[\u0000-\u001f\u007f]/.test(v)?v:null;
 const hash=/^[0-9a-f]{40}$/;
 let host=null,scope=null,epoch=0,controller=null,loaded=false,candidates=[],providers={},selection='',state='idle';
 let metaController=null,metaEpoch=0,metaState='idle',metaResult=null;
 let mediaController=null,mediaEpoch=0,mediaState='idle',mediaResult=null,grantOpen=false;
 let socialEnabled=false,socialUI=null,socialHost=null;
 function socialSelection(){
  const c=candidates.find(x=>x.key===selection);
  if(!c?.reviewVerified||!c.finalApproved||!c.outputRecorded||mediaState!=='ready'||mediaResult?.key!==c.key)return null;
  return {run:c.run,creation_instance:c.creationInstance,source_head:c.sourceHead,revision:c.revision,review_verified:true,final_approved:true,media_available:true};
 }
 function resetSocial(){socialEnabled=false;socialUI?.reset();socialUI=null;socialHost?.remove();socialHost=null}
 function paintSocial(){
  if(!socialEnabled||typeof deps.createSocialUI!=='function')return;
  if(!socialUI)socialUI=deps.createSocialUI({document:doc,logos:deps.logos,identity:deps.identity,active:()=>socialEnabled&&deps.active(),canRead:deps.canRead,selection:socialSelection,authLost:deps.authLost});
  if(!socialHost){socialHost=el('section',undefined,'upload-panel');host.append(socialHost)}
  else if(socialHost.parentNode!==host)host.append(socialHost);
  socialUI.mount(socialHost);
 }
 const live=()=>deps.active()&&deps.canRead()?deps.identity():null;
 function clearMetadata(){metaEpoch++;metaController?.abort();metaController=null;metaResult=null;metaState='idle'}
 function clearMedia(){mediaEpoch++;mediaController?.abort();mediaController=null;mediaState='idle';mediaResult=null;grantOpen=false}
 function invalidate(){epoch++;controller?.abort();controller=null;clearMetadata();clearMedia();resetSocial();host?.replaceChildren();host=null;scope=null;loaded=false;candidates=[];providers={};selection='';state='idle'}
 function sync(){if(live()!==scope)invalidate()}
 function owns(at,ownScope){return at===epoch&&scope!==null&&scope===ownScope&&scope===live()}
 function normalize(x){
  if(!x||!Object.hasOwn(formats,x.format)||typeof x.run!=='string'||!/^[A-Za-z0-9][A-Za-z0-9_-]{0,99}$/.test(x.run)||x.run.startsWith('draft-')||['constructor','prototype','__proto__'].includes(x.run)||!Number.isSafeInteger(x.revision)||x.revision<1
    ||typeof x.creation_instance!=='string'||!/^[0-9a-f]{32}$/.test(x.creation_instance)||!hash.test(x.source_head||''))return null;
  const key=JSON.stringify([x.run,x.creation_instance,x.revision,x.source_head]);
  return {key,run:x.run,format:x.format,revision:x.revision,creationInstance:x.creation_instance,sourceHead:x.source_head,
   outputRecorded:x.final_output_recorded===true,reviewRecorded:x.review_recorded===true,reviewVerified:x.review_verified===true,
   approvalRecorded:x.final_approval_recorded===true,finalApproved:x.final_approved===true,
   mediaAvailable:x.media_available===true,reason:Object.hasOwn(reasonLabels,x.reason)?reasonLabels[x.reason]:'The verified output is not available.'};
 }
 function normalizedProvider(x){
  return x&&['verified','unlinked','unavailable'].includes(x.status)?{status:x.status,account:clean(x.account_label)}:{status:'unavailable',account:null};
 }
 function status(text,verified=false){
  const n=el('span',text,'upload-status');n.dataset.verified=String(verified===true);return n;
 }
 function fact(list,label,text,ok=false){const row=el('div',undefined,'upload-fact'),dt=el('dt',label),dd=el('dd');dd.append(status(text,ok));row.append(dt,dd);list.append(row)}
 function card(id){
  const name=names[id],provider=providers[id]||normalizedProvider(null),node=el('article',undefined,'upload-provider');
  const head=el('div',undefined,'upload-provider-head'),details=el('div');
  if(typeof deps.logos?.[id]==='string'&&/^[A-Za-z0-9+/=]+$/.test(deps.logos[id])){
   const logo=el('img');logo.src='data:image/png;base64,'+deps.logos[id];logo.alt='';logo.width=28;logo.height=28;head.append(logo);
  }
  details.append(el('h4',name),status(provider.status==='verified'?'Account verified':provider.status==='unlinked'?'Not linked':'Connection not verified',provider.status==='verified'));
  if(provider.status==='verified'&&provider.account)details.append(el('p',provider.account,'upload-label'));
  head.append(details);node.append(head);
  const button=el('button','Upload to '+name,'btn');button.type='button';
  // No verified server publishing operation currently exists. It is
  // intentionally impossible to enable it with a response flag alone.
  button.disabled=true;node.append(button);return node;
 }
 function paint(){
  if(!host||!owns(epoch,scope))return;
  const active=candidates.find(x=>x.key===selection)||null;
  const currentReady=active&&mediaState==='ready'&&mediaResult?.key===active.key?mediaResult:null;
  const oldSection=host.firstElementChild,oldFrame=host.querySelector?.('.upload-preview iframe'),oldGrid=host.querySelector?.('.upload-grid');
  // Keep an already opened Drive iframe mounted when unrelated metadata
  // readback re-renders; do not restart playback or repeat Google auth loads.
  const preserve=!!(currentReady&&oldSection&&oldGrid&&oldFrame?.getAttribute('src')===currentReady.preview);
  if(!preserve){if(socialEnabled&&socialHost?.parentNode===host){for(const child of Array.from(host.children))if(child!==socialHost)child.remove()}else host.replaceChildren()}
  host.classList.add('upload-view');
  const section=el('section',undefined,'upload-panel');
  section.append(el('h2','Verified outputs'));
  const feedback=el('p',state==='loading'?'Checking verified outputs…':state==='error'?'Could not check verified outputs. Refresh to retry.':state==='denied'?'Your account does not have upload access.':!candidates.length?'No verified outputs available.':active?(active.reviewVerified&&active.finalApproved?(currentReady?'Review, approval and private Drive output verified.':'Review and approval recorded. Private output verification is still required.'):'Output review or approval is not yet verified.'):'Select an output to review.','upload-note');feedback.setAttribute('role','status');feedback.dataset.uploadFeedback='true';section.append(feedback);
  const grid=el('div',undefined,'upload-grid'),left=el('div',undefined,'upload-output'),right=el('div',undefined,'upload-meta');
  if(!preserve&&candidates.length){
   const select=el('select',undefined,'upload-output-select');select.setAttribute('aria-label','Select upload output');
   for(const c of candidates){const opt=el('option',c.run+' · '+formats[c.format]);opt.value=c.key;select.append(opt)}
   select.value=selection;select.onchange=()=>{if(!owns(epoch,scope))return;if(selection===select.value)return;clearMetadata();clearMedia();selection=select.value;paint()};left.append(select);
  }
  if(!preserve){
   const preview=el('div',undefined,'upload-preview');
   if(currentReady){
    preview.dataset.ready='true';const frame=el('iframe');frame.setAttribute('title','Verified Drive video preview');frame.setAttribute('sandbox','allow-scripts allow-same-origin allow-presentation');frame.setAttribute('referrerpolicy','no-referrer');frame.setAttribute('allow','fullscreen');frame.setAttribute('allowfullscreen','');frame.setAttribute('loading','lazy');frame.setAttribute('src',currentReady.preview);preview.append(frame);
   }else{
    const svg=doc.createElementNS('http://www.w3.org/2000/svg','svg');svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('fill','none');svg.setAttribute('stroke','currentColor');svg.setAttribute('stroke-width','1.5');svg.setAttribute('aria-hidden','true');
    const path=doc.createElementNS('http://www.w3.org/2000/svg','path');path.setAttribute('d','M5 4h14v16H5zM10 8l5 4-5 4z');svg.append(path);preview.append(svg);
    preview.append(el('h3','Drive preview'),el('p',active?'Verify private Drive output to view it.':'Select a verified output to preview.','upload-label'));
   }
   left.append(preview);
   if(currentReady){
    if(currentReady.filename)left.append(el('p',currentReady.filename,'upload-label'));
    const actions=el('div',undefined,'upload-preview-actions');
    for(const [label,url] of [['Open in Drive',currentReady.view],['Download',currentReady.download]]){
     const link=el('a',label,'btn');link.href=url;link.target='_blank';link.rel='noopener noreferrer';link.referrerPolicy='no-referrer';actions.append(link)
    }
    left.append(actions,el('p','If the preview asks for Google login, open the private video in Drive.','upload-label'))
   }else if(active?.reviewVerified&&active.finalApproved&&active.outputRecorded){
    const actions=el('div',undefined,'upload-preview-actions'),captured=active.key,at=epoch,ownScope=scope;
    const ownsAction=()=>owns(at,ownScope)&&selection===captured;
    const noticeText=mediaState==='reader_required'?'Your verified email needs read-only access to this video.':mediaState==='missing'?'Verified Drive video not found.':mediaState==='unavailable'||mediaState==='error'?'Drive video could not be verified.':mediaState==='denied'?'Drive access denied.':mediaState==='stale'?'Output changed. Refresh the Upload tab.':mediaState==='grant_uncertain'?'Access change not confirmed. Check Drive access again.':'';
    const notice=el('span',noticeText,'upload-label');notice.setAttribute('role','status');
    if(mediaState==='reader_required'&&grantOpen){
     const prompt=el('div',undefined,'upload-preview-grant'),confirm=el('button','Grant reader access','btn'),cancel=el('button','Cancel','btn');
     prompt.append(el('p','Allow your verified email to view and download this video only. Private Drive access remains until removed in Drive, even after signing out.','upload-note'));
     confirm.type=cancel.type='button';confirm.onclick=()=>{if(ownsAction()&&grantOpen)void readMedia(active,'grant-reader')};cancel.onclick=()=>{if(!ownsAction())return;grantOpen=false;paint()};actions.append(confirm,cancel);prompt.append(actions);left.append(prompt,notice);
    }else{
     const isGrant=mediaState==='reader_required',btn=el('button',mediaState==='loading'?'Checking Drive…':mediaState==='granting'?'Granting access…':isGrant?'Grant access':'Prepare Drive preview','btn');btn.type='button';btn.disabled=['loading','granting','stale'].includes(mediaState);
     btn.onclick=()=>{if(!ownsAction())return;if(isGrant){grantOpen=true;paint()}else void readMedia(active,'inspect')};actions.append(btn);left.append(actions,notice);
    }
   }
  }
  right.append(el('h3','Metadata & source review'));
  const facts=el('dl',undefined,'upload-facts');
  fact(facts,'Format',active?formats[active.format]:'—');
  fact(facts,'Revision',active?String(active.revision):'—');
  fact(facts,'Independent review record',active?(active.reviewVerified?'Verified record':active.reviewRecorded?'Recorded · not verified':'Pending'):'—',active?.reviewVerified);
  fact(facts,'Final approval record',active?(active.finalApproved?'Verified record':active.approvalRecorded?'Recorded · not verified':'Pending'):'—',active?.finalApproved);
  fact(facts,'Final video',active?(active.outputRecorded?'Registered':'Not registered'):'—',false);
  fact(facts,'Drive output',active?(currentReady?'File verified':'Not verified'):'—',!!currentReady);
  right.append(facts);
  if(active&&!currentReady)right.append(el('p',active.reason,'upload-note'));
  if(active?.reviewVerified&&active.finalApproved){
   const control=el('div',undefined,'upload-metadata-control');
   const btn=el('button',metaState==='loading'?'Checking metadata…':metaState==='ready'?'Refresh metadata':'View reviewed metadata','btn');btn.type='button';btn.disabled=metaState==='loading';
   const captured=active.key;btn.onclick=()=>{if(owns(epoch,scope)&&selection===captured)void readMetadata(active)};
   const notice=el('span',metaState==='error'?'Private metadata unavailable. Retry.':metaState==='denied'?'Metadata access denied.':metaState==='stale'?'Output changed. Refresh the Upload tab.':metaState==='ready'?'Private package verified.':'','upload-label');notice.setAttribute('role','status');
   if(metaState==='stale')btn.disabled=true;
   control.append(btn,notice);right.append(control);
  }
  if(preserve){oldGrid.querySelector('.upload-meta').replaceWith(right);oldSection.querySelector('[data-upload-feedback]').replaceWith(feedback);oldSection.querySelector('.upload-private-metadata')?.remove()}
  else{grid.append(left,right);section.append(grid)}
  if(active&&metaResult?.key===active.key&&metaState==='ready'){
   const metadata=el('section',undefined,'upload-private-metadata'),rows=el('dl');
   metadata.append(el('h3','Reviewed publishing metadata'));
   for(const [label,key] of [['Title','title'],['Description','description'],['Tags','tags'],['Summary','summary']]){
    const block=el('div'),data=el('dd');block.append(el('dt',label));
    if(key==='tags'&&metaResult.data.tags.length){const tags=el('div',undefined,'upload-tags');for(const tag of metaResult.data.tags)tags.append(el('span',tag));data.append(tags)}
    else data.textContent=key==='tags'?'—':metaResult.data[key];
    block.append(data);rows.append(block)
   }
   metadata.append(rows);(preserve?oldSection:section).append(metadata);
  }
  if(preserve){if(socialEnabled)paintSocial();return}
  if(socialEnabled&&socialHost?.parentNode===host)host.insertBefore(section,socialHost);else host.append(section);
  if(socialEnabled&&typeof deps.createSocialUI==='function'){paintSocial();return}
  const destinations=el('section',undefined,'upload-panel');
  destinations.append(el('h2','Publish to'),el('p','Only accounts verified for your signed-in identity may publish.','upload-label'));
  const social=el('div',undefined,'upload-provider-list');for(const id of Object.keys(names))social.append(card(id));
  destinations.append(social,el('p','Download the verified video to upload manually. Direct platform publishing is not active.','upload-note'));host.append(destinations);
 }
 function normalizeMedia(j,active){
  if(!j||j.run!==active.run||j.creation_instance!==active.creationInstance||j.source_head!==active.sourceHead||j.revision!==active.revision||!['reader_required','ready','missing','unavailable'].includes(j.state))return null;
  if(j.state!=='ready'){
   if(['preview_url','view_url','download_url'].some(k=>j[k]!==null&&j[k]!==undefined))return null;
   return {key:active.key,state:j.state}
  }
  const prefix='https://drive.google.com/file/d/';
  const match=typeof j.view_url==='string'&&/^https:\/\/drive\.google\.com\/file\/d\/([A-Za-z0-9_-]{10,200})\/view$/.exec(j.view_url);
  if(!match)return null;
  const id=match[1],preview=prefix+id+'/preview',view=prefix+id+'/view',download='https://drive.google.com/uc?export=download&id='+id;
  if(j.preview_url!==preview||j.view_url!==view||j.download_url!==download)return null;
  return {key:active.key,state:'ready',preview,view,download,filename:clean(j.filename,255)};
 }
 async function readMedia(active,action){
  if(mediaController||!owns(epoch,scope)||selection!==active.key||!active.reviewVerified||!active.finalApproved||!active.outputRecorded||!['inspect','grant-reader'].includes(action))return;
  if(action==='grant-reader'&&(mediaState!=='reader_required'||!grantOpen))return;
  const grant=action==='grant-reader',at=epoch,ownScope=scope,seq=++mediaEpoch,abort=new AbortController();mediaController=abort;mediaState=grant?'granting':'loading';mediaResult=null;grantOpen=false;paint();let timer;
  const current=()=>owns(at,ownScope)&&seq===mediaEpoch&&selection===active.key&&mediaController===abort;
  try{
   const body={run:active.run,creation_instance:active.creationInstance,expected_head:active.sourceHead,expected_revision:active.revision,action,...(grant?{confirmed:true}:{})};
   const {r,j}=await Promise.race([deps.request('/api/upload/media',body,abort.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{abort.abort();reject(Error('Drive request timed out'))},30000)})]);
   if(!current())return;
   if(r.status===401){deps.authLost();return}
   if(r.status===403){mediaState='denied';return}
   if(r.status===409){mediaState='stale';return}
   const data=r.ok?normalizeMedia(j,active):null;
   if(!data){mediaState=grant?'grant_uncertain':'error';return}
   mediaResult=data;mediaState=grant&&data.state!=='ready'?'grant_uncertain':data.state;
  }catch{if(current())mediaState=grant?'grant_uncertain':'error'}
  finally{clearTimeout(timer);if(current()){mediaController=null;paint()}}
 }
 function normalizeMetadata(j,active){
  if(!j||j.run!==active.run||j.creation_instance!==active.creationInstance||j.source_head!==active.sourceHead||j.revision!==active.revision)return null;
  const v=j.metadata,allowed=['title','description','tags','summary'];
  const bounded=(s,n)=>typeof s==='string'&&s.length<=n&&!!s.trim()&&!/[\u0000-\u0008\u000b-\u001f\u007f]/.test(s);
  if(!v||Object.keys(v).length!==allowed.length||!allowed.every(k=>Object.hasOwn(v,k))||!bounded(v.title,100)||!bounded(v.description,5000)||!bounded(v.summary,4000)||!Array.isArray(v.tags)||v.tags.length>40||v.tags.some(t=>!bounded(t,100))||new Set(v.tags).size!==v.tags.length)return null;
  return {title:v.title,description:v.description,tags:[...v.tags],summary:v.summary}
 }
 async function readMetadata(active){
  if(metaController||!owns(epoch,scope)||selection!==active.key||!active.reviewVerified||!active.finalApproved)return;
  const at=epoch,ownScope=scope,seq=++metaEpoch,abort=new AbortController();metaController=abort;metaState='loading';metaResult=null;paint();let timer;
  const current=()=>owns(at,ownScope)&&seq===metaEpoch&&selection===active.key&&metaController===abort;
  try{
   const {r,j}=await Promise.race([deps.request('/api/upload/metadata',{run:active.run,creation_instance:active.creationInstance,expected_head:active.sourceHead,expected_revision:active.revision},abort.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{abort.abort();reject(Error('Metadata request timed out'))},30000)})]);
   if(!current())return;
   if(r.status===401){deps.authLost();return}
   if(r.status===403){metaState='denied';return}
   if(r.status===409){metaState='stale';return}
   const data=r.ok?normalizeMetadata(j,active):null;
   if(!data){metaState='error';return}
   metaResult={key:active.key,data};metaState='ready';
  }catch{if(current())metaState='error'}
  finally{clearTimeout(timer);if(current()){metaController=null;paint()}}
 }
 async function read(){
  if(controller||loaded||!owns(epoch,scope))return;
  const at=epoch,ownScope=scope,abort=new AbortController();controller=abort;state='loading';paint();let timer;
  try{
   const {r,j}=await Promise.race([deps.request('/api/upload',undefined,abort.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{abort.abort();reject(Error('Upload request timed out'))},15000)})]);
   if(!owns(at,ownScope))return;
   if(r.status===401){deps.authLost();return}
   if(r.status===403){state='denied';loaded=true;return}
   if(!r.ok||j?.available!==true||!Array.isArray(j.candidates)||j.candidates.length>500){state='error';loaded=true;return}
   const rows=j.candidates.map(normalize).filter(Boolean);const keys=new Set();candidates=rows.filter(x=>{if(keys.has(x.key))return false;keys.add(x.key);return true});
   // Prefer independently verified + approved output; all other rows
   // remain visibly blocked rather than being described as ready.
   candidates.sort((a,b)=>Number(b.reviewVerified&&b.finalApproved)-Number(a.reviewVerified&&a.finalApproved)||a.run.localeCompare(b.run)||b.revision-a.revision);
   if(!candidates.some(x=>x.key===selection))selection=candidates[0]?.key||'';
   providers=Object.create(null);
   for(const id of Object.keys(names))providers[id]=normalizedProvider(j.providers?.[id]);
   socialEnabled=j.social_link_enabled===true&&typeof deps.createSocialUI==='function';
   state='ready';loaded=true;
  }catch{if(owns(at,ownScope)){state='error';loaded=true}}
  finally{clearTimeout(timer);if(controller===abort){controller=null;if(owns(at,ownScope))paint()}}
 }
 function mount(node){sync();scope=live();host=node;if(!scope)return;paint();void read()}
 return {mount,sync,reset:invalidate};
};const uploadLogos={"facebook":"iVBORw0KGgoAAAANSUhEUgAAADwAAAA8CAYAAAA6/NlyAAAFOklEQVR4nN2bP2wbVRzHP7/XKDlFQjooK02KRCWWEMJUpBYrXQutysBCRaggjcRQp0gsQf0DEmuTpUqdQi0QCwstZWJonDIgMRCnTHQgV1q2Qq+LfTayfwy2G//Pne/OifuRTo7v3v3e75vfe8/v/e6dEBN2Uu1ijkQZJhHGRJlUsIHxpqIOgqOKK7CBIWNZZN1FcePwS6I0ZifV9nKcQUkgJEIZEzJa5rrs4Ya3LE4kDhKRYGtOE5Q4H1pkJ4QMwkVvWTLhTYUgdqGtbJaF+eIVudGrgZ4EW3M6TolrfRTaiJCuRtwJeqsJesPIaT2jJdZ3TCyAMkOZW9asvhf0Vt8RtpNq53OcF0gGrSROFC4VUnLWb3lfgu2k2oUcqwqTPXsWIwLrajjhp4lvK9ia03HKrNL6+7nb2MQwvZ3oroIHSGyNTavIlJvuPGnpOmhJme8ZHLEA+wvD3LJn1O5UYKjThZFZvRR3n514AQ6/BBP7YGxv5ajn3j+Vzzv34d5D2HgAP9/tblPh1fww54C2A1nbJm19qDMI1wIr8IE9Ch8dgZMHWwVuh/MQXl7wVVQVzhZSsth8oUVwnP320AFYmQkutEYAwSg8EsNU8yDW2ofLXCAGsZ++CT993LvYoAg8i/JV8/kGwcOzehwIPHvZjncPwsLRqK36QElYc5qoP2WavlyKus6xvZXo7hCCcq7+xBPB1geaIIamvHC0f824LU1R3orwHs5HXdfYXjj5etRWA9MQZQPVkVmjX/0cOhC1xR5RErXJyBCAljkeaa6nyluTwe+5/Qd888vWBKM2+QjZLcQbJglcGAIQ4RgaymBb9j3vv6wCp9MVse2oCe8Z4XDlY0Zta5hHIc21JX/Ff9nPb8IXP8bhxRPUKvKcsYbimS8HaYKq8G2HyEZJboQ3DCaeVE0QwbfvRtBkfSDKfiPwSvxVdedxvi/ViAgTRgW7L9V1we2PYFSZNOhALfBDIWAbBiujEZbxwHnpQUesWQ015Vg42p/VkALvXIabG+HMDE6EFf76N7wZAzjhzcTP4xxs3A9txjEKbnh34icCsSA4RiBcr+gTd/4Ob0PhsVHIhjcVL0o0U09RskZLg9GH74Rv0ophzRRLZMK7EzMKvz8Ib8byyBrS4iK9i1Yqy7uWI6iddjaqR/Y+uLlePawiZNy0uENVr9egt2Xi5Vvt17K1pwx++CELn3zXS+2+UVVuQDWn5RVZtIZ7y1q6ufb//bEAg4ybj389LKYiuDLTCtmsdz1CpvaMaWtqWeLiTvkTM4rwWe3LE8HeVck8pVF26je0NS4enr4oq4H5+hMNgqtRXu2vT7GhCOlcqnHXXuvyUDilGk+eus849X23Rotgb1kc06bggKHAhXZbmNomAPIpWVRlMWan4kJFWfJS8nW7ix0zHoX/uKiwHp9f8SCwnl+R+U7XO6d40uIWikwDm3E4FhObani7W4HuOa20uJiBEf2nn62H2ybxvGVxMEzv4uatAr9Zo7zmZ3Opr6yltyxOISVT1YEshifJPaOiLI2McsTvSyGB0rSFFZlHOcUuaOKqPFKYz6/IfJA3YALnpb0VSVf7dZqdibairMoepgopWQp6c0+JeG9ZHC8l75dLnKAS7X4IV5RVykx7K7Lt4NSJUE8eil/KdS8lL1JmujoHV6IX3yj0arhXeTpuHw5C1YmMNafjWuKYGI6xlTIKskFI6/7KIKxZoyxF+ZZaJIJrVJvZErD0a1JtKvutE8AEW6/hjTfd5mgJFyGrZbJa5t7oM6zVRHpROgj8D68G8f+RF+EgAAAAAElFTkSuQmCC","youtube":"iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAn0lEQVR42sWTwQ3DIAxFH6gDsEEYwSOwQjbIiNkgHSEjkA3Y4PfQJGpVgdpw6JcsQGAj289OEj3ydOp27pwLgO2nVHl/39cVqQAgCcEk0I82SQKBXXA+zDwQO0pg/iXvT+UMKbUCxHYXhgGWBeYZYuxoYwgXOdg2GMdnGjlXOVjrJTIopfVF9kCuXredD6D6QHLnML2jbED4BmX392l8ADl8hRUrwAcKAAAAAElFTkSuQmCC","tiktok":"iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADZklEQVR42u2Xa2hbZRjHf+eWpG3apk2zZGg7m3mJaevohqAywQtss7ZTcIUV5wXFijj8oAgqiF+GIgzsBwXx8sHLBBkTHFXcHFuxWxXmNBuW+mHSVdq5pE0bp1ku5/L4oXG2qy1NuxqQPXDgvIfnPO/vPO/zPv/zKoADKJTIVEpsVwBKDqAv52WtspJA10NU+P0oIqS+7GXyVAynyDgOIEu5tFVBufPgEfkmnZGTeVP63/xAbnfXFhVj2UvgFqHF4+ImQ2dj+ybao63/fQ04UrhZE2LbS8/S7A+VrgjDD7Sx+923Wdu6Hgxj5Wtgy4HDkrRsudRio2Oy85NPJdJxv7hQFopz+QCcTE7EcS5CWCLyy0efy2PehnljLHobKm4PRn09ejCE5HJkYicQkVk+9rEYZwd/xt91LxUBPxoQdpXRoJctow+oKt7bNhLo3E5k/QZaVwdZfS7BqR1PsCcdn+36+598tms333/8Hju33Ee0qYny2OkFpW5BAEXXqX3wYW7sfopHrwvT7qsiaOiguxmobmDfhXFm5kBRVbK2zZ7j/Xx1fIAWj4+wy8tQ/vzSAKo2t9H09DO8cv1a7qr2zsi1PSf9FyEKX5vEpi+bpC+bXFor1uvqCO14hO7GhunJbQe7/wfMA9+SGhklMTWJo6ygFnha1rGuuYk2XxUA1hf9jL34Bm+NnORgdoIJMUnX+Zb9JzMvgLsxzM21NdToGuRMcvsO0TMSoyc98o8YISsnx6phcJXbNT2wLCZTKQ5lJy5x0kCdEcKyKJZpXgAzkcCx7elBeRla87U4jjMnSxV+P3phVudckqxlXh6A9OBPDMcL+1yBYHcnm7d2gMcDhgt3JErg8Se5ZVWASk2DvEnuxyHOmBeKF7N/bZOaJne/+rpMzmitiakpeXl/r9zx/oey6cgx2fXrWRnPmyIiYh+NyenoVoka3mJb+vxa4KlvkHcO980SGUdExm1H4qYlVuGZPRqXTOfz8povIurCwlO8GF19Q0R69/eKmNYcxRPHEfvEkGS2vyB7AxskpLmLFjRlMQeTUHUNz3Vso+ueDkKNa9BUFfltgtxAjLGvj7L3zCA9fwwTt3NFr/+iAP6u1qirilurg1xjlCM5k+HMeb7Lpxiy0jhL7AmLBrhyMPnfn4ykVAB/AaIQHtjf81FDAAAAAElFTkSuQmCC","instagram":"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"};const draftHandoffPresentation=function draftHandoffPresentation(run){
 const clip=run?.version===9&&run.format==='clip',short=run?.version===7&&run.format==='short',video=run?.version===8&&run.format==='video'&&['topic','reference'].includes(run.route);
 if(clip||!short&&!video||run?.draft_handoff==='not_required')return null;
 const producer=video&&run.route==='topic'?'02-storyboard':'01-reference',steps=Array.isArray(run.steps)?run.steps:Array.isArray(run.view?.steps)?run.view.steps:[],at=steps.findIndex(s=>s?.id===producer);
 if(at<0||steps[at].state!=='done')return null;
 const pending=steps.slice(at+1).filter(s=>s&&typeof s.id==='string'&&!['done','skipped'].includes(s.state)).map(s=>s.id);
 if(!pending.length)return null;
 const status=run.draft_handoff,message=status==='registered'?'Private draft receipt registered · physical access not verified':status==='missing'?'Private draft package not registered':'Private draft package unverified — refresh source';
 return {blocked:status!=='registered',message,pending};
};const createVisualQualityUI=function createVisualQualityUI(deps){
 const doc=deps.document||document,head=/^[a-f0-9]{40}$/,idPattern=/^[a-f0-9]{32}$/,hash=/^[a-f0-9]{64}$/,levels=['low','medium','high'],label=level=>level[0].toUpperCase()+level.slice(1);
 const effort={low:'Focused · shorter',medium:'Balanced · moderate',high:'Extensive · longer'};
 const el=(tag,text,cls)=>{const n=doc.createElement(tag);if(text!==undefined)n.textContent=String(text);if(cls)n.className=cls;return n};
 let identity=null,epoch=0,host=null,current=null,styles=null,sources=null,flight=null,choice=null,source='',name='',confirmed=false,status='',error=false,saveBusy=false;
 function identityNow(){return deps.readable()?deps.identity():null}
 function reset(){epoch++;flight?.abort();flight=null;identity=identityNow();host=null;current=null;styles=sources=null;choice=null;source=name='';confirmed=false;status='';error=false;saveBusy=false}
 function sync(){if(identity!==identityNow())reset();if(!deps.active()){host=null;if(flight){epoch++;flight.abort();flight=null;saveBusy=false;styles=sources=null}}}
 function owns(at){return at===epoch&&identity!==null&&identity===identityNow()&&deps.active()&&deps.writable()}
 const validName=value=>typeof value==='string'&&value===value.trim()&&value.length>0&&new TextEncoder().encode(value).length<=70&&!/[\u0000-\u001f\u007f]/.test(value);
 function normalizeStyle(x){return x&&idPattern.test(x.style_id||'')&&hash.test(x.style_sha256||'')&&validName(x.name)?{style_id:x.style_id,name:x.name}:null}
 function selected(){sync();return deps.writable()&&choice?{...choice}:null}
 function rowLabel(r){
  const q=r?.visual_quality;
  if(q?.mode==='effort'&&levels.includes(q.level))return 'Effort: '+label(q.level)+' · '+effort[q.level];
  if(q?.mode==='saved_style'&&idPattern.test(q.style_id||''))return 'Saved Rea Video style'+(styles?.find(s=>s.style_id===q.style_id)?' · '+styles.find(s=>s.style_id===q.style_id).name:'');
  return 'Workflow default';
 }
 function selectField(title,options,value,change){const wrap=el('label',undefined,'vq-controls'),caption=el('span',title,'vq-help'),n=el('select');n.setAttribute('aria-label',title);for(const [id,text] of options){const o=el('option',text);o.value=id;n.append(o)}n.value=value;n.onchange=()=>change(n.value);wrap.append(caption,n);return [wrap,n]}
 function btn(text,action,disabled=false,primary=false){const b=el('button',text,primary?'primary':'btn');b.type='button';b.disabled=disabled;b.onclick=action;return b}
 function render(){
  if(!host||!deps.active()||identity!==identityNow())return;
  host.replaceChildren();host.classList.add('visual-quality');
  if(current){host.append(el('h3','Current run'),el('p',rowLabel(current),'vq-help'))}
  if(!deps.writable()){host.append(el('p','Visual quality is set when a run is created.','vq-help'));return}
  host.append(el('h3','Effort'),el('p','Relative production effort and time. Required quality checks stay the same.','vq-help'));
  const grid=el('div',undefined,'vq-grid');for(const level of levels){const b=btn(label(level),()=>{choice={mode:'effort',level};render()});b.append(el('small',effort[level]));b.setAttribute('aria-pressed',String(choice?.mode==='effort'&&choice.level===level));grid.append(b)}host.append(grid);
  const [selectWrap,select]=selectField('Saved Rea Video style',[['','Select a saved style'],...(styles||[]).map(s=>[s.style_id,s.name])],choice?.mode==='saved_style'?choice.style_id:'',v=>{choice=v&&styles?.some(s=>s.style_id===v)?{mode:'saved_style',style_id:v}:null;render()});
  select.disabled=!styles?.length||saveBusy;host.append(selectWrap);
  const options=el('div',undefined,'vq-row');
  options.append(btn('Refresh styles',()=>void load(true),!!flight||saveBusy),btn('Use workflow default',()=>{choice=null;render()},!choice));
  host.append(options,el('p',choice?'Selected for the next native Video run. Review in Create run.':'Select an effort or saved style for the next run.','vq-help'));
  if(styles!==null&&!styles.length)host.append(el('p','No saved styles.','vq-help'));
  const save=el('div',undefined,'visual-quality vq-divider');save.append(el('h3','Save Rea Video style'));
  if(sources?.length){
   const [sourceWrap,sourceInput]=selectField('Analysed reference run',[['','Select a reference run'],...sources.map(s=>[s.run,s.run+' · rev '+s.revision])],source,v=>{source=v;confirmed=false;render()});sourceInput.disabled=saveBusy;
   const input=el('input');input.type='text';input.maxLength=70;input.autocomplete='off';input.value=name;input.placeholder='Rea Video';input.setAttribute('aria-label','Style name');input.disabled=saveBusy;
   const check=el('input');check.type='checkbox';check.checked=confirmed;check.disabled=saveBusy;const confirm=el('label',undefined,'vq-confirm');confirm.append(check,el('span','Save these general visual controls for future runs. No source video is copied.'));
   const submit=btn('Save style',()=>void saveStyle(),true,true);
   const validate=()=>{submit.disabled=saveBusy||!sources?.some(s=>s.run===source)||!validName(name.trim())||!confirmed};
   input.oninput=()=>{name=input.value;validate()};check.onchange=()=>{confirmed=check.checked;validate()};validate();save.append(sourceWrap,input,el('p','Use up to 70 UTF-8 bytes for the name.','vq-help'),confirm,submit);
  }else save.append(el('p',sources===null?'Checking verified reference runs…':'No eligible analysed reference runs.','vq-help'));
  host.append(save);const notice=el('p',status,'vq-status');notice.setAttribute('role','status');notice.dataset.error=String(error);host.append(notice);
 }
 async function bounded(path,options,controller,ms=30000){let timer;try{return await Promise.race([(async()=>{const r=await deps.fetch(path,{credentials:'same-origin',cache:'no-store',...options,signal:controller.signal});return {r,j:await r.json()}})(),new Promise((_,reject)=>{timer=setTimeout(()=>{controller.abort();reject(Error('Request timed out'))},ms)})])}finally{clearTimeout(timer)}}
 async function load(force=false){
  if(!deps.writable()||!deps.active()||flight||saveBusy||!force&&styles!==null&&sources!==null)return;
  const at=epoch,controller=new AbortController();flight=controller;status='Checking saved styles…';error=false;render();
  try{
   const {r,j}=await bounded('/api/visual-quality',{},controller);if(!owns(at))return;
   if(r.status===401){deps.authLost?.();return}
   if(!r.ok||j?.available!==true||!Array.isArray(j.styles)||j.styles.length>1000)throw Error('Saved styles unavailable.');
   const rows=j.styles.map(normalizeStyle);if(rows.some(x=>!x)||new Set(rows.map(x=>x.style_id)).size!==rows.length)throw Error('Saved styles unavailable.');styles=rows;
   if(choice?.mode==='saved_style'&&!styles.some(s=>s.style_id===choice.style_id))choice=null;
   const refs=new Map((deps.runs()||[]).map(r=>[r.run||r.name,r.revision]));
   sources=[];
   if(refs.size){
    const {r:p,j:plan}=await bounded('/api/run-lifecycle',{},controller);if(!owns(at))return;if(p.status===401){deps.authLost?.();return}
    if(!p.ok||plan?.available!==true||!head.test(plan.source_head||'')||!Array.isArray(plan.runs))throw Error('Verified reference runs unavailable.');
    sources=plan.runs.filter(r=>r.pipeline==='video'&&r.visual_style_eligible===true&&refs.get(r.run)===r.revision&&idPattern.test(r.creation_instance||'')&&Number.isSafeInteger(r.revision)&&r.revision>0).map(r=>({run:r.run,creation_instance:r.creation_instance,revision:r.revision,source_head:plan.source_head}));
   }
   if(!sources.some(s=>s.run===source)){source='';confirmed=false}
   status='';
  }catch{if(owns(at)){styles=null;sources=[];status='Saved styles or verified reference runs unavailable. Refresh to retry.';error=true}}
  finally{if(flight===controller){flight=null;render()}}
 }
 async function saveStyle(){
  const selectedSource=sources?.find(r=>r.run===source);if(!deps.writable()||!deps.active()||flight||saveBusy||!selectedSource||!confirmed||!name.trim())return;
  const at=epoch,controller=new AbortController();flight=controller;saveBusy=true;status='Saving style…';error=false;render();
  const body={action:'save-style',run:selectedSource.run,creation_instance:selectedSource.creation_instance,expected_head:selectedSource.source_head,expected_revision:selectedSource.revision,name:name.trim(),confirmed:true};
  let done=false;
  try{
   for(let i=0;i<4;i++){
    const {r,j}=await bounded('/api/visual-quality',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify(body)},controller,90000);
    if(!owns(at))return;if(r.status===401){deps.authLost?.();return}
    if(r.status===202&&j?.pending===true&&Number.isInteger(j.retry_after_seconds)&&j.retry_after_seconds>=1&&j.retry_after_seconds<=30&&i<3){await new Promise(resolve=>setTimeout(resolve,j.retry_after_seconds*1000));if(!owns(at)||controller.signal.aborted)return;continue}
    const saved=r.ok?normalizeStyle(j):null;if(!saved||saved.name!==body.name)throw Error('Style save could not be verified.');
    done=true;choice={mode:'saved_style',style_id:saved.style_id};styles=[...(styles||[]).filter(s=>s.style_id!==saved.style_id),saved];name='';confirmed=false;status='Style saved.';break
   }
   if(!done){status='Save is pending. Refresh before reviewing again.';error=true}
  }catch{if(owns(at)){status='Style save could not be verified. Refresh before retrying.';error=true;confirmed=false}}
  finally{if(flight===controller){flight=null;saveBusy=false;render()}}
 }
 function mount(node,run){sync();host=node;current=run;render();if(deps.writable()&&styles===null&&!flight&&!error)void load()}
 return {mount,sync,reset,selected};
};const normalizeUptimeMonitor=function normalizeUptimeMonitor(value){
 const empty=()=>({status:'unavailable',observedAt:null,stale:true,monitors:[]});
 if(!value||typeof value!=='object'||!['ok','unavailable'].includes(value.status)||typeof value.stale!=='boolean')return empty();
 const stamp=x=>typeof x==='string'&&/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/.test(x)&&Number.isFinite(Date.parse(x))&&new Date(Date.parse(x)).toISOString().slice(0,19)===x.slice(0,19)?x:null;
 if(value.status==='unavailable')return empty();
 const observedAt=stamp(value.observedAt);if(!observedAt||!Array.isArray(value.monitors)||value.monitors.length<1||value.monitors.length>3)return empty();
 const seen=new Set(),monitors=[],num=(x,max)=>x===null||typeof x==='number'&&Number.isFinite(x)&&x>=0&&x<=max;
 for(const row of value.monitors){
  if(!row||!['console','workflow','house'].includes(row.service)||seen.has(row.service)||!['up','down','paused','pending','unknown'].includes(row.status)||row.intervalSeconds!==300||!num(row.uptime7d,100)||!num(row.uptime30d,100)||!num(row.responseMs,300000)||!(row.lastIncidentAt===null||stamp(row.lastIncidentAt))||![null,'down','up'].includes(row.lastIncidentState))return empty();
  seen.add(row.service);const measured=['up','down'].includes(row.status);monitors.push({service:row.service,status:row.status,intervalSeconds:300,uptime7d:measured?row.uptime7d:null,uptime30d:measured?row.uptime30d:null,responseMs:measured?row.responseMs:null,lastIncidentAt:row.lastIncidentAt,lastIncidentState:row.lastIncidentAt===null?null:row.lastIncidentState});
 }
 return {status:'ok',observedAt,stale:value.stale,monitors};
};const uptimeMonitorMarkup=function uptimeMonitorMarkup(snapshot,{busy=false}={}){
 const esc=x=>String(x??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
 const stamp=x=>x&&Number.isFinite(Date.parse(x))?new Date(x).toLocaleString():'Not observed';
 const val=(x,suffix)=>typeof x==='number'&&Number.isFinite(x)?x.toLocaleString(undefined,{maximumFractionDigits:2})+suffix:'—';
 const names={console:'Console',workflow:'Workflow',house:'House'},states={up:'Up',down:'Down',paused:'Paused',pending:'Pending',unknown:'Unknown'};
 const actions='<div class="uptime-summary"><p class="meta" role="status">'+(!snapshot?(busy?'Checking saved uptime observations…':'Awaiting verified uptime observations.') :snapshot.status!=='ok'?'Uptime observations unavailable.':((snapshot.stale||Date.now()-Date.parse(snapshot.observedAt)>=300000)?'Stale observation · ':'Observed · ')+esc(stamp(snapshot.observedAt)))+'</p><button type="button" class="btn" data-uptime-refresh'+(busy?' disabled aria-busy="true"':'')+'>'+(busy?'Checking…':'Refresh uptime')+'</button></div>';
 const rows=(snapshot?.monitors||[]).map(m=>'<article class="uptime-service"><div class="uptime-service-head"><strong>'+esc(names[m.service])+'</strong><span class="uptime-state" data-uptime-state="'+esc(m.status)+'">'+esc(states[m.status])+'</span></div><dl class="uptime-values"><div><dt>7-day uptime</dt><dd>'+esc(val(m.uptime7d,'%'))+'</dd></div><div><dt>30-day uptime</dt><dd>'+esc(val(m.uptime30d,'%'))+'</dd></div><div><dt>Response time</dt><dd>'+esc(val(m.responseMs,' ms'))+'</dd></div><div><dt>Check interval</dt><dd>5 min</dd></div></dl><p class="meta">Last incident: '+esc(m.lastIncidentAt?stamp(m.lastIncidentAt)+(m.lastIncidentState?' · '+states[m.lastIncidentState]:''):'Not observed')+'</p></article>').join('');
 return '<div class="uptime-panel">'+actions+rows+'<p class="meta">Edge reachability only · saved measurements, not internal dependencies.</p></div>';
};const createApiMonitorPresentation=function createApiMonitorPresentation({infra,esc,fmt,pill,stat,monitorBadge,nfmt,bytesfmt,observed,monitorAccess,technicalWrite,canPoll}){
function usagePeriod(v){return v==='current_billing_period'?'Current billing period':v==='lifetime'?'Lifetime':v==='last_7_days'?'Last 7 days':v==='last_30_days'?'Last 30 days':'Period not reported'}
function composioUsagePanel(usage,title='Composio usage & billing'){
 const stamp=typeof usage?.observedAt==='string'?Date.parse(usage.observedAt):NaN,age=Date.now()-stamp;
 const valid=usage?.source==='dashboard_observation'&&Number.isFinite(stamp)&&age>=-300000;
 if(!valid)return '<p class="meta">No verified Composio billing observation is available yet.</p>';
 const count=v=>Number.isSafeInteger(v)&&v>=0?nfmt(v):'Unavailable',usd=v=>Number.isSafeInteger(v)&&v>=0?'USD '+(v/100).toFixed(2):'Unavailable',period=usagePeriod(usage.toolCallsPeriod),stale=usage.stale===true||age>86400000;
 const p=usage.platform;
 let body='<div class="row"><p class="meta">Source: Composio dashboard observation · '+esc(new Date(stamp).toISOString())+'</p>'+monitorBadge(stale?'warn':'neutral',stale?'Observation stale':'Observation recent')+'</div><div class="cf-metrics">'+stat(count(usage.toolCallsTotal),'Total tool calls')+stat(usd(usage.walletBalanceUsdCents),'Wallet balance (USD)')+'</div><p class="small">Total tool calls period: '+esc(period)+'.</p>';
 if(p&&p.plan==='Hobby')body+='<div class="row"><span class="small">Platform plan · separate allowance '+pill('pending','Hobby')+'</span>'+stat(count(p.monthlyToolCallLimit),'Monthly tool-call limit')+'</div>';
 else body+='<p class="small">Platform allowance: not reported.</p>';
 return apiUsageGroup(title,body);
}
function apiUsageGroup(title,body){return '<article class="task"><h3>'+esc(title)+'</h3>'+body+'</article>'}
function cloudflareApiUsage(){
 const s=infra,details='<button data-tab="cloudflare" type="button">Open Resource Monitor</button>';
 if(s?.status!=='ok')return apiUsageGroup('Cloudflare usage','<p class="meta">No verified Cloudflare usage snapshot is available.</p>'+details);
 const today=s.workers?.today||{},day=s.window?.todayUTC,age=Date.now()-Date.parse(s.checkedAt),current=Number.isFinite(age)&&age>=-60000&&age<=45*60000;
 return apiUsageGroup('Cloudflare usage','<div class="row"><p class="meta">UTC day '+esc(day||'not reported')+' · Observed '+esc(fmt(s.checkedAt))+'</p>'+monitorBadge(current?'neutral':'warn',current?'Observation recent':'Observation stale or unverified')+'</div><div class="cf-metrics">'+stat(nfmt(today.requests),'Account UTC-day requests')+stat(nfmt(today.errors),'Account UTC-day errors')+stat(nfmt(today.subrequests),'Account UTC-day subrequests')+'</div>'+details)
}
function ownerProviderObservations(provider=null){
 if(!monitorAccess()||!canPoll())return '';
 const p=infra?.providerObservations,stamp=v=>typeof v==='string'&&Number.isFinite(Date.parse(v))?Date.parse(v):NaN,validTime=v=>Number.isFinite(stamp(v))&&stamp(v)<=Date.now()+5000;
 if(p?.schema!==1||!validTime(p.observedAt))return '';
 const when=v=>validTime(v)?v:'Unavailable',reset=v=>Number.isFinite(stamp(v))?v:'Unavailable',aged=v=>!validTime(v)||Date.now()-stamp(v)>=6*3600000;
 const state=(v,at,until)=>v?.status==='unavailable'?'Unavailable':v?.stale===true||v?.status==='stale'||aged(at)||(Number.isFinite(stamp(until))&&stamp(until)<=Date.now())?'Last observation stale':'Observed';
 const badge=(v,at,until)=>{const text=state(v,at,until);return monitorBadge(text==='Last observation stale'?'warn':'neutral',text)};
 const count=v=>observed(v)?nfmt(v):'Unavailable';
 let out='',g=p.github,q=p.vidiq;
 if((provider===null||provider==='github')&&g?.source==='github_oauth_rate_limit'&&g.period==='current_rate_limit_window'&&validTime(g.observedAt)&&g.buckets&&typeof g.buckets==='object'){
  const families=[['core','Core REST'],['graphql','GraphQL'],['search','Search'],['code_search','Code search']];
  out+=apiUsageGroup('GitHub · API rate windows','<p class="meta">Source: authenticated OAuth rate-limit observation · '+esc(when(g.observedAt))+'</p><p class="small">Saved rate-limit windows, not cumulative API calls.</p>'+families.map(([key,label])=>{const b=g.buckets[key];return '<article class="task"><div class="row"><strong>'+esc(label)+'</strong>'+(b?badge(b,g.observedAt,b.resetAt):pill('warning','Unavailable'))+'</div>'+(b?'<div class="cf-metrics">'+stat(count(b.limit),'Observed window limit')+stat(count(b.used),'Observed window used')+stat(count(b.remaining),'Observed window remaining')+'</div><p class="small">Reset: '+esc(reset(b.resetAt))+(Number.isFinite(stamp(b.resetAt))&&stamp(b.resetAt)<=Date.now()?' · Window reset since observation.':'')+'</p>':'<p class="small">No verified counts for this resource family.</p>')+'</article>'}).join(''));
 }

 if((provider===null||provider==='vidiq')&&q?.source==='vidiq_credit_balance'&&q.period==='current_credit_balance'&&validTime(q.observedAt)&&['limited','unlimited'].includes(q.type)){
  out+=apiUsageGroup('vidIQ · credit balance','<div class="row"><p class="meta">Source: vidIQ credit balance · '+esc(when(q.observedAt))+'</p>'+badge(q,q.observedAt,q.renewableResetsAt)+'</div><div class="cf-metrics">'+stat(q.type==='unlimited'?'Unlimited as reported':count(q.totalCredits),'Credits balance')+stat(count(q.renewableCredits),'Renewable credits')+stat(count(q.maxRenewableCredits),'Renewable credit limit')+stat(count(q.addOnCredits),'Add-on credits')+stat(count(q.maxAddOnCredits),'Add-on credit limit')+'</div><p class="small">Renewable reset: '+esc(reset(q.renewableResetsAt))+(Number.isFinite(stamp(q.renewableResetsAt))&&stamp(q.renewableResetsAt)<=Date.now()?' · Renewal passed since observation.':'')+' · Credits are not API request counts or billing plan inference.</p>');
 }
 return out
}
function driveProviderQuota(){
 if(!monitorAccess()||!canPoll())return '';
 const stamp=v=>typeof v==='string'&&Number.isFinite(Date.parse(v))?Date.parse(v):NaN,validTime=v=>Number.isFinite(stamp(v))&&stamp(v)<=Date.now()+5000;
 const valid=(d,source)=>d?.source===source&&d.period==='point_in_time'&&validTime(d.observedAt)&&Array.isArray(d.accounts)&&d.accounts.length>0&&d.accounts.length<=20&&d.accounts.every(a=>a&&typeof a.id==='string'&&/^drive-(?:[1-9]|1[0-9]|20)$/.test(a.id)&&validTime(a.observedAt))&&new Set(d.accounts.map(a=>a.id)).size===d.accounts.length;
 const verified=infra?.driveProviderObservations,paired=valid(verified,'drive_storage_quota_verified'),historic=monitorAccess()&&infra?.providerObservations?.schema===1&&validTime(infra.providerObservations.observedAt)?infra.providerObservations.drive:null;
 const d=paired?verified:valid(historic,'drive_storage_quota')?historic:null;if(!d)return '';
 const email=a=>technicalWrite()&&paired&&a.stale===false&&a.status==='observed'&&Date.now()-stamp(a.observedAt)<6*3600000&&typeof a.email==='string'&&a.email.length<=254&&/^[A-Za-z0-9_%+-]+(?:[.][A-Za-z0-9_%+-]+)*@(?:[A-Za-z0-9](?:[A-Za-z0-9-]{0,61}[A-Za-z0-9])?[.])+[A-Za-z]{2,63}$/.test(a.email)?a.email:'';
 const duplicates=new Set(),seen=new Set();for(const a of d.accounts){const e=email(a).toLowerCase();if(e&&seen.has(e))duplicates.add(e);seen.add(e)}
 const bytes=v=>observed(v)?bytesfmt(v):'Unavailable';
 return apiUsageGroup('Google Drive · storage quota','<p class="meta">Source: '+(paired?'verified Drive account and storage-quota observation':'Drive storage-quota observation')+' · per account, point in time</p><p class="small">Reported storage usage is not API usage. '+(paired?'Account observations remain separate.':'Historical numeric observations; account identity unavailable.')+'</p>'+d.accounts.map(a=>{const e=email(a),old=a.stale===true||a.status==='stale'||Date.now()-stamp(a.observedAt)>=6*3600000,unavailable=a.status==='unavailable',label=e&&!duplicates.has(e.toLowerCase())?e:'Drive account '+a.id.slice(6);return '<article class="task"><div class="row"><strong>'+esc(label)+'</strong>'+monitorBadge(unavailable?'neutral':old?'warn':'neutral',unavailable?'Unavailable':old?'Last observation stale':'Observed')+'</div><p class="small">Observed '+esc(a.observedAt)+'</p><div class="cf-metrics">'+stat(bytes(a.limitBytes),'Storage limit')+stat(bytes(a.usageBytes),'Storage usage')+stat(bytes(a.usageInDriveBytes),'Usage in Drive')+stat(bytes(a.usageInDriveTrashBytes),'Usage in Drive trash')+'</div></article>'}).join(''));
}

 function composioAccounts(){const usage=infra?.composioUsage;
 const accounts=usage?.source==='dashboard_observation'&&typeof usage.observedAt==='string'&&Number.isFinite(Date.parse(usage.observedAt))&&Date.now()-Date.parse(usage.observedAt)>=-300000&&Array.isArray(usage.accounts)?usage.accounts:null;
 const safe=accounts!==null&&accounts.length>0&&accounts.length<=20&&accounts.every(a=>a&&typeof a.id==='string'&&/^account-(?:[1-9]|1[0-9]|20)$/.test(a.id))&&new Set(accounts.map(a=>a.id)).size===accounts.length;
 let accountStats='';if(safe){const ids=canPoll()&&technicalWrite()&&Array.isArray(infra?.composioAccountIdentities)?infra.composioAccountIdentities:[];for(const a of accounts){const match=ids.filter(i=>i?.id===a.id&&typeof i.email==='string'&&i.email.length<=254),email=match.length===1?match[0].email:'';accountStats+=composioUsagePanel({...a,source:'dashboard_observation'},'Composio · Account '+a.id.slice(8)+(email?' · '+email:''))}}
 else accountStats=composioUsagePanel(null);
 return accountStats;
 }
 function providerCapability(id,label=''){
  const capabilities=infra?.providerCapabilities;
  const items=capabilities?.schema===1&&Array.isArray(capabilities.items)?capabilities.items:Array.isArray(capabilities)?capabilities:[];
  if(items.length>40)return '';
  const rows=items.filter(r=>r?.id===id);
  if(rows.length!==1)return '';
  const x=rows[0],state={observed:'Observed',stale:'Last observation stale',unavailable:'Unavailable'};
  if(!Object.hasOwn(state,x.status))return '';
  const connection={connected:'Connection reported',not_connected:'Not connected',unknown:'Connection unknown'};
  const reason=x.status==='unavailable'&&typeof x.reason==='string'&&x.reason.length<=250?x.reason:'';
  const connectionText=Object.hasOwn(connection,x.connectionStatus)?connection[x.connectionStatus]+(x.connectionStale?' · last observation stale':''):'';
  const observation=typeof x.observedAt==='string'&&Number.isFinite(Date.parse(x.observedAt))?'Observed '+fmt(x.observedAt):'';
  const activitySpecs={gmail:['pidailey_mail_delivery_journal','last_30_days','Local project mail delivery · last 30 days',['accepted','pending','sending','uncertain','cancelled']],discord:['pidailey_discord_delivery_journal','last_30_days','Local project Discord delivery · last 30 days',['accepted','pending','sending','uncertain','failed','cancelled']],youtube:['saved_youtube_analytics','saved_content_observation','Saved YouTube content observation',['views','videosObserved']]};
  const spec=activitySpecs[id],a=x.activity,counts=a?.metrics,labels={accepted:'Accepted',pending:'Pending',sending:'Sending',uncertain:'Uncertain',cancelled:'Cancelled',failed:'Failed',views:'Views',videosObserved:'Videos observed'};
  const activity=spec&&a?.source===spec[0]&&a.period===spec[1]&&typeof a.observedAt==='string'&&Number.isFinite(Date.parse(a.observedAt))&&counts&&typeof counts==='object'&&Object.keys(counts).length===spec[3].length&&spec[3].every(k=>Number.isSafeInteger(counts[k])&&counts[k]>=0)?'<article class="task"><h3>'+esc(spec[2])+'</h3><p class="meta">Observed '+esc(fmt(a.observedAt))+' · not API quota.</p><div class="cf-metrics">'+spec[3].map(k=>stat(nfmt(counts[k]),labels[k])).join('')+'</div></article>':'';
  return '<div class="provider-capability">'+(label?'<strong>'+esc(label)+'</strong>':'')+monitorBadge(x.status==='stale'?'warn':'neutral',state[x.status])+(connectionText?'<p class="meta">'+esc(connectionText)+'</p>':'')+(observation?'<p class="meta">'+esc(observation)+'</p>':'')+(reason?'<p class="meta">'+esc(reason)+'</p>':'')+'</div>'+activity
 }
 function providerPanels(discord=''){
  if(!monitorAccess())return {};
  const metrics={'cloudflare':cloudflareApiUsage(),'github':ownerProviderObservations('github'),'composio':'<h3>Composio usage &amp; billing</h3>'+composioAccounts(),'google-drive':driveProviderQuota(),'vidiq':ownerProviderObservations('vidiq'),'discord':discord};
  const out={};
  for(const id of ['cloudflare','oracle-cloud','neon','github','gitlab','pypi','composio','google-cloud','google-drive','gmail','google-analytics','hugging-face','instagram','sentry','tiktok','youtube','vidiq','goatcounter','uptimerobot','discord']){
   let detail=providerCapability(id),sub='';
   if(id==='google-cloud')for(const [k,label] of [['google-sheets','Google Sheets'],['google-calendar','Google Calendar'],['google-docs','Google Docs']])sub+=providerCapability(k,label);
   if(id==='vidiq')sub+=providerCapability('vidiq-mcp','vidIQ MCP');
   if(id==='discord')sub+=providerCapability('discord-user','Discord user');
   out[id]=detail+sub+(metrics[id]||(!detail&&!sub?'<p class="meta">No verified observation available.</p>':''));
  }
  return out
 }
 return {apiUsageGroup,composioUsagePanel,cloudflareApiUsage,ownerProviderObservations,driveProviderQuota,composioAccounts,providerPanels};
};const providerDirectory=function providerDirectory(panels={},openIds=[]){
 const groups=[
  ['Infrastructure',[
   ['Cloudflare','https://dash.cloudflare.com/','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'],
   ['Oracle Cloud','https://cloud.oracle.com/','iVBORw0KGgoAAAANSUhEUgAAAEAAAABAEAIAAAB1mzrKAAAISklEQVR4nOyafVATZx7HN8nGEMkblAP0JDFVi7wpdgSUBK72BghqaZUWanuCgtrRnigSnMqdIr3ReryIeHN1lLNBVDTiS6WUBLTnHRh6Kq0ipKBVkwAnaCk2u4tJYJO9mdPnZq5EkZoIZJ7P88/+vt9N/thPyG52QZubw8L4fAQyStDBBhQABUABUAAUAAVAAVAAFAAFQAFQABQABUABUAAUAAVAAVAAFAAFOE8ACjacC2saR/WrOfxayaW47e7uYb7Rf5mYOiMnhKCXTJk3ZR4tkhPDiUH8aBKaBLzCyXRSGkpDNRLniHPWxK7irmLTzVv/aI3t72+615BhDGzQ1cy03CYUvTPAC5wFzXkPZDgPRCXBMu916aVZezi5MTUJoUgSo4fRA/oxTBGpI3XEx+dDvvjiftXB4MIIwsNg08aBegwLQLsn/sgLnDLvww933ORhb0f87uwL/Vw7Y3VSiVQihlX6lR/u6vrrgj9eJyeZduAyUI8ZAZwHInlwsEhSOPnoLgYqkoqkoHEdrKQhzBBm0GTJ35tAeHQUabWgGdWTMDcgOG/+fDH6WbxK5aqH/tFioKIroitiVHFOHcANCNJGFIJmlP4CONeFtEC1WKz4uNZIk3DjuCP5lswc9B70JhuuH7h+oH9WX7NhMrXbWmAtALVzoVWiTcwm9/2eHwiFaFSIIESAFDPPMs+CfngoJabG1Lr6FZy4g8QHXZvazoHmhQhAL7vlcFT+/odmNfgwosQvi18GzdOwXGhdeW36DwuOHNn7ORZYv6RmP3mc1JsPg350QLPRZW6f8rFo5qKvvA4vr8qoYE0PqpttAv3TGBjQ626V3ypPmfFaDhlufpUgQONkAVNPZRp2F/Hylt1LSwfZE5hnXmtee68pn9zCuvdtdbOiDBRjF59dCV7psT4D2dKdochJVg4rBzT2wdKPvvm3Vv2Gkm651OnnAHav8KS/Py8u+dQKf5DZh1JiuViubsma9sVrx8uhf7TufVTVe7BOl7Gm/42dlAbHcRw09uGlL2OkbWNf9St+hQ0ypwnwHVzxijwZiaRL6U+23WhbaltqMMiz32fh8e39TdGgGE/ggrZzl1GDRn7y/Wik0Xbcdhw0Q4ikn6af9tWlLsjKApETBLDus1/3OM9Vx8W99U+Q2afvuoLYG4XJrr3ekA+y8Qomu7qvXmfUKtr3pYDMPlyjLG/JIOus2w+C1SBzqAB+rfTd+GGuFqiNxhhjTE9PWXnBRpC5Av+mle/Y5UMp8SA8CGRDKJ6wZcIWfq0kWcZ3igB39/Bj0WIw2Qf/rmr5iU5yqSWh3wNkrgAZbpqD43hd1dUT74DMPm4zIiIkcjA5VAA7dfqCkGGudvu2fl35ZQ2YXI2+FRpN9TUw2YcTM+3b0B1gcqgAxl1RsigZTPYhK1paWlrA5GqQutaYllgw2YdxVxgpjASTQwXQJJxWTiuYhnDCSlrJh2st3j+mgsjVeBhqfrU3B+mklJQSZD+HlszP4+eByaECEATxQ/zAph26kC6w6eJ0Ip1g0w5TkClg06ECKA2RRzzZbRJjKmMq6xu35YI2ELkaE6tZ9186hPjR5LQnnmapRkyLaZ0iwDq5Q9OhAZN9WKwgLHQ2mFwNNCq4LWSYj5d1kkFpUCJP3+mXCTAd+v6TFi6Y7MPfPn9TbCCYXA3PP0n2LB7mCodQ3Pl985dgcqiAfo8rPfXrwWQfwcKEde+J0dOs19y3gswVQC+7LeBs46YnXEiaDzL7mL+/lK2JAJNDBRiDLh5T/YRkDh4dPAqyn0PbI1AIFL6DKb/grshYXr6+qX/IPkVL5tXx6kA2hMyB2wO3jdsvhqtzQeRQARbvhzf7VuB5dcFVVSCzj+fstJYN+by0WWskQpCNV3iloaHSbk/PlVvXzwWZfXBZLXb2I4u3+Y0HLU4R8Gj1NJWV5WcgjTabzQayISQxNjM2i94t+nXFn7kq//1z3wLFeIL7U0BLWL5IWhhecRSJpJfQS0AzhP/eK+1hHvp7wYgfUo5YgMnLoLmxCMNOKMuHudqhyfnx/HjxmdID1WyfNxcvXjluzgo+uxLmpKeLNx+YWb2PlsxbxVsFGvtgtcrCMk+TV4fy5uwX9EQM7WazubH+vy2/ebGBgYq6Rd2geRoWs9bYXN07/fCcEqkxqH59TQ1ZQB4zrwP96IBmM6+w2Xws+v6iMq8LKdMyfFluAdisZzqU1gZdva7+xo3UvigmGW7eScSDxskCHt94qvHbFBggFiva1LG0ZF4ebwQ/wZHMgSMDR0iybXXbarPX/d8YNOQG60XLJ6B2LmgJYxnrU7deb4soC50aeDDwIJLFZDKZoB8eqtBYaizVkWnbZAJiYadf2wieAThMwOPvyoDguvmZUy/vlVZWDnO/yCUWpcFr8Vr95Iylb3fiuDboknzEb/E854Ch4G2tsV8X68LSuLLPbJM6EjsSQeNqWElDhiFDR6aVykKe/9A7TMDjX4DtemtrbHtZyjVpN6Y+XlAmePRPff/bYbyuRiqCisByj+UrBDe+SkmVbiY8DB1ah/3apzv4jvmkhy9h3+kn767ciNy5kySMOkPwVQ/OZCNFZD1ZD/Ya8xSRFWQFwVetPH33zuA7ldIofWLxyUyEnGRaiweDnRyDA84Bz7JY0zgzvcr5qyL/FZfr7j63IkrMniEWB5QyTguThEm0SI6ao0aKR3YafC5OWK1WK9VB8Am+1aov0BeYTPrw9vP9nt98fjHcmN6wQaWy3O5f2Hvtmd5t7AuAPAm6U94VCoACoAAoAAqAAqAAKAAKgAKgACgACoACoAAoAAqAAqAAKAAKgAL+T8B/BgBxVy9LizIwywAAAABJRU5ErkJggg==']
  ]],
  ['Database &amp; storage',[
   ['Neon','https://console.neon.tech/','iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAACyklEQVR42u2aT0hUURTGv/NmMo0EpT+miygJzBcV0nuTWhJuNJdR0qaExDdRULRqUYt06SqEinozWlFQCC0qkiAELcicmYr8c0eDiEIIgoiiEHXenBaFhFS+CsGZc8/23Qfv/njnu993OWSNugyhFTcdMiC8NAANQAPQAERX8M+P6QPAzzN3e1QB8Ip/BkDgRMx0dmfq9kMqcp+Bet0CGoAGoAFoABqABqABaAAagAagAWgAGoAGoAEsCgCV6pIZUhfWiAXgwdiQxpIBa9jdKLYFCFhnBOjxNhWtEasBDBQa4AehZHS/ZBFcysw37KR7UvIpQGBqD6loB6HNkAjgR0vwcUuVdFdPnM2T7AP2znzO77VeuisFGyGuQor6LeWuFesECTAJ9MRWnRWSrXAxkH5oq0iD5CywHMAdK+m2SA5DQWJybeW2Sk6DBNAZW0U6a/vagpLjcPOXopJ7O8e78uXeBzDqpjyvd+vQxdUyAXwvOydoDNjjXWXZCKAHwKQPWSiF5z2ylLs9uwAw9TC4loD3PlavIlCfraL7sqoFEmZ4kAJUCWDMx/JcgG+GkpGjWaUBg2Utr6e8VDWAfh/LA8w4/zeROiNEcGjzkY+TKKgD+Lr/SF18lYGced1Vpsj9iNk4TUCTpdy3AJ3yIY4Hsu4YZIDjZvg0AYcAzIh1gjHTuUJINwD4JNYJxszDvQTsAPBGrBOMmc4oE1cR8FSqFUaiPPxuKpW7C+C7IgEAwIstB7+uNwv3ADgnEgAAdKPRi5vOMSKcAJD2+958PmBZaPhy6YLcbBgoYloAXSh3OuzRyAQI1wDk/RcABmoQSL3KtL8hvsm5ZSl3gkC3ARSJaIFfBSkjQFXzBamsnhCZDVKEPpEAZoMUF9T/LkiJmBEaMRunE2a4CeA2kQB+ClKtc4OUuCmxuUEqSIT2xfihZHjPFjJIWWNuDQB8AwPw3w2xLaRRAAAAAElFTkSuQmCC'],
   ['Google Drive','https://drive.google.com/drive/my-drive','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']
  ]],
  ['Development',[
   ['GitHub','https://github.com/settings/developers','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAEdElEQVR42q1XUWhbZRT+vv/eptnaRjZ6b7IkK7FEkF7dHupWRKTuRRS1+iSyp4IPVmQiOvRhsKXTKvigE4f6ID4K0gfLUIZzMjpQrHOiHVPBIFmbJrf32m62TWmTJseXdGbpvW225jz+/3/P+e75zv/95xANmmVZgXnXPSTAAER6AESFjAIARXIAciB/J3Bmt2FcuHr1arERv9zqQMIwIivkCRE5DCDUIN4Fkp8HRYYzrmvfEYBkMtm6tLBwDMCrItKGOzCSBQDvtYdCI+l0erVhANW/HhORPjTBSE4ERZ7xysYGAHHT3Lcm8rUAcTTRCGR18oms40z6AkgYRmQFuNTs4LUggsCB2kyoWs5XyLHa4AT+IPAFybk7iHeDwCiBX9YXBIivkGPJZLJ1A4ClhYVj9ZxTqVO26z53b09PBEo9D9KukroE8gqBiwTGQU4C+LfK9zyBI52mGbZd91mSI7U+RaSvWtz/U1AtunR9tVPTDtq2femmFhhG+5ymdQ0NDf2ZSqUqdY4Zj8fv0TTNnZqaur6+Hg6H70al8nf97QiKJDOuaxMAIqb5sYgM1edQ6foD+Xz+8nZ4j0ajXeVS6ZrHzfjEdpwXlWVZgarIbLRyuWe7hVepVCyvdRE5bFlWQM277iEvhSNZgKZd3C4ATdN+IvmPx1Zo3nUPKQEGfL49mc/nr20XwMzMzBxEXvfMAjCgqg/LBtMDgS+bdf+DbW3evkR6FICoV/qnp6fTzQKQyWRukJzyqlG1/qTWmUNSmiqDIrMblsioYo0Y1VRoZ/N1mJ0e0qwUAK8K7QiHw2azYicSiaAX1QBcBcCzYVAijzYLwOrycr+ItHps2YoiP/oIxcsiwqbQD7ziyYrIhAI57vPRgT3h8GvbDR4xjEERecynLsZVaNeubwEs+mTh3Yhpnuzt7W253cCpVEpFTPOoAJ/6HFncLXJu/TE6LSIvVVG9r5E/l0XegMi+arVOg/xMAd+rQOByNpud9/LY3d19V6FQ6FXAgxWRQYgkfS+FUqft2dkjCgB0kVMki1VeBiHidoo8BPLXKh17ReREWeRcqVg8k0qllJfT5cXFMVQq31Uqlbc2DU6utoicuqUli5jmsIgcX2+r9UDAIrljrVj8oVYXNKWezs3OnvHkOxJ5RMrlCw00qcO246Ru6YjaQ6G3q50NAITKxeJwNpv9KyhyP8mjAD5QSr2ws6PjGz/Huq5PNiBIk+2h0DueTWk0Gt1bLpUmAOwBUKamPWXb9tnbKb6wYZQA6D7bea2lpS+Xy037tuUx09y/JnL2JgjyPIDzBBYFCD/c3z8yOjpa3gTAGgDNK7hOPj7jOL9tOZjEYrH4Wqn0FUT21+91mmbrZnNf2DDKqH9fyCuarj+Zy+U2vIjKp4nIdoRCfSSHSd4yUhUKBdXovEmySPLNHTt3HvQK7gsAANLp9KrtOKkWwKJSHwJYALmUSCTWtqjw6yCXSH6kBwL32Y5zPJPJrGxbzy3DaO/q6tq11blYLBZPJpONTtH4D5kM1XUUU39CAAAAAElFTkSuQmCC'],
   ['GitLab','https://gitlab.com/dashboard/projects','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAC/UlEQVR42r2XTW7TQBTHf29sQ0kKTSO1CkhIKaVVYFVOgFGFxI5wAVr2VJQTtD0BqWDBDgQXgBMAB0DqDgSLGAQS4jOiQKldz7BImjqJ7XwYeJIla2y/95/ff549hpiouxW3vjhf5S9FWj7puflSpWwFUgdwQjNz/OlLL1PxPvlU9wMqkPX9c19JZgrKP8jhK7Xccz0Gyfn2uXA5q4BoDhFzI1XA28UzVaAcGXLrbrmQBT/gRoYKdbfiJgow0INcqSPLowqw/I7izTFL1mIF1C9VygJLaQhH4L8UM7oQparS1GaxIQZ/24YoVRVRu5a4kkewIWVCHVQVwLuLcwtdiy+7DfH4I1Sbi9EGCLW9Kunp3LeLZ+8Np8C4qe8HS6rAU2m1Xz2NwD+KRhjuzKiP1cqy5Zj/XRxRppAvjlXt4kl9GSD4Lfz8KvxqyL8sSm4SxsYNh/MGA1XZW5n/BrTbLAxg+5P660LGjhomShrL6bTBjhYHsBwonNDYY8L2R4XR2Wc9UYJcITZRQQGNuCvjRcP0bIjlmJGLW45helYnFQdoKDBbyQlg6pQmXxxeRL5omJrtQd7VqWZLGSPP0vsVJkqaYyWNqEGRN/1Wfe7XRj1Wtu3XkmwY1pJ95PniQAvHc8LdR0pqXkNrvTGYp01LcoVeEbmJAZBHZ69lU+56XrvXguvz6yKsDerxj6/C9w8KUYZj0ww665b1bDh3Xq33bEr9lbllhdzqbs2kCBXoEJzBXxkNjbl56Pbr+4m74p3VStkJ9ZO+34Yp4GQrwxvgc7+Po9lSfnBF7npe6rb8wJK5moj0bCJ1CGoGKHVdeN86YpGbTdsO1qXmNfr+F6RacgiYB3IJD+wCLwA/GflQAjosmaTMzP4OIiV2myTkSzzyoQW0LXk4VxN6LYlFjtm0n8cjH1kAgP+gZYkkdIlpIb+ajDyTAICde5WyY+knSGeXiDFbKgyuyDVvqH9JNayAI9deelbonzOYzShyFQYXhi2eOfYezFaDh6fdLDn+AIzAHVqMYRnRAAAAAElFTkSuQmCC'],
   ['PyPI','https://pypi.org/manage/project/pidailey/releases/','iVBORw0KGgoAAAANSUhEUgAAACAAAAAeCAYAAABNChwpAAADJUlEQVR42u2Xv28cRRTH3+zuzM7sj9u9u70zGCFToBRxrCOWDY0xBVWk1OkTKBD/ClQgUdEhFNq0RKTjIiGz+IewIIpEkQiMteT2dmZ29ma9u1QGI0zOd4TQ3LeemfeZ995o3hfBHIrjeNnznPcptbcRQl5RlPe11p+urq5+N+tZ6KILh8Mh6/W6N03TuuY4bLPV8pcQ+nO7UoUQQu5pPdmRUn04GAwe/2uApmmMw8PD64zRGxjjN9rt4FXTNGHKHpAyT6TM94tici9Jko+2trb4TAB7e3vrjkNvEUK2wzC4TAgx5ylVXdfAuXiklPo2z4s7SqnPNzY2ynMB4jhe8TzvHcbstxljV13XYfAMdXJyUmeZeKj15Gsh+BdXrgzuIoQadHBw8EGr5b/mOGzD89wQnoOUKgoh5D7n4if04MEPx5ZpNXXTQBR1OrZtW/9lcCG4llJlhNC6qiqwbJsULd97uWkayKXgSfJEGQbCURS1MX42LEUxqdN0nGJMJkEQtKPohQgAIEmSR39EQAgBY8xnjPlN08A4TUda68IwLbffj1qGYcxacxiNxiMA0K7rsZWVVzpnn+2pzr0iQgg8z2kDOFBVVZ0kyW9lWZaUumG3G9Kndf14POZanyhKmbm8/FJ32rOdmmPTNI2W73UBAHSpy6Nfjn6t6waCsBW5rmsCAGRZppXSI9M0ca/XC2zb9i+aqZmKTDDBJCRLAAB5XsjRk1FBmVt3Op2g33eW5umPubvMcajbNHXd6/d9QsjcDWrA/6wFwAJgAbAAWABYUua366p6izlsYBNCn0fQLMtSIcROnudfobOTMCX4lkXwtu85lzHGUydhKXPe6794oc9IKTURQnwvhLjPOf94MBj8eO5YfuoFCDFvYAtv+r576Z+moWkAZVnWaZo+zPP8G875Z2tra1/OZEyGwyELw/Amtsxrtk02Pc/5ixs6D6CqKkjT9LFSakcIcUdK+TcvMJc1i+O4Ryl9z8bWm4zR15lDg1MAjDFwzhPO+X6e5/eOj4+f6obmAjir3d3dq4zSd+u6vu563pHW+m6WZZ+sr6//POtZvwOeHHbbOsRIpQAAAABJRU5ErkJggg==']
  ]],
  ['APIs &amp; automation',[
   ['Composio','https://dashboard.composio.dev/','iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAACYUlEQVR42u1Z0XGDMAx98jFQ0gVKhigdhzBOwxAhC5ROhPqBRVzXLgbs4txFd/mBC+hJ6ElPJiS2Q8slATUYJQgdDbh9vtM51vMpufOMq/PFjCYGEJUSgBpQ+u4xoT5emF8++JxtBo4X5mBHGA0ALM1KNgDWAskOwNI6SVoDWy2kTrLOgAPQ6euNOvNasdq5lq8mt8v1QaGzXxKN80dKps0ZePngMxPqmerqBOAYPj+lbslCuhrQDtOAW/9Gp74iYsKJGI0wTYzeUvxnUerISfTO0q3FqdmsOqzYm2lcoIR1WOF17tPbHYDLbO6XLGlA+QPwZenY8jUoA4eWS7NgBjWmOBU9brHCSZE8FhPTxL+1bkyaYBaQkcJrZGa7eftAEL9rjjeb1w8n5/iepoKF+Qwz03a2pxog1H1FtLkGGGj69/nP6XhhJkYzKHQTf/Md9ARcegbfgyfZlv8w3SdVLwBXlSegyiAlZzYuyUxf/Q5akTHriHUPO07vromfAJ4AngCeAPLXA3NNzDdiJwdwaLkEj93dVF2zsxP/0L/mWFK79kRkv9S3jLW2A41z0lwwyNnDnG+QswdNW9TTqo3DslVIE2udLsOh+TzlknOyQbB/fUXUV0RbtgrbooHwYS5H9fUwot4nb9mhyLKkUWMDUU4CiDLMgESXoElDO8wULryLvZ3dpQYGhc7Ur3/q53HHX6eQqs4+EGr2oYPZiITFYp8PaF1MUT6hmGe9oT2AMbOVyNK0476+VDyq4/kCCHQ8PwALHf8fAHJOlnBaTQqAgYbgALAy2lH7wKrZRoOKOel+A2fpXpmbt/HOAAAAAElFTkSuQmCC'],
   ['Google Cloud APIs','https://console.cloud.google.com/apis/dashboard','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']
  ]],
  ['AI models',[
   ['Hugging Face','https://huggingface.co/settings/tokens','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']
  ]],
  ['Content',[
   ['YouTube','https://studio.youtube.com/','iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAYAAAAf8/9hAAAAn0lEQVR42sWTwQ3DIAxFH6gDsEEYwSOwQjbIiNkgHSEjkA3Y4PfQJGpVgdpw6JcsQGAj289OEj3ydOp27pwLgO2nVHl/39cVqQAgCcEk0I82SQKBXXA+zDwQO0pg/iXvT+UMKbUCxHYXhgGWBeYZYuxoYwgXOdg2GMdnGjlXOVjrJTIopfVF9kCuXredD6D6QHLnML2jbED4BmX392l8ADl8hRUrwAcKAAAAAElFTkSuQmCC'],
   ['vidIQ','https://app.vidiq.com/','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADzklEQVR42u2XXW/aZhTHf4DB2LwYm4BZSAAnSrOlWZrQaldTb3a1+2n7IPtUm3o3Tf0Mk1YpSUOSboogr5uXgHF4dcCwC1ICbbdCVCU3OVf2o3P8/HzO/zw+9iz9WO9zj+blnu0B4N4BhHcXXKdK/+pyeO8JRPGJsbsBcJ0qvctjXMemW/1z4JDcoC9pCJHMXWVgsHnn8oie9Qa3VaYbW0Kwj+iHM/h9nzYrwocW3VaZnvWGVuUQKod4pRlEKYRXXcZNrCMoWVBy+MQYV+54bMD3CQB6nQatyiERzwWz6Tl8QRHoAgUOzyEpNwiIcVK6REiWxmIbzRYA+6Z4e4C3Npue44fvv8PI5SiWSrz+4wz2C8iNOs8zs3y5FiWRiBD2XwFQ7wSoNUWOygDORBD/C5BMzLD+ZI3802cor34HwKmZ6LrI14/85B8HgdpIhANARI5gN7oTQQgfI1Q1bXitKArPnm6QSukYhoEsy5yeHFO1bQBiikJ6bp6vci4go4SuPgohTFInWZbp+iJoqoqRy6JqGqoW5/TkmM3NLYqlEgC6rrOyYmMYC6wmodYU8V+ZtKoMuwcY6yBhYrW6tWFGPLEvsCpnbG5u8cuvLykUCrTaXVYfL2OaJgCGsUCqv0fg/Dfau4e40QxCbAlByeCOQEwE0Gw2r0sQJaYoqKpDsWhTLJUoFApsb78e+up6EqtSwTAWBmd97YCedUBn9GWUDEwD8CGLKQqKory3LknSsGwAno6Nt23SsxhAiNogC04Vnxi7PQCApqosLi7SancByM6nWFwwMAxj6NP3K/SCOl51GX80gyDFx3QwFYBtXw4Vr2px1tefULEscrksrVaL+bk0+fwG6bl5ANr+NPXEt4iPzhGkOIKSGQpxahECVCyLimVdd0IcVYuTz29g5LJDgb6tPYAUipLMrhLuRm/fhqOCsm2bncIeO4VdAFY+X8IwFsY2HbWc6rBmRKn3vLwq9qYH+Of8gs2tbWz7kmKpxE5hj/2DvxHlBtFUia4vQjKbHIv5ywZwWUz6AJlM3OXE6nJS8WLaUwKcnZ7w088v8AXjuO0yrXaX814aRUjwcsfDbq2OEDmiE9DH4vSwQzYpo4RuHq8GHUxbnA7gomxR688Ap0jaoM5edZm2lKHbz1A5k+kHAMyxuM9iHsy6iB5uosXCVKp1rHZ0uhKE5CCwhKRlb1ro+iQbtXdVDVB2oGqKI9+AaUQYCOOPZujwnBCMbTzNWOY61bH7/5qghHed+pKGkP0GsW3jCd6cdNPOhJOObO9lYLhR5OHH5AHgbuxfe7BZDRqgmAgAAAAASUVORK5CYII='],
   ['Instagram','https://developers.facebook.com/apps/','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'],
   ['TikTok','https://developers.tiktok.com/apps/','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADZklEQVR42u2Xa2hbZRjHf+eWpG3apk2zZGg7m3mJaevohqAywQtss7ZTcIUV5wXFijj8oAgqiF+GIgzsBwXx8sHLBBkTHFXcHFuxWxXmNBuW+mHSVdq5pE0bp1ku5/L4oXG2qy1NuxqQPXDgvIfnPO/vPO/zPv/zKoADKJTIVEpsVwBKDqAv52WtspJA10NU+P0oIqS+7GXyVAynyDgOIEu5tFVBufPgEfkmnZGTeVP63/xAbnfXFhVj2UvgFqHF4+ImQ2dj+ybao63/fQ04UrhZE2LbS8/S7A+VrgjDD7Sx+923Wdu6Hgxj5Wtgy4HDkrRsudRio2Oy85NPJdJxv7hQFopz+QCcTE7EcS5CWCLyy0efy2PehnljLHobKm4PRn09ejCE5HJkYicQkVk+9rEYZwd/xt91LxUBPxoQdpXRoJctow+oKt7bNhLo3E5k/QZaVwdZfS7BqR1PsCcdn+36+598tms333/8Hju33Ee0qYny2OkFpW5BAEXXqX3wYW7sfopHrwvT7qsiaOiguxmobmDfhXFm5kBRVbK2zZ7j/Xx1fIAWj4+wy8tQ/vzSAKo2t9H09DO8cv1a7qr2zsi1PSf9FyEKX5vEpi+bpC+bXFor1uvqCO14hO7GhunJbQe7/wfMA9+SGhklMTWJo6ygFnha1rGuuYk2XxUA1hf9jL34Bm+NnORgdoIJMUnX+Zb9JzMvgLsxzM21NdToGuRMcvsO0TMSoyc98o8YISsnx6phcJXbNT2wLCZTKQ5lJy5x0kCdEcKyKJZpXgAzkcCx7elBeRla87U4jjMnSxV+P3phVudckqxlXh6A9OBPDMcL+1yBYHcnm7d2gMcDhgt3JErg8Se5ZVWASk2DvEnuxyHOmBeKF7N/bZOaJne/+rpMzmitiakpeXl/r9zx/oey6cgx2fXrWRnPmyIiYh+NyenoVoka3mJb+vxa4KlvkHcO980SGUdExm1H4qYlVuGZPRqXTOfz8povIurCwlO8GF19Q0R69/eKmNYcxRPHEfvEkGS2vyB7AxskpLmLFjRlMQeTUHUNz3Vso+ueDkKNa9BUFfltgtxAjLGvj7L3zCA9fwwTt3NFr/+iAP6u1qirilurg1xjlCM5k+HMeb7Lpxiy0jhL7AmLBrhyMPnfn4ykVAB/AaIQHtjf81FDAAAAAElFTkSuQmCC']
  ]],
  ['Monitoring',[
   ['GoatCounter','https://subhajit.goatcounter.com/','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAAD30lEQVR42r3Xa4hVVRQH8N+9c9V0pjDpDk1mTNBrhB5+MDIqDKkwmCQLKlLLMikKoojoXQQ96AW960ZNwYRWZqVJSNCTQpKimiKxhz3IytFyzBy1efRlndic5o537kALDvfuc/Zee+21/uu/1i5Uyp1QwGScgtmYhgMwHn34Hd/gA6zGWvwJi7vnGY0UKuXOJizExWjD2GHmD6InDFiCldg8GkMKlXLnQjwap01lIJ6G8FBe+sKQB7ECvfUYUsReKA3xbUsYthg3YBm+R398L2EGOlDBERAhrVka2hvnbsAYHI4JybcJaMXOcPUTeAHrMQn7h3fG4CjMwkZ83d44d3DljuU1G9CLt/FOuHoKGuN/UwDyrPjdiFfwEn7EIdgvdJVxaoTtk/bGuX21GPFvbMN1JRwToDwTLbn5O3E/bomNDo3wnBuhhF14HLcFYIfFxX/AFYY0YCrOwwWRkpmswWnYFuPxWISb0Bzv+vEsro0UrmpEMf8iJvajC09jUw75r+c4oBeP4KLgiuwAC8Nb++4pC6pJGfdFSDIO6Ii0G8xOFL+DWBXe+jzRvQB3Yu9q2VGsEoIm3IE5yafXcCO2592ZjD8MT3ya6F8UOBk3lBHFITYfi+vChRlG3sfV6K7mrsSIj4M7vkz44kpcEsQ3bBYUcTnuTjjhC8zPTrUnpks2mBkha43x5qD7FameQm7ROXgsiEbk+oXBEzXTbKLvbDyZ6Psq9ujK9BWTybNwbzJ5C64Z6ea5ucsDS7ti3BagnJTHwDQ8FCwIO3ArXq630sWagSCl55JPpwcmipVyp1L0AQ8E8cDfkb9PYSDbPPFUa8R3HT5K51SRXtwe+k+IQ18RGbO6iKMxPcn1Z3APdg+huCl4oCMK07QaQ/FzMOWvMZ4U4wOLkS5r8BeW4mZsr6KzMfgfDsKlGD9cCU6MeDc8nZXzGTi/iB8wDyfjsizXq7i1OxRlMh93YXKl3Fm1F0h0vZccroixhVpBlSg/MpqTw5LOqQvP4w18m++OkrXXRxaI0j6nMBJkJ4pmR7d0cK5f3BS1YG0YtSHebYtyvQzHxfwXMb8w0vRKjHg40FxN+gNXPdga4zaMi6q6AEtKdXbTLTgpGf8UNaQ5ofcG7BPPlNz69RmWSnWefmbCG724KnjhxED31OCXiXHifNV9NTCgHg+UcEay9jO8hT8ipStx6ubopFqit5gYafxLANbi7nl1GdCK45Pxqtg8pd+t8ayv5V4wUpke7hWbvDmam1GxjvgfGwATcV83mrvhSD0wJu4Ckmal5/80oBCEk8l3RikjNWB33Ip/C/SvGu0V/R/LRi875XBFTAAAAABJRU5ErkJggg=='],
   ['UptimeRobot','https://dashboard.uptimerobot.com/','iVBORw0KGgoAAAANSUhEUgAAADAAAAAwCAYAAABXAvmHAAAD4klEQVR42t1az0scWRD+ql6DLTQRREM8JkQTHJhAdg85ONIHwese9LCQg2cPJuDfEUhy8JxDYA962GvAQ5OW4GF3wYEZognxqGgQDA2O0K9qD+O4o6uxX8+PzKSu3TP1fe99VfXqVRPaYGFlMRDyxkDeqMAOE3OgikEi8gBAVVMinKhIwjBH0PSQNd2LCitJq74pN+jdBd8mQxMwdE8Jt3M5VxzA6hcTHO9Ed9/UukIgrCwGwn5RGQUVoXbsIDErCSostbLrrjgBKFWfP4bhX9oF/CoisPJ3PPnyn7YSCLeXR6y1U3mlkkdaxpiN6MGLry0TmK4ujavxwk6t+ndlZdPo/eTrT7kJlD4+K6rSE/xAI9LN+OGr8nXPuZfB11MwPSl9fFZ0IjBdXRrvBfDNJKarS+OZCITbyyNqvBA9Zmq8MNxeHrmRgLV2qtsBm4mACFlrp74bxKXq88dK+DV/wBGL4BGp3lfCHQDB2aOEFPtK9JkZW6oqLaTYv5rrBDVXWOv5v+dZfRXcImBWCSWABm54+5QUsQLviPEtT3o1ae2PRsX2Gg+E/WIe8KJUIsKcAn5GCANKmAEwJYo1Jo1dpSTsFwF8OI+BcHfBV0bBeT8F8wQ8RWbwF8wn4CkE8847ziiEuwv+OQGbDE04r75gXolmWg5OohlXEipCNhma+C8LGbrnKpt2gG8mIUolpx+dYeawshi4HNLOAnau7UcGYE4Ft7KTxu2wshiwkDfm6Gg2p+azxMSskxLIG2OQN+qS5+upskPFilAiIs6+mt4oC+xwZsaCRzfn+ZaENFD3kTWP2GEm5iB7FdT7nW9msvsg5oBVMeiwxXc6fuZx8KGKQW5cfWS0AJ23wCEmPUafG6tq6vB+0gVMSXYJacpEOHE4yu534UZiP7uEcMIqkp0x0efOB3F2HyqSMMMcZdYbYwvQ0w7CP637yIgH5oih6aGD5oQUcQflEzt1a5oeMmu657RGwDsAtQ7gr539t0MGSvc4KqwkpDjIXv3wTYG1tosHWHNpMUlxEBVWknodsPrFiTlpTKrrbTw+rLu2lg3MDAAmON4hZnWrIFhtBwlSXQdj1bmxD453zglEd9/USFBxL4NYVeBtzpioKfDWFTwAkKDSGIicn4NYamX1fOehBZPGKtjKc63COa9VOK2Vf76LrSYSv3VrkJED/EE8+fLPiyq+3Owbs+Ec0N0Az6zGmI3/h+Elix68+Eo2jXqOgE2jq0ZOV/YD7ydffyLSzZ4BT7p53ajp2oYmfviq3Askbhox/dxDvob19Zj1cp3oy0H3hd3o508NLhDp1489rt2VH/S5zb/OTyV7u/2r/gAAAABJRU5ErkJggg=='],
   ['Google Analytics','https://analytics.google.com/analytics/web/','iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAAACXBIWXMAAATrAAAE6wHYKlsNAAAAGXRFWHRTb2Z0d2FyZQB3d3cuaW5rc2NhcGUub3Jnm+48GgAABBtJREFUeJztm1toHFUYx3/f7GwU01o3xQvNUgVLFSHVUh99UPDWKrFW+yKIPogXKIjtVmmiD1ETtVUrQh+qVfGCYPdFUPHBC775oLSKl4dkQbvZhJBSUk0Qszu7nw9Na3a7Mzsz2Z2TIfN//M45//OfH2dmdmbniKqykmWZDmBatukAS9bHknEupK9WIyPCVPoUx3hUK36HS1xPgfm8XCMwjNAPpBc1/SVwJG3zItv1dCufWAIo5+VehA+Bbo9uBRW2XXCfjnl5xQ6Ak5ebasI3QFfLzsJoV5ob6ddZty7xugh+J3ZNOIyfgwdQNpbL7PXqEisA8ye5FbguyBiBxxgS1+OMFQARbgk6RuGy8iZ3aLECAPSGGaQOWbe2uAHwd+43SITVbm1xA9B2JQBMBzCtBIDpAKaVADAdwLQSAKYDmFYCwHQA00oAmA5gWiseQOSvxYv7JCMOuyy4R+HahXJB4HMb3rz8gE5HmSfSFVB6Wu60HMYEnlfYwpm3ut3A9QqDFShM5OT+KDNFBqCUk60onwFrPbqtVuGT8ZxsjypXJABKu6UH4SP8nXKWCO8W90mm07kgqhVgsQvoCTAik3J4vFNxFisaAELgJa1wdyeiNCqqa8CGEGM2tj1FE0UFwPWtrIe8LpZt03L+ISRRTLKcAUSiBIDpAKaVADAdwLQSAKYDmFYCwHQA00oAmA5gWgkA0wFMy/db4d+HpGvNHLcp3AysQ5lB+NlO8+kVI3qycxE7K18AxnNyx8XCIYWrzxUXHladCm+UcvJKtsgwR7XakZQdVMtTYCInD4nwBYsPvl4XIQyVruSo1xeZy1WegSf3yGYV3gJSPrx2jM8x2J5Y0ckTQM1imAAfJwo8MzUgly45VYRyBTAxIGuB2wP6dTsV+pcWKVq5r4Aqm/C39OulbG5aDa5mY8JtbhBqbk2uAKTGqpCTrWlSnQnhdKqxoOF8qOn5XmflCqCqTIWZDGWySfVECKdSY0GgGMIHESbc2lwBTM/yEyGIK3zbpPx1UB85sy2mvmbxVVAf4ITXviFXAFsOawV4J+Bko9OzTQAIbwNOAJ9q1eK9xmJ6Bz+i/BAwk+cxeN4GHYdhoOBzIkfgiQVwdcru1zGUV336ABxa/7L+dn5Z1YIngbJPn0KXctCrgyeAqw7qaYRttIYwj/Jw7wFttvwByBZ5VuH9Fj4A+ewq9rg12jv1e4QHgX9b+PyhVe5ip855dfK1be7Pp+QS22YAeARY/L+9o/ClVBnMvq6/tDQCSnvlAeA5/v885qxGRRnpfY0P8BGqnJc+hBFgK/W3679FOJJO8UL7N04OiT3+DzfgsI4UM5ri1/UvaahbU2m3bMA+9w/wWHa/9wZHV+Wlx4G+mkVGakymZzi+IrbOtkuxe3prt/4DXIgWhna2tcEAAAAASUVORK5CYII='],
   ['Sentry','https://sentry.io/organizations/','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']
  ]],
  ['Communications',[
   ['Discord','https://discord.com/developers/applications','iVBORw0KGgoAAAANSUhEUgAAACAAAAAgCAYAAABzenr0AAADvElEQVR42r2Xy29UdRTHP+cyt0M7M9zhISIWq6sucEOTNrRIrYuWREc2NMZMVxJY0KQGFlAXDQvThaxY9G9g0hhZSKshw8IGpQ0lKQttTFdaFUg0DXPpPDKPclzM7TDTe+fRsfUkN5n8fmfO43de3yNnLkdohKzkrTAQAQaAE0AHYDnXNrAKPAbmgFk7OJJoRK7UM8BKxToFHUflU4TWhqxVMgjTCjfsQHSlKQOsVKxNlElFx0TERxOkqgVBplSYsAPRtBePUc1rlEWEK80qBxARH8IVlEUrFetsyIBwMtaF6gMRjrNDJMJxVB+Ek7GumgZYqVinonEROcgOk4gcVDS+9SWM8pij3N4N5eVGoNy2UrE2lwGiTO7ks9cKhyiTFQY4Tz/WiIBAa/Fr9Ny7SnVsMxS+ovc6To1st0JCf69JX4+Pd97aw/yjPD/8lMfaJ8Uu9EL54D2Tvm6T3/7YYH6xwP2FPPa6Vq0ORceB8/LJBTssyNNqTcYKCV9db2O/ZWzrqZ/bL/niy3RVI1Ayih41gEitDjd8tmXbygH2WwbDZ1tqJAOtQMRwersnHTog9J80m064/pMmhw5ILZYBwxksnjQ0YOL3S9MG+P3C0EBNB04YzlTzpNO9pmdss1l3XLNZ5bn9siEZZdRhlI3Uypt2wxX7O3ezXLqaYvRakifPNkrnT55tMHotyaWrKe7czbpyoaO9ag5Vz65jb7qv4nN5AFIZeLhUKJ0/XCqQylTy1JNV3ohsr4ujR9x/euP1V2dHDnv/LuepJWsTyPgcJOPq/6GgO/lGz+/l+3t5Dr8m9HW/im1ft0kqrfz9j/LhoDvmXrIcWvU5MKqr0doeGfZ73g2+39JMoTw2HAznovWkurJ8/lHeswLq8WyVVUZzPmDWwXAV3fDrb3NkMjD8cQt+v+D3Cx3tBtdvpNkXEt4+todQcFMB/P7nBi/Wlc8v7i31jmxW+WYmx0w8540bYdZnB0cS4eStaZDPtvLMxHPcX8jz0aDJ6V6TXB5W/yrW+s+/bni6lMsXe8WPC3m+u1d9ICE6bQdGEnLmcsTBgPpLPfwXaKVUbrUmZ1WlZWAVkXftQHTFALAD0RVBpuplTD3lQF3lxTkkU5twvVSgKkyosrzbiEiVZRUmXJDMDkTTCOdUdW33lOsawrnyHaGiRTmhGNoNI1R1TZChrZuSq0cmgtElRE7tZDhUWUbkVCIYXWpoM7ID0RWEHpSbqlr4D14XUG4i9FTbERtbTlXHYZvLKTqtIs0vp//Xev4vwQSLH3PNG4gAAAAASUVORK5CYII='],
   ['Gmail','https://mail.google.com/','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']
  ]]
 ];
 const ids={'Cloudflare':'cloudflare','Oracle Cloud':'oracle-cloud','Neon':'neon','Google Drive':'google-drive','GitHub':'github','GitLab':'gitlab','PyPI':'pypi','Composio':'composio','Google Cloud APIs':'google-cloud','Hugging Face':'hugging-face','YouTube':'youtube','vidIQ':'vidiq','Instagram':'instagram','TikTok':'tiktok','GoatCounter':'goatcounter','UptimeRobot':'uptimerobot','Google Analytics':'google-analytics','Sentry':'sentry','Discord':'discord','Gmail':'gmail'};
 const tile=([label,url,png])=>{
  const id=ids[label],body=typeof panels[id]==='string'&&panels[id]?panels[id]:'<p class="meta">No verified observation available.</p>';
  return '<details class="provider-directory-item" data-api-provider="'+id+'"'+(openIds.includes(id)?' open':'')+'><summary class="provider-directory-tile">'+(png?'<img'+(label==='GitHub'?' class="provider-directory-light-mark"':'')+' src="data:image/png;base64,'+png+'" alt="" width="28" height="28" aria-hidden="true">':'<span class="provider-directory-placeholder" aria-hidden="true"></span>')+'<span class="provider-directory-name">'+label+'</span></summary><div class="provider-directory-panel monitor-card">'+body+'<a class="cf-link provider-directory-dashboard" href="'+url+'" target="_blank" rel="noopener noreferrer" referrerpolicy="no-referrer">Open dashboard<span class="provider-directory-sr"> for '+label+'</span></a></div></details>';
 };
 return '<section class="provider-directory span12" aria-labelledby="provider-directory-title"><h2 id="provider-directory-title">APIs</h2><p class="provider-directory-label">Providers</p>'+groups.map(([title,providers],i)=>'<div class="provider-directory-group" role="group" aria-labelledby="provider-category-'+i+'"><h3 class="provider-directory-category" id="provider-category-'+i+'">'+title+'</h3><div class="provider-directory-grid">'+providers.map(tile).join('')+'</div></div>').join('')+'</section>';
};const createRunLifecycleDialog=function createRunLifecycleDialog(deps){
 const doc=deps.document||document,path='/api/run-lifecycle',headPattern=/^[a-f0-9]{40}$/,pipelinePattern=/^[a-z0-9][a-z0-9-]{0,63}$/,validRun=(pipeline,run)=>typeof run==='string'&&(pipeline==='video'?/^[A-Za-z0-9][A-Za-z0-9_-]{0,99}$/:/^[a-z0-9][a-z0-9-]{0,63}$/).test(run)&&(pipeline!=='video'||!run.startsWith('draft-'))&&!['__proto__','constructor','prototype'].includes(run);
 let scope=null,snapshot=null,seq=0,dialog=null,autoTimer=null,autoRunning=false,readTimer=null,readController=null;
 const el=(tag,txt,cls)=>{const n=doc.createElement(tag);if(txt!==undefined)n.textContent=String(txt);if(cls)n.className=cls;return n};
 function current(key=deps.scope()){return key!==null&&scope===key&&deps.canRead()?snapshot:null}
 function row(pipeline,run,revision){const result=current()?.runs.find(r=>r.pipeline===pipeline&&r.run===run);return result&&(!Number.isSafeInteger(revision)||result.revision===revision)?result:null}
 function mayCreate(){return deps.canWrite()&&current()?.available===true}
 function mayDelete(pipeline,run,revision){return mayCreate()&&row(pipeline,run,revision)?.can_delete===true}
 function serverConnected(pipeline,run,revision,sourceHead){return Number.isSafeInteger(revision)&&(!sourceHead||current()?.source_head===sourceHead)&&row(pipeline,run,revision)?.server_connected===true}
 function serverConnecting(pipeline,run,revision){return row(pipeline,run,revision)?.server_pending===true}
 function repairs(pipeline){return mayCreate()?(current()?.repairs||[]).filter(r=>r.pipeline===pipeline&&!serverConnecting(r.pipeline,r.run,r.revision)).map(({run,revision,creation_instance})=>({run,revision,creationInstance:creation_instance})):[]}
 function repairRow(plan,pipeline,run,revision,creationInstance){return plan?.available?plan.repairs.find(r=>r.pipeline===pipeline&&r.run===run&&r.revision===revision&&r.creation_instance===creationInstance):null}
 function normalize(j){
  if(!j||typeof j.available!=='boolean'||typeof j.source_head!=='string'||!headPattern.test(j.source_head)||!Array.isArray(j.runs)||j.runs.length>4000)throw Error('Run controls unavailable. Refresh before retrying.');
  const seen=new Set(),runs=[];
  for(const r of j.runs){
   if(!r||!pipelinePattern.test(r.pipeline||'')||!validRun(r.pipeline,r.run)||!Number.isSafeInteger(r.revision)||r.revision<0||typeof r.can_delete!=='boolean')throw Error('Run listing could not be verified.');
   const key=r.pipeline+'/'+r.run;if(seen.has(key))throw Error('Run listing could not be verified.');seen.add(key);
   const c=r.creator;
   // Stable opaque creator identity is retained only for stale-plan comparisons;
   // it is never rendered. A server-projected false or absent creator is unknown.
   const creator=c&&typeof c==='object'&&typeof c.id==='string'&&/^[a-f0-9]{64}$/.test(c.id)&&typeof c.label==='string'&&c.label.trim()&&c.label.length<=128?{id:c.id,label:c.label}:null;
   // Keep the independently verified account/profile display projection separate
   // from the opaque ownership comparison. A label alone never proves a profile.
   const creation_instance=/^[a-f0-9]{32}$/.test(r.creation_instance||'')?r.creation_instance:null;
   const displayInstance=/^[a-f0-9]{32}$/.test(c?.creation_instance||'')?c.creation_instance:null;
   const avatar=c?.avatar_url,avatarPrefix='/api/run-creator/'+r.pipeline+'/'+r.run+'/'+displayInstance+'/avatar?v=';
   const avatarVersion=typeof avatar==='string'&&displayInstance&&avatar.startsWith(avatarPrefix)?avatar.slice(avatarPrefix.length):null;
   const display=creator&&displayInstance&&(!creation_instance||creation_instance===displayInstance)&&c.kind==='portal'&&(c.username===null||typeof c.username==='string'&&/^[A-Za-z0-9][A-Za-z0-9._-]{2,31}$/.test(c.username))&&Number.isSafeInteger(c.profile_revision)&&c.profile_revision>0&&(avatar===null||typeof avatarVersion==='string'&&/^[1-9][0-9]{0,15}$/.test(avatarVersion)&&Number.isSafeInteger(Number(avatarVersion)))?{kind:'portal',username:c.username,avatar_url:avatar,profile_revision:c.profile_revision}:null;
   runs.push({pipeline:r.pipeline,run:r.run,revision:r.revision,creator,display,can_delete:j.available&&creator!==null&&r.can_delete===true,creation_instance,drive_pending:r.drive_pending===true,server_connected:r.server_connected===true&&r.drive_pending!==true,server_pending:r.server_pending===true&&r.drive_pending===true&&creation_instance!==null,server_retry_after_seconds:Number.isInteger(r.server_retry_after_seconds)?Math.max(0,Math.min(180,r.server_retry_after_seconds)):0});
  }
  const repairs=[],repairKeys=new Set();
  if(j.repairs!==undefined){if(!Array.isArray(j.repairs)||j.repairs.length>500)throw Error('Drive repair listing unavailable.');for(const r of j.repairs){
   if(!j.available||!r||!pipelinePattern.test(r.pipeline||'')||!validRun(r.pipeline,r.run)||!Number.isSafeInteger(r.revision)||r.revision<0||!/^[a-f0-9]{32}$/.test(r.creation_instance||''))throw Error('Drive repair listing unavailable.');
   const key=r.pipeline+'/'+r.run+'/'+r.creation_instance,existing=runs.find(x=>x.pipeline===r.pipeline&&x.run===r.run);if(repairKeys.has(key)||r.revision===0&&existing||r.revision>0&&(!existing||!existing.creator||existing.revision!==r.revision||existing.creation_instance!==r.creation_instance||!existing.drive_pending))throw Error('Drive repair listing unavailable.');
   repairKeys.add(key);repairs.push({pipeline:r.pipeline,run:r.run,revision:r.revision,creation_instance:r.creation_instance});
  }}
  return {available:j.available,source_head:j.source_head,runs,repairs};
 }
 async function request(body,signal,owns){
  const options={credentials:'same-origin',cache:'no-store',...(signal?{signal}:{}),method:body===undefined?'GET':'POST',...(body===undefined?{}:{headers:{'content-type':'application/json'},body:JSON.stringify(body)})};
  const r=await deps.fetch(path,options);let j=null;try{j=await r.json()}catch{}
  if(!r.ok){if(r.status===401&&owns())deps.authLost?.();const error=Error(r.status===409?'The repository changed. Refresh and review again.':r.status===403?'This account is not authorized for that run.':r.status===429?'Too many requests. Please wait before retrying.':r.status===503?'Run management is temporarily unavailable.' :'Request was not verified. Refresh before retrying.');error.status=r.status;throw error}
  return j;
 }
 function dismiss(){if(dialog){const d=dialog;dialog=null;try{if(d.open)d.close()}finally{d.remove()}}}
 function cancelRead(){clearTimeout(readTimer);readTimer=null;readController?.abort();readController=null}
 function reset(){seq++;scope=null;snapshot=null;cancelRead();clearTimeout(autoTimer);autoTimer=null;dismiss()}
 function ownsScope(key,at){return at===seq&&scope===key&&key!==null&&deps.scope()===key&&deps.canRead()}
 function readPlan(key,at,delay=0){
  if(!ownsScope(key,at))return;
  cancelRead();
  if(delay){readTimer=setTimeout(()=>readPlan(key,at),delay);return}
  const controller=new AbortController();readController=controller;
  const live=()=>ownsScope(key,at)&&readController===controller&&!controller.signal.aborted;
  void(async()=>{
   let deadline;
   try{
    const plan=normalize(await Promise.race([request(undefined,controller.signal,live),new Promise((_,reject)=>{deadline=setTimeout(()=>{reject(Error('Request timed out'));controller.abort()},30000)})]));
    if(live()){snapshot=plan;deps.changed?.();autoConnect()}
   }catch(e){
    if(ownsScope(key,at)&&readController===controller){
     snapshot=null;
     if(!e.status||e.status===429||e.status>=500)readPlan(key,at,30000);
     deps.changed?.();
    }
   }finally{clearTimeout(deadline);if(readController===controller)readController=null}
  })();
 }
 // Continue only a server-projected central reservation from the current
 // authenticated creator. No confirmation text is synthesized, no new run
 // is made and no deleted or legacy folder is touched by this operation.
 function autoConnect(){
  clearTimeout(autoTimer);autoTimer=null;
  const key=scope,at=seq,p=current(),r=p?.available&&deps.canWrite()?p.runs.find(x=>x.server_pending):null;
  if(!r||autoRunning)return;
  const live=()=>at===seq&&key===scope&&key===deps.scope()&&deps.canRead()&&deps.canWrite();
  autoTimer=setTimeout(async()=>{
   if(!live()||autoRunning)return;autoRunning=true;let failed=false;
   try{
    const result=await request({action:'connect-server',pipeline:r.pipeline,run:r.run,creation_instance:r.creation_instance,expected_head:p.source_head,expected_revision:r.revision},AbortSignal.timeout(90000),live);
    if(result?.action!=='connect-server'||result.pipeline!==r.pipeline||result.run!==r.run||result.creation_instance!==r.creation_instance||result.revision!==r.revision||result.source_head!==p.source_head||result.publication!=='unchanged'||result.execution_authorized!==false)throw Error('Server state changed');
    if(result.drive_pending&&result.drive_pending_reason!=='continuation_required')failed=true;
   }catch{failed=true}
   try{if(live()){const plan=normalize(await request(undefined,AbortSignal.timeout(30000),live));if(live()){snapshot=plan;deps.changed?.()}}}catch{if(live()){snapshot=null;readPlan(key,at,30000);deps.changed?.()}failed=true}
   autoRunning=false;
   if(live()){if(failed&&snapshot)autoTimer=setTimeout(autoConnect,30000);else autoConnect()}else autoConnect()
  },Math.max(500,r.server_retry_after_seconds*1000+250));
 }
 function sync(){
  const key=deps.canRead()?deps.scope():null;
  if(key===null){if(scope!==null||dialog)reset();return}
  if(scope===key)return;
  if(dialog)dismiss();cancelRead();clearTimeout(autoTimer);autoTimer=null;scope=key;snapshot=null;const at=++seq;
  readPlan(key,at);
 }
 function invalidate(){reset();sync()}
 function creatorLabel(pipeline,run,revision){return row(pipeline,run,revision)?.creator?.label||'Unknown'}
 function creatorRecord(pipeline,run,revision,sourceHead){const display=Number.isSafeInteger(revision)&&headPattern.test(sourceHead||'')&&current()?.source_head===sourceHead&&row(pipeline,run,revision)?.display;return display?{creator:display}:null}
 function open(target){
  const {pipeline,action,definition,run,revision,creationInstance}=target||{},key=deps.scope(),owns=()=>deps.canRead()&&deps.canWrite()&&deps.scope()===key&&scope===key&&(!target.owns||target.owns());
  if(!owns()||!pipelinePattern.test(pipeline||'')||!['create','delete','repair-drive'].includes(action)||!mayCreate()||dialog||action==='delete'&&!mayDelete(pipeline,run,revision)||action==='repair-drive'&&!repairRow(current(),pipeline,run,revision,creationInstance)){if(action==='repair-drive'&&deps.canRead()&&deps.canWrite()&&!dialog){deps.blocked?.('Run status changed. Refresh and try connecting again.');invalidate()}return false;}
  const prior=action==='delete'?row(pipeline,run,revision):action==='repair-drive'?repairRow(current(),pipeline,run,revision,creationInstance):null,verb=action==='create'?'Create run':action==='delete'?'Delete run':revision===0?'Clean up server':'Connect server',opener=doc.activeElement,d=el('dialog',undefined,'run-lifecycle-dialog');dialog=d;
  const heading=el('h2',verb);heading.id='run-lifecycle-heading';d.setAttribute('aria-labelledby',heading.id);
  const notice=el('p','Checking current run access…','run-lifecycle-notice');notice.setAttribute('role','status');notice.setAttribute('aria-live','polite');
  const review=el('p',undefined,'run-lifecycle-review'),fields=el('div',undefined,'run-lifecycle-fields'),actions=el('div',undefined,'run-lifecycle-actions'),cancel=el('button','Cancel'),submit=el('button',verb,action==='delete'?'run-delete-confirm':'primary');
  cancel.type=submit.type='button';submit.disabled=true;actions.append(cancel,submit);const scroll=el('div',undefined,'run-lifecycle-scroll');scroll.append(review,notice,fields);d.append(heading,scroll,actions);doc.body.append(d);
  let pending=false,ready=false,done=false,plan=null,getValues=()=>null,modePicker=null,fieldHost=fields,serverPlanStarted=false,serverPlanError='',modeQualityInitialized=false,refreshServerQuality=()=>{},validateMode=()=>{submit.disabled=true};
  const live=()=>dialog===d&&owns();
  const tell=(s,err=false)=>{if(err&&!ready&&modePicker)serverPlanError=s;notice.textContent=s;notice.dataset.error=String(err);if(err)notice.scrollIntoView?.({block:'nearest',behavior:'instant'})};
  const close=()=>{if(dialog===d)dismiss();if(opener?.isConnected)opener.focus?.({preventScroll:true})};
  const closeIfIdle=()=>{if(!pending)close()};
  cancel.onclick=closeIfIdle;d.addEventListener('cancel',e=>{e.preventDefault();closeIfIdle()});
  try{d.showModal()}catch{close();return false}
  function field(label,{type='text',max=4000,value='',choices=null,required=false}={}){
   const wrap=el('label'),caption=el('span',label),input=el(choices?'select':type==='textarea'?'textarea':'input');if(!choices&&type!=='textarea')input.type=type;
   if(choices)for(const [id,title] of choices){const o=el('option',title);o.value=id;input.append(o)}else input.maxLength=max;
   input.value=value;input.required=required;input.setAttribute('aria-label',label);wrap.append(caption,input);fieldHost.append(wrap);return {wrap,input,caption};
  }
  function render(p){
   if(!live())return close();
   plan=p;
   if(!p.available){tell('This account cannot manage runs.',true);return}
   const selected=action==='delete'?p.runs.find(r=>r.pipeline===pipeline&&r.run===run):null;
   if(action==='delete'&&(!selected||!selected.creator||selected.can_delete!==true||selected.revision!==prior?.revision||selected.creator.id!==prior?.creator?.id)){tell('The run or its ownership changed. Close and refresh the dashboard.',true);return}
   const repair=action==='repair-drive'?repairRow(p,pipeline,run,revision,creationInstance):null;
   if(action==='repair-drive'&&(!repair||repair.creation_instance!==prior?.creation_instance)){tell('The pending Drive operation changed. Close and refresh the dashboard.',true);return}
   review.textContent=(definition?.label|| (pipeline==='video'?'Video':pipeline))+(selected?' · '+selected.run+' · Revision '+selected.revision+' · Creator: '+selected.creator.label:repair?' · '+repair.run+' · '+(repair.revision===0?'Deleted run':'Revision '+repair.revision):'')+' · Source '+p.source_head.slice(0,12);
   if(action==='delete')fieldHost.append(el('p','This permanently removes the selected run’s canonical records and its managed run-folder assets where supported. No other runs or accounts are selected.','run-lifecycle-review'));
   if(repair)fieldHost.append(el('p',repair.revision===0?'Retry cleanup of this deleted run’s exact managed Drive folder. No canonical run or repository commit will be created.':'Connect this exact run to its managed storage. No new run or agent will be dispatched.','run-lifecycle-review'));
   let id=null,objective=null,inputs=[],custom=null,customInputs=null,native=null;
   if(action==='create'){
    id=field('Run ID',{max:pipeline==='video'?100:64,required:true});id.input.placeholder='my-run';
    if(pipeline==='video'){
     const format=field('Format',{choices:[['short','Short'],['video','Long video'],['clip','Clip']],value:'short'}),type=field('Run Type',{choices:[['original','Original'],['reference','Reference']],value:'original'}),topic=field('Topic',{required:true}),reference=field('YouTube URL',{type:'url'});
     reference.caption.className='run-reference-caption';const mark=el('span',undefined,'run-reference-mark');mark.setAttribute('aria-hidden','true');reference.caption.textContent='';reference.caption.append(mark,el('span','YouTube URL'));reference.input.placeholder='https://youtu.be/…';reference.input.inputMode='url';reference.input.autocomplete='off';topic.input.placeholder='Video topic';
     const desired=deps.visualQualityChoice?.(),visualMode=field('Visual Quality',{choices:[['','Workflow default'],['low','Low · focused · shorter'],['medium','Medium · balanced'],['high','High · extensive · longer'],['saved_style','Saved Rea Video style']],value:desired?.mode==='effort'&&['low','medium','high'].includes(desired.level)?desired.level:desired?.mode==='saved_style'?'saved_style':''}),savedStyle=field('Saved Rea Video style',{choices:[['','Select a saved style']]});
     const qualityInfo=el('p','Relative effort only. All required quality checks remain.','run-lifecycle-review');fieldHost.append(qualityInfo);
     native={format,type,topic,reference,visualMode,savedStyle,styles:null,desired,qualityInfo};
     function nativeFields(){const isReference=type.input.value==='reference';topic.wrap.hidden=isReference;reference.wrap.hidden=!isReference;topic.input.required=!isReference;reference.input.required=isReference;}
     format.input.addEventListener('change',nativeFields);type.input.addEventListener('change',nativeFields);nativeFields();
    }else{
     if(!definition||!Array.isArray(definition.inputFields)){tell('The verified workflow definition is unavailable. Close and refresh.',true);return}
     objective=field(definition.objectiveLabel||'Objective',{type:'textarea',required:true});
     for(const spec of definition.inputFields){const f=field(spec.label+(spec.required?' *':''),{type:spec.type==='textarea'?'textarea':spec.type==='url'?'url':'text',required:!!spec.required});inputs.push({spec,...f})}
     if(pipeline==='builder'){
      custom=field('Custom workflow (optional JSON)',{type:'textarea',max:30000});customInputs=field('Custom inputs (JSON object)',{type:'textarea',max:30000});customInputs.input.placeholder='{}';customInputs.wrap.hidden=true;
      custom.input.addEventListener('input',()=>{const present=!!custom.input.value.trim();customInputs.wrap.hidden=!present;for(const f of inputs)f.wrap.hidden=present});
     }
    }
   }
   const safe=el('label',undefined,'run-lifecycle-check'),check=el('input');check.type='checkbox';safe.append(check,el('span',action==='create'?'I confirm these inputs can be published publicly. No credentials, personal data, private metrics or restricted material. Storage setup is limited to this run.':action==='delete'?'I understand this exact run will be deleted.':'I understand this retries only the selected managed Drive folder, including any verified remaining setup phases.'));fieldHost.append(safe);
   const phrase=el('span',undefined,'run-lifecycle-confirm'),confirm=field('Type the exact confirmation',{max:180,required:true});confirm.caption.append(phrase);confirm.input.setAttribute('aria-label','Type the exact confirmation');confirm.input.autocomplete='off';
   function values(){if(modePicker&&!modePicker.server.checked)return null;
    const name=id?id.input.value.trim():run;const expected=(action==='create'?'Create ':action==='delete'?'Delete ':revision===0?'Clean up server ':'Connect server ')+pipeline+'/'+name;
    phrase.textContent=validRun(pipeline,name)?expected:'Enter a valid run ID first.';
    if(!validRun(pipeline,name)||!check.checked||confirm.input.value!==expected)return null;
    if(action==='create'&&p.runs.some(r=>r.pipeline===pipeline&&r.run===name))return null;
    const payload={action,pipeline,run:name,expected_head:p.source_head,expected_revision:selected?.revision??repair?.revision??0,confirmed:true,public_safe:true,quote:repair?'Repair Drive '+pipeline+'/'+name:expected};
    if(action==='delete')return payload;
    if(repair)return {...payload,creation_instance:repair.creation_instance};
    if(native){
     const format=native.format.input.value,kind=native.type.input.value,route=kind==='reference'?'reference':'topic',reference=kind==='reference'?native.reference.input.value.trim():'',topic=kind==='reference'?'':native.topic.input.value.trim(),brief='';
     if(!['short','video','clip'].includes(format)||!['original','reference'].includes(kind)||(kind==='reference'?!reference:!topic))return null;
     if(reference){try{const url=new URL(reference);if(url.protocol!=='https:'||url.username||url.password||url.port)return null;const videoId=url.hostname==='youtu.be'?url.pathname.replace(/^\/+|\/+$/g,''):['youtube.com','www.youtube.com','m.youtube.com'].includes(url.hostname)?(url.pathname==='/watch'?url.searchParams.get('v'):/^\/(shorts|live)\/([^/]+)/.exec(url.pathname)?.[2]):null;if(!/^[A-Za-z0-9_-]{11}$/.test(videoId||''))return null}catch{return null}}
     Object.assign(payload,{format,topic,brief,...(reference?{reference}:{}),...(format==='clip'?{}:reference?{direction:'reference'}:{direction:'original'})});
     if(format==='video')payload.route=route;
     const mode=native.visualMode.input.value;
     if(['low','medium','high'].includes(mode))payload.visual_quality={mode:'effort',level:mode};
     else if(mode==='saved_style'){const id=native.savedStyle.input.value;if(!native.styles?.some(s=>s.style_id===id))return null;payload.visual_quality={mode:'saved_style',style_id:id}}
     else if(mode!=='')return null;
     return payload;
    }
    payload.objective=objective.input.value.trim();if(!payload.objective)return null;
    if(custom?.input.value.trim()){
     try{const def=JSON.parse(custom.input.value),vals=JSON.parse(customInputs.input.value.trim()||'{}');if(!def||Array.isArray(def)||typeof def!=='object'||!Array.isArray(def.inputFields)||!vals||Array.isArray(vals)||typeof vals!=='object'||Object.entries(vals).some(([k,v])=>typeof v!=='string'||!def.inputFields.some(f=>f.id===k))||def.inputFields.some(f=>f.required&&!(typeof vals[f.id]==='string'&&vals[f.id].trim())))return null;payload.definition=def;payload.inputs=vals}catch{return null}
    }else {if(inputs.some(f=>f.spec.required&&!f.input.value.trim()))return null;payload.inputs=Object.fromEntries(inputs.map(f=>[f.spec.id,f.input.value.trim()]))}
    return payload;
   }
   getValues=values;const validate=()=>{submit.disabled=!ready||pending||done||!live()||!getValues()};validateMode=validate;fields.addEventListener('input',validate);fields.addEventListener('change',validate);
   if(native){
    const qualityChanged=async()=>{if(modePicker&&!modePicker.server.checked)return;
     const want=native.visualMode.input.value==='saved_style';native.savedStyle.wrap.hidden=!want;
     if(!want){native.qualityInfo.textContent='Relative effort only. All required quality checks remain.';validate();return}
     if(native.styles!==null){validate();return}
     native.savedStyle.input.disabled=true;native.qualityInfo.textContent='Checking saved styles…';validate();
     try{
      const response=await deps.fetch('/api/visual-quality',{credentials:'same-origin',cache:'no-store',method:'GET',signal:AbortSignal.timeout(30000)});
      if(!live())return;if(response.status===401){deps.authLost?.();return}
      const j=await response.json();
      if(!response.ok||j?.available!==true||!Array.isArray(j.styles)||j.styles.length>1000||j.styles.some(x=>!x||!/^[a-f0-9]{32}$/.test(x.style_id||'')||!/^[a-f0-9]{64}$/.test(x.style_sha256||'')||typeof x.name!=='string'||!x.name.trim()||x.name.length>128)||new Set(j.styles.map(x=>x.style_id)).size!==j.styles.length)throw Error('Saved styles unavailable');
      native.styles=j.styles;native.savedStyle.input.replaceChildren();
      const empty=el('option','Select a saved style');empty.value='';native.savedStyle.input.append(empty);
      for(const style of native.styles){const option=el('option',style.name);option.value=style.style_id;native.savedStyle.input.append(option)}
      const wanted=native.desired?.style_id;native.savedStyle.input.value=native.styles.some(s=>s.style_id===wanted)?wanted:'';
      native.qualityInfo.textContent=native.styles.length?'Verified saved style · all required quality checks remain.':'No saved styles. Choose effort instead.';
     }catch{if(live())native.qualityInfo.textContent='Saved styles unavailable. Choose effort or switch away and retry.'}
     finally{if(live()){native.savedStyle.input.disabled=!native.styles?.length;validate()}}
    };
    native.visualMode.input.addEventListener('change',qualityChanged);refreshServerQuality=()=>{void qualityChanged()};if(!modePicker)refreshServerQuality();
   }
   ready=true;if(modePicker){modePicker.update();if(modePicker.server.checked)(id?.input||confirm.input).focus?.()}else{tell('Review the selected workflow and type the confirmation. No agent will be dispatched.');validate();(id?.input||confirm.input).focus?.()}
  }
  submit.onclick=async()=>{
   if(!live()||pending||!ready||done)return;const body=getValues();if(!body)return;pending=true;submit.disabled=cancel.disabled=true;if(modePicker)modePicker.local.disabled=modePicker.server.disabled=true;submit.setAttribute('aria-busy','true');submit.textContent=action==='create'?'Creating…':action==='delete'?'Deleting…':revision===0?'Cleaning up…':'Connecting…';tell(action==='repair-drive'&&revision>0?'Connecting to the server…':'Submitting the reviewed operation…');
   try{
    const initialController=new AbortController(),initialDeadline=setTimeout(()=>initialController.abort(),90000);let j;try{j=await request(body,initialController.signal,live)}finally{clearTimeout(initialDeadline)}
    if(!live())return close();
    const repaired=body.action==='repair-drive';
    if(!j||j.publication!==(repaired?'unchanged':'committed')||j.action!==body.action||j.pipeline!==body.pipeline||j.run!==body.run||j.execution_authorized!==false||!headPattern.test(j.source_head||'')||(repaired?(j.source_head!==body.expected_head||j.revision!==body.expected_revision||j.creation_instance!==body.creation_instance||typeof j.drive_pending!=='boolean'):j.source_head===body.expected_head)||body.action==='create'&&!Number.isSafeInteger(j.revision))throw Error('Publication could not be confirmed. Refresh before retrying.');
    // Only an independently verified healthy server pause may continue. The
    // original reviewed Git outcome stays intact even if storage later fails.
    // Do not auto-repair a deletion, a generic pending/ambiguous write, or a
    // different revision/instance/head; the server rechecks actor each time.
    let result=j;
    if((body.action==='create'||repaired&&body.expected_revision>0)&&j.drive_pending===true&&j.drive_pending_reason==='continuation_required'){
     const {pipeline:fixedPipeline,run:fixedRun,source_head:fixedHead,revision:fixedRevision,creation_instance:fixedInstance}=j;
     const exactContinuation=q=>q&&q.drive_pending===true&&q.drive_pending_reason==='continuation_required'&&q.pipeline===fixedPipeline&&q.run===fixedRun&&q.source_head===fixedHead&&q.revision===fixedRevision&&q.creation_instance===fixedInstance&&q.execution_authorized===false&&Number.isSafeInteger(fixedRevision)&&fixedRevision>0&&/^[a-f0-9]{32}$/.test(fixedInstance||'')&&q.drive_continuation&&Object.keys(q.drive_continuation).sort().join(',')==='action,confirmed,creation_instance,expected_head,expected_revision,pipeline,public_safe,quote,run'&&q.drive_continuation.action==='repair-drive'&&q.drive_continuation.pipeline===fixedPipeline&&q.drive_continuation.run===fixedRun&&q.drive_continuation.expected_head===fixedHead&&q.drive_continuation.expected_revision===fixedRevision&&q.drive_continuation.creation_instance===fixedInstance&&q.drive_continuation.confirmed===true&&q.drive_continuation.public_safe===true&&q.drive_continuation.quote==='Repair Drive '+fixedPipeline+'/'+fixedRun;
     let phase=j;
     for(let n=0;n<4&&exactContinuation(phase);n++){
      if(!live())return close();
      tell('Completing verified storage setup…');
      const next={action:'repair-drive',pipeline:fixedPipeline,run:fixedRun,expected_head:fixedHead,expected_revision:fixedRevision,creation_instance:fixedInstance,confirmed:true,public_safe:true,quote:'Repair Drive '+fixedPipeline+'/'+fixedRun};
      // Timeout is ambiguous, not a retry signal. Stop while preserving the
      // verified Git outcome, and let the user review Repair Drive later.
      let q;const controller=new AbortController(),deadline=setTimeout(()=>controller.abort(),90000);
      try{q=await request(next,controller.signal,live)}catch{break}finally{clearTimeout(deadline)}
      if(!live())return close();
      if(!q||q.action!=='repair-drive'||q.publication!=='unchanged'||q.pipeline!==fixedPipeline||q.run!==fixedRun||q.source_head!==fixedHead||q.revision!==fixedRevision||q.creation_instance!==fixedInstance||q.execution_authorized!==false||typeof q.drive_pending!=='boolean')break;
      phase=q;result={...j,drive_pending:q.drive_pending,server_connected:q.server_connected===true,drive_pending_reason:q.drive_pending_reason,retry_after_seconds:q.retry_after_seconds};
      if(!q.drive_pending)break;
     }
     // A stopped sequence must be manually reviewed; don't hand a stale
     // continuation marker to another UI component.
     result={...result};if(result.drive_pending_reason==='continuation_required')delete result.drive_pending_reason;delete result.drive_continuation;
    }
    if(!live())return close();
    done=true;
    const connectPending=repaired&&body.expected_revision>0&&result.drive_pending;
    const wait=Number.isSafeInteger(result.retry_after_seconds)&&result.retry_after_seconds>0&&result.retry_after_seconds<=180?result.retry_after_seconds:0;
    tell(body.action==='create'?(result.drive_pending?'Run created. Storage setup is pending. No agent was assigned.':'Run created. No agent was assigned.'):repaired?(connectPending?(wait?'Server connection is pending. Wait '+wait+' seconds, then try again.':'Server connection could not be verified. Close and try again.'):result.drive_pending?'Server cleanup remains pending.':body.expected_revision===0?'Server cleanup verified.':'Server connection verified.'):'Run deletion verified.',connectPending);
    cancel.disabled=false;cancel.textContent=connectPending?'Close':'Done';
    // Keep an unverified connection result visible, not an apparently inert
    // button. An explicit second click is needed after an ambiguous result.
    const finish=()=>{snapshot=null;scope=null;++seq;close();deps.completed?.(body.action,body.pipeline,body.run,result);sync()};
    if(connectPending){cancel.onclick=finish;d.addEventListener('cancel',e=>{e.preventDefault();finish()},{once:true});return}
    finish();
   }catch(e){if(live()){done=true;tell(e.message||'Request was not confirmed. Refresh before retrying.',true);cancel.disabled=false;cancel.textContent='Close';snapshot=null;scope=null;++seq}}
   finally{pending=false;if(live()){cancel.disabled=false;submit.removeAttribute?.('aria-busy');submit.textContent=verb}}
  };
  function readServerPlan(){void (async()=>{try{const p=normalize(await request(undefined,AbortSignal.timeout(30000),live));if(live())render(p)}catch(e){if(live())tell(e.message||'Run controls unavailable.',true)}})();}
  const desktopMode=action==='create'&&doc.body?.classList?.contains('pidailey-desktop-compact')===true&&(doc.defaultView?.isTauri===true||doc.defaultView?.__PIDAILEY_DESKTOP__===true);
  if(desktopMode){
   const picker=el('fieldset',undefined,'pd-run-mode'),legend=el('legend','Run location');picker.append(legend);
   function locationOption(value,label){
    const wrap=el('label',undefined,'pd-run-mode-option'),input=el('input');input.type='radio';input.name='pd-run-location';input.value=value;input.setAttribute('aria-label',label);
    const svg=doc.createElementNS('http://www.w3.org/2000/svg','svg');svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('fill','none');svg.setAttribute('stroke','currentColor');svg.setAttribute('stroke-width','1.7');svg.setAttribute('stroke-linecap','round');svg.setAttribute('stroke-linejoin','round');svg.setAttribute('aria-hidden','true');svg.setAttribute('focusable','false');
    const path=doc.createElementNS('http://www.w3.org/2000/svg','path');path.setAttribute('d',value==='local'?'M5 4h14v12H5zM2 19h20l-3-3H5z':'M6 8v8M6 13c7 0 10-2 10-5');svg.append(path);
    if(value==='server')for(const [x,y] of [[6,5],[6,19],[16,5]]){const dot=doc.createElementNS('http://www.w3.org/2000/svg','circle');dot.setAttribute('cx',String(x));dot.setAttribute('cy',String(y));dot.setAttribute('r','2.5');svg.append(dot)}
    wrap.append(input,svg,el('span',label));picker.append(wrap);return input;
   }
   const local=locationOption('local','Local'),server=locationOption('server','Server'),modeNote=el('p',undefined,'pd-run-mode-message'),serverFields=el('div',undefined,'run-lifecycle-fields');
   modeNote.setAttribute('role','status');modeNote.setAttribute('aria-live','polite');
   fieldHost=serverFields;fields.append(picker,modeNote,serverFields);
   const update=()=>{
    serverFields.hidden=!server.checked;
    modeNote.textContent=local.checked?'Device-local run creation is not connected in this build. Selecting Local will not create a server run.':server.checked?'Server run · existing shared workflow and storage.':'Choose where this run will live.';
    if(!server.checked)tell('Select a run location to continue.');
    else if(!serverPlanStarted){serverPlanStarted=true;tell('Checking current run access…');readServerPlan()}
    else if(serverPlanError)tell(serverPlanError,true);
    else if(ready)tell('Review the selected workflow and type the confirmation. No agent will be dispatched.');
    else tell('Checking current run access…');
    if(server.checked&&ready&&!modeQualityInitialized){modeQualityInitialized=true;refreshServerQuality()}
    validateMode();
   };
   modePicker={local,server,update};local.addEventListener('change',update);server.addEventListener('change',update);
   modePicker.update();modePicker.local.focus?.();
  }
  if(!modePicker)readServerPlan();
  return true;
 }
 return {sync,reset,invalidate,creatorLabel,creatorRecord,mayCreate,mayDelete,serverConnected,serverConnecting,repairs,open};
};const pipelineNavigation={"builder":[{"id":"dashboard","label":"Workflow builder"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Definition quality"},{"id":"review","label":"Workflow review"},{"id":"analytics","label":"Workflow analytics"}],"software":[{"id":"dashboard","label":"Engineering dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Code quality"},{"id":"review","label":"Code review"},{"id":"analytics","label":"Delivery analytics"}],"research":[{"id":"dashboard","label":"Research dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Evidence quality"},{"id":"review","label":"Findings review"},{"id":"analytics","label":"Research analytics"}],"projects":[{"id":"dashboard","label":"Project dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Milestone quality"},{"id":"review","label":"Project review"},{"id":"analytics","label":"Project analytics"}],"orchestration":[{"id":"dashboard","label":"Orchestration dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Task quality"},{"id":"review","label":"Execution review"},{"id":"analytics","label":"Task analytics"}],"data-analysis":[{"id":"dashboard","label":"Analysis dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Data quality"},{"id":"review","label":"Analysis review"},{"id":"analytics","label":"Analysis analytics"}],"security":[{"id":"dashboard","label":"Audit dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Audit quality"},{"id":"review","label":"Defensive review"},{"id":"analytics","label":"Audit analytics"}],"design":[{"id":"dashboard","label":"Design dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Design quality"},{"id":"review","label":"Design review"},{"id":"analytics","label":"Design analytics"}],"marketing":[{"id":"dashboard","label":"Campaign dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Campaign quality"},{"id":"review","label":"Campaign review"},{"id":"analytics","label":"Campaign analytics"}],"documents":[{"id":"dashboard","label":"Document dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Document quality"},{"id":"review","label":"Editorial review"},{"id":"analytics","label":"Document analytics"}],"game-development":[{"id":"dashboard","label":"Game dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Game quality"},{"id":"review","label":"Game review"},{"id":"analytics","label":"Game analytics"}],"support":[{"id":"dashboard","label":"Support dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Response quality"},{"id":"review","label":"Case review"},{"id":"analytics","label":"Support analytics"}],"audio":[{"id":"dashboard","label":"Audio dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Audio quality"},{"id":"review","label":"Audio review"},{"id":"analytics","label":"Audio analytics"}],"education":[{"id":"dashboard","label":"Learning dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Learning quality"},{"id":"review","label":"Lesson review"},{"id":"analytics","label":"Learning analytics"}],"e-commerce":[{"id":"dashboard","label":"E-commerce dashboard"},{"id":"handoffs","label":"Handoffs"},{"id":"assignments","label":"Assignments"},{"id":"recovery","label":"Recovery"},{"id":"quality","label":"Store quality"},{"id":"review","label":"Store review"},{"id":"analytics","label":"Commerce analytics"}]};const pipelineLabels={"builder":"Universal Workflow Builder","software":"Software Engineering","research":"Deep Research","projects":"Project Management","orchestration":"Agent Orchestration","data-analysis":"Data Analysis","security":"Defensive Security Audit","design":"UI/UX Design","marketing":"Marketing Campaigns","documents":"Document Generation","game-development":"Game Development","support":"Customer Support","audio":"Audio Production","education":"Education","e-commerce":"E-commerce"};const pipelineIcons={"builder":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 3h7v7H3zM14 3h7v7h-7zM8 14h8v7H8zM6.5 10v2h11v-2M12 12v2\"/></g></svg>"},"software":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m8 6-6 6 6 6m8-12 6 6-6 6m-2-15-4 18\"/></g></svg>"},"research":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 20h16M10 20v-3m-2 0a6 6 0 0 0 6-6M9 6l4-3 5 7-4 3zM6 14h8\"/></g></svg>"},"projects":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 5h7l2 3h9v12H3zM7 13h10M7 16h7\"/></g></svg>"},"orchestration":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M9 2h6v5H9zM2 12h6v5H2zM16 12h6v5h-6zM12 7v3M5 12v-2h14v2M5 17v4h14v-4\"/></g></svg>"},"data-analysis":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 4v16M13 16l3-5 3 3\"/></g></svg>"},"security":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM9 12l2 2 4-5\"/></g></svg>"},"design":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 4h16v16H4zM4 9h16M9 9v11M13 13h4v4h-4z\"/></g></svg>"},"marketing":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 10h5l12-6v16l-12-6H3zM6 14l2 6h4l-2-5M22 9v6\"/></g></svg>"},"documents":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M6 3h9l4 4v14H6zM15 3v5h4M9 12h7M9 16h7\"/></g></svg>"},"game-development":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M7 7h10a4 4 0 0 1 4 3l1 7c0 4-4 3-7-1H9c-3 4-7 5-7 1l1-7a4 4 0 0 1 4-3zM7 10v5m-2-2.5h4M16 12h.1m3 2h.1\"/></g></svg>"},"support":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 12a8 8 0 0 1 16 0v5a4 4 0 0 1-4 4h-3M4 11H2v6h4v-6zM20 11h2v6h-4v-6z\"/></g></svg>"},"audio":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M3 12h2m2-6v12m3-15v18m4-15v12m3-8v4m4-2h1\"/></g></svg>"},"education":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"m2 9 10-5 10 5-10 5-10-5zM6 11v6c3 3 9 3 12 0v-6M22 9v8\"/></g></svg>"},"e-commerce":{"dashboard":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></svg>","handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>","assignments":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M8 3h8v4H8zM8 5H5v16h14V5h-3M8 12h8M8 16h8\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M4 4h11v16H4zM7 8h5M7 12h5M16 13a4 4 0 1 0 0 8 4 4 0 0 0 0-8zm3 7 3 3\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\" focusable=\"false\"><g transform=\"scale(.64)\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></g><g transform=\"translate(14 14) scale(.38)\" stroke-width=\"2.3\"><path d=\"M4 8h16l1 13H3L4 8zM8 8V6a4 4 0 0 1 8 0v2M8 12h.01M16 12h.01\"/></g></svg>"}};const createCreatorRefreshPoll=function createCreatorRefreshPoll({snapshot,read,apply,settled=()=>{},now=()=>Date.now(),schedule=(fn,ms)=>setTimeout(fn,ms),cancel=id=>clearTimeout(id)}){
 const interval=60000,deadline=15000;
 let seen=null,serial=0,nextAt=0,globalNextAt=0,flight=null,resumePending=false;
 function current(){
  let s;try{s=snapshot()}catch{s=null}
  const key=typeof s?.key==='string'&&s.key?s.key:null;
  if(key!==seen){seen=key;serial++;nextAt=key===null?0:now()+(resumePending?0:interval);if(key!==null)resumePending=false}
  return key===null?null:s
 }
 function due(){return current()&&!flight?Math.max(nextAt,globalNextAt):null}
 function pause(resume=false){seen=null;serial++;nextAt=0;resumePending=resume===true;flight?.controller?.abort()}
 async function tick(){
  const s=current();if(!s||flight||now()<Math.max(nextAt,globalNextAt))return false;
  const epoch=serial,token={controller:typeof AbortController==='function'?new AbortController():null};flight=token;
  // Deadline is only a single in-flight GET abort timer, not a polling lane.
  let timeout;
  try{
   const timed=new Promise((_,reject)=>{timeout=schedule(()=>{token.controller?.abort();reject(Error('Creator refresh timed out.'))},deadline)});
   let result=null;
   try{result=await Promise.race([Promise.resolve().then(()=>read(token.controller?.signal)),timed])}catch{}
   if(flight===token&&epoch===serial&&current()?.key===s.key&&serial===epoch){try{apply(result,s.scope)}catch{}}
  }finally{
   if(timeout!==undefined)cancel(timeout);
   if(flight===token){flight=null;globalNextAt=now()+interval;nextAt=Math.max(nextAt,globalNextAt)}
   settled()
  }
  return true
 }
 return {due,tick,pause}
};const createCreatorBadges=function createCreatorBadges(){
 const failed=new Set(),resident=new Map(),limit=64,slug=/^[a-z0-9][a-z0-9-]{0,63}$/,username=/^[A-Za-z0-9][A-Za-z0-9._-]{2,31}$/,avatar=/^\/api\/run-creator\/([a-z0-9][a-z0-9-]{0,63})\/([A-Za-z0-9][A-Za-z0-9_-]{0,99})\/([a-f0-9]{32})\/avatar\?v=([1-9][0-9]{0,15})$/;
 const knownKinds=new Set(['portal','console_master','console_drive']);
 const empty=state=>({state,label:state==='unknown'?'Unknown':'Creator not verified',avatar:null});
 function view(record,{pipeline,run,allowed=true}={}){
  if(!allowed)return empty('unknown');
  // Video v6 has no authenticated creation receipt. Its authoritative legacy
  // snapshots may omit the field; never derive it from Git commits or agents.
  if(!record||typeof record!=='object'||!Object.hasOwn(record,'creator'))return empty(pipeline==='video'?'unknown':'unverified');
  const c=record.creator;if(c===null)return empty('unknown');
  if(!c||typeof c!=='object'||Array.isArray(c)||!knownKinds.has(c.kind))return empty('unverified');
  if(c.kind!=='portal')return c.username===null&&c.avatar_url===null?empty('unknown'):empty('unverified');
  if(c.username!==null&&(typeof c.username!=='string'||!username.test(c.username)))return empty('unverified');
  if(c.username===null&&c.avatar_url===null)return empty('unknown');
  if(!Number.isSafeInteger(c.profile_revision)||c.profile_revision<=0)return empty('unverified');
  const state=c.username===null?'unknown':'verified',label=c.username===null?'Unknown':c.username;
  if(c.avatar_url===null)return {state,label,avatar:null};
  const validRun=pipeline==='video'?/^[A-Za-z0-9][A-Za-z0-9_-]{0,99}$/.test(run||'')&&!String(run).startsWith('draft-'):slug.test(run||'');
  if(typeof c.avatar_url!=='string'||!slug.test(pipeline||'')||!validRun||['__proto__','constructor','prototype'].includes(pipeline)||['__proto__','constructor','prototype'].includes(run))return empty('unverified');
  const m=avatar.exec(c.avatar_url);if(!m||m[1]!==pipeline||m[2]!==run||!Number.isSafeInteger(Number(m[4])))return empty('unverified');
  return {state,label,avatar:c.avatar_url};
 }
 function badge(make,record,scope){
  const primary=view(record,scope),alternate=scope?.fallback?view(scope.fallback,scope):null;
  // The native workspace may not include a creator profile; only use a
  // separately verified current run record, never a raw lifecycle account label.
  const v=primary.state==='unknown'&&!primary.avatar&&alternate&&(alternate.state==='verified'||alternate.avatar)?alternate:primary,node=make('span',undefined,'creator-badge'),portrait=make('span',undefined,'creator-avatar');node.dataset.creatorState=v.state;if(typeof scope?.pipeline==='string'&&typeof scope?.run==='string'&&typeof scope?.slot==='string'){node.dataset.creatorPipeline=scope.pipeline;node.dataset.creatorRun=scope.run;node.dataset.creatorSlot=scope.slot}portrait.setAttribute('aria-hidden','true');
  if(v.avatar&&!failed.has(v.avatar)){const image=make('img',undefined,'creator-avatar-image');image.dataset.creatorSrc=v.avatar;image.dataset.creatorSlot=typeof scope?.slot==='string'?scope.slot:'badge';image.setAttribute('alt','');image.setAttribute('aria-hidden','true');image.setAttribute('loading','lazy');image.setAttribute('decoding','async');image.setAttribute('referrerpolicy','no-referrer');image.setAttribute('width','24');image.setAttribute('height','24');portrait.append(image)}
  node.append(portrait,make('span',v.state==='unverified'?'Creator not verified':'Created by '+v.label,'creator-name'));return node;
 }
 function error(event){const image=event?.target;if(!image?.classList?.contains('creator-avatar-image'))return;const src=image.getAttribute('src');if(image.isConnected!==false&&typeof src==='string'&&avatar.test(src)){if(failed.size>=limit)failed.delete(failed.values().next().value);failed.add(src)}image.hidden=true;image.removeAttribute('src')}
 // Hydrate only the emitted authorized badges. Reattach successful same-slot
 // image nodes after a safe same-scope repaint instead of defeating the private
 // avatar's no-store policy with a fresh download on every freshness update.
 function retire(image){image.hidden=true;image.removeAttribute('src')}
 function hydrate(root){
  if(!root?.querySelectorAll)return;const seen=new Set();
  for(const image of root.querySelectorAll('.creator-avatar-image[data-creator-src]')){
   const src=image.dataset.creatorSrc,slot=image.dataset.creatorSlot||'badge',key=slot+'|'+src;
   if(typeof src!=='string'||!avatar.test(src)||failed.has(src)){retire(image);continue}seen.add(key);
   const old=resident.get(key);if(old&&old!==image){image.replaceWith(old);continue}
   const closed=image.closest?.('details:not([open])');if((closed&&!image.closest?.('summary'))||image.closest?.('[hidden]'))continue;
   if(image.getAttribute('src')!==src)image.setAttribute('src',src);
   if(!old&&resident.size<limit)resident.set(key,image);
  }
  for(const [key,image] of resident)if(!seen.has(key)){retire(image);resident.delete(key)}
 }
 function replaceVisible(root,make,resolve,allowed){
  if(!root?.querySelectorAll)return;
  for(const node of root.querySelectorAll('.creator-badge[data-creator-pipeline][data-creator-run][data-creator-slot]')){
   const {creatorPipeline:pipeline,creatorRun:run,creatorSlot:slot}=node.dataset,record=resolve({pipeline,run,slot});
   if(record===null)continue;
   node.replaceWith(badge(make,record,{pipeline,run,allowed,slot}));
  }
  hydrate(root);
 }
 return {view,badge,error,hydrate,replaceVisible,clear(){for(const image of resident.values())retire(image);resident.clear();failed.clear()}};
};const creatorBadges=createCreatorBadges();const renderActivityRow=function renderActivityRow(make,{tag='div',rowClass='step-row',id,label,index,agent,icon,state,detail}){
 const key=typeof id==='string'&&id?id:'',name=typeof label==='string'&&label?label:key||'Unknown step';
 const prefix=/^(\d{2,})-/.exec(key)?.[1],number=prefix||(Number.isInteger(index)&&index>=0?String(index+1).padStart(2,'0'):'');
 const title=(number?number+' ':'')+(prefix&&name===key?key.slice(prefix.length+1):name);
 const actual=typeof state==='string'?state:'other';
 const kind=['done','completed','approved'].includes(actual)?'done':['claimed','running'].includes(actual)?'active':['blocked','failed'].includes(actual)?'blocked':'other';
 const statuses={done:'Completed',completed:'Completed',approved:'Approved',claimed:'Claimed',running:'Running',blocked:'Blocked',failed:'Failed',pending:'Pending',ready:'Ready',paused:'Paused',skipped:'Skipped',cancelled:'Cancelled'};const status=Object.hasOwn(statuses,actual)?statuses[actual]:'Unavailable';
 const row=make(tag,undefined,rowClass+' assignment-layout-row activity-layout-row');row.dataset.state=actual;row.dataset.assignmentState=actual;row.dataset.activityStep=key;
 const identity=make('div',undefined,'assignment-layout-agent'),mark=make('span',undefined,'assignment-mark');mark.setAttribute('aria-hidden','true');
 if(icon)mark.append(icon);else mark.textContent='—';identity.append(mark,make('strong',typeof agent==='string'&&agent?agent:'Unavailable','assignment-agent'));
 const task=make('div',undefined,'assignment-layout-task'),heading=make('div',undefined,'activity-step-heading'),dot=make('span',undefined,'activity-step-dot');dot.setAttribute('aria-hidden','true');heading.append(dot,make('strong',title,'activity-step-title'));
 const chip=make('span',status,'status-label chip activity-status');chip.dataset.state=actual;chip.dataset.kind=kind;task.append(heading,chip);
 if(typeof detail==='string'&&detail)task.append(make('p',detail,'meta activity-deliverable'));row.append(identity,task);return row;
};const universalPortal=function universalPortal(ctx){
 const navigation=ctx.navigation,labels=ctx.pipelineLabels,icons=ctx.pipelineIcons;
 const videoIcons={"handoffs":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3 7h17m-4-4 4 4-4 4M21 17H4m4-4-4 4 4 4\"/></svg>","recovery":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3 11a9 9 0 1 1 3 7M3 4v7h7M12 8v4l3 2\"/></svg>","quality":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M12 3 4 6v6c0 5 8 9 8 9s8-4 8-9V6zM8 12l3 3 5-6\"/></svg>","review":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><rect x=\"3\" y=\"4\" width=\"18\" height=\"16\" rx=\"2\"/><path d=\"m10 8 5 4-5 4z\"/></svg>","analytics":"<svg viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\"><path d=\"M3 4v16h18M7 16v-4m5 4V8m5 8V5\"/></svg>"};
 const names=Object.entries(labels);
 const videoTabs=[{id:'handoffs',label:'Handoffs'},{id:'recovery',label:'Recovery'},{id:'quality',label:'Visual Quality'},{id:'analytics',label:'Video analytics'}];
 const viewTitle=(id,tab)=>(id==='video'?videoTabs:navigation[id]||[]).find(x=>x.id===tab)?.label||'Pipeline';
 const projectionViews=['handoffs','recovery','quality','review','analytics'];

 const {make,request,role,identity,active,open,paint,authLost}=ctx;
 const el=(tag,text,cls)=>make(tag,text,cls),button=(text,fn,disabled=false)=>{const b=el('button',text,'btn');b.type='button';b.disabled=disabled;b.onclick=fn;return b};
 const agents=['ChatGPT','Claude','Gemini','Muse'];
 const canonicalAgent=a=>a==='Muse/Subhajit'?'Muse':a;
 const labelAgent=a=>canonicalAgent(a)||'Unassigned';
 const agentIcons={Gemini:'gemini',ChatGPT:'chatgpt',Claude:'claude',Muse:'muse'};
 function markAgent(a){const id=canonicalAgent(a);if(!Object.hasOwn(agentIcons,id))return null;const key=agentIcons[id];const img=el('img',undefined,'pipeline-agent-icon');img.setAttribute('src','/agent-icons/'+key+'.png');img.setAttribute('alt','');img.setAttribute('aria-hidden','true');return img}
 function shownEvent(event){return JSON.stringify(event,(k,v)=>['agent','agent_id','canonical_agent','planned_agent'].includes(k)?canonicalAgent(v):v)}
 function agentLine(panel,label,agent,value){const card=el('article',undefined,'run universal-record'),caption=el('strong',String(label),'pipeline-agent-caption'),detail=el('p',String(value),'meta pipeline-agent-caption'),mark=markAgent(agent);if(mark)detail.append(mark);card.append(caption,detail);panel.append(card);return card}
 let selected='',section='dashboard',run='',catalog=[],runs=[],detail=null,detailCreator={},listHead='',detailHead='',creatorPauseEpoch=0,creatorPauseCandidates=new Set(),loaded=false,busy=false,error='',actor='',generation=0,choices=new Map(),projection=null,report=null,videoRun='';
 const full=()=>role()==='full',authorized=()=>['full','read_only'].includes(role());
 const guard=()=>active()&&authorized()&&identity()===actor;
 function reset(clearSelection=true){generation++;catalog=[];runs=[];listHead='';creatorPauseCandidates.clear();creatorPauseEpoch++;detail=null;detailCreator={};detailHead='';loaded=false;busy=false;error='';run='';choices.clear();actor='';projection=null;report=null;videoRun='';if(clearSelection){selected='';section='dashboard'}}
 function select(id,tab){if(id==='video'&&tab==='review')tab='quality';if(!authorized()||!(id==='video'||names.some(x=>x[0]===id)))return;const allowedTabs=id==='video'?videoTabs:navigation[id]||[];if(!(id==='video'&&tab==='runs')&&!allowedTabs.some(x=>x.id===tab))return;if(actor!==identity()){reset(false);actor=identity()}const changed=id!==selected||tab!==section;if(changed){generation++;projection=null;report=null;busy=false;if(id!==selected){selected=id;run='';detail=null;detailCreator={};detailHead='';choices.clear();videoRun=''}}section=tab;error='';if(id==='video'&&tab==='runs'){ctx.openVideo?.('runs');return}open(viewTitle(id,tab),changed);if(id==='video')return;if(!loaded)refresh();else if(run)refreshRun()}
 function makeNav(host,id,tabs){for(const {id:tab,label:title} of tabs){const b=el('button',undefined,'nav-item pipeline-nav-item');b.type='button';b.dataset.pipelineTab=tab;b.dataset.pipelineLabel=title;b.setAttribute('aria-label',title);const icon=el('span',undefined,'pipeline-nav-icon');icon.setAttribute('aria-hidden','true');icon.innerHTML=(id==='video'?videoIcons[tab]:icons?.[id]?.[tab])||'';b.append(icon,el('span',title,'pipeline-nav-label'));b.onclick=()=>select(id,tab);host.append(b)}}
 function pickWorkflow(id){select(id,id==='video'?'runs':'dashboard');if(!authorized())return;const folder=id==='video'?document.getElementById('video-pipeline-folder'):document.getElementById('universal-folders')?.children[0];if(folder)folder.open=true}
 function setVideo(){if(!authorized())return;if(actor!==identity()){reset(false);actor=identity()}if(selected!=='video'){generation++;busy=false;selected='video';detail=null;detailCreator={};detailHead='';choices.clear();projection=null;report=null;run='';videoRun=''}}
 function syncNav(q){
  const host=document.getElementById('universal-folders'),video=document.getElementById('video-pipeline-extra'),videoFolder=document.getElementById('video-pipeline-folder'),label=document.getElementById('workflow-nav-label'),picker=document.getElementById('workflow-select-toggle'),panel=document.getElementById('workflow-select-panel'),options=document.getElementById('workflow-select-options');
  if(!host)return 0;
  const allowed=authorized();
  if(picker)picker.hidden=!allowed;
  if(!allowed){reset(!ctx.refreshing?.());host.hidden=true;host.replaceChildren();if(videoFolder)videoFolder.hidden=true;if(video)video.hidden=true;if(label)label.hidden=true;if(panel)panel.hidden=true;if(picker)picker.setAttribute('aria-expanded','false');return 0}
  if(actor&&actor!==identity())reset(false);if(selected&&!actor)actor=identity();
  if(options&&!options.children.length){for(const [id,title] of [['video','Video'],...names]){const b=el('button',title,'workflow-option');b.type='button';b.dataset.workflow=id;b.onclick=()=>{pickWorkflow(id);picker?.focus?.()};options.append(b)}}
  if(options){for(const b of options.children)b.setAttribute('aria-pressed',String(b.dataset.workflow===selected))}
  const showingVideo=selected==='video',showingOther=!!selected&&!showingVideo;
  if(label)label.hidden=!selected;
  if(videoFolder)videoFolder.hidden=!showingVideo;
  if(video){video.hidden=!showingVideo;if(showingVideo&&!video.children.length)makeNav(video,'video',videoTabs)}
  host.hidden=!showingOther;
  if(!showingOther)host.replaceChildren();
  if(showingOther&&host.children[0]?.dataset.pipeline!==selected){const d=el('details',undefined,'pipeline-folder');d.dataset.pipeline=selected;d.open=true;d.append(el('summary',labels[selected]));makeNav(d,selected,navigation[selected]);host.replaceChildren(d)}
  const update=(folder,id,title)=>{const match=title.toLowerCase().includes(q);let n=0;for(const b of Array.from(folder.children).filter(b=>b.dataset.pipelineTab)){b.hidden=!!q&&!match&&!String(b.dataset.pipelineLabel).toLowerCase().includes(q);if(!b.hidden)n++;const on=active()&&selected===id&&section===b.dataset.pipelineTab;b.classList.toggle('active',on);if(on)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current')}return n};
  if(showingOther){const folder=host.children[0],n=update(folder,selected,labels[selected]);folder.hidden=n===0;return n}
  return showingVideo&&video?update(video,'video','Video'):0;
 }
 async function readProjection(g){if(!projectionViews.includes(section))return;const requested=section;projection=null;const {r,j}=await request('/api/pipelines/'+encodeURIComponent(selected)+'/'+encodeURIComponent(run)+'/'+requested);if(g!==generation||!guard())return;if(r.status===401){authLost();return}if(!r.ok||j?.pipeline!==selected||j?.run!==run||j?.view!==requested||j?.revision!==detail?.revision||!j.data||typeof j.data!=='object')throw Error('Verified data unavailable. Refresh before retrying.');projection=j.data}
 async function readReport(step){if(!guard()||busy||!detail)return;const g=++generation;busy=true;error='';report=null;paint();try{const {r,j}=await request('/api/pipelines/'+encodeURIComponent(selected)+'/'+encodeURIComponent(run)+'/reports/'+encodeURIComponent(step));if(g!==generation||!guard())return;if(r.status===401){authLost();return}if(!r.ok||j?.pipeline!==selected||j?.run!==run||j?.step!==step||j?.revision!==detail.revision||typeof j.report!=='string'||j.sha256!==detail.steps[step]?.report_sha256)throw Error('Verified report unavailable.');report=j}catch(e){if(g===generation&&guard())error=e.message}finally{if(g===generation&&guard()){busy=false;paint()}}}
 async function refresh(){if(!guard()||busy||selected==='video')return;const g=++generation;busy=true;error='';paint();try{const {r,j}=await request('/api/pipelines');if(g!==generation||!guard())return;if(r.status===401){authLost();return}if(!r.ok)throw Error(j?.error||'Pipeline catalog unavailable.');const c=Array.isArray(j?.catalog)?j.catalog:j?.catalog?.pipelines??j?.pipelines;const rr=j?.runs;if(!Array.isArray(c)||!Array.isArray(rr))throw Error('Invalid pipeline response.');catalog=c;runs=rr;listHead=validCreatorHead(j.source_head)?j.source_head:'';creatorPauseCandidates.clear();creatorPauseEpoch++;loaded=true;if(run&&!runs.some(x=>x.pipeline===selected&&x.run===run)){run='';detail=null;detailCreator={};detailHead='';choices.clear()}if(run){await readDetail(g);if(g===generation&&guard())await readProjection(g)}}catch(e){if(g===generation&&guard()){runs=runs.map(({creator,...r})=>r);listHead=detailHead='';creatorPauseCandidates.clear();creatorPauseEpoch++;detailCreator={};error=e.message||'Refresh failed.'}}finally{if(g===generation&&guard()){busy=false;paint()}}}
 async function refreshRun(){if(!guard()||busy||!run)return;const g=++generation;busy=true;error='';projection=null;report=null;paint();try{await readDetail(g);if(g===generation&&guard())await readProjection(g)}catch(e){if(g===generation&&guard()){detailCreator={};detailHead='';error=e.message||'Run unavailable.'}}finally{if(g===generation&&guard()){busy=false;paint()}}}
 async function readDetail(g){const {r,j}=await request('/api/pipelines/'+encodeURIComponent(selected)+'/'+encodeURIComponent(run));if(g!==generation||!guard())return;if(r.status===401){authLost();return}if(!r.ok)throw Error(j?.error||'Run unavailable.');const s=j?.state??j?.run??j;if(!s||typeof s!=='object'||s.pipeline!==selected||s.run!==run||!Number.isInteger(s.revision)||!s.steps)throw Error('Invalid run response.');detail=s;detailHead=validCreatorHead(j.source_head)?j.source_head:'';detailCreator=Object.hasOwn(j,"creator")?{creator:j.creator}:{};for(const [step,agent] of choices){if(s.steps[step]?.state!=='pending'||canonicalAgent(s.steps[step]?.agent)===agent)choices.delete(step)}}
 async function choose(id){if(!id||busy||!guard())return;run=id;detail=null;detailCreator={};detailHead='';projection=null;report=null;choices.clear();const g=++generation;busy=true;error='';paint();try{await readDetail(g);if(g===generation&&guard())await readProjection(g)}catch(e){if(g===generation&&guard())error=e.message}finally{if(g===generation&&guard()){busy=false;paint()}}}
 async function mutate(path,body,keepChoices=false){if(!guard()||busy||!full()||['create','delete'].includes(body?.action))return;const g=++generation;busy=true;error='';paint();try{const {r,j}=await request(path,{...body,confirmed:true});if(g!==generation||!guard())return;if(r.status===401){authLost();return}if(!r.ok)throw Error(j?.error||'Commit failed. Refresh before retrying.');const s=j?.state??j?.run??j;if(!s||s.pipeline!==selected||!Number.isInteger(s.revision)||!s.steps)throw Error('Commit unconfirmed. Refresh before retrying.');detail=s;detailHead=validCreatorHead(j.source_head)?j.source_head:'';detailCreator=Object.hasOwn(j,"creator")?{creator:j.creator}:{};run=s.run;loaded=false;if(!keepChoices)choices.clear();busy=false;await refresh()}catch(e){if(g===generation&&guard()){error=e.message||'Request unconfirmed. Refresh before retrying.';detail=null}}finally{if(g===generation&&guard()){busy=false;paint()}}}
 function field(label,type='text'){const wrap=el('label',undefined,'field'),title=el('span',label),input=el(type==='textarea'?'textarea':'input');if(type!=='textarea')input.type=type;wrap.append(title,input);return {wrap,input}}
 function publicSafe(){const label=el('label',undefined,'notice universal-confirm'),input=el('input');input.type='checkbox';label.append(input,el('span','Public GitHub repository. I confirm this content is public-safe and contains no credentials, personal data, private metrics or restricted material.'));return {label,input}}

 function appendStageActions(row,s,st,endpoint){
  const revision=detail.revision,owner=actor,domain=selected,runId=run,epoch=generation;
  const ownsAction=()=>guard()&&full()&&!busy&&section==='dashboard'&&actor===owner&&selected===domain&&run===runId&&generation===epoch&&detail?.revision===revision;
  const ready=(s.dependsOn||[]).every(x=>detail.steps[x]?.state==='done'),actions=el('div',undefined,'universal-stage-actions');
  const submit=(text,fn)=>{const b=button(text,fn);b.className='btn universal-primary';return b};
  if(full()&&!busy&&st.state==='pending'&&ready&&st.agent&&s.approvalRequired&&!detail.approvals?.[s.id]){
   const f=field('Owner approval (exact text)'),safe=publicSafe();
   actions.append(f.wrap,safe.label,submit('Approve',()=>{if(!ownsAction())return;if(!safe.input.checked){error='Confirm approval is public-safe.';paint();return}if(f.input.value.trim())mutate(endpoint,{action:'approve',public_safe:true,step:s.id,quote:f.input.value.trim(),expected_revision:revision})}))
  }
  if(full()&&!busy&&st.state==='pending'&&st.agent&&ready&&(!s.approvalRequired||detail.approvals?.[s.id]))actions.append(submit('Record claim',()=>{if(ownsAction())mutate(endpoint,{action:'claim',step:s.id,agent:canonicalAgent(st.agent),expected_revision:revision})}));
  if(full()&&!busy&&st.state==='claimed'&&st.agent){
   const report=field('Task report','textarea'),safe=publicSafe();
   actions.append(report.wrap,safe.label,submit('Complete with report',()=>{if(!ownsAction())return;if(!safe.input.checked){error='Confirm report is public-safe.';paint();return}if(report.input.value.trim())mutate(endpoint,{action:'complete',public_safe:true,step:s.id,agent:canonicalAgent(st.agent),report:report.input.value.trim(),expected_revision:revision})}))
  }
  if(st.report_sha256)actions.append(el('p','Report SHA-256: '+st.report_sha256,'meta universal-digest'));
  if(actions.children.length)row.append(actions)
 }
 function universalMetric(label,value,hint){
  const c=el('div',undefined,'stat universal-metric');c.append(el('span',label,'metric-label'),el('strong',String(value),'metric-value'));if(hint)c.append(el('small',hint,'meta'));return c
 }
 function render(area){
  if(selected==='video'){renderVideo(area);return}
  const def=catalog.find(x=>x.id===selected);
  if(!authorized()||actor!==identity())return;
  const panel=el('section',undefined,'data-panel universal-panel'),bar=el('div',undefined,'panel-bar universal-panel-bar'),title=el('h2',undefined,'universal-panel-title'),glyph=el('span',undefined,'pipeline-nav-icon');
  glyph.setAttribute('aria-hidden','true');glyph.innerHTML=icons?.[selected]?.[section]||'';title.append(glyph,el('span',viewTitle(selected,section)));bar.append(title);
  const controls=el('div',undefined,'universal-toolbar');
  if(busy){const status=el('span','Syncing…','meta universal-sync');status.setAttribute('role','status');controls.append(status)}
  // The actual Portal owns a header refresh that calls this same operation.
  // Keep a local action only for hosts without that global control.
  if(!ctx.hasGlobalRefresh)controls.append(button('Refresh',()=>{ctx.refreshLifecycle?.();return refresh()},busy));
  if(controls.children.length)bar.append(controls);panel.append(bar);
  const body=el('div',undefined,'panel-body universal-body');panel.append(body);area.append(panel);
  if(error){const notice=el('p',error,'notice universal-error');notice.setAttribute('role','status');body.append(notice)}
  if(!def){body.append(el('p',loaded?'Definition unavailable.':'Framework data not loaded.','empty universal-empty'));return}
  if(def.description)body.append(el('p',def.description,'meta universal-description'));
  const relevant=runs.filter(x=>x.pipeline===selected),group=el('section',undefined,'universal-run-group'),heading=el('div',undefined,'universal-section-heading'),list=el('div',undefined,'run-list universal-run-list');
  heading.append(el('h3','Shared runs'),el('span',String(relevant.length),'universal-count'));group.append(heading);
  for(const r of relevant){
   const id=r.run;if(typeof id!=='string')continue;
   const row=el('div',undefined,'creator-run-choice universal-run-choice');
   row.dataset.selected=String(run===id);const pick=button(id,()=>choose(id),busy);pick.setAttribute('aria-pressed',String(run===id));
   row.append(pick,ctx.creatorBadge(r,selected,id,'portal-universal-list'));list.append(row)
  }
  if(relevant.length)group.append(list);else group.append(el('p','No recorded runs.','empty universal-empty'));
  body.append(group);
  if(section==='dashboard'){
   const metrics=el('div',undefined,'summary-grid universal-metrics'),count=Object.values(detail?.steps||{});
   const actual={runs:relevant.length,completed:detail?count.filter(s=>s.state==='done').length:'—',approvals:detail?Object.keys(detail.approvals||{}).length:'—'};
   const meaning={runs:'Recorded runs',completed:'Completed stages in selected run',approvals:'Approvals in selected run'};
   for(const m of def.metrics||[{key:'runs',label:'Runs'},{key:'completed',label:'Completed'},{key:'approvals',label:'Approvals'}])if(m.key in actual)metrics.append(universalMetric(m.label,actual[m.key],meaning[m.key]));
   if(metrics.children.length)body.append(metrics);
   const activity=el('section',undefined,'universal-stack');
   if(detail){
    const current=el('div',undefined,'universal-current');current.append(el('h3','Current run activity'),el('p',detail.run+' · Revision '+detail.revision,'meta'),ctx.creatorBadge(detailCreator,selected,detail.run,'portal-universal-current',detail.revision,detailHead));
    if(detail.objective)current.append(el('p',detail.objective,'meta'));activity.append(current)
   }else activity.append(el('h3','Workflow stages','universal-subheading'));
   const endpoint='/api/pipelines/'+encodeURIComponent(selected)+'/'+encodeURIComponent(run);
   for(const [i,s] of (detail?.definition?.stages||def.stages||[]).entries()){
    if(!detail){const row=el('article',undefined,'run universal-record');row.append(el('strong',s.label),el('span',s.role||'','meta'),el('p',s.deliverable,'meta'));activity.append(row);continue}
    const st=detail.steps?.[s.id]||{},row=ctx.activityRow({tag:'article',rowClass:'run',id:s.id,label:s.label,index:i,agent:Object.hasOwn(st,'agent')?labelAgent(st.agent):'Unavailable',icon:markAgent(st.agent),state:st.state,detail:s.deliverable});
    appendStageActions(row,s,st,endpoint);activity.append(row)
   }
   body.append(activity);const captured=generation,capturedRun=run,capturedRevision=detail?.revision;
   ctx.lifecycleControls?.(body,{pipeline:selected,definition:def,run:detail?.run,revision:capturedRevision,owns:()=>guard()&&full()&&!busy&&generation===captured&&run===capturedRun&&detail?.revision===capturedRevision});return
  }
  if(!detail){body.append(el('p','Select a run.','empty universal-empty'));return}
  const current=el('div',undefined,'universal-current'),stack=el('section',undefined,'universal-stack');
  current.append(el('h3',detail.run),el('p','Revision '+detail.revision,'meta'),ctx.creatorBadge(detailCreator,selected,detail.run,'portal-universal-current',detail.revision,detailHead));
  if(detail.objective)current.append(el('p',detail.objective,'meta'));body.append(current,stack);
  const stages=detail.definition?.stages||def.stages||[],endpoint='/api/pipelines/'+encodeURIComponent(selected)+'/'+encodeURIComponent(run);
  if(section==='assignments'){
   for(const s of stages){
    const st=detail.steps[s.id]||{},row=el('div',undefined,'assignment-row assignment-layout-row');
    row.dataset.assignmentState=st.state||'unknown';
    const identity=el('div',undefined,'assignment-layout-agent'),task=el('div',undefined,'assignment-layout-task'),controls=el('div',undefined,'assignment-layout-controls');
    task.append(el('strong',s.label),el('span',s.role||'','meta'));
    const choice=el('select');choice.setAttribute('aria-label',s.label+' assigned agent');
    for(const a of ['',...agents]){const op=el('option',a||'Unassigned');op.value=a;choice.append(op)}
    choice.value=choices.has(s.id)?choices.get(s.id)||'':canonicalAgent(st.agent)||'';choice.disabled=!full()||busy||st.state!=='pending';
    const markSlot=el('span',undefined,'pipeline-agent-slot'),firstMark=markAgent(choice.value);if(firstMark)markSlot.append(firstMark);
    const agentText=el('span',labelAgent(choice.value),'assignment-agent');identity.append(markSlot,agentText);
    row.append(identity,task,el('span',st.state||'unknown','assignment-layout-state'));
    choice.onchange=()=>{const val=choice.value||null,nextMark=markAgent(val);markSlot.replaceChildren(...(nextMark?[nextMark]:[]));agentText.textContent=labelAgent(val);if(val===(canonicalAgent(st.agent)||null))choices.delete(s.id);else choices.set(s.id,val);commit.disabled=!choices.size||!full()||busy;discard.disabled=!choices.size||busy};
    controls.append(choice);row.append(controls);stack.append(row)
   }
   const actionBar=el('div',undefined,'universal-actions'),commit=button('Commit assignments',()=>mutate(endpoint,{action:'assign',expected_revision:detail.revision,changes:Array.from(choices,([step,agent])=>({step,agent}))}),!full()||busy||!choices.size),discard=button('Discard changes',()=>{choices.clear();paint()},busy||!choices.size);
   commit.className='btn universal-primary';actionBar.append(commit,discard);body.append(actionBar);return
  }
  if(projectionViews.includes(section))renderProjection(stack,stages,endpoint)
 }
 function line(panel,label,value){const item=el('article',undefined,'run universal-record');item.append(el('strong',String(label)),el('p',String(value),'meta'));panel.append(item);return item}
 function renderProjection(panel,stages,endpoint){if(!projection){panel.append(el('p',busy?'Loading verified data…':'Verified data unavailable. Refresh.','empty'));return}const d=projection,stage=id=>stages.find(x=>x.id===id)?.label||id;
  const reportRows=()=>{for(const row of d.reports||[]){const card=line(panel,stage(row.step),'Verified SHA-256: '+row.sha256);card.append(button('View verified report',()=>readReport(row.step),busy))}if(!(d.reports||[]).length)panel.append(el('p','No verified reports yet.','empty'));if(report){const pre=el('pre',report.report,'notice');pre.style.whiteSpace='pre-wrap';pre.className='notice universal-report';panel.append(pre)}};
  if(section==='handoffs'){for(const edge of d.edges||[])line(panel,stage(edge.from)+' → '+stage(edge.to),edge.ready?'Upstream complete':'Awaiting upstream');panel.append(el('p','Ready stages: '+(d.ready||[]).map(stage).join(', '),'meta'));if(!(d.edges||[]).length)line(panel,'No dependencies','No recorded dependencies.');for(const event of d.events||[])line(panel,'Revision '+event.revision+' · '+event.action,shownEvent(event))}
  if(section==='recovery'){for(const item of d.blocked||[])line(panel,stage(item.step),item.reason+' · '+(item.dependencies||[]).map(stage).join(', '));for(const item of d.releasable||[]){const card=agentLine(panel,stage(item.step),item.agent,labelAgent(item.agent)+' · Claimed');if(full()) {const ack=el('label',undefined,'notice universal-confirm'),check=el('input');check.type='checkbox';ack.append(check,el('span','Return to pending and revoke prior approval.'));card.append(ack,button('Release claim',()=>{if(check.checked)mutate(endpoint,{action:'release',step:item.step,agent:canonicalAgent(item.agent),expected_revision:detail.revision})},busy))}}if(!(d.blocked||[]).length&&!(d.releasable||[]).length)line(panel,'No recovery needed','No blocked or releasable stages.')}
  if(section==='quality'||section==='review'){for(const gate of d.gates||[])line(panel,stage(gate.step),gate.required?(gate.approved?'Approved at revision '+gate.approval_revision:'Approval pending'):'No approval required');if(section==='quality'){for(const criterion of d.criteria||[])line(panel,stage(criterion.step)+' · '+criterion.role,criterion.deliverable);panel.append(el('p','Approval and report integrity do not establish quality.','meta'));reportRows()}else{for(const event of d.events||[])line(panel,'Revision '+event.revision+' · '+event.action,shownEvent(event));if(!(d.events||[]).length)line(panel,'No review events','No recorded events.');for(const [id,step] of Object.entries(detail.steps))if(step.report_sha256){const card=line(panel,stage(id),'Verified SHA-256: '+step.report_sha256);card.append(button('View verified report',()=>readReport(id),busy))}if(report){const pre=el('pre',report.report,'notice');pre.style.whiteSpace='pre-wrap';pre.className='notice universal-report';panel.append(pre)}}}
  if(section==='analytics'){const metrics=el('div',undefined,'summary-grid universal-metrics universal-analytics');for(const k of ['total','pending','claimed','done','assigned','approved','revision'])metrics.append(universalMetric(k[0].toUpperCase()+k.slice(1),d[k]??'—'));for(const [k,v] of Object.entries(d.events||{}))metrics.append(universalMetric(k+' events',v));panel.append(metrics)}
 }
 function renderVideo(area){
  if(!authorized()||actor!==identity())return;
  const panel=el('section',undefined,'data-panel universal-panel video-supplement'),bar=el('div',undefined,'panel-bar universal-panel-bar'),title=el('h2',undefined,'universal-panel-title'),glyph=el('span',undefined,'pipeline-nav-icon'),body=el('div',undefined,'panel-body universal-body');
  glyph.setAttribute('aria-hidden','true');glyph.innerHTML=videoIcons[section]||'';title.append(glyph,el('span',viewTitle('video',section)));bar.append(title);panel.append(bar,body);area.append(panel);
  const list=(ctx.videoRuns?.()||[]).filter(item=>typeof item?.name==='string'&&item.name),r=list.find(x=>x.name===videoRun)||list[0];
  if(!r){if(section==='quality')ctx.visualQuality?.(body,null);body.append(el('p','No recorded video runs.','empty universal-empty'));return}
  // Render a single verified creator for the currently displayed run. Options
  // intentionally show only run names; no repeated badge or duplicate avatar.
  const picker=el('details',undefined,'video-run-selector'),summary=el('summary',undefined,'video-run-selector-label'),name=el('span',r.name,'video-run-selector-name'),options=el('div',undefined,'video-run-options');
  summary.append(el('span','Run','video-run-selector-caption'),name);picker.append(summary);
  options.setAttribute('role','group');options.setAttribute('aria-label','Video runs');
  for(const item of list){
   const pick=button(item.name,()=>{if(!guard()||selected!=='video')return;videoRun=item.name;paint();area.querySelector?.('.video-run-selector summary')?.focus?.({preventScroll:true})});
   pick.setAttribute('aria-pressed',String(item.name===r.name));options.append(pick)
  }
  if(list.length>1){picker.append(options);body.append(picker)}
  const current=el('div',undefined,'universal-current video-run-current');
  current.append(el('p',r.name+' · '+r.format+' · Revision '+(r.revision??'unavailable'),'meta video-run-meta'),ctx.creatorBadge(r,'video',r.name,'portal-video-current',r.revision));body.append(current);
  if(section==='quality')ctx.visualQuality?.(body,r);const stack=el('div',undefined,'universal-stack video-records');body.append(stack);
  const steps=(r.steps||[]).map(s=>{const review=ctx.finalReview?.(r,s.id,s.state);return review&&review.state!==s.state?{...s,state:review.state}:s}),v7=r.version===7&&r.format==='short'||r.version===8&&r.format==='video'&&['topic','reference'].includes(r.route)||r.version===9&&r.format==='clip',graph=v7?Object.fromEntries(steps.map(x=>[x.id,{role:ctx.finalReview?.(r,x.id,x.state)?.label||({'01-reference':'Reference / Intake','02-voiceover':'Voiceover','03-production':'Production & QA','04-upload':'Upload','01-research':'Research','02-storyboard':'Storyboard','03-voiceover':'Voiceover','04-assembly':'Assembly','05-render':'Render & QA','06-upload':'Upload','01-autoclip':'AutoClip','02-upload':'Upload'})[x.id]||x.id,deps:Array.isArray(x.deps)?x.deps:[]}])):{},stage=id=>graph[id]?.role||id;
  if(section==='handoffs'){
   const review=ctx.finalReview?.(r);if(review)stack.append(el('p',review.message,review.blocked?'notice':'meta'));
   const draft=ctx.draftHandoff?.(r);if(draft)stack.append(el('p',draft.message,draft.blocked?'notice':'meta'));
   let n=0;for(const st of steps){for(const dep of graph[st.id]?.deps||[]){const up=steps.find(x=>x.id===dep);if(up){
    n++;const record=el('article',undefined,'run universal-record video-handoff'),path=el('strong',undefined,'video-handoff-path'),arrow=el('span','→','video-handoff-arrow');
    arrow.setAttribute('aria-hidden','true');path.append(el('span',stage(dep)),arrow,el('span',stage(st.id)));
    const blocked=!!(draft?.blocked&&draft.pending.includes(st.id)&&up.state==='done'),status=el('p',blocked?draft.message:up.state==='done'?'Upstream complete':'Upstream '+up.state,'meta video-handoff-status');status.dataset.complete=String(up.state==='done'&&!blocked);record.append(path,status);stack.append(record)
   }}}if(!n)line(stack,'No handoffs','No recorded dependency edges.')
  }
  if(section==='recovery'){const review=ctx.finalReview?.(r);if(review?.blocked)stack.append(el('p',review.message,'notice'));const draft=ctx.draftHandoff?.(r);if(draft?.blocked)stack.append(el('p',draft.message,'notice'));const attention=steps.filter(st=>['blocked','failed','claimed'].includes(st.state));for(const st of attention)agentLine(stack,stage(st.id),st.agent,st.state+' · '+labelAgent(st.agent));if(!attention.length&&!draft?.blocked)line(stack,'No stages need recovery','No blocked, failed or claimed stages.')}
  if(section==='quality'){const ids=v7?steps.map(s=>s.id):[];for(const st of steps.filter(x=>ids.includes(x.id)))agentLine(stack,stage(st.id),st.agent,st.state+' · '+labelAgent(st.agent));const review=ctx.finalReview?.(r);if(review)stack.append(el('p',review.message,review.blocked?'notice':'meta'));stack.append(el('p','Stage status only. Private reports and approvals are unavailable here.','meta'))}
  if(section==='analytics'){const metrics=el('div',undefined,'summary-grid universal-metrics universal-analytics');metrics.append(universalMetric('Total',steps.length));for(const st of ['pending','claimed','done','blocked'])metrics.append(universalMetric(st[0].toUpperCase()+st.slice(1),steps.filter(x=>x.state===st).length));metrics.append(universalMetric('Assigned',steps.filter(x=>x.agent&&x.agent!=='Unassigned').length));stack.append(metrics)}
 }
 function framework(){return selected==='video'?'Video Framework':(labels[selected]?labels[selected]+' Framework':'')}
 function isVideo(){return selected==='video'}
 function visualQualityActive(){return selected==='video'&&section==='quality'&&active()}

 const validCreatorHead=h=>typeof h==='string'&&/^[a-f0-9]{40}$/.test(h);
 const linkedCreator=r=>r?.creator?.kind==='portal';
 function creatorRecords(data,head){
  if(!data||!validCreatorHead(head)||data.source_head!==head||!Array.isArray(data.runs)||data.runs.length>1000)return null;
  const records=new Map();
  for(const row of data.runs){
   if(!row||typeof row.pipeline!=='string'||typeof row.run!=='string')return null;
   const key=row.pipeline+'/'+row.run;if(records.has(key))return null;
   records.set(key,Object.hasOwn(row,'creator')?{creator:row.creator}:{});
  }
  return records;
 }

 function creatorRefreshScope(){
  if(!guard()||busy||selected==='video'||!validCreatorHead(listHead)||!runs.some(r=>r.pipeline===selected&&linkedCreator(r))&&!linkedCreator(detailCreator)&&!creatorPauseCandidates.has(selected))return null;
  return JSON.stringify([generation,actor,selected,section,run,listHead,detailHead,creatorPauseEpoch]);
 }
 function applyCreatorRefresh(data,capturedScope){
  if(!capturedScope||creatorRefreshScope()!==capturedScope)return false;
  const records=creatorRecords(data,listHead);
  if(records)creatorPauseCandidates.delete(selected);else creatorPauseCandidates.clear();
  runs=runs.map(r=>{if(records&&r.pipeline!==selected)return r;const {creator,...rest}=r;return {...rest,...(records?.get(r.pipeline+'/'+r.run)||{})}});
  detailCreator=detail&&detailHead===listHead&&records?records.get(selected+'/'+detail.run)||{}:{};
  ctx.updateCreatorBadges?.(({pipeline,run:requestedRun,slot})=>{
   if(pipeline!==selected)return null;
   if(slot==='portal-universal-list')return runs.find(r=>r.pipeline===pipeline&&r.run===requestedRun)||{};
   if(slot==='portal-universal-current'&&detail?.run===requestedRun)return detailCreator;
   return null;
  });
  return true;
 }
 function pauseCreatorRefresh(){
  if(!guard()){creatorPauseCandidates.clear()}else{
   for(const row of runs)if(linkedCreator(row))creatorPauseCandidates.add(row.pipeline);
   if(linkedCreator(detailCreator)&&selected!=='video')creatorPauseCandidates.add(selected);
  }
  creatorPauseEpoch++;
  runs=runs.map(({creator,...row})=>row);detailCreator={};
  ctx.updateCreatorBadges?.(()=>({}));
  return guard()&&validCreatorHead(listHead)&&creatorPauseCandidates.has(selected);
 }
 function suspend(){if(busy){generation++;busy=false;loaded=false;detail=null;detailCreator={};detailHead='';error='Refresh required.'}}return {syncNav,reset,suspend,render,refresh,framework,isVideo,visualQualityActive,pickWorkflow,setVideo,creatorRefreshScope,applyCreatorRefresh,pauseCreatorRefresh,lifecycleScope:()=>guard()&&selected!=='video'&&section==='dashboard'?JSON.stringify([selected,run,detail?.revision,listHead,detailHead]):null};
};const createScopedPollScheduler=function createScopedPollScheduler({now=()=>Date.now(),limit=16}={}){
 const lanes=new Map(),maxLanes=Number.isFinite(limit)?Math.min(16,Math.max(1,Math.floor(limit))):16;
 const duration=(n,fallback)=>Number.isFinite(n)?Math.min(120000,Math.max(1000,n)):fallback;
 const clock=()=>{const t=now();return Number.isFinite(t)?t:Date.now()};
 function record(name,scope){
  if(typeof name!=='string'||!name||name.length>80)return null;
  let lane=lanes.get(name);
  if(!lane){if(lanes.size>=maxLanes)return null;lane={scope,epoch:0,nextAt:0,busy:null};lanes.set(name,lane)}
  // The lane key stays static; account, run and view identities only replace
  // its scope. No unbounded cache of previous runs or account identifiers.
  if(!Object.is(lane.scope,scope)){lane.scope=scope;lane.epoch++;lane.nextAt=0}
  return lane;
 }
 async function run(name,{eligible=false,scope='',interval=30000,backoff=60000,force=false,task}={}){
  const lane=record(name,scope);if(!lane)return {status:'unavailable'};
  if(!eligible||typeof task!=='function')return {status:'paused'};
  if(lane.busy)return {status:'busy'};
  if(!force&&clock()<lane.nextAt)return {status:'waiting',nextAt:lane.nextAt};
  const token={epoch:lane.epoch},isCurrent=()=>lane.busy===token&&lane.epoch===token.epoch;
  lane.busy=token;let ok=false;
  try{ok=(await task({scope,isCurrent}))!==false}catch{ok=false}
  const current=isCurrent();
  if(lane.busy===token)lane.busy=null;
  if(current){
   // Schedule from completion, not from ticks during the request. A slow
   // response cannot cause an immediate catch-up burst or stacked reads.
   lane.nextAt=Math.max(lane.nextAt,clock()+duration(ok?interval:backoff,ok?30000:60000));
  }
  return {status:current?(ok?'ok':'error'):'stale',nextAt:lane.nextAt};
 }
 function mark(name,{scope='',interval=30000}={}){
  const lane=record(name,scope);if(!lane)return false;
  // A scoped mutation already returned the updated payload. Mark its read
  // cadence without invoking any read, mutation, or unrelated lane.
  lane.nextAt=clock()+duration(interval,30000);return true;
 }
 function invalidate(name,{scope=''}={}){
  const lane=record(name,scope);if(!lane)return false;
  lane.epoch++;lane.nextAt=0;
  // Leave any old read in flight until it settles; client ownership/epoch
  // guards reject stale payloads. This prevents concurrent duplicate reads.
  return true;
 }
 return {run,mark,invalidate};
};const visiblePollPanel=function visiblePollPanel(panel,doc=typeof document==='undefined'?null:document,win=typeof window==='undefined'?null:window){
 if(!panel||doc&&doc.visibilityState&&doc.visibilityState!=='visible'||win?.navigator?.onLine===false)return false;
 if(panel.hidden||panel.closest?.('[hidden],[aria-hidden="true"]'))return false;
 if(win?.getComputedStyle){const style=win.getComputedStyle(panel);if(style.display==='none'||style.visibility==='hidden')return false}
 if(typeof panel.getClientRects==='function'&&!panel.getClientRects().length)return false;
 if(typeof panel.getBoundingClientRect==='function'){
  const box=panel.getBoundingClientRect(),width=win?.innerWidth??doc?.documentElement?.clientWidth,height=win?.innerHeight??doc?.documentElement?.clientHeight;
  if(Number.isFinite(width)&&Number.isFinite(height)&&width>0&&height>0){
   return box.right>0&&box.bottom>0&&box.left<width&&box.top<height&&box.right>box.left&&box.bottom>box.top;
  }
 }
 // Synthetic clients may expose only the explicit mounted/hidden flag.
 // Real browsers always provide geometry for the viewport intersection.
 return true;
};const createPortalAuth=function createPortalAuth({$,request,message,onSuccess,transitionView}){
 const email=$('auth-email'),submit=$('submit'),announcement=$('auth-announcement'),credentials=$('credentials'),verification=$('verification'),boxes=$('otp-boxes');
 const digits=Array.from({length:6},(_,i)=>$('otp-'+i)),card=$('auth-card'),heading=$('auth-heading'),retry=$('auth-retry'),expiry=$('otp-expiry');
 let ready=null,busy=false,challenge=null,epoch=0,expiresAt=0,expiryTimer=null,readyBusy=false;
 const normalizedEmail=value=>String(value??'').trim().toLowerCase();
 const validEmail=value=>value.length<=254&&/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value);
 function controls(){
  email.disabled=busy;
  submit.disabled=busy||ready!==true||!validEmail(normalizedEmail(email.value));
  for(const input of digits)input.disabled=busy||!challenge;
  retry.hidden=verification.hidden&&ready!==false;
  retry.textContent=verification.hidden?'Retry connection':'Start again';
  retry.disabled=busy||readyBusy;
  const verifying=busy&&!credentials.hidden;
  if(verifying){
   submit.textContent='';submit.setAttribute('data-verifying','true');submit.setAttribute('aria-label','Sending verification code');submit.setAttribute('aria-busy','true');
   if(!announcement.textContent)announcement.textContent='Sending verification code';
  }else{
   submit.textContent='Authenticate';submit.removeAttribute('data-verifying');submit.removeAttribute('aria-label');submit.removeAttribute('aria-busy');announcement.textContent='';
  }
 }
 // Animate only the newly revealed stage; never defer auth or focus. A
 // current-height interpolation avoids abrupt card resize on real browsers.
 function stopAuthMotion(){for(const node of [card,heading,credentials,verification])node.getAnimations?.().forEach(a=>a.cancel())}
 function cardHeight(){return card.getBoundingClientRect?.().height||0}
 function animateStage(view,direction,previousHeight){
  if(typeof matchMedia!=='function'||matchMedia('(prefers-reduced-motion: reduce)').matches)return;
  if(typeof view.animate!=='function'){transitionView(view);return}
  // Cancel old stage motion before playing the next transition. The forms remain correctly hidden throughout.
  stopAuthMotion();
  const easing='cubic-bezier(.22,.8,.25,1)',duration=260,x=direction*24;
  for(const node of [heading,view])node.animate([{opacity:.32,transform:'translateX('+x+'px)'},{opacity:1,transform:'translateX(0)'}],{duration,easing});
  const nextHeight=cardHeight();
  if(previousHeight>0&&nextHeight>0&&Math.abs(nextHeight-previousHeight)>1)card.animate([{height:previousHeight+'px'},{height:nextHeight+'px'}],{duration,easing});
 }
 function stage(step){card.setAttribute('data-step',String(step))}
 function clearCode(){for(const input of digits)input.value='';boxes.classList.remove('invalid');for(const input of digits)input.removeAttribute('aria-invalid')}
 function clearExpiry(){if(expiryTimer!==null)clearTimeout(expiryTimer);expiryTimer=null;expiresAt=0}
 function expire(){
  if(!challenge||busy)return;
  clearExpiry();challenge=null;clearCode();expiry.textContent='Code expired.';
  message('Start again to request a new code.',true);controls();
 }
 function checkExpiry(){if(challenge&&expiresAt&&Date.now()>=expiresAt){expire();return !challenge}return false}
 async function boundedRequest(path,body,limit=30000){
  const controller=new AbortController();let timer;
  try{return await Promise.race([request(path,body,controller.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{controller.abort();reject(Error('Authentication request timed out'))},limit)})])}
  finally{clearTimeout(timer)}
 }
 function reset(){
  stopAuthMotion();stage(1);epoch++;clearExpiry();challenge=null;busy=false;readyBusy=false;email.value='';email.removeAttribute('aria-invalid');clearCode();
  $('verification-email').textContent='';$('form-title').textContent='Enter your email.';
  document.title='Authenticate · Pidailey Workflow';credentials.hidden=false;verification.hidden=true;
  message(ready===false?'Email verification is not available yet. Please check back later.':'');controls();
 }
 email.oninput=()=>{if(busy)return;email.removeAttribute('aria-invalid');message('');controls()};
 credentials.onsubmit=async e=>{
  e.preventDefault();if(busy||ready!==true||challenge)return;
  const address=normalizedEmail(email.value);
  if(!validEmail(address)){email.setAttribute('aria-invalid','true');message('Enter a valid email address.',true);controls();return}
  const at=epoch;busy=true;controls();message('');
  try{
   const {r,j}=await boundedRequest('/api/auth/email/start',{email:address});if(at!==epoch)return;
   if(r.status!==202||j?.ok!==true||typeof j.challenge!=='string'||!/^[A-Za-z0-9_-]{43}$/.test(j.challenge)||j.email!==address||!Number.isSafeInteger(j.expiresIn)||j.expiresIn<1||j.expiresIn>600){message(j?.error||'Unable to send the verification code. Please retry.',true);return}
   const previousHeight=cardHeight();challenge=j.challenge;email.value='';credentials.hidden=true;verification.hidden=false;clearCode();stage(2);
   $('form-title').textContent='Verification code';
   $('verification-email').textContent='Verification code has been sent to '+j.email+'. Please check your inbox for the six digit code.';
   expiresAt=Date.now()+j.expiresIn*1000;
   expiry.textContent=j.expiresIn>=60?'Expires in '+Math.ceil(j.expiresIn/60)+' minute'+(Math.ceil(j.expiresIn/60)===1?'':'s')+'.':'Expires in '+j.expiresIn+' second'+(j.expiresIn===1?'':'s')+'.';
   expiryTimer=setTimeout(()=>{if(at===epoch)expire()},j.expiresIn*1000);
   message('');animateStage(verification,1,previousHeight);
  }catch{if(at===epoch)message('Connection interrupted. Try again.',true)}
  finally{if(at===epoch){busy=false;checkExpiry();controls();if(challenge)digits[0].focus()}}
 };
 function codeValue(){return digits.map(x=>x.value).join('')}
 function removeError(){boxes.classList.remove('invalid');for(const input of digits)input.removeAttribute('aria-invalid');message('')}
 function setValues(value,index){
  const clean=value.replace(/[\s-]/g,'');if(!/^[0-9]+$/.test(clean)||clean.length>6)return;
  const start=clean.length===6?0:index;
  for(let n=start;n<digits.length;n++)digits[n].value=clean[n-start]||'';
  const next=digits.findIndex(x=>!x.value);if(next>=0)digits[next].focus();
  return maybeVerify();
 }
 async function maybeVerify(){
  if(busy||!challenge||checkExpiry()||!digits.every(x=>/^[0-9]$/.test(x.value)))return;
  const at=epoch,code=codeValue();
  busy=true;controls();message('Verifying…');
  try{
   const {r,j}=await boundedRequest('/api/auth/email/verify',{challenge,code});if(at!==epoch)return;
   clearCode();
   if(r.ok&&j?.ok===true){clearExpiry();challenge=null;stopAuthMotion();verification.hidden=true;$('verification-email').textContent='';$('form-title').textContent='Authenticated';message('Opening Workflow…');await onSuccess();return}
   if(r.status===400){boxes.classList.add('invalid');for(const input of digits)input.setAttribute('aria-invalid','true')}
   if(r.status===429){clearExpiry();challenge=null;expiry.textContent='Code unavailable.'}
   message(r.status===400?'The code is invalid or expired. Try again or start again.':j?.error||'Verification failed. Please retry.',true);
  }catch{if(at===epoch){clearCode();message('Connection interrupted. Try again.',true)}}
  finally{if(at===epoch){busy=false;checkExpiry();controls();if(challenge)digits[0].focus()}}
 }
 digits.forEach((input,i)=>{
  input.oninput=()=>{
   if(busy||!challenge||checkExpiry())return;
   removeError();
   // Some SMS autofill implementations insert the entire code into the
   // first field. Distribute it into the individual visible digit boxes.
   const value=input.value.replace(/[^0-9]/g,'');
   if(value.length>1){input.value='';return setValues(value.slice(0,6),i)}
   input.value=value.slice(0,1);
   if(input.value&&i<5)digits[i+1].focus();
   return maybeVerify();
  };
  input.onpaste=e=>{
   e.preventDefault();if(busy||!challenge||checkExpiry())return;
   const value=e.clipboardData?.getData('text')||'',clean=value.replace(/[\s-]/g,'');
   if(!/^[0-9]{1,6}$/.test(clean))return;
   removeError();return setValues(value,i);
  };
  input.onkeydown=e=>{
   if(busy||!challenge||checkExpiry())return;
   if(e.key==='Backspace'&&!input.value&&i>0){e.preventDefault();removeError();digits[i-1].value='';digits[i-1].focus()}
   else if(e.key==='ArrowLeft'&&i>0){e.preventDefault();digits[i-1].focus()}
   else if(e.key==='ArrowRight'&&i<5){e.preventDefault();digits[i+1].focus()}
  };
  input.onfocus=()=>input.select?.();
 });
 verification.onsubmit=e=>{e.preventDefault();return maybeVerify()};
 async function readiness(){
  if(readyBusy)return;const at=epoch;readyBusy=true;controls();
  try{const {r,j}=await boundedRequest('/api/readiness',undefined,15000);if(at===epoch)ready=r.ok&&j.emailCode===true}catch{if(at===epoch)ready=false}
  finally{if(at===epoch){readyBusy=false;controls();if(!$('auth').hidden&&!challenge)message(ready===false?'Email verification is temporarily unavailable. Retry connection.':'')}}
 }
 retry.onclick=async()=>{if(busy||readyBusy)return;if(!verification.hidden){reset();email.focus();return}message('Checking connection…');await readiness()};
 return {reset,readiness};
};const normalizeProfileAvatar=async function normalizeProfileAvatar(file){
 const max=1024*1024,edge=2048,decodeEdge=8192,decodePixels=16*1024*1024;
 if(!file||!Number.isSafeInteger(file.size)||file.size<1||file.size>max)throw Error('Choose a profile image up to 1 MB.');
 const type=String(file.type||'').toLowerCase();
 const eligible=['image/jpeg','image/jpg','image/png','image/webp','image/heic','image/heif','','application/octet-stream'];
 if(!eligible.includes(type))throw Error('Choose a JPEG, PNG, WebP, HEIC or HEIF still image.');
 const heif=['image/heic','image/heif'].includes(type)||(!type||type==='application/octet-stream')&&/\.(heic|heif)$/i.test(file.name||'');
 const invalid=()=>Error(heif?'This HEIC or HEIF image could not be converted. Choose a supported still image.':'This image could not be opened or resized. Choose a supported still image.');
 const buffer=await file.arrayBuffer();if(buffer.byteLength!==file.size)throw invalid();
 // HEIF is an ISO BMFF container. Reject renamed arbitrary files and sequences;
 // bound all declared image dimensions BEFORE asking a native image decoder.
 const bytes=new Uint8Array(buffer),view=new DataView(buffer),text=(i,n)=>String.fromCharCode(...bytes.subarray(i,i+n));
 const u32=i=>view.getUint32(i,false),dims=(w,h)=>Number.isSafeInteger(w)&&Number.isSafeInteger(h)&&w>0&&h>0&&w<=decodeEdge&&h<=decodeEdge&&w*h<=decodePixels;
 const u16=i=>view.getUint16(i,false),le32=i=>view.getUint32(i,true),le24=i=>bytes[i]|bytes[i+1]<<8|bytes[i+2]<<16;
 let sourceMime=null,sourceDimensions=null;
 // Derive native MIME from bytes, not platform-specific File.type. Bound
 // dimensions before decode; screen animated/truncated containers locally.
 if(bytes.length>=33&&[137,80,78,71,13,10,26,10].every((v,i)=>bytes[i]===v)){
  if(u32(8)!==13||text(12,4)!=='IHDR')throw invalid();sourceMime='image/png';sourceDimensions=[u32(16),u32(20)];let i=8,ended=false;
  while(i+12<=bytes.length){const len=u32(i),kind=text(i+4,4),next=i+12+len;if(next>bytes.length||['acTL','fcTL','fdAT'].includes(kind))throw invalid();if(kind==='IEND'){ended=len===0&&next===bytes.length;break}i=next}if(!ended)throw invalid();
 }else if(bytes.length>=20&&bytes[0]===255&&bytes[1]===216){
  sourceMime='image/jpeg';let i=2,scan=false,seenScan=false,ended=false,scanBytes=0;const sof=new Set([0xc0,0xc1,0xc2,0xc3,0xc5,0xc6,0xc7,0xc9,0xca,0xcb,0xcd,0xce,0xcf]);
  while(i<bytes.length){let m;if(scan){const next=bytes.indexOf(255,i);if(next<0)throw invalid();scanBytes+=next-i;i=next+1;while(bytes[i]===255)i++;m=bytes[i++];if(m===0){scanBytes++;continue}if(m>=208&&m<=215)continue;if(!scanBytes)throw invalid();scan=false}else{if(bytes[i++]!==255)throw invalid();while(bytes[i]===255)i++;m=bytes[i++]}
   if(m===217){ended=i===bytes.length&&seenScan;break}if(m===0||m===216||m===1||m>=208&&m<=215||i+2>bytes.length)throw invalid();const len=u16(i);if(len<2||i+len>bytes.length-2)throw invalid();if(sof.has(m)){if(len<11||sourceDimensions)throw invalid();sourceDimensions=[u16(i+5),u16(i+3)]}if(m===218){if(!sourceDimensions)throw invalid();seenScan=true;scan=true;scanBytes=0}i+=len}
  if(!sourceDimensions||!ended)throw invalid();
 }else if(bytes.length>=26&&text(0,4)==='RIFF'&&text(8,4)==='WEBP'){
  if(le32(4)!==bytes.length-8)throw invalid();sourceMime='image/webp';let i=12,canvas=null;
  while(i+8<=bytes.length){const kind=text(i,4),len=le32(i+4),at=i+8,next=at+len+(len&1);if(next>bytes.length||['ANIM','ANMF'].includes(kind))throw invalid();if(kind==='VP8X'){if(len!==10||bytes[at]&2||canvas)throw invalid();canvas=[le24(at+4)+1,le24(at+7)+1]}else if(kind==='VP8L'){if(len<5||bytes[at]!==47||sourceDimensions)throw invalid();const bits=le32(at+1);sourceDimensions=[(bits&0x3fff)+1,((bits>>>14)&0x3fff)+1]}else if(kind==='VP8 '){if(len<10||bytes[at]&1||bytes[at+3]!==157||bytes[at+4]!==1||bytes[at+5]!==42||sourceDimensions)throw invalid();sourceDimensions=[(bytes[at+6]|bytes[at+7]<<8)&0x3fff,(bytes[at+8]|bytes[at+9]<<8)&0x3fff]}i=next}
  if(i!==bytes.length||!sourceDimensions||canvas&&canvas.some((v,j)=>v!==sourceDimensions[j]))throw invalid();
 }
 if(sourceMime){
  if(heif||!dims(...sourceDimensions))throw invalid();
  if(Math.max(...sourceDimensions)<=edge)return type===sourceMime?file:new Blob([buffer],{type:sourceMime});
 }else if(!heif)throw invalid();
 let count=0,spatial=0,primary=0;
 function scan(start,end,level){
  let i=start;
  while(i<end){
   if(++count>4096||end-i<8)throw invalid();
   const size=u32(i),kind=text(i+4,4),finish=i+size;
   // Still-image files need no extended/unbounded box sizes under our cap.
   if(size<8||finish>end)throw invalid();
   if(level===0&&kind==='meta'){if(size<12)throw invalid();scan(i+12,finish,1)}
   else if(level===1&&kind==='pitm'){if(size<14)throw invalid();primary++}
   else if(level===1&&kind==='iprp')scan(i+8,finish,2);
   else if(level===2&&kind==='ipco')scan(i+8,finish,3);
   else if(level===3&&kind==='ispe'){
    if(size!==20||!dims(u32(i+12),u32(i+16))||++spatial>256)throw invalid();
   }
   i=finish;
  }
 }
 let brands=[];if(!sourceMime){
 if(bytes.length<24||text(4,4)!=='ftyp')throw invalid();
 const first=u32(0);if(first<16||first>256||first>bytes.length||first%4!==0)throw invalid();
 brands=[text(8,4)];for(let i=16;i<first;i+=4)brands.push(text(i,4));
 if(!brands.some(x=>['heic','heix','heim','heis','mif1'].includes(x))||brands.some(x=>['msf1','hevc','hevx','hevm','hevs','avif','avis'].includes(x)))throw invalid();
 scan(0,bytes.length,0);if(primary!==1||!spatial)throw invalid();}
 let bitmap=null,canvas=null;
 const boundedBitmap=async(source,options)=>{
  let timer,expired=false;
  try{return await Promise.race([createImageBitmap(source,options).then(value=>{if(expired){value.close?.();return null}return value}),new Promise((_,reject)=>{timer=setTimeout(()=>{expired=true;reject(invalid())},5000)})])}
  catch{if(expired)throw invalid();return null}finally{clearTimeout(timer)}
 };
 const encode=async(canvas,mime,quality)=>{let timer;try{return await Promise.race([new Promise(resolve=>canvas.toBlob(resolve,mime,quality)),new Promise((_,reject)=>{timer=setTimeout(()=>reject(invalid()),2000)})])}finally{clearTimeout(timer)}};
 try{
  // Rewrap with a normalized HEIF MIME for browsers that recognize a valid
  // HEIC but received an empty/platform-specific File.type.
  const input=new Blob([buffer],{type:sourceMime||(brands.includes('mif1')&&!brands.includes('heic')&&!brands.includes('heix')?'image/heif':'image/heic')});
  if(typeof createImageBitmap==='function'){
   bitmap=await boundedBitmap(input,{imageOrientation:'from-image'});
  }
  if(!bitmap&&!sourceMime&&typeof Worker==='function'&&typeof createImageBitmap==='function'){
   // Native HEIC decoding is platform dependent. The pinned same-origin
   // worker decodes offline; it receives only an in-memory buffer, never a
   // URL, account identifier, or network destination. Terminate on deadline.
   const worker=new Worker('/avatar-heif-worker.js',{type:'module'});
   let timer;
   try{
    const decoded=await new Promise((resolve,reject)=>{
     timer=setTimeout(()=>reject(invalid()),12000);
     worker.onmessage=e=>{const v=e.data;if(!v||v.error||!dims(v.width,v.height)||!(v.bytes instanceof ArrayBuffer)||v.bytes.byteLength!==v.width*v.height*4)reject(invalid());else resolve(v)};
     worker.onerror=()=>reject(invalid());worker.onmessageerror=()=>reject(invalid());
     worker.postMessage(buffer,[buffer]);
    });
    bitmap=await boundedBitmap(new ImageData(new Uint8ClampedArray(decoded.bytes),decoded.width,decoded.height),{});
   }finally{clearTimeout(timer);worker.terminate()}
  }
  if(!bitmap)throw invalid();
  if(!dims(bitmap.width,bitmap.height))throw invalid();
  canvas=document.createElement('canvas');
  // Preserve aspect ratio and orientation. Never grow the frame; reduce only
  // to the existing server dimension/byte ceiling and strip EXIF by encoding.
  const scale=Math.min(1,edge/Math.max(bitmap.width,bitmap.height));
  let width=Math.max(1,Math.round(bitmap.width*scale)),height=Math.max(1,Math.round(bitmap.height*scale));
  for(let i=0;i<4;i++){
   canvas.width=width;canvas.height=height;const alpha=sourceMime==='image/png'||sourceMime==='image/webp',ctx=canvas.getContext('2d',{alpha});if(!ctx)throw invalid();
   if(!alpha){ctx.fillStyle='#fff';ctx.fillRect(0,0,width,height)}ctx.drawImage(bitmap,0,0,width,height);
   // Preserve alpha for PNG/WebP; browser fallback to PNG is accepted but
   // never silently flatten transparent pictures just to satisfy size.
   const formats=sourceMime==='image/png'?['image/png','image/webp']:sourceMime==='image/webp'?['image/webp','image/png']:['image/jpeg'];
   for(const mime of formats)for(const quality of mime==='image/png'?[undefined]:[0.92,0.8,0.65]){
    const output=await encode(canvas,mime,quality);
    if(output&&formats.includes(output.type)&&output.size>0&&output.size<=max)return output;
   }
   width=Math.max(1,Math.floor(width*.75));height=Math.max(1,Math.floor(height*.75));
  }
  throw invalid();
 }catch{throw invalid()}finally{bitmap?.close?.();if(canvas){canvas.width=1;canvas.height=1}}
};
/* Pidailey premium desktop navigation: fixed-route, memory-only presentation. */
function createPortalDesktopNavigation(win, doc, session) {
  const desktop = win.isTauri === true || win.__PIDAILEY_DESKTOP__ === true;
  // No run IDs, pipeline titles, account identifiers, filters, URL, or storage.
  const routes = new Set(['select', 'overview', 'runs', 'assignments', 'upload', 'resources', 'api', 'users', 'account']);
  const offsets = new Map();
  const MAX_OFFSET = 1000000;
  let running = null;
  // Motion is shared in the approved signed-in workspace. Scroll memory stays native-only.
  const active = () => session() && doc.body?.classList.contains('signed-in')
    && doc.getElementById('workspace')?.hidden === false;
  const desktopActive = () => desktop && active();
  function cancel() {
    const previous = running;
    running = null;
    try { previous?.cancel?.(); } catch { /* No effect on navigation. */ }
  }
  function reset() {
    offsets.clear();
    cancel();
  }
  function capture(route, filtered, lockedY) {
    if (!desktopActive() || filtered || !routes.has(route)) return;
    const y = Number.isFinite(lockedY) ? lockedY : win.scrollY;
    if (!Number.isFinite(y)) return;
    offsets.set(route, Math.max(0, Math.min(MAX_OFFSET, Math.floor(y))));
  }
  function restore(route, filtered, scrollLocked) {
    if (!desktopActive() || scrollLocked) return;
    const content = doc.getElementById('workspace-content');
    if (content?.contains(doc.activeElement)) return;
    const desired = !filtered && routes.has(route) ? offsets.get(route) || 0 : 0;
    const scroller = doc.scrollingElement;
    const max = scroller && Number.isFinite(scroller.scrollHeight) && Number.isFinite(scroller.clientHeight)
      ? Math.max(0, scroller.scrollHeight - scroller.clientHeight) : MAX_OFFSET;
    const top = Math.min(desired, max);
    // Existing site smooth-scroll must not create a second delayed navigation animation.
    try {
      win.scrollTo({top, left: 0, behavior: 'instant'});
    } catch {
      return; // Stop safely on an unsupported host rather than replaying on a timer.
    }
    // A programmatic restore should not masquerade as the user's scroll gesture.
    if (typeof win.Event === 'function') win.dispatchEvent(new win.Event('pidailey-desktop-view-restored'));
  }
  function transition(el, backward) {
    // Non-workspace/auth transitions retain their existing behavior.
    if (!active() || !el || el !== doc.getElementById('workspace-content')) return false;
    cancel();
    if (typeof el.animate !== 'function' || win.matchMedia?.('(prefers-reduced-motion: reduce)')?.matches
      || el.contains(doc.activeElement)) return true;
    try {
      const motion = el.animate([
        {opacity: .92, transform: 'translate3d(' + (backward ? -6 : 6) + 'px,2px,0)'},
        {opacity: 1, transform: 'translate3d(0,0,0)'}
      ], {duration: 180, easing: 'cubic-bezier(.22,.8,.24,1)'});
      running = motion;
      motion.onfinish = () => { if (running === motion) running = null; };
      motion.oncancel = motion.onfinish;
    } catch { /* Cosmetic only; navigation and focus already work without animation. */ }
    return true;
  }
  return {capture, restore, transition, reset};
}
/* End premium desktop navigation controller */

const $=id=>document.getElementById(id);let workspaceData=null,view='select',filter='';
const desktopNavigation=createPortalDesktopNavigation(window,document,()=>approvedMode());
function message(x,error=false){$('status').textContent=x||'';$('status').dataset.error=String(error)}
async function request(path,body,signal,etag){let r=await fetch(path,{method:body===undefined?'GET':'POST',cache:'no-store',credentials:'same-origin',...(signal?{signal}:{}),...(body===undefined?(etag?{headers:{'if-none-match':etag}}:{}):{headers:{'content-type':'application/json'},body:JSON.stringify(body)})});let j;if(r.status===304)return {r,j:null};try{j=await r.json()}catch{j={error:'Unexpected response. Please retry.'}}return {r,j}}
function make(tag,text,cls){let el=document.createElement(tag);if(text!==undefined)el.textContent=text;if(cls)el.className=cls;return el}
const narrow=matchMedia('(max-width: 760px)');
var sectionScrollLock,sectionTouchY;
function sectionCanScroll(target,delta){
 const nav=$(sectionScrollLock?.owner==='workflow'?'workflow-select-options':'drawer-nav');
 if(!nav||!target||!nav.contains?.(target)||!Number.isFinite(delta)||delta===0)return false;
 const top=Number(nav.scrollTop)||0,remaining=(Number(nav.scrollHeight)||0)-(Number(nav.clientHeight)||0)-top;
 return delta<0?top>1:remaining>1
}
function sectionStopWheel(e){if(!sectionScrollLock||e.ctrlKey)return;if(!sectionCanScroll(e.target,e.deltaY)&&e.cancelable!==false)e.preventDefault()}
function sectionTouchStart(e){sectionTouchY=e.touches?.length===1?e.touches[0].clientY:undefined}
function sectionStopTouch(e){
 if(!sectionScrollLock||e.touches?.length!==1){sectionTouchY=undefined;return}
 const y=e.touches[0].clientY,delta=Number.isFinite(sectionTouchY)?sectionTouchY-y:0;sectionTouchY=y;
 if(delta&&!sectionCanScroll(e.target,delta)&&e.cancelable!==false)e.preventDefault()
}
function sectionResetTouch(){sectionTouchY=undefined}
function setSectionScrollLock(on,owner='navigation'){
 if(typeof document==='undefined'||!document.body?.style?.setProperty||!document.documentElement?.style?.setProperty)return;
 const root=document.documentElement.style,body=document.body.style;
 if(on){
  if(sectionScrollLock)return;
  const x=Number(window.scrollX)||0,y=Number(window.scrollY)||0;
  const changes=[[root,'overflow','hidden'],[root,'overscroll-behavior','none'],[root,'scroll-behavior','auto'],[body,'position','fixed'],[body,'top',String(-y)+'px'],[body,'left',String(-x)+'px'],[body,'width','100%'],[body,'overflow','hidden'],[body,'overscroll-behavior','none']];
  const saved=changes.map(([style,key])=>[style,key,style.getPropertyValue(key),style.getPropertyPriority(key)]);
  sectionScrollLock={x,y,saved,owner};
  for(const [style,key,val] of changes)style.setProperty(key,val);
  document.addEventListener('wheel',sectionStopWheel,{passive:false,capture:true});
  document.addEventListener('touchstart',sectionTouchStart,{passive:true,capture:true});
  document.addEventListener('touchmove',sectionStopTouch,{passive:false,capture:true});
  document.addEventListener('touchend',sectionResetTouch,{passive:true,capture:true});
  document.addEventListener('touchcancel',sectionResetTouch,{passive:true,capture:true});
 }else if(sectionScrollLock?.owner===owner){
  const {x,y,saved}=sectionScrollLock;sectionScrollLock=undefined;sectionResetTouch();
  for(const [event,fn] of [['wheel',sectionStopWheel],['touchstart',sectionTouchStart],['touchmove',sectionStopTouch],['touchend',sectionResetTouch],['touchcancel',sectionResetTouch]])document.removeEventListener(event,fn,true);
  // Keep scroll-behavior:auto until the saved position is restored.
  const restore=([style,key,val,priority])=>{if(val)style.setProperty(key,val,priority);else style.removeProperty(key)};
  for(const entry of saved)if(entry[1]!=='scroll-behavior')restore(entry);
  window.scrollTo?.(x,y);
  for(const entry of saved)if(entry[1]==='scroll-behavior')restore(entry)
 }
}
function closeNav(){setSectionScrollLock(false);if($('workspace-main'))$('workspace-main').inert=false; $('nav-drawer').classList.remove('open');$('nav-drawer').inert=narrow.matches;document.body.classList.remove('drawer-open');$('drawer-backdrop').hidden=true;$('menu').setAttribute('aria-expanded','false') }
narrow.addEventListener('change',closeNav);window.addEventListener('pagehide',closeNav);closeNav();
function openNav(){if(!narrow.matches||!workspaceData||$('workspace').hidden)return;setSectionScrollLock(true);if($('workspace-main'))$('workspace-main').inert=true;$('nav-drawer').inert=false;$('nav-drawer').classList.add('open');document.body.classList.add('drawer-open');$('drawer-backdrop').hidden=false;$('menu').setAttribute('aria-expanded','true');$('drawer-close').focus({preventScroll:true}) }
function transitionView(el,backward=false){if(desktopNavigation.transition(el,backward))return;if(!el||typeof el.animate!=='function'||matchMedia('(prefers-reduced-motion: reduce)').matches)return;el.getAnimations?.().forEach(a=>a.cancel());el.animate([{opacity:.65,transform:'translateX('+(backward?-14:14)+'px)'},{opacity:1,transform:'translateX(0)'}],{duration:280,easing:'cubic-bezier(.22,.8,.25,1)'})}

const labels={select:'Getting started',overview:'Account home',runs:'Runs',assignments:'Assignments',upload:'Upload',resources:'Resource monitor',api:'API Monitor',users:'Users',account:'My account'};
const universal=universalPortal({finalReview:finalReviewPresentation,draftHandoff:draftHandoffPresentation,visualQuality:(body,run)=>{const node=make('div',undefined,'visual-quality');body.append(node);visualQuality.mount(node,run)},navigation:pipelineNavigation,pipelineLabels,pipelineIcons,videoRuns:()=>workspaceData?.runs||[],make,request,lifecycleControls:portalLifecycleControls,refreshLifecycle:()=>portalLifecycle.invalidate(),hasGlobalRefresh:true,activityRow:record=>renderActivityRow(make,record),creatorBadge:(record,pipeline,run,slot,revision,sourceHead)=>portalCreatorBadge(record,pipeline,run,slot,revision,sourceHead),updateCreatorBadges:resolve=>creatorBadges.replaceVisible($('workspace-content'),make,resolve,['full','read_only'].includes(workspaceRole(workspaceData))),role:()=>workspaceRole(workspaceData),identity:()=>String(workspaceData?.email||'')+'|'+workspaceRole(workspaceData),active:()=>view==='pipeline',refreshing:()=>workspaceData===null&&!$('workspace').hidden,openVideo:(tab)=>setView(tab),open:(title,changed)=>{const within=view==='pipeline';labels.pipeline=title;setView('pipeline');if(within&&changed){desktopNavigation.restore('pipeline',true,Boolean(sectionScrollLock));transitionView($('workspace-content'))}},paint:()=>{if(view==='pipeline'&&workspaceData)renderWorkspace()},authLost:()=>showAuth()});
let resourceData=null,apiData=null,workspaceRefreshEpoch=0,profileData=null,profileState='unavailable',avatarNonce=0,profileNotice='',profileNoticeError=false,profileMutationAt=-1,profileUsernameDraft=null,runState='all',runFormat='all',resourceRange='today';
const popovers=[['notifications-toggle','notifications-popover'],['account-toggle','account-popover'],['account-select','account-select-panel']];
const approvedMode=()=>workspaceData?.status==='approved'&&workspaceRole(workspaceData)!=='none';
let desktopPairActor=null,desktopPairBusy=false;
function desktopPairAllowed(){return document.documentElement?.dataset?.desktopNotifications==='enabled'&&workspaceData?.status==='approved'&&workspaceData?.access==='full'}
function updateDesktopPairUI(){const panel=$('desktop-pair-panel'),input=$('desktop-pair-code'),status=$('desktop-pair-status');if(!panel||!input||!status)return;const actor=desktopPairAllowed()?workspaceData.email:null;if(actor!==desktopPairActor){desktopPairActor=actor;input.value='';status.textContent=''}panel.hidden=!actor}
$('desktop-pair-form')?.addEventListener?.('submit',async e=>{e.preventDefault();if(!desktopPairAllowed()||desktopPairBusy)return;const code=$('desktop-pair-code').value.trim().toUpperCase();if(!/^[0-9A-HJKMNP-TV-Z]{16}$/.test(code)){$('desktop-pair-status').textContent='Enter the 16-character code displayed in your desktop app.';return}
 const actor=desktopPairActor,submit=e.currentTarget.querySelector('button');desktopPairBusy=true;submit.disabled=true;$('desktop-pair-status').textContent='Linking…';
 try{const {r,j}=await request('/api/desktop-notifications/pair/approve',{version:1,code,confirmed:true});if(desktopPairActor!==actor||!desktopPairAllowed())return;$('desktop-pair-status').textContent=r.ok&&j?.ok===true?'Desktop linked. Alerts will appear in the app.':(r.status===409?'Code expired or invalid. Start again in the app.':'Unable to link desktop. Check access and try again.');if(r.ok)$('desktop-pair-code').value=''}catch{if(desktopPairActor===actor)$('desktop-pair-status').textContent='Connection unavailable. Try again.'}finally{desktopPairBusy=false;submit.disabled=false}
});

const WORKFLOW_READ_MS=30000,WORKFLOW_BACKOFF_MS=60000;let workspaceEtag=null,portalTimer=null,portalTimerDue=0,resourceDeadlines=new Map(),fullRefreshFlight=null;
const scheduled=createScopedPollScheduler();
const creatorRefreshPoll=createCreatorRefreshPoll({
 snapshot:()=>{if(!portalVisible()||!approvedMode()||view!=='pipeline'||universal.isVideo())return null;const scope=universal.creatorRefreshScope?.();return scope?{scope,key:JSON.stringify([workspaceRefreshEpoch,workflowReadEpoch,workspaceData?.email,workspaceRole(workspaceData),scope])}:null},
 read:async signal=>{const {r,j}=await request('/api/pipelines',undefined,signal);return {status:r.status,data:r.ok?j:null}},
 apply:(result,scope)=>{if(result?.status===401){showAuth();return}universal.applyCreatorRefresh?.(result?.status===200?result.data:null,scope);if(result?.status===403)void refresh()},
 settled:()=>armPortalTimer()
});let resourcePanelElement=null,resourceBusy=false,resourceLoadState='idle',resourceController=null,resourceControllerExplicit=false;
let uptimeData=null,uptimeOwner=null,uptimeCheckedAt=0,uptimeFlight=null;const UPTIME_CACHE_MS=300000;
let workflowReadBusy=false,workflowReadNextAt=0,workflowReadEpoch=0,workflowReadFailed=false;
function workflowView(){return view==='overview'||view==='runs'||view==='pipeline'&&universal.isVideo()}
function sourceRunFreshness(j){const f=j?.runFreshness,stamp=typeof f?.observedAt==='string'&&Number.isFinite(Date.parse(f.observedAt))&&Date.parse(f.observedAt)<=Date.now()+5000?f.observedAt:null,until=typeof f?.cooldownUntil==='string'&&Number.isFinite(Date.parse(f.cooldownUntil))&&Date.parse(f.cooldownUntil)>Date.now()?f.cooldownUntil:null,pending=f?.pending===true,verified=!!stamp&&f?.stale===false&&!pending&&!until;return {stamp,until,pending,verified,label:until?'GitHub sync held until '+new Date(until).toLocaleString():pending?'Workflow sync queued':verified?'Live':stamp?'Workflow snapshot stale':'Awaiting verified workflow sync'}}
function emptyWorkflowMessage(){return sourceRunFreshness(workspaceData).verified?'No shared runs are currently available.':'Current shared run status is not verified.'}
function drawWorkflowFreshness(area){const f=sourceRunFreshness(workspaceData),box=make('section',undefined,'data-panel');box.setAttribute('role','status');const row=make('div',undefined,'panel-bar'),text=make('div');text.append(make('strong',workflowReadFailed?'Workflow refresh unavailable':f.label),make('p',f.stamp?'Updated '+new Date(f.stamp).toLocaleString(undefined,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit',second:'2-digit'}):'Awaiting first verified sync','meta'));row.append(text);box.append(row);area.append(box)}
function workflowPollEligible(){return approvedMode()&&(workflowView()||view==='assignments'&&assignmentPhase!=='saving')&&!$('workspace').hidden&&document.visibilityState==='visible'&&(typeof navigator==='undefined'||navigator.onLine!==false)}
async function refreshWorkflowSaved(force=false){
 if(!workflowPollEligible()||workflowReadBusy||(!force&&Date.now()<workflowReadNextAt))return;
 const at=workspaceRefreshEpoch,epoch=workflowReadEpoch,email=workspaceData.email,role=workspaceRole(workspaceData),currentView=view,sentTag=workspaceEtag;
 const owns=()=>at===workspaceRefreshEpoch&&epoch===workflowReadEpoch&&workflowPollEligible()&&workspaceData?.email===email&&view===currentView;
 workflowReadBusy=true;let timer=null,badEcho=false,controller=typeof AbortController==='function'?new AbortController():null;
 try{const pending=request('/api/workspace',undefined,controller?.signal,sentTag),deadline=typeof setTimeout==='function'?new Promise((_,reject)=>{timer=setTimeout(()=>{controller?.abort();reject(Error('Saved workflow read timed out'))},10000)}):null;
 const {r,j}=await (deadline?Promise.race([pending,deadline]):pending);if(!owns())return;
 if(r.status===401||r.status===403){showAuth();return}
 if(r.status===304){if(!sentTag||workspaceEtag!==sentTag||readWorkspaceTag(r)!==sentTag){badEcho=true;throw Error('Saved workflow tag mismatch')}workflowReadFailed=false;workflowReadNextAt=Date.now()+WORKFLOW_READ_MS;return}
 if(!r.ok||!j||typeof j.email!=='string'||!Array.isArray(j.runs)||typeof j.status!=='string')throw Error('Saved workflow unavailable');
 if(j.email!==email||j.status!=='approved'||workspaceRole(j)!==role||ownerAdminCap(workspaceData)!==ownerAdminCap(j)){const cached=j.email===email&&profileState==='ready'?profileData:null;workflowReadEpoch++;const nextEpoch=++workspaceRefreshEpoch;workspaceEtag=null;resourceData=apiData=null;resourceLoadState='idle';workspaceData=null;clearAssignmentPlan();clearUserAdmin();clearProfile();closePopovers();showWorkspace(j);if(cached){profileData=cached;profileState='ready';updateIdentity();if(view==='account')renderWorkspace()}else await loadProfile(nextEpoch);return}
 const changed=workflowReadFailed||JSON.stringify(workspaceData.runs)!==JSON.stringify(j.runs)||JSON.stringify(workspaceData.runFreshness)!==JSON.stringify(j.runFreshness);
 let assignmentInvalidated=false;
 if(view==='assignments'&&assignmentPlan&&!reservedDraftRun(assignmentRun)&&assignmentPhase!=='saving'){
   const observed=j.runs.find(r=>r.name===assignmentRun);
   if(!observed){clearAssignmentPlan();assignmentInvalidated=true}
   else if(Number.isSafeInteger(observed.revision)&&observed.revision>assignmentPlan.source_revision){
    // A genuinely newer canonical revision cannot leave an old picker active.
    assignmentInvalidated=true;assignmentOpenId=null;assignmentReviewTarget=null;
    if(assignmentReadBusy){abortAssignmentRead();assignmentEpoch++;assignmentReadBusy=false;assignmentPhase='ready'}
    const steps=new Map(runSteps(observed).map(s=>[s.id,s]));
    assignmentPlan={...assignmentPlan,fresh:false,manual_available:false,source_revision:observed.revision,layers:assignmentPlan.layers.map(layer=>({...layer,assignments:layer.assignments.map(a=>{const s=steps.get(a.step_id);return s?{...a,canonical_agent:assignmentString(s.agent)&&s.agent!=='Unassigned'?s.agent:null,effective_agent:null,state:s.state}:a})}))};
    assignmentMessage='Workflow changed. Refresh the plan and review staged choices before committing.';assignmentError=false;
   }
  }
  workspaceData=j;workspaceEtag=readWorkspaceTag(r);workflowReadFailed=false;workflowReadNextAt=Date.now()+WORKFLOW_READ_MS;
 if(changed){
  if(view==='assignments'&&!assignmentInvalidated&&(assignmentOpenId||assignmentReviewTarget||pendingAssignmentChoices.size||assignmentReadBusy||document.activeElement?.closest?.('.assignment-panel select,.assignment-panel input')))assignmentRepaintPending=true;
  else renderWorkspace()
 }
 }catch{if(owns()){workspaceEtag=null;workflowReadFailed=true;workflowReadNextAt=Date.now()+(badEcho&&sentTag?0:WORKFLOW_BACKOFF_MS);resourceData=apiData=null;clearAssignmentPlan();clearUserAdmin();workspaceData={status:'approved',email,access:role,runs:[],runFreshness:null};renderWorkspace()}}
 finally{if(timer!==null)clearTimeout(timer);workflowReadBusy=false;armPortalTimer()}
}
const activeStates=['ready','claimed','pending','running'];
const doneStates=['done','completed','approved','skipped'];
const blockedStates=['blocked','failed','cancelled'];
function workspaceRole(j){return j?.status==='approved'&&['full','read_only','none'].includes(j.access)?j.access:'none'}
function roleLabel(j){if(j?.status==='pending')return 'Onboarding';if(j?.status==='revoked')return 'Revoked';return ({full:'Full access',read_only:'Read-only',none:'None'})[workspaceRole(j)]}
let workflowDrawerBackground=null;
function workflowDrawerOpen(){return !!workflowDrawerBackground&&!$('workflow-select-panel').hidden}
function closeWorkflowDrawer(restoreFocus=false){
 const saved=workflowDrawerBackground;workflowDrawerBackground=null;
 const panel=$('workflow-select-panel'),trigger=$('workflow-select-toggle');
 panel.inert=true;panel.hidden=true;$('workflow-select-backdrop').hidden=true;trigger.setAttribute('aria-expanded','false');
 if(saved){for(const [node,inert] of saved)node.inert=inert;setSectionScrollLock(false,'workflow');if(restoreFocus&&approvedMode()&&!trigger.hidden&&!$('workspace').hidden)trigger.focus({preventScroll:true})}
}
function openWorkflowDrawer(){
 const panel=$('workflow-select-panel'),trigger=$('workflow-select-toggle');
 if(!approvedMode()||trigger.hidden||$('workspace').hidden)return false;
 if(workflowDrawerOpen())return true;
 closeNav();closePopovers();
 workflowDrawerBackground=[$('portal-topbar'),$('workspace')].map(node=>[node,Boolean(node.inert)]);
 for(const [node] of workflowDrawerBackground)node.inert=true;
 setSectionScrollLock(true,'workflow');panel.inert=false;panel.hidden=false;$('workflow-select-backdrop').hidden=false;trigger.setAttribute('aria-expanded','true');
 const options=Array.from($('workflow-select-options').children).filter(el=>!el.hidden&&!el.disabled);
 (options.find(b=>b.getAttribute('aria-pressed')==='true')||options[0]||$('workflow-select-close')).focus({preventScroll:true});return true
}
function toggleWorkflowDrawer(){if(workflowDrawerOpen())closeWorkflowDrawer(true);else openWorkflowDrawer()}
function workflowDrawerKey(e){
 if(!workflowDrawerOpen())return false;
 if(e.key==='Escape'){e.preventDefault?.();closeWorkflowDrawer(true);return true}
 if(e.key==='Tab'){const items=[$('workflow-select-close'),...Array.from($('workflow-select-options').children)].filter(el=>!el.hidden&&!el.disabled),first=items[0],last=items.at(-1),at=document.activeElement;if(first&&(e.shiftKey&&at===first||!e.shiftKey&&at===last||!items.includes(at))){e.preventDefault?.();(e.shiftKey?last:first).focus()}return true}
 if((e.metaKey||e.ctrlKey)&&String(e.key).toLowerCase()==='k'){e.preventDefault?.();return true}
 return false
}
function workflowDrawerOutside(e){if(workflowDrawerOpen()&&e.target?.nodeType&&!$('workflow-select-panel').contains(e.target)&&!$('workflow-select-toggle').contains(e.target))closeWorkflowDrawer(true)}
function closePopovers(except=''){closeWorkflowDrawer(false);for(const [toggle,panel] of popovers){if(panel===except)continue;$(panel).hidden=true;$(toggle).setAttribute('aria-expanded','false')}}
function togglePopover(toggle,panel){if($(toggle).hidden)return;let opening=$(panel).hidden;closePopovers();if(opening){$(panel).hidden=false;$(toggle).setAttribute('aria-expanded','true');if(panel==='account-popover')updateIdentity()}}
for(const [toggle,panel] of popovers)$(toggle).onclick=()=>togglePopover(toggle,panel);
$('workflow-select-toggle').onclick=toggleWorkflowDrawer;
$('workflow-select-close').onclick=()=>closeWorkflowDrawer(true);
$('workflow-select-backdrop').onclick=()=>closeWorkflowDrawer(true);
window.addEventListener('pagehide',()=>closeWorkflowDrawer(false));
$('workflow-select-toggle').onkeydown=e=>{if(e.key==='ArrowDown'||e.key==='ArrowUp'){e.preventDefault();if(!workflowDrawerOpen())openWorkflowDrawer()}};
$('workflow-select-options').onkeydown=e=>{if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;const options=Array.from($('workflow-select-options').children);if(!options.length)return;e.preventDefault();const at=options.indexOf(document.activeElement);const next=e.key==='Home'?0:e.key==='End'?options.length-1:(at+(e.key==='ArrowDown'?1:-1)+options.length)%options.length;options[next].focus()};
function svgIcon(type){const ns='http://www.w3.org/2000/svg',icon=document.createElementNS(ns,'svg');icon.setAttribute('viewBox','0 0 24 24');icon.setAttribute('fill','none');icon.setAttribute('stroke','currentColor');icon.setAttribute('stroke-width','1.7');icon.setAttribute('stroke-linecap','round');icon.setAttribute('stroke-linejoin','round');icon.setAttribute('aria-hidden','true');const path=(d)=>{const el=document.createElementNS(ns,'path');el.setAttribute('d',d);icon.append(el)};if(type==='search'){const ring=document.createElementNS(ns,'circle');ring.setAttribute('cx','10.5');ring.setAttribute('cy','10.5');ring.setAttribute('r','6.5');icon.append(ring);path('m16 16 5 5')}else if(type==='database'){const a=document.createElementNS(ns,'ellipse');a.setAttribute('cx','12');a.setAttribute('cy','5');a.setAttribute('rx','8');a.setAttribute('ry','3');icon.append(a);path('M4 5v7c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 12v7c0 1.7 3.6 3 8 3s8-1.3 8-3v-7')}else if(type==='check')path('m5 12 4 4L19 6');else if(type==='runs')path('m7 4 7 8-7 8M14 4l7 8-7 8');else if(type==='workflow')path('m7 10 5-5 5 5m-10 4 5 5 5-5');else if(type==='chevron')path('m9 6 6 6-6 6');else path('M4 6h16M4 12h16M4 18h16');return icon}
function setAvatar(img,show){if(!show){img.hidden=true;if(img.getAttribute('src')!==null)img.removeAttribute('src');delete img.dataset.avatarFailed;return}const src='/api/profile/avatar?v='+String(avatarNonce);if(img.dataset.avatarFailed===src){img.hidden=true;return}img.hidden=false;if(img.getAttribute('src')!==src){img.setAttribute('src',src);img.onerror=()=>{img.dataset.avatarFailed=src;img.hidden=true;img.removeAttribute('src')}}}
function updateIdentity(){updateDesktopPairUI();const j=workspaceData,email=typeof j?.email==='string'?j.email:'';for(const id of ['sidebar-email','selected-email','menu-email'])$(id).textContent=email||'My account';$('menu-username').textContent=profileData?.username||'My account';$('notification-status').textContent=j?.status==='pending'?'Account status: onboarding is not yet verified.':'';$('notification-badge').hidden=true;const has=Boolean(email&&profileData?.hasAvatar),menu=$('menu-avatar');setAvatar($('top-avatar'),has);setAvatar($('sidebar-avatar'),has);if(!has||!$('account-popover').hidden||menu.getAttribute('src')!==null)setAvatar(menu,has)}
function updateNav(){const q=$('nav-search').value.trim().toLowerCase(),full=workspaceRole(workspaceData)==='full',allowed=approvedMode();let matches=universal.syncNav(q)||0;if(!allowed||$('workflow-select-toggle').hidden)closeWorkflowDrawer(false);const video=universal.isVideo();for(const b of document.querySelectorAll('.nav-item[data-view]')){const v=b.dataset.view,authorized=(!['resources','api'].includes(v)||full)&&(v!=='users'||ownerAdminCap(workspaceData))&&(!['runs','assignments','upload'].includes(v)||allowed&&video)&&(v!=='upload'||full),visible=authorized&&(!q||labels[v].toLowerCase().includes(q));b.hidden=!visible;if(visible)matches++;let on=v===view;b.classList.toggle('active',on);if(on)b.setAttribute('aria-current','page');else b.removeAttribute('aria-current')}$('resource-label').hidden=!full;$('nav-no-results').hidden=matches>0}
function setView(next,initialFilter=''){if(!Object.hasOwn(labels,next))return;if(['resources','api'].includes(next)&&workspaceRole(workspaceData)!=='full'||next==='users'&&!ownerAdminCap(workspaceData))return;if(['runs','assignments','upload','pipeline'].includes(next)&&!approvedMode()||next==='upload'&&workspaceRole(workspaceData)!=='full')return;if(view!==next)desktopNavigation.capture(view,Boolean(filter)||runState!=='all'||runFormat!=='all',sectionScrollLock?.y);if(['runs','assignments','upload'].includes(next))universal.setVideo();if(view==='pipeline'&&next!=='pipeline')universal.suspend();const changed=view!==next,backward=next==='select'||next==='overview';if(changed){workflowReadEpoch++;cancelResourceRead(true);cancelUptimeRead(true)}if(changed&&(view==='assignments'||next==='assignments'))clearAssignmentPlan();if(changed&&(view==='users'||next==='users'))clearUserAdmin();view=next;filter=initialFilter;runState='all';runFormat='all';closePopovers();const wasOpen=$('menu').getAttribute('aria-expanded')==='true';closeNav();$('nav-search').value='';if(wasOpen)$('menu').focus({preventScroll:true});renderWorkspace();if(changed){desktopNavigation.restore(view,Boolean(initialFilter),Boolean(sectionScrollLock));transitionView($('workspace-content'),backward)}else if(initialFilter)desktopNavigation.restore(view,true,Boolean(sectionScrollLock));updateNav();kickPortalReads()}
function clearProfile(){creatorBadges.clear();profileData=null;profileState='unavailable';profileNotice='';profileNoticeError=false;profileMutationAt=-1;profileUsernameDraft=null;avatarNonce++;updateIdentity()}
function validProfile(j){if(!j||typeof j.hasAvatar!=='boolean'||!(j.username===null||typeof j.username==='string'&&/^[A-Za-z0-9][A-Za-z0-9._-]{2,31}$/.test(j.username)))return null;return {username:j.username,hasAvatar:j.hasAvatar}}
async function loadProfile(at){if(!workspaceData||at!==workspaceRefreshEpoch)return;profileState='loading';const controller=new AbortController(),deadline=setTimeout(()=>controller.abort(),30000);try{const {r,j}=await request('/api/profile',undefined,controller.signal);if(at!==workspaceRefreshEpoch||!workspaceData)return;if(r.status===401){showAuth();return}let p=r.ok?validProfile(j):null;if(p){profileData=p;profileState='ready'}else profileState='unavailable'}catch{if(at!==workspaceRefreshEpoch||!workspaceData)return;profileState='unavailable'}finally{clearTimeout(deadline)}if(at===workspaceRefreshEpoch&&workspaceData){updateIdentity();if(view==='account')renderWorkspace()}}
function profileError(status,code){const avatarErrors={avatar_dimensions:[400,'Profile image dimensions must be at most 2048 × 2048 pixels.'],avatar_format:[400,'Choose a JPEG, PNG or WebP image.'],avatar_invalid:[400,'Choose a valid still JPEG, PNG or WebP image.'],avatar_size:[413,'Profile image must be at most 1 MiB.'],avatar_storage:[409,'Profile image storage limit reached. Try a smaller picture.']};if(Object.hasOwn(avatarErrors,code)&&avatarErrors[code][0]===status)return avatarErrors[code][1];return ({400:'Please enter a valid username or image.',403:'This profile change was not allowed.',409:'Photo storage is temporarily full.',413:'Photo is too large. Use an image up to 1 MB.',429:'Too many changes. Please wait and try again.'})[status]||'Profile settings are temporarily unavailable. Please try again.'}
function profileSection(area,j){let box=make('section',undefined,'data-panel'),bar=make('div',undefined,'panel-bar');bar.append(make('h2','Account details'));box.append(bar);for(const [label,value] of [['Email',j.email||''],['Access',roleLabel(j)]]){let row=make('div',undefined,'account-row');row.append(make('span',label),make('strong',value));box.append(row)}area.append(box);
let settings=make('section',undefined,'data-panel'),title=make('div',undefined,'panel-bar');title.append(make('h2','Profile settings'));settings.append(title);const content=make('div',undefined,'settings-box');settings.append(content);area.append(settings);
if(profileState!=='ready'||!profileData){content.append(make('p',profileState==='loading'?'Loading profile settings…':'Profile settings are unavailable. Refresh to retry.','settings-note'));return}
const profileRow=make('div',undefined,'settings-profile-row'),photo=make('img',undefined,'profile-avatar'),placeholder=make('div',profileData.username?.slice(0,1).toUpperCase()||j.email?.slice(0,1).toUpperCase()||'A','profile-placeholder');photo.setAttribute('alt','Your profile photo');if(profileData.hasAvatar){setAvatar(photo,true);placeholder.hidden=true;photo.onerror=()=>{photo.hidden=true;placeholder.hidden=false;photo.removeAttribute('src')}}else photo.hidden=true;profileRow.append(photo,placeholder,make('p','Your profile photo is visible only to this account.','settings-note'));content.append(profileRow);
let usernameForm=make('form'),label=make('label','Username'),name=make('input'),save=make('button','Save username','primary');name.setAttribute('id','profile-username');label.setAttribute('for','profile-username');name.setAttribute('autocomplete','username');name.setAttribute('maxlength','32');name.value=profileUsernameDraft??profileData.username??'';name.oninput=()=>{if(workspaceRefreshEpoch===at&&workspaceData?.email===j.email&&view==='account'&&profileMutationAt!==at)profileUsernameDraft=name.value};name.placeholder='Username';save.type='submit';const usernameActions=make('div',undefined,'settings-actions');usernameActions.append(save);usernameForm.append(label,name,make('p','Use 3–32 letters, numbers, dots, underscores or hyphens. Leave empty to remove.','settings-note'),usernameActions);content.append(usernameForm);
let avatarForm=make('form'),fileLabel=make('label','Profile picture'),file=make('input'),upload=make('button','Upload photo','btn'),remove=make('button','Remove photo','btn');file.type='file';file.setAttribute('id','profile-photo');file.setAttribute('accept','image/jpeg,image/png,image/webp,image/heic,image/heif,.jpg,.jpeg,.png,.webp,.heic,.heif');fileLabel.setAttribute('for','profile-photo');upload.type='submit';remove.type='button';remove.disabled=!profileData.hasAvatar;const fileActions=make('div',undefined,'settings-actions');fileActions.append(upload,remove);avatarForm.append(fileLabel,file,make('p','JPG, PNG, WebP, HEIC or HEIF, maximum 1 MB; larger images are resized locally to fit within 2048 × 2048 pixels.','settings-note'),fileActions);content.append(avatarForm);
let notice=make('p',profileNotice,'settings-message');notice.dataset.error=String(profileNoticeError);notice.setAttribute('role','status');notice.setAttribute('id','profile-setting-status');content.append(notice);const at=workspaceRefreshEpoch;if(profileMutationAt===at){save.disabled=upload.disabled=remove.disabled=file.disabled=name.disabled=true;notice.textContent=profileNotice||'Saving…'}
const report=(m,error=false)=>{if(workspaceRefreshEpoch!==at||workspaceData?.email!==j.email)return;profileNotice=m;profileNoticeError=error;notice.textContent=m;notice.dataset.error=String(error);const visibleNotice=document.getElementById('profile-setting-status');if(visibleNotice&&visibleNotice!==notice&&view==='account'){visibleNotice.textContent=m;visibleNotice.dataset.error=String(error)}};
async function change(path,opts,msg,avatar=false,expectedUsername){if(profileMutationAt===at||!workspaceData||workspaceRefreshEpoch!==at||view!=='account')return;const email=workspaceData.email,viewEpoch=workflowReadEpoch,sessionCurrent=()=>at===workspaceRefreshEpoch&&workspaceData?.email===email,live=()=>sessionCurrent()&&view==='account'&&workflowReadEpoch===viewEpoch&&profileMutationAt===at;profileMutationAt=at;save.disabled=upload.disabled=remove.disabled=file.disabled=name.disabled=true;report('Saving…');let token=null;const seen=new Set(),endTime=Date.now()+120000;try{for(let phase=0;phase<15;phase++){if(!live()){if(sessionCurrent()){profileNotice='Profile update stopped. Refresh and review before retrying.';profileNoticeError=true}return}const remaining=endTime-Date.now();if(remaining<=0){report('Profile storage is still pending. Refresh and review before retrying.',true);return}const headers={...opts.headers,...(token?{'x-pidailey-profile-continuation':token}:{})},controller=new AbortController(),deadline=setTimeout(()=>controller.abort(),Math.min(30000,remaining));let r,out=null;try{r=await fetch(path,{cache:'no-store',credentials:'same-origin',...opts,headers,signal:controller.signal});try{out=await r.json()}catch{}}finally{clearTimeout(deadline)}if(!sessionCurrent())return;if(!live()){profileNotice='Profile update stopped. Refresh and review before retrying.';profileNoticeError=true;return}if(r.status===401){showAuth();return}if(r.status===202&&r.ok){if(!out||typeof out!=='object'||Array.isArray(out)||Object.keys(out).sort().join(',')!=='continuation,status'||out.status!=='pending'||typeof out.continuation!=='string'||!/^[a-f0-9]{64}$/.test(out.continuation)||seen.has(out.continuation)||phase===14||!live()){profileNotice='Profile storage remains pending. Refresh and review before retrying.';profileNoticeError=true;return}token=out.continuation;seen.add(token);report('Completing profile storage…');continue}const p=r.status===200&&r.ok?validProfile(out):null;if(!p){profileNotice=token&&r.status===409&&!(avatar&&out?.code==='avatar_storage')?'Profile storage changed. Refresh and review before retrying.':(!avatar&&r.status===409?'Profile storage changed. Refresh and review before retrying.':profileError(r.status,avatar?out?.code:null));profileNoticeError=true;return}if(!avatar&&p.username!==expectedUsername){profileNotice='Profile update could not be confirmed. Refresh and review before retrying.';profileNoticeError=true;return}profileData=p;if(avatar)avatarNonce++;else profileUsernameDraft=null;profileNotice=msg;profileNoticeError=false;updateIdentity();return}}catch{if(sessionCurrent()){profileNotice=Date.now()>=endTime?'Profile storage is still pending. Refresh and review before retrying.':'Connection interrupted. Refresh and review before retrying.';profileNoticeError=true}}finally{if(profileMutationAt===at)profileMutationAt=-1;if(sessionCurrent()&&view==='account')renderWorkspace()}}
usernameForm.onsubmit=e=>{e.preventDefault();if(profileMutationAt===at||workspaceRefreshEpoch!==at||workspaceData?.email!==j.email||view!=='account')return;const v=name.value.trim();profileUsernameDraft=name.value;if(v&&!/^[A-Za-z0-9][A-Za-z0-9._-]{2,31}$/.test(v)){report('Please enter a valid username.',true);return}return change('/api/profile',{method:'POST',headers:{'content-type':'application/json'},body:JSON.stringify({username:v||null})},'Username updated.',false,v||null)};
avatarForm.onsubmit=async e=>{e.preventDefault();const f=file.files?.[0];if(!f){report('Choose an image first.',true);return}const supported=['image/jpeg','image/png','image/webp'],eligible=[...supported,'image/jpg','image/heic','image/heif','','application/octet-stream'];if(!eligible.includes(String(f.type||'').toLowerCase())){report('Choose a JPEG, PNG, WebP, HEIC or HEIF still image.',true);return}if(!f.size||f.size>1048576){report('Choose a JPG, PNG, WebP, HEIC or HEIF image up to 1 MB.',true);return}const send=blob=>change('/api/profile/avatar',{method:'POST',headers:{'content-type':blob.type},body:blob},'Profile picture updated.',true);if(profileMutationAt===at||workspaceRefreshEpoch!==at||!workspaceData||view!=='account')return;profileMutationAt=at;save.disabled=upload.disabled=remove.disabled=file.disabled=name.disabled=true;report('Preparing photo…');let blob;try{blob=await normalizeProfileAvatar(f);if(!blob||!supported.includes(blob.type)||!blob.size||blob.size>1048576)throw Error('The converted photo exceeds the profile image limit.')}catch(err){if(at===workspaceRefreshEpoch&&workspaceData){profileNotice=err instanceof Error?err.message:'Unable to open this photo. Choose another image.';profileNoticeError=true}}finally{if(profileMutationAt===at)profileMutationAt=-1}if(at!==workspaceRefreshEpoch||!workspaceData||view!=='account')return;if(!blob||!supported.includes(blob.type)||!blob.size||blob.size>1048576||avatarForm.isConnected===false){renderWorkspace();return}return send(blob)};
remove.onclick=()=>change('/api/profile/avatar',{method:'DELETE'},'Profile picture removed.',true)}
function runSteps(r){return Array.isArray(r?.steps)?r.steps:[]}
function displayRunSteps(r){return runSteps(r).map(s=>{const review=finalReviewPresentation(r,s.id,s.state);return review&&review.state!==s.state?{...s,state:review.state}:s})}
function canonicalAgent(a){return a==='Muse/Subhajit'?'Muse':a}
function safeAgent(s){return ['Gemini','ChatGPT','Muse','Muse/Subhajit','Claude','Unassigned'].includes(s?.agent)?canonicalAgent(s.agent):null}

function stateKind(state){return ['done','completed','approved'].includes(state)?'done':['claimed','running'].includes(state)?'active':['blocked','failed'].includes(state)?'blocked':'other'}
function createMetric(label,value,tone='neutral'){let stat=make('div',undefined,'stat');stat.dataset.tone=value==='Unavailable'?'unknown':tone;stat.append(make('span',label,'metric-label'),make('strong',String(value),'metric-value'));return stat}
function stateLabel(state){return ({done:'Completed',completed:'Completed',approved:'Approved',claimed:'Claimed',running:'Running',blocked:'Blocked',failed:'Failed',pending:'Pending',ready:'Ready',paused:'Paused',skipped:'Skipped',cancelled:'Cancelled'})[state]||'Unavailable'}
function statusLabel(text,kind){let badge=make('span',text,'status-label');badge.dataset.kind=kind;return badge}
function runStatus(stages,run){if(!stages.length)return ['Unknown','other'];if(stages.some(s=>stateKind(s?.state)==='blocked'))return ['Needs attention','blocked'];if(stages.some(s=>stateKind(s?.state)==='active'))return ['Active','active'];if(stages.every(s=>doneStates.includes(s?.state)))return [finalReviewPresentation(run)?.verified?'Reviewed':'Resolved','done'];if(stages.some(s=>['pending','ready'].includes(s?.state)))return ['Waiting','other'];return ['Other','other']}
function resolvedCount(stages){return stages.filter(s=>doneStates.includes(s?.state)).length}
function makeSearch(placeholder='Search runs',cls='search'){let wrapper=make('label',undefined,cls),field=make('input');field.type='search';field.placeholder=placeholder;field.setAttribute('aria-label',placeholder);field.value=filter;wrapper.append(svgIcon('search'),field);return {wrapper,field}}
function heading(title,icon){const h=make('h2');if(icon)h.append(svgIcon(icon));h.append(make('span',title));return h}
function choice(options,value,label){const el=make('select');el.setAttribute('aria-label',label);for(const [id,name] of options){let o=make('option',name);o.value=id;el.append(o)}el.value=value;return el}
function statusChart(area,steps,title='Step outcomes'){let section=make('section',undefined,'chart-card');section.append(make('h2',title));const counts={done:0,active:0,blocked:0,other:0};for(const s of steps)counts[stateKind(s?.state)]++;const legend=make('div',undefined,'chart-legend'),bar=make('div',undefined,'status-chart');bar.setAttribute('role','img');bar.setAttribute('aria-label',Object.entries(counts).map(([key,v])=>key+': '+v).join(', '));for(const [key,label] of [['done','Completed'],['active','Active'],['blocked','Needs attention'],['other','Waiting / other']]){let item=make('span',undefined,'legend-item'),dot=make('i',undefined,'legend-mark');dot.dataset.kind=key;item.append(dot,make('span',label),make('strong',String(counts[key])));legend.append(item);if(steps.length&&counts[key]){let segment=make('span',undefined,'status-segment');segment.dataset.kind=key;segment.style.width=String(counts[key]/steps.length*100)+'%';bar.append(segment)}}section.append(legend);if(steps.length){section.append(bar,make('p','Current recorded step outcomes','chart-caption'))}else section.append(make('p','No recorded steps are available.','no-history'));area.append(section)}
function renderApiMonitor(area,openIds=[]){
 const section=make('section',undefined,'api-monitor-native');section.id='portal-api-monitor';resourcePanelElement=section;
 const escape=v=>String(v??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
 const nfmt=v=>typeof v==='number'&&Number.isFinite(v)?v.toLocaleString():'—',observed=v=>typeof v==='number'&&Number.isFinite(v)&&v>=0;
 const bytesfmt=v=>!observed(v)?'—':v<1024?nfmt(v)+' B':v<1048576?(v/1024).toFixed(1)+' KiB':v<1073741824?(v/1048576).toFixed(2)+' MiB':(v/1073741824).toFixed(2)+' GiB';
 const fmt=v=>v?new Date(v).toLocaleString(undefined,{month:'short',day:'numeric',hour:'2-digit',minute:'2-digit'}):'Not synced';
 const stat=(value,label)=>'<div class="stat"><strong>'+escape(value)+'</strong><span>'+escape(label)+'</span></div>';
 const monitorBadge=(kind,label)=>'<span class="monitor-badge monitor-'+(['up','down','warn','neutral'].includes(kind)?kind:'neutral')+'"><i aria-hidden="true"></i>'+escape(label)+'</span>';
 const pill=(_,label)=>'<span class="pill">'+escape(label)+'</span>';
 const allowed=()=>workspaceRole(workspaceData)==='full'&&approvedMode();
 const canonical=createApiMonitorPresentation({infra:apiData,esc:escape,fmt,pill,stat,monitorBadge,nfmt,bytesfmt,observed,monitorAccess:allowed,technicalWrite:allowed,canPoll:allowed});
 const panels=canonical.providerPanels('<p class="meta">Bot identity and signed notification setup.</p><a class="cf-link" href="https://console.pidailey.workers.dev/?app=pidailey&amp;view=api" target="_blank" rel="noopener noreferrer">Manage Discord</a> <a class="cf-link" href="https://console.pidailey.workers.dev/discord-privacy.html" target="_blank" rel="noopener noreferrer">Privacy notice</a>');panels.uptimerobot=uptimeMonitorMarkup(uptimeData,{busy:!!uptimeFlight});
 section.innerHTML=(!apiData?'<p class="meta">'+(resourceLoadState==='unavailable'?'API report unavailable. Refresh to retry.':'Open a provider to check saved observations.')+'</p>':'')+providerDirectory(panels,openIds);
 section.addEventListener('click',e=>{if(e.target.closest?.('[data-uptime-refresh]')){void readUptimeMonitor(true);return}if(e.target.closest?.('button[data-tab="cloudflare"]'))setView('resources')});
 area.append(section);
}
function renderResources(area){if(view==='resources'){const health=make('section',undefined,'data-panel uptime-health-card'),bar=make('div',undefined,'panel-bar'),content=make('div');bar.append(make('h2','Service health'));content.innerHTML=uptimeMonitorMarkup(uptimeData,{busy:!!uptimeFlight});content.addEventListener('click',e=>{if(e.target.closest?.('[data-uptime-refresh]'))void readUptimeMonitor(true)});health.append(bar,content);area.append(health)}let j=resourceData,section=make('section',undefined,'data-panel resource-panel'),bar=make('div',undefined,'panel-bar');resourcePanelElement=section;bar.append(heading('Cloudflare resource usage','database'));section.append(bar);if(!j||j.status!=='ok'){section.append(make('p',j?.status==='pending'?'Waiting for a verified resource report.':resourceLoadState==='idle'||resourceLoadState==='loading'?'Waiting for resource observation.':'Resource report unavailable. Refresh to retry.','empty'));area.append(section);return}
const value=(n,unit='')=>typeof n==='number'&&Number.isFinite(n)&&n>=0?n.toLocaleString()+unit:'Unavailable',count=n=>Number.isSafeInteger(n)&&n>=0;
const w=j.workers||{},today=w.today||{},last=w.last24h||{},d=j.d1||{};
const sections=j.sections||{},sectionState=key=>sections[key]?.status,sectionValue=(key,n,unit='')=>sectionState(key)==='unavailable'?'Unavailable':value(n,unit)+(sectionState(key)==='retained'&&typeof n==='number'&&Number.isFinite(n)&&n>=0?' · Last observed':'');
if(j.partial===true){section.append(make('p','Partial observation. Retained measurements are not current.','chart-caption'));const states=make('div',undefined,'resource-timestamp');for(const [key,label] of [['workerAnalytics','Worker analytics'],['workerInventory','Workers'],['d1Analytics','D1 analytics'],['d1Inventory','D1 databases'],['deployments','Deployments'],['cron','Cron triggers'],['build','Builds']]){const item=sections[key];if(item?.status==='retained'||item?.status==='unavailable'){const stamp=typeof item.observedAt==='string'&&Number.isFinite(Date.parse(item.observedAt))?new Date(item.observedAt).toLocaleString():null;states.append(make('span',label+': '+(item.status==='retained'?'Last observed'+(stamp?' '+stamp:''):'Unavailable')))}}section.append(states)}
const range=make('div',undefined,'range-filters'),select=choice([['today','Today (UTC)'],['last','Last 24 hours']],resourceRange,'Resource reporting period');range.append(make('label','Period'),select);section.append(range);
let metrics=make('div',undefined,'summary-grid resource-grid');section.append(metrics);
function drawMetrics(){const period=resourceRange==='today'?today:last,label=resourceRange==='today'?'today (UTC)':'last 24h';metrics.replaceChildren();for(const [name,val,tone] of [['Workers',sectionValue('workerInventory',w.count)],['Requests '+label,sectionValue('workerAnalytics',period.requests)],['Errors '+label,sectionValue('workerAnalytics',period.errors),sectionState('workerAnalytics')&&sectionState('workerAnalytics')!=='ok'?'neutral':count(period.errors)&&period.errors>0?'error':count(period.requests)&&period.requests>0&&period.errors===0?'good':'neutral'],['Subrequests (last 24h)',sectionValue('workerAnalytics',last.subrequests)],['CPU p50 (last 24h)',sectionValue('workerAnalytics',last.cpuP50Ms,' ms')],['CPU p99 (last 24h)',sectionValue('workerAnalytics',last.cpuP99Ms,' ms')],['D1 databases',sectionValue('d1Inventory',d.count)],['D1 storage',sectionValue('d1Inventory',d.storageBytes,' bytes')],['Cron triggers',sectionValue('cron',j.cron?.count)]])metrics.append(createMetric(name,val,tone));drawAggregate(period,label)}
let graph=make('div',undefined,'panel-body');section.append(graph);

function drawAggregate(period,label){graph.replaceChildren();let card=make('section',undefined,'chart-card');card.append(make('h2','Request outcomes '+label));let req=sectionState('workerAnalytics')==='unavailable'?null:period.requests,err=sectionState('workerAnalytics')==='unavailable'?null:period.errors;if(sectionState('workerAnalytics')==='retained')card.append(make('p','Last observed request outcomes; not current.','chart-caption'));const eligible=count(req)&&count(err)&&err<=req;let legend=make('div',undefined,'chart-legend');const entry=(label,n,kind)=>{let item=make('span',undefined,'legend-item'),dot=make('i',undefined,'legend-mark');dot.dataset.kind=kind;item.append(dot,make('span',label),make('strong',value(n)));return item};if(eligible){legend.append(entry('Without recorded errors',req-err,'done'),entry('Errors',err,err?'blocked':'other'));card.append(legend);if(req>0){let result=make('div',undefined,'status-chart');for(const [n,kind] of [[req-err,'done'],[err,'blocked']])if(n>0){let seg=make('span',undefined,'status-segment');seg.dataset.kind=kind;seg.style.width=n/req*100+'%';result.append(seg)}result.setAttribute('role','img');result.setAttribute('aria-label','Aggregate request outcomes: '+String(req-err)+' without recorded errors, '+String(err)+' errors');card.append(result,make('p','Recorded total: '+value(req)+' requests','chart-caption'))}else card.append(make('p','No requests recorded in this reporting period.','chart-caption'))}else{legend.append(entry('Total requests',req,'other'),entry('Errors',err,count(err)&&err>0?'blocked':'other'));card.append(legend,make('p','Request outcome breakdown unavailable.','chart-caption'))}card.append(make('p','Historical time-series is not available in this verified report.','no-history'));graph.append(card)}
select.onchange=()=>{if(['today','last'].includes(select.value)){resourceRange=select.value;drawMetrics()}};drawMetrics();
const stamp=typeof j.checkedAt==='string'&&Number.isFinite(Date.parse(j.checkedAt))?new Date(j.checkedAt).toLocaleString():'Unavailable';let timestamp=make('div',undefined,'resource-timestamp');timestamp.append(make('strong','Report timestamp'),make('span',stamp),make('span',stamp==='Unavailable'?'Timestamp unavailable':j.partial===true?'Partial report':'Verified report'));section.append(timestamp);area.append(section)}

function renderStep(s,run){const id=typeof s?.id==='string'?s.id:'',agent=safeAgent(s),mark=assignmentAgentMark(agent),review=finalReviewPresentation(run,id,s?.state);return renderActivityRow(make,{id,label:review?.label||(Object.hasOwn(assignmentRoleTitles,id)?assignmentRoleTitles[id]:id),agent:agent??'Unavailable',icon:mark.children[0],state:review?.state??s?.state,detail:review?.message})}
function portalLifecycleScope(){
 if(!workspaceData||!approvedMode()||!portalVisible())return null;
 const detail=view==='runs'?JSON.stringify((workspaceData.runs||[]).map(r=>[r.name,r.revision])):view==='pipeline'?universal.lifecycleScope():null;
 return detail===null?null:JSON.stringify([workspaceRefreshEpoch,workspaceData.email,workspaceRole(workspaceData),view,detail,view==='runs'?workspaceData?.runFreshness?.source_head:null]);
}
const uploadUI=createUploadUI({document,request,logos:uploadLogos,createSocialUI:createSocialOAuthUI,identity:()=>String(workspaceRefreshEpoch)+'|'+String(workspaceData?.email||'')+'|'+workspaceRole(workspaceData),canRead:()=>approvedMode()&&workspaceRole(workspaceData)==='full',active:()=>portalVisible()&&view==='upload',authLost:()=>showAuth()});
const visualQuality=createVisualQualityUI({document,fetch:(...a)=>fetch(...a),identity:()=>String(workspaceData?.email||'')+'|'+workspaceRole(workspaceData),readable:()=>approvedMode(),writable:()=>approvedMode()&&workspaceRole(workspaceData)==='full',active:()=>portalVisible()&&universal.visualQualityActive(),runs:()=>workspaceData?.runs||[],isReference:r=>r?.visual_style_eligible===true,authLost:()=>showAuth()});
const portalLifecycle=createRunLifecycleDialog({document,visualQualityChoice:()=>visualQuality.selected(),fetch:(...a)=>fetch(...a),scope:portalLifecycleScope,canRead:()=>portalLifecycleScope()!==null,canWrite:()=>workspaceRole(workspaceData)==='full',changed:()=>{if(workspaceData)renderWorkspace()},authLost:()=>showAuth(),blocked:message=>{portalLifecycleMessage=message;if(workspaceData)renderWorkspace()},completed:(action,pipeline,run,result)=>{portalLifecycleMessage=result?.drive_pending?(action==='create'?'Server setup is continuing automatically.':'Server operation remains pending.'):action==='repair-drive'?(result.revision===0?'Server cleanup verified.':'Server connection verified.'):action==='create'?'Run created. No agent was assigned.':'Run deleted.';if(pipeline==='video')void refreshWorkflowSaved(true);else void universal.refresh()}});
let portalLifecycleMessage='';
function portalLifecycleButton(label,handler){const b=make('button',label,'btn');b.type='button';b.onclick=handler;return b}
function portalCreatorBadge(record,pipeline,run,slot,revision=record?.revision,sourceHead=pipeline==='video'?workspaceData?.runFreshness?.source_head:null){const allowed=['full','read_only'].includes(workspaceRole(workspaceData)),fallback=allowed&&typeof portalLifecycle!=='undefined'?portalLifecycle.creatorRecord(pipeline,run,revision,sourceHead):null;return creatorBadges.badge(make,record,{pipeline,run,allowed,slot,fallback})}
function portalLifecycleRepairControls(panel,opts){
 const pending=portalLifecycle.repairs(opts.pipeline);if(!pending.length)return;
 const controls=make('div',undefined,'run-lifecycle-controls');
 for(const repair of pending){const label=(repair.revision===0?'Clean up server':'Connect server')+' · '+repair.run+(pending.filter(x=>x.run===repair.run).length>1?' · '+repair.creationInstance.slice(-8):'');controls.append(portalLifecycleButton(label,()=>portalLifecycle.open({...opts,...repair,action:'repair-drive'})))}
 panel.append(make('p','Pending server connections','meta'),controls);
}
function portalLifecycleControls(panel,opts){
 if(!opts||!approvedMode())return;
 const {pipeline,run,revision}=opts,controls=make('div',undefined,'run-lifecycle-controls');
 if(portalLifecycle.mayCreate())controls.append(portalLifecycleButton('Create run',()=>portalLifecycle.open({...opts,action:'create'})));
 if(run&&portalLifecycle.mayDelete(pipeline,run,revision))controls.append(portalLifecycleButton('Delete run',()=>portalLifecycle.open({...opts,action:'delete'})));
 if(run&&portalLifecycle.serverConnected(pipeline,run,revision)){const indicator=make('span','Server','run-server-indicator');indicator.setAttribute('aria-label','Server connected');controls.prepend(indicator)}else if(run&&portalLifecycle.serverConnecting(pipeline,run,revision)){const indicator=make('span','Server','run-server-indicator pending');indicator.setAttribute('aria-label','Server connecting');controls.prepend(indicator)}if(controls.children.length)panel.append(controls);portalLifecycleRepairControls(panel,opts);
}
function nativeLifecycleTarget(r){const key=portalLifecycleScope();return {pipeline:'video',run:r?.name,revision:r?.revision,owns:()=>portalLifecycleScope()===key&&view==='runs'&&(!r||workspaceData?.runs?.some(x=>x.name===r.name&&x.revision===r.revision))}}
function renderRunCard(r,list){let row=make('article',undefined,'run'),header=make('div',undefined,'run-head'),stages=displayRunSteps(r),complete=resolvedCount(stages),badges=make('div',undefined,'run-badges');if(portalLifecycle.serverConnected('video',r.name,r.revision,workspaceData?.runFreshness?.source_head)){const indicator=make('span','Server','run-server-indicator');indicator.setAttribute('aria-label','Server connected');badges.append(indicator)}else if(portalLifecycle.serverConnecting('video',r.name,r.revision)){const indicator=make('span','Server','run-server-indicator pending');indicator.setAttribute('aria-label','Server connecting');badges.append(indicator)}badges.append(make('span',r.format||'workflow','type-tag'),statusLabel(...runStatus(stages,r)));const heading=make('div',undefined,'run-heading-with-creator');heading.append(make('strong',typeof r.name==='string'?r.name:'Unnamed run'),portalCreatorBadge(r,'video',r.name,'portal-video-card'));header.append(heading,badges);row.append(header);const handoff=draftHandoffPresentation(r);if(handoff)row.append(make('p',handoff.message,handoff.blocked?'notice':'meta'));if(portalLifecycle.mayDelete('video',r.name,r.revision)){const target=nativeLifecycleTarget(r),actions=make('div',undefined,'run-lifecycle-controls');actions.append(portalLifecycleButton('Delete run',()=>portalLifecycle.open({...target,action:'delete'})));row.append(actions)}if(stages.length){const details=make('div',undefined,'progress-details');details.append(make('span',complete+' of '+stages.length+' steps resolved'),make('strong',Math.round(complete/stages.length*100)+'%'));row.append(details);let progress=make('div',undefined,'progress-track');progress.setAttribute('aria-label',complete+' of '+stages.length+' steps resolved');progress.setAttribute('role','progressbar');progress.setAttribute('aria-valuemin','0');progress.setAttribute('aria-valuemax',String(stages.length));progress.setAttribute('aria-valuenow',String(complete));let fill=make('span');fill.style.width=complete/stages.length*100+'%';progress.append(fill);row.append(progress);let steps=make('div',undefined,'steps');for(let s of stages)steps.append(renderStep(handoff?.blocked&&handoff.pending.includes(s.id)&&s.state==='ready'?{...s,state:'blocked'}:s,r));row.append(steps)}else row.append(make('p','No recorded steps.','hint'));list.append(row)}
function renderRuns(area,runs){let panel=make('section',undefined,'data-panel card-runs'),title=make('div',undefined,'panel-bar');title.append(heading('Shared runs','runs'));if(portalLifecycle.mayCreate()){const target=nativeLifecycleTarget(null);title.append(portalLifecycleButton('Create run',()=>portalLifecycle.open({...target,action:'create'})))}panel.append(title);portalLifecycleRepairControls(panel,nativeLifecycleTarget(null));let filters=make('div',undefined,'filter-bar'),search=makeSearch('Search runs'),formats=[...new Set(runs.map(r=>r.format).filter(s=>typeof s==='string'))].sort(),statusSelect=choice([['all','All statuses'],['active','Active'],['done','Completed'],['blocked','Needs attention'],['other','Waiting / other']],runState,'Filter run status'),formatSelect=choice([['all','All formats'],...formats.map(f=>[f,f])],runFormat,'Filter run format');filters.append(search.wrapper,statusSelect,formatSelect);panel.append(filters);let list=make('div',undefined,'run-list');panel.append(list);area.append(panel);function renderRows(){list.replaceChildren();let needle=filter.toLowerCase(),items=runs.filter(r=>(r.name||'').toLowerCase().includes(needle)&&(runFormat==='all'||r.format===runFormat)&&(runState==='all'||(runState==='done'?displayRunSteps(r).length>0&&displayRunSteps(r).every(s=>doneStates.includes(s?.state)):displayRunSteps(r).some(s=>stateKind(s.state)===runState))));if(!items.length){list.append(make('p',runs.length?'No matching runs.':emptyWorkflowMessage(),'empty'));creatorBadges.hydrate($('workspace-content'));return}for(const r of items)renderRunCard(r,list);creatorBadges.hydrate($('workspace-content'))}search.field.oninput=()=>{filter=search.field.value;renderRows()};statusSelect.onchange=()=>{runState=statusSelect.value;renderRows()};formatSelect.onchange=()=>{runFormat=formatSelect.value;renderRows()};renderRows()}
function renderHome(area,runs,role){let hero=make('section',undefined,'home-hero'),search=makeSearch('Search runs','home-search');hero.append(search.wrapper);area.append(hero);let sectionTitle=make('h2',undefined,'home-section-title');sectionTitle.append(svgIcon('runs'),make('span','Shared runs'),make('span',String(runs.length>0||sourceRunFreshness(workspaceData).verified?runs.length:'—'),'count'));area.append(sectionTitle);let list=make('div',undefined,'home-run-list');area.append(list);
function renderHomeList(){list.replaceChildren();const q=search.field.value.toLowerCase().trim(),items=runs.filter(r=>(r.name||'').toLowerCase().includes(q));if(!items.length){list.append(make('p',runs.length?'No matching runs.':emptyWorkflowMessage(),'empty'));creatorBadges.hydrate($('workspace-content'));return}for(const r of items){let row=make('button',undefined,'home-run'),text=make('span');row.type='button';const stages=displayRunSteps(r);text.append(make('strong',r.name),make('small',stages.length?resolvedCount(stages)+' of '+stages.length+' steps resolved':'No recorded steps'),portalCreatorBadge(r,'video',r.name,'portal-home-run'));row.append(svgIcon('runs'),text,statusLabel(...runStatus(stages,r)),svgIcon('chevron'));row.onclick=()=>setView('runs',r.name);list.append(row)}creatorBadges.hydrate($('workspace-content'))}search.field.oninput=()=>{filter=search.field.value;renderHomeList()};renderHomeList();let metrics=make('div',undefined,'summary-grid overview-summary'),steps=runs.flatMap(displayRunSteps),finished=steps.filter(s=>stateKind(s?.state)==='done').length,known=runs.length>0||sourceRunFreshness(workspaceData).verified;for(const [label,v] of [['Shared runs',runs.length],['Completed steps',finished],['Active steps',steps.filter(s=>stateKind(s?.state)==='active').length]])metrics.append(createMetric(label,known?v:'—'));area.append(metrics);if(known)statusChart(area,steps);else area.append(make('p','Step outcomes unavailable until the workflow snapshot is verified.','meta'));if(role==='full')renderResources(area)}

let assignmentRun='',assignmentPhase='idle',assignmentPlan=null,assignmentMessage='',assignmentError=false,assignmentEpoch=0,assignmentReadBusy=false,assignmentReadController=null;
const pendingAssignmentChoices=new Map();let assignmentReviewTarget=null,assignmentOpenId=null,assignmentFocusId=null,assignmentRepaintPending=false;
const assignmentPath=run=>'/api/assignment-plan?run='+encodeURIComponent(run);
const assignmentString=(value)=>typeof value==='string'&&value.trim().length>0&&value.length<=160;
function validAssignmentPlan(j,run){const source=assignmentWorkflow(run),validFormat=({7:'short',8:'video',9:'clip'})[source.version],fixed=fixedWorkflow(source.version,source.route),order=fixed&&Object.keys(fixed);if(!validFormat||source.format!==validFormat||!fixed)return false;if(fixed?j?.workflow_version!==source.version||source.version===8&&j.workflow_route!==source.route:[7,8,9].includes(j?.workflow_version))return false;if(fixed){const rows=Array.isArray(j.layers)?j.layers.flatMap(l=>Array.isArray(l.assignments)?l.assignments:[]):[];if(rows.some(a=>a.required_agent!==fixed[a.step_id]||[a.effective_agent,a.canonical_agent,a.planned_agent].some(x=>x!=null&&!['Gemini','ChatGPT','Claude','Muse'].includes(canonicalAgent(x)))||!Array.isArray(a.eligible_agents)||a.eligible_agents.length>4||a.eligible_agents.some(x=>!['Gemini','ChatGPT','Claude','Muse'].includes(canonicalAgent(x.agent_id)))||new Set(a.eligible_agents.map(x=>canonicalAgent(x.agent_id))).size!==a.eligible_agents.length))return false;if(rows.length!==order.length||!order.every((id,i)=>rows.filter(a=>a.step_id===id&&Array.isArray(a.deps)&&a.deps.length===(i?1:0)&&(!i||a.deps[0]===order[i-1])).length===1))return false}const seen=new Set(),steps=new Set();return j?.ok===true&&j.mode==='shadow'&&j.run_id===run&&Number.isSafeInteger(j.plan_revision)&&j.plan_revision>=0&&Number.isSafeInteger(j.source_revision)&&j.source_revision>=0&&typeof j.fresh==='boolean'&&(j.manual_available===undefined||typeof j.manual_available==='boolean')&&(j.source_review===undefined||typeof j.source_review==='string'&&/^[0-9a-f]{64}$/.test(j.source_review))&&Array.isArray(j.layers)&&j.layers.length<=100&&j.layers[0]?.assignments?.[0]?.step_id===(order?.[0]||'01-reference')&&j.layers.every(layer=>assignmentString(layer?.layer_id)&&Array.isArray(layer.assignments)&&layer.assignments.length<=100&&layer.assignments.every(a=>assignmentString(a?.assignment_id)&&!seen.has(a.assignment_id)&&(seen.add(a.assignment_id),true)&&Object.hasOwn(assignmentRoleTitles,a.step_id)&&!steps.has(a.step_id)&&(steps.add(a.step_id),true)&&['pending','claimed','done','blocked','ready','paused'].includes(a.state)&&(a.shadow_state===null||['queued','leased','retry_wait','shadow_done','dead','superseded'].includes(a.shadow_state))&&['unassigned','planned','authorized','needs_review'].includes(a.selection_state)&&Array.isArray(a.deps)&&a.deps.every(d=>Object.hasOwn(assignmentRoleTitles,d))&&Array.isArray(a.eligible_agents)&&a.eligible_agents.length<=100&&a.eligible_agents.every(agent=>assignmentString(agent?.agent_id)&&['verified','unknown','unavailable'].includes(agent.availability)&&['verified','unknown','incompatible'].includes(agent.capability_status)&&typeof agent.selectable==='boolean')&&(a.planned_agent===null||assignmentString(a.planned_agent))))}
function abortAssignmentRead(){assignmentReadController?.abort();assignmentReadController=null}
function clearAssignmentPlan(){assignmentReviewTarget=null;assignmentOpenId=null;assignmentFocusId=null;assignmentRepaintPending=false;abortAssignmentRead();assignmentEpoch++;assignmentReadBusy=false;pendingAssignmentChoices.clear();assignmentRun='';assignmentPhase='idle';assignmentPlan=null;assignmentMessage='';assignmentError=false}
function assignmentVisible(){return view==='assignments'&&approvedMode()&&!$('workspace').hidden&&document.visibilityState==='visible'&&(typeof navigator==='undefined'||navigator.onLine!==false)}
function staleAssignment(at,seq,run){return at!==workspaceRefreshEpoch||seq!==assignmentEpoch||assignmentRun!==run||!assignmentVisible()}
async function loadAssignmentPlan(run,paint=true,message='',error=false,reviewId=null,focusOnReady=false){
 if(!assignmentVisible()||!assignmentString(run)||!selectableAssignmentRun(run))return false;
 if(assignmentReadBusy&&assignmentRun===run)return false;
 const sameRun=assignmentRun===run,old=sameRun?assignmentPlan:null,at=workspaceRefreshEpoch,seq=++assignmentEpoch;abortAssignmentRead();assignmentRun=run;assignmentReadBusy=true;
 // Keep the selected run's list and scroll geometry while its explicit review is in flight.
 const reviewing=!!(reviewId&&old);assignmentOpenId=null;assignmentFocusId=null;assignmentReviewTarget=reviewing?reviewId:null;
 assignmentPhase='loading';assignmentPlan=reviewing?old:null;if(!sameRun||reservedDraftRun(run))pendingAssignmentChoices.clear();
 if(!reviewing){assignmentMessage=message;assignmentError=error}
 if(paint)renderWorkspace();
 let success=false;
 try{
  const {r,j}=await readSavedAssignment(run);if(staleAssignment(at,seq,run))return false;
  if(r.status===401){showAuth();return false}
  if(r.ok&&validAssignmentPlan(j,run)){
   const observedRevision=workspaceData?.runs?.find(r=>r.name===run)?.revision,minimum=Math.max(old?.source_revision||0,Number.isSafeInteger(observedRevision)?observedRevision:0);
   if(!reservedDraftRun(run)&&j.source_revision<minimum){assignmentPlan=old&&old.source_revision>=minimum?old:null;assignmentMessage='Waiting for the confirmed GitHub revision. Refresh again when ready.';assignmentError=false}
   else{assignmentPlan=j;if(!reservedDraftRun(run)){for(const [id,value] of pendingAssignmentChoices){const row=j.layers.flatMap(l=>l.assignments).find(a=>a.assignment_id===id);if(row&&chosenAssignment(row)===value)pendingAssignmentChoices.delete(id)}}if(!j.fresh&&(reservedDraftRun(run)||!manualPlanAvailable(j))){assignmentMessage='Plan source not verified. Refresh before applying.';assignmentError=true}}
   assignmentPhase='ready';success=true
  }else{
   assignmentPlan=null;assignmentPhase='unavailable';assignmentMessage=r.status===403?'Assignment-plan access changed. Refresh your account.':r.status===404?'No verified assignment plan for this run. Refresh to retry.':'Assignment planning is unavailable for this run.';assignmentError=true
  }
 }catch{if(staleAssignment(at,seq,run))return false;assignmentPlan=null;assignmentPhase='unavailable';assignmentMessage='Connection interrupted. Retry assignment planning.';assignmentError=true}
 finally{if(seq===assignmentEpoch)assignmentReadBusy=false}
 if(!staleAssignment(at,seq,run)){
  const stillReviewing=reviewId&&assignmentReviewTarget===reviewId;assignmentReviewTarget=null;
  if(success&&stillReviewing&&assignmentPlan?.layers.flatMap(l=>l.assignments).some(a=>a.assignment_id===reviewId&&assignmentEditable(a,assignmentPlan))){
   assignmentOpenId=reviewId;assignmentFocusId=focusOnReady?reviewId:null;assignmentMessage='';assignmentError=false
  }else if(success&&stillReviewing&&!assignmentMessage.startsWith('Waiting for the confirmed GitHub revision')){
   assignmentMessage='Assignment cannot be edited in the current verified state.';assignmentError=true
  }
  renderWorkspace()
 }return success
}
async function readSavedAssignment(run){const controller=typeof AbortController==='function'?new AbortController():null;assignmentReadController=controller;let timer;try{const pending=request(assignmentPath(run),undefined,controller?.signal);return await(typeof setTimeout==='function'?Promise.race([pending,new Promise((_,reject)=>{timer=setTimeout(()=>{controller?.abort();reject(Error('Plan read timed out'))},8000)})]):pending)}finally{if(timer!==undefined)clearTimeout(timer);if(assignmentReadController===controller)assignmentReadController=null}}
function assignmentStatus(a){return ({unassigned:'Unassigned',planned:'Planned',authorized:'Authorized',needs_review:'Needs review'})[a.selection_state]||'Unassigned'}
function assignmentEditable(a,p){return workspaceRole(workspaceData)==='full'&&a.state==='pending'&&!['leased','retry_wait','shadow_done','dead','superseded'].includes(a.shadow_state)&&assignmentPhase==='ready'&&!reservedDraftRun(assignmentRun)&&manualPlanAvailable(p)}
function assignmentReviewable(a,p){return workspaceRole(workspaceData)==='full'&&!reservedDraftRun(assignmentRun)&&assignmentPhase==='ready'&&!assignmentReadBusy&&a.state==='pending'&&!['leased','retry_wait','shadow_done','dead','superseded'].includes(a.shadow_state)&&!assignmentEditable(a,p)&&p.fresh===false&&typeof p.source_head==='string'&&/^[a-f0-9]{40}$/.test(p.source_head)}
function manualPlanAvailable(p){return p?.manual_available===true&&/^[a-f0-9]{64}$/.test(p.source_review||'')&&/^[a-f0-9]{40}$/.test(p.source_head||'')}
function availableAgent(agent){return agent?.selectable===true&&agent.availability!=='unavailable'&&agent.capability_status!=='incompatible'}
function chosenAssignment(row){return canonicalAgent(row.canonical_agent||null)}
function eligibleChoices(row){const choices=new Map();for(const a of row.eligible_agents){if(!['Gemini','ChatGPT','Claude','Muse'].includes(canonicalAgent(a.agent_id)))continue;const id=canonicalAgent(a.agent_id);if(!choices.has(id)||a.agent_id===id)choices.set(id,a)}return choices}
function makeAgentSelect(row){let select=make('select');select.setAttribute('aria-label','Select agent for '+row.assignment_id);const unassigned=make('option','Unassigned');unassigned.value='';select.append(unassigned);let seen=new Set();for(const [id,a] of eligibleChoices(row)){seen.add(id);const reason=a.availability==='unavailable'?' (unavailable)':a.capability_status==='incompatible'?' (incompatible)':'',opt=make('option',id+reason);opt.value=id;opt.disabled=!availableAgent(a);select.append(opt)}for(const id of ['Gemini','ChatGPT','Claude','Muse'])if(!seen.has(id)){const opt=make('option',id);opt.value=id;opt.disabled=true;select.append(opt);seen.add(id)}const existing=chosenAssignment(row);if(existing&&!seen.has(existing)){let recorded=make('option',existing+' (recorded)');recorded.value=existing;recorded.disabled=true;select.append(recorded)}select.value=pendingAssignmentChoices.has(row.assignment_id)?pendingAssignmentChoices.get(row.assignment_id)||'':existing||'';return select}
function assignmentChoiceValid(row,value){const existing=chosenAssignment(row);return value===null?existing!==null:typeof value==='string'&&value!==existing&&availableAgent(eligibleChoices(row).get(value))}
function stagedAssignmentChanges(plan){return [...pendingAssignmentChoices].map(([assignment_id,agent_id])=>({assignment_id,agent_id}))}
function canCommitAssignments(plan){return assignmentVisible()&&plan===assignmentPlan&&assignmentPhase==='ready'&&!reservedDraftRun(assignmentRun)&&manualPlanAvailable(plan)&&pendingAssignmentChoices.size>0&&stagedAssignmentChanges(plan).every(c=>{const row=plan.layers.flatMap(l=>l.assignments).find(a=>a.assignment_id===c.assignment_id);return row&&assignmentEditable(row,plan)&&assignmentChoiceValid(row,c.agent_id)})}
async function publishManualAssignments(plan,run){
 if(!canCommitAssignments(plan)||run!==assignmentRun)return;
 const changes=stagedAssignmentChanges(plan);
 abortAssignmentRead();const at=workspaceRefreshEpoch,seq=++assignmentEpoch;assignmentReadBusy=false;assignmentOpenId=null;assignmentPhase='saving';assignmentMessage='Committing assignments…';assignmentError=false;renderWorkspace();
 try{
  const {r,j}=await request('/api/manual-assignment?run='+encodeURIComponent(run),{changes,expected_source_revision:plan.source_revision,expected_source_review:plan.source_review,confirmed:true});
  if((at!==workspaceRefreshEpoch||seq!==assignmentEpoch||assignmentRun!==run||view!=='assignments'))return;
  if(r.status===401){showAuth();return}
  if(r.status===403){assignmentPlan=null;pendingAssignmentChoices.clear();assignmentPhase='unavailable';assignmentMessage='Assignment access changed. Refresh your account.';assignmentError=true}
  else{
   const proof=r.ok&&j?.ok===true&&Array.isArray(j.changes)&&j.changes.length===changes.length&&changes.every(c=>j.changes.filter(x=>x.assignment_id===c.assignment_id&&x.canonical_agent===c.agent_id).length===1)&&j.execution_authorized===false&&/^[a-f0-9]{40}$/.test(j.source_head||'')&&Number.isSafeInteger(j.source_revision)&&((j.publication==='committed'&&j.source_revision===plan.source_revision+1&&j.source_head!==plan.source_head)||(j.publication==='unchanged'&&j.source_revision===plan.source_revision&&j.source_head===plan.source_head));
   if(proof){
    const published=new Map(j.changes.map(c=>[c.assignment_id,c.canonical_agent]));
    assignmentPlan={...plan,fresh:false,manual_available:false,source_revision:j.source_revision,source_head:j.source_head,layers:plan.layers.map(layer=>({...layer,assignments:layer.assignments.map(a=>published.has(a.assignment_id)?{...a,canonical_agent:published.get(a.assignment_id),effective_agent:null}:a)}))};
    pendingAssignmentChoices.clear();assignmentPhase='ready';assignmentMessage=(j.publication==='unchanged'?'Assignments unchanged.':'Assignments committed.')+' GitHub revision '+j.source_revision+'.';assignmentError=false;
   }else{assignmentPlan={...plan,fresh:false,manual_available:false};assignmentPhase='ready';assignmentMessage=r.status===409?'Assignment source changed. Refresh plan and review staged choices before retrying.':'Publication not confirmed. Refresh plan and review staged choices before retrying.';assignmentError=true}
  }
 }catch{if((at!==workspaceRefreshEpoch||seq!==assignmentEpoch||assignmentRun!==run||view!=='assignments'))return;assignmentPlan={...plan,fresh:false,manual_available:false};assignmentPhase='ready';assignmentMessage='Connection interrupted. Publication not confirmed; refresh plan and review staged choices before retrying.';assignmentError=true}
 if(!(at!==workspaceRefreshEpoch||seq!==assignmentEpoch||assignmentRun!==run||view!=='assignments'))renderWorkspace()
}
function recordedAssignmentHistory(panel,run){let box=make('div',undefined,'assignment-history'),h=make('h2','Recorded assignments');box.append(h,make('p','These are recorded workflow steps.','hint'));const steps=runSteps(run);if(!steps.length)box.append(make('p','No recorded assignments.','empty'));else for(const s of steps)box.append(renderStep(s,run));panel.append(box)}

const reservedDraftRun=run=>typeof run==='string'&&run.startsWith('draft-');
const selectableAssignmentRun=run=>!reservedDraftRun(run)&&workspaceData?.runs?.some(r=>r.name===run);
const assignmentRoleTitles={"01-reference":"Reference","02-voiceover":"Voiceover","03-production":"Production & QA","04-upload":"Upload","01-research":"Research","02-storyboard":"Storyboard","03-voiceover":"Voiceover","04-assembly":"Assembly","05-render":"Render & QA","06-upload":"Upload","01-autoclip":"AutoClip","02-upload":"Upload"};
function fixedWorkflow(version,route){return version===7||version===8&&route==='reference'?{'01-reference':'ChatGPT','02-voiceover':'Gemini','03-production':'ChatGPT','04-upload':'Claude'}:version===8&&route==='topic'?{'01-research':'Gemini','02-storyboard':'ChatGPT','03-voiceover':'Gemini','04-assembly':'ChatGPT','05-render':'ChatGPT','06-upload':'Claude'}:version===9?{'01-autoclip':'Muse','02-upload':'Claude'}:null}
function assignmentWorkflow(run){return workspaceData?.runs?.find(r=>r.name===run)||{}}
function assignmentTaskTitle(a,run){return finalReviewPresentation(run,a.step_id,a.state)?.label||(Object.hasOwn(assignmentRoleTitles,a.step_id)?assignmentRoleTitles[a.step_id]:a.step_id)}
function assignmentAgentMark(agent){agent=canonicalAgent(agent);const mark=make('span',undefined,'assignment-mark'),icons={Gemini:'gemini',ChatGPT:'chatgpt',Claude:'claude',Muse:'muse'};mark.dataset.agent=agent||'none';mark.setAttribute('aria-hidden','true');if(Object.hasOwn(icons,agent)){const icon=make('img');icon.setAttribute('src','/agent-icons/'+icons[agent]+'.png');icon.setAttribute('alt','');icon.setAttribute('aria-hidden','true');mark.append(icon)}else mark.textContent='—';return mark}
function renderAssignments(area,runs){let panel=make('section',undefined,'data-panel assignment-panel'),bar=make('div',undefined,'panel-bar');bar.append(heading('Assignments','runs'));panel.append(bar);area.append(panel);let realOptions=[],seen=new Set();for(const r of runs){if(!assignmentString(r?.name)||seen.has(r.name)||reservedDraftRun(r.name))continue;seen.add(r.name);realOptions.push([r.name,r.name])}
if(assignmentRun&&!seen.has(assignmentRun))clearAssignmentPlan();if(!assignmentRun&&realOptions.length)void loadAssignmentPlan(realOptions[0][0],false);
const runSelect=choice([['','Select a run'],...realOptions],assignmentRun,'Assignment run'),toolRow=make('div',undefined,'filter-bar assignment-controls');runSelect.disabled=!realOptions.length||assignmentPhase==='saving'||pendingAssignmentChoices.size>0;runSelect.onchange=()=>{if(runSelect.disabled)return;if(runSelect.value){if(selectableAssignmentRun(runSelect.value))void loadAssignmentPlan(runSelect.value,true)}else{clearAssignmentPlan();renderWorkspace()}};toolRow.append(make('span','Run'),runSelect);const retry=make('button','Refresh plan','btn');retry.type='button';retry.disabled=!assignmentRun||assignmentPhase==='loading'||assignmentPhase==='saving'||assignmentReadBusy;retry.onclick=()=>loadAssignmentPlan(assignmentRun);toolRow.append(retry);panel.append(toolRow);const draft=draftHandoffPresentation(runs.find(r=>r.name===assignmentRun));if(draft)panel.append(make('p',draft.message,draft.blocked?'notice':'meta'));
const planStatus=make('p',assignmentMessage,'assignment-status');planStatus.dataset.error=String(assignmentError);planStatus.setAttribute('role','status');panel.append(planStatus);
if(assignmentPhase==='loading'&&!assignmentPlan){panel.append(make('p','Loading your assignment plan…','empty'));return}
if(assignmentPhase==='saving'&&!assignmentPlan){panel.append(make('p','Saving assignments…','empty'));return}
const p=assignmentPlan,run=runs.find(r=>r.name===assignmentRun);if(!p){if(run&&!reservedDraftRun(assignmentRun))recordedAssignmentHistory(panel,run);else if(!assignmentRun)panel.append(make('p','No runs available. Create a run in Runs.','empty'));return}
const note=make('p',workspaceRole(workspaceData)==='full'?'Select agents, then Commit all changes. No automatic agent dispatch.':'Read-only: recorded assignments are visible.','assignment-note');panel.append(note);
{
 // A single reserved status strip prevents revision/result copy from shifting the rows.
 planStatus.classList.add('assignment-live-status');
 let label=assignmentMessage;
 if(!label)label='GitHub revision '+p.source_revision;
 if(!assignmentReviewTarget&&workspaceRole(workspaceData)==='full'&&!manualPlanAvailable(p)&&!p.layers.some(l=>l.assignments.some(a=>assignmentReviewable(a,p)))&&!assignmentMessage)label='Manual assignment publishing is unavailable.';
 planStatus.textContent=label
}
if(!p.layers.length){panel.append(make('p','No assignment layers are available in this plan.','empty'));return}
const list=make('div',undefined,'assignment-list');let closeOpen=null,reviewFocus=null,commitButton=null,discardButton=null,stagedCount=null;
 const voiceWarning=make('p','','assignment-review-note');voiceWarning.hidden=true;panel.append(voiceWarning);const independentVoiceWarning=()=>{const topic=p.workflow_version===8&&p.workflow_route==='topic',rows=p.layers.flatMap(l=>l.assignments),assigned=id=>{const row=rows.find(a=>a.step_id===id);return row?(pendingAssignmentChoices.has(row.assignment_id)?pendingAssignmentChoices.get(row.assignment_id):chosenAssignment(row)):null},a=assigned(topic?'03-voiceover':'02-voiceover'),b=assigned(topic?'04-assembly':'03-production');return ['Gemini','ChatGPT','Claude','Muse'].includes(a)&&a===b?'Independent voice review requires a different reviewer. Reassign before production.':''};const updateBatch=()=>{const message=independentVoiceWarning();voiceWarning.textContent=message;voiceWarning.hidden=!message;if(!commitButton)return;commitButton.disabled=!canCommitAssignments(p);discardButton.disabled=assignmentPhase==='saving'||!pendingAssignmentChoices.size;stagedCount.textContent=pendingAssignmentChoices.size+' staged';runSelect.disabled=assignmentPhase==='saving'||pendingAssignmentChoices.size>0;};
 if(workspaceRole(workspaceData)==='full'){
 const batchBar=make('div',undefined,'assignment-batch-controls');stagedCount=make('span',undefined,'meta');commitButton=make('button','Commit','btn assignment-commit');discardButton=make('button','Discard changes','btn');commitButton.type=discardButton.type='button';
 commitButton.onclick=()=>publishManualAssignments(p,assignmentRun);discardButton.onclick=()=>{if(assignmentPhase==='saving')return;pendingAssignmentChoices.clear();assignmentOpenId=null;renderWorkspace()};batchBar.append(stagedCount,discardButton,commitButton);panel.append(batchBar);updateBatch()
 }
for(const layer of p.layers){
 const section=make('section',undefined,'assignment-layer');section.dataset.layer=layer.layer_id;
 for(const a of layer.assignments){
  const row=make('article',undefined,'assignment-row assignment-layout-row');row.dataset.assignment=a.assignment_id;const name=assignmentTaskTitle(a,run),review=run?.revision===p.source_revision?finalReviewPresentation(run,a.step_id,a.state):null,displayState=review?.state??a.state,current=chosenAssignment(a),editable=assignmentEditable(a,p),reviewable=assignmentReviewable(a,p),reviewing=assignmentReadBusy&&assignmentReviewTarget===a.assignment_id,identity=make('div',undefined,'assignment-identity assignment-layout-agent'),info=make('div',undefined,'assignment-info assignment-layout-task');
  const shown=()=>pendingAssignmentChoices.has(a.assignment_id)?pendingAssignmentChoices.get(a.assignment_id):current;
  const agentLabel=()=>shown()||'Unassigned';
  const agentText=make('span',agentLabel(),'assignment-agent');info.append(make('strong',name,'assignment-step'),make('small',a.step_id,'assignment-id'),make('small','Recommended: '+a.required_agent,'assignment-id'));if(review)info.append(make('small',review.message,'assignment-id'));const mark=assignmentAgentMark(shown());identity.append(mark,agentText);row.append(identity,info);
  row.dataset.assignmentState=displayState;const badge=make('span',stateLabel(displayState),'assignment-state');badge.dataset.state=displayState;if(Array.isArray(a.deps)&&a.deps.length)row.setAttribute('title','Depends on: '+a.deps.map(id=>assignmentTaskTitle({step_id:id},run)).join(', '));
  const state=make('div',undefined,'assignment-layout-state');state.append(badge);row.append(state);const actions=make('div',undefined,'assignment-actions assignment-layout-controls');
  if(workspaceRole(workspaceData)==='full'){
   const action=make('button',current?'Switch':'Assign','btn assignment-action');action.type='button';action.disabled=!editable&&!reviewable;action.setAttribute('aria-label',(current?'Switch':'Assign')+' '+name);action.setAttribute('aria-expanded','false');actions.append(action);
   const editor=make('div',undefined,'assignment-editor');editor.hidden=true;const editorId='assignment-editor-'+encodeURIComponent(a.assignment_id);editor.setAttribute('id',editorId);if(editable||reviewing)action.setAttribute('aria-controls',editorId);
   if(reviewable)action.onclick=e=>assignmentPlan===p&&assignmentReviewable(a,p)?loadAssignmentPlan(assignmentRun,true,'Reviewing latest assignment…',false,a.assignment_id,e?.detail===0):undefined;
   if(reviewing){
    // The native select is not present until the reviewed options are ready.
    // A status placeholder occupies exactly the same grid slot instead.
    const waiting=make('span','Reviewing assignment…','assignment-review-wait'),controls=make('div',undefined,'assignment-editor-actions'),cancel=make('button','Cancel','btn'),apply=make('button','Apply assignment','btn');
    waiting.setAttribute('role','status');editor.setAttribute('aria-busy','true');editor.hidden=false;action.setAttribute('aria-expanded','true');cancel.type=apply.type='button';apply.disabled=true;
    cancel.onclick=()=>{assignmentReviewTarget=null;assignmentOpenId=null;abortAssignmentRead();assignmentEpoch++;assignmentReadBusy=false;assignmentPhase='ready';renderWorkspace()};
    cancel.classList.add('assignment-reset');controls.append(cancel);editor.append(waiting,controls)
   }else if(editable){
    const selector=makeAgentSelect(a),controls=make('div',undefined,'assignment-editor-actions'),cancel=make('button','Reset','btn assignment-reset');cancel.type='button';
    const selected=()=>selector.value||null;
    const update=()=>{const value=selected();if(value===current)pendingAssignmentChoices.delete(a.assignment_id);else if(assignmentChoiceValid(a,value))pendingAssignmentChoices.set(a.assignment_id,value);agentText.textContent=agentLabel();const next=assignmentAgentMark(shown()),children=Array.from(next.children);mark.replaceChildren(...children);mark.dataset.agent=shown()||'none';if(!children.length)mark.textContent=next.textContent;updateBatch()};
    const close=(focus=false,repaint=true)=>{
     editor.hidden=true;action.setAttribute('aria-expanded','false');if(assignmentOpenId===a.assignment_id)assignmentOpenId=null;
     if(closeOpen===close)closeOpen=null;
     if(repaint&&assignmentRepaintPending){renderWorkspace();return}if(focus)action.focus({preventScroll:true})
    };
    action.onclick=e=>{if(assignmentPlan!==p||!assignmentEditable(a,p))return;if(!editor.hidden){close(true);return}if(closeOpen)closeOpen(false,false);assignmentOpenId=a.assignment_id;editor.hidden=false;closeOpen=close;action.setAttribute('aria-expanded','true');if(e?.detail===0)selector.focus({preventScroll:true})};
    selector.onchange=update;cancel.onclick=()=>{pendingAssignmentChoices.delete(a.assignment_id);selector.value=current||'';update();close(true)};editor.addEventListener('keydown',e=>{if(e.key==='Escape'){e.preventDefault();close(true)}});controls.append(cancel);editor.append(selector,controls);if(assignmentOpenId===a.assignment_id){editor.hidden=false;closeOpen=close;action.setAttribute('aria-expanded','true');if(assignmentFocusId===a.assignment_id)reviewFocus=selector}
   }
   row.append(actions);if(editable||reviewing)row.append(editor);
  }else row.append(actions);
  section.append(row);
 }
 if(layer.assignments.length)list.append(section)
}
panel.append(list);assignmentFocusId=null;if(reviewFocus&&(!document.activeElement||document.activeElement===document.body))reviewFocus.focus({preventScroll:true});
}

let userAdminEpoch=0,userAdminRows=null,userAdminCount=null,userAdminCursor=null,userAdminNext=null,userAdminFilter='all',userAdminBusy=false,userAdminMessage='',userAdminConfirm=null,userAdminLastAt=0;
const userAdminSelections=new Map(),userRoles=[['none','None'],['read_only','Read-only'],['full','Full access']];
const userRoleName=role=>userRoles.find(([id])=>id===role)?.[1]||'None';
function ownerAdminCap(j){return workspaceRole(j)==='full'&&j?.can_admin_users===true}function canAdminUsers(){return ownerAdminCap(workspaceData)&&view==='users'}
function clearUserAdmin(){userAdminEpoch++;userAdminRows=null;userAdminCount=null;userAdminCursor=null;userAdminNext=null;userAdminFilter='all';userAdminBusy=false;userAdminMessage='';userAdminConfirm=null;userAdminLastAt=0;userAdminSelections.clear()}
function validUserList(j,filter){return j&&Array.isArray(j.accounts)&&j.accounts.length<=50&&Number.isSafeInteger(j.pendingCount)&&j.pendingCount>=0&&(j.next===null||typeof j.next==='string'&&/^[A-Za-z0-9_-]{22}$/.test(j.next))&&j.accounts.every(a=>a&&/^[A-Za-z0-9_-]{22}$/.test(a.id)&&typeof a.email==='string'&&a.email.length>0&&a.email.length<=254&&j.accounts.filter(x=>x.id===a.id).length===1&&['pending','approved','revoked'].includes(a.status)&&userRoles.some(([id])=>id===a.access)&&(a.status==='approved'||a.access==='none')&&Number.isSafeInteger(a.revision)&&a.revision>=1&&(filter!=='pending'||a.status==='pending'))}
function userChoice(row){let saved=userAdminSelections.get(row.id);return saved?.revision===row.revision?saved.mode:row.access}
function userAdminOwns(at,seq,email,filter){return at===workspaceRefreshEpoch&&seq===userAdminEpoch&&workspaceData?.email===email&&canAdminUsers()&&portalVisible()&&filter===userAdminFilter}
async function loadUsers(force=false,after=userAdminCursor){
 if(!canAdminUsers()||userAdminBusy||!portalVisible()||!force&&(Date.now()-userAdminLastAt<30000))return;
 const at=workspaceRefreshEpoch,seq=++userAdminEpoch,email=workspaceData.email,filter=userAdminFilter;userAdminBusy=true;userAdminLastAt=Date.now();
 try{const {r,j}=await request('/api/users?status='+filter+(after?'&after='+encodeURIComponent(after):''));if(!userAdminOwns(at,seq,email,filter))return;if(r.status===401){showAuth();return}if(r.status===403){clearUserAdmin();view='overview';void refresh();return}if(!r.ok||!validUserList(j,filter))throw Error('Pending requests unavailable.');userAdminRows=j.accounts;if(userAdminConfirm&&!j.accounts.some(row=>row.id===userAdminConfirm.id&&row.revision===userAdminConfirm.revision))userAdminConfirm=null;userAdminCount=j.pendingCount;userAdminNext=j.next;userAdminCursor=after;userAdminMessage='';for(const row of userAdminRows){const saved=userAdminSelections.get(row.id);if(saved&&saved.revision!==row.revision)userAdminSelections.delete(row.id)}}catch{if(userAdminOwns(at,seq,email,filter)){userAdminRows=[];userAdminCount=null;userAdminNext=null;userAdminMessage='Pending requests unavailable. Refresh to retry.';userAdminSelections.clear();userAdminConfirm=null}}finally{if(userAdminOwns(at,seq,email,filter)){userAdminBusy=false;userAdminLastAt=Date.now();renderWorkspace();armPortalTimer()}}
}

function beginUserAdmin(row,action){if(!canAdminUsers()||userAdminBusy||!['approve','revoke','access'].includes(action)||!userAdminRows?.some(x=>x.id===row.id&&x.revision===row.revision&&x.protected!==true))return;const mode=action==='revoke'?'none':userChoice(row);if(!userRoles.some(([id])=>id===mode)||action==='access'&&(row.status!=='approved'||mode===row.access)||action==='approve'&&row.status!=='revoked'||action==='revoke'&&row.status==='revoked')return;userAdminConfirm={id:row.id,revision:row.revision,action,mode,email:row.email};renderWorkspace()}
async function saveUserAdmin(){
 if(!canAdminUsers()||userAdminBusy||!userAdminConfirm)return;const c=userAdminConfirm,row=userAdminRows?.find(x=>x.id===c.id&&x.revision===c.revision);if(!row||row.protected===true||c.action==='approve'&&row.status!=='revoked'||c.action==='access'&&row.status!=='approved'||c.action==='revoke'&&row.status==='revoked')return;const at=workspaceRefreshEpoch,seq=++userAdminEpoch,email=workspaceData.email,filter=userAdminFilter;userAdminBusy=true;userAdminConfirm=null;renderWorkspace();
 const body={id:c.id,revision:c.revision,action:c.action,confirmed:true,...(c.action==='revoke'?{}:{access:c.mode})};
 try{const {r,j}=await request('/api/users',body);if(!userAdminOwns(at,seq,email,filter))return;if(r.status===401){showAuth();return}if(r.status===403){clearUserAdmin();view='overview';void refresh();return}if(r.status===409){userAdminRows=[];userAdminCount=null;userAdminMessage='Account changed. Refresh and review.';return}if(!r.ok||j?.ok!==true||j.revision!==c.revision+1||j.access!==c.mode||j.status!==(c.action==='revoke'?'revoked':'approved'))throw Error('Change not confirmed');clearUserAdmin();await refresh();return}catch{if(userAdminOwns(at,seq,email,filter)){userAdminRows=[];userAdminCount=null;userAdminMessage='Access change not confirmed. Refresh before retrying.'}}finally{if(userAdminOwns(at,seq,email,filter)){userAdminBusy=false;renderWorkspace()}}
}
function renderUsers(area){
 if(!canAdminUsers())return;let panel=make('section',undefined,'data-panel users-admin'),bar=make('div',undefined,'panel-bar'),title=make('div');const onboarding=(userAdminRows||[]).filter(r=>r.status!=='revoked'&&(r.awaiting_key===true||r.awaiting_verification===true||r.status==='pending')).length;title.append(make('h2','Accounts'),make('p',userAdminRows===null?'Accounts not loaded':onboarding+' onboarding on this page','hint'));bar.append(title);
 let controls=make('div',undefined,'account-actions');let retry=make('button','Refresh accounts','btn');retry.type='button';retry.disabled=userAdminBusy;retry.onclick=()=>{userAdminConfirm=null;void loadUsers(true)};controls.append(retry);
 if(userAdminNext){let next=make('button','Next page','btn');next.type='button';next.disabled=userAdminBusy;next.onclick=()=>loadUsers(true,userAdminNext);controls.append(next)}bar.append(controls);panel.append(bar);
 if(userAdminMessage){let notice=make('p',userAdminMessage,'notice');notice.setAttribute('role','status');panel.append(notice)}
 if(userAdminRows===null){if(!userAdminBusy)void loadUsers();panel.append(make('p','Loading accounts…','empty'));area.append(panel);return}
 if(!userAdminRows.length&&!userAdminMessage)panel.append(make('p','No accounts on this page.','empty'));
 for(const row of userAdminRows){let card=make('article',undefined,'user-admin-card'),head=make('div',undefined,'user-card-head');const pending=row.status==='pending',revoked=row.status==='revoked',label=revoked?'Revoked':row.awaiting_key===true?'Preparing key':row.awaiting_verification===true?'Awaiting verification':pending?'Onboarding':'Active';head.append(make('strong',row.email),make('span',label,'type-tag'));card.append(head,make('p','Access: '+userRoleName(row.access),'hint'));if(!revoked&&row.awaiting_key===true)card.append(make('p','Awaiting key provisioning','hint'));else if(!revoked&&row.awaiting_verification===true)card.append(make('p','Key ready · sign-in required','hint'));else if(pending)card.append(make('p','Onboarding is not yet verified','hint'));if(row.protected===true){card.append(make('p','Workflow owner · protected','hint'));panel.append(card);continue}
 const form=make('div',undefined,'user-controls');if(!pending){const sel=choice(userRoles,userChoice(row),'Access for '+row.email);sel.setAttribute('data-user-role','true');sel.disabled=userAdminBusy;sel.onchange=()=>userAdminSelections.set(row.id,{revision:row.revision,mode:sel.value});let apply=make('button',revoked?'Restore access':'Apply access','primary');apply.type='button';apply.disabled=userAdminBusy;apply.onclick=()=>beginUserAdmin(row,revoked?'approve':'access');form.append(sel,apply)}if(!revoked){const revoke=make('button','Revoke access','btn');revoke.type='button';revoke.disabled=userAdminBusy;revoke.onclick=()=>beginUserAdmin(row,'revoke');form.append(revoke)}card.append(form);
 if(userAdminConfirm?.id===row.id){const box=make('div',undefined,'user-confirm'),verb=userAdminConfirm.action==='approve'?'Restore access with '+userRoleName(userAdminConfirm.mode):userAdminConfirm.action==='access'?'Set access to '+userRoleName(userAdminConfirm.mode):'Revoke access';box.append(make('p',verb+'?'));let confirm=make('button',userAdminConfirm.action==='approve'?'Confirm restoration':userAdminConfirm.action==='access'?'Confirm access change':'Confirm revocation','primary'),cancel=make('button','Cancel','btn');confirm.type=cancel.type='button';confirm.onclick=saveUserAdmin;cancel.onclick=()=>{userAdminConfirm=null;renderWorkspace()};box.append(confirm,cancel);card.append(box)}panel.append(card)}
 area.append(panel)
}

function renderWorkflowLanding(area){
 const section=make('section',undefined,'workflow-start'),icon=make('div',undefined,'workflow-start-icon'),title=make('h2','Getting started'),caption=make('p','Select a flow to begin.','workflow-start-caption'),list=make('ul',undefined,'workflow-start-list');
 title.setAttribute('id','workflow-start-title');section.setAttribute('aria-labelledby','workflow-start-title');icon.setAttribute('aria-hidden','true');icon.append(svgIcon('workflow'));list.setAttribute('role','list');list.setAttribute('aria-label','Available workflows');
 const at=workspaceRefreshEpoch,account=workspaceData?.email;
 // Same real ordered catalog and guarded navigation as the header selector.
 for(const [id,label] of [['video','Video'],...Object.entries(pipelineLabels)]){
  const item=make('li'),row=make('button',undefined,'workflow-start-row');row.type='button';row.dataset.workflow=id;row.append(make('span',label),svgIcon('chevron'));
  row.onclick=()=>{if(view!=='select'||!approvedMode()||at!==workspaceRefreshEpoch||account!==workspaceData?.email)return;universal.pickWorkflow(id);const heading=$('workspace-title');if(view!=='select'&&!heading.hidden){heading.setAttribute('tabindex','-1');heading.focus?.({preventScroll:true})}};
  item.append(row);list.append(item)
 }
 section.append(icon,title,caption,list);area.append(section)
}
function renderWorkspace(){visualQuality.sync();portalLifecycle.sync();uploadUI.sync();let j=workspaceData;if(!j){creatorBadges.clear();clearPortalTimer();return}let role=workspaceRole(j),approved=j.status==='approved',allowed=approved&&role!=='none',runs=allowed&&Array.isArray(j.runs)?j.runs:[];if(['resources','api'].includes(view)&&role!=='full'||view==='users'&&!ownerAdminCap(j)||['runs','assignments','upload','pipeline'].includes(view)&&!allowed||view==='upload'&&role!=='full')view='select';let area=$('workspace-content');const openApiProviders=view==='api'?Array.from(area.querySelectorAll?.('[data-api-provider][open]')||[],node=>node.dataset.apiProvider):[];resourcePanelElement=null;assignmentRepaintPending=false;const reusableUpload=view==='upload'&&area.firstElementChild?.classList?.contains('upload-view')?area.firstElementChild:null;if(!reusableUpload)area.replaceChildren();$('workspace-breadcrumb').hidden=['select','overview'].includes(view)&&allowed;$('crumb').textContent=labels[view];$('workspace-title').textContent=view==='account'?'My account':!approved?'Onboarding':!allowed?'Access unavailable':labels[view];$('workspace-title').hidden=['select','overview'].includes(view)&&allowed;$('refresh').hidden=allowed&&view==='select';$('workspace-heading').hidden=allowed&&view==='select';const eyebrow=$('workspace-framework');if(eyebrow){const text=allowed?(view==='pipeline'?universal.framework():['runs','assignments','upload'].includes(view)?'Video Framework':''):'';eyebrow.textContent=text;eyebrow.hidden=!text}updateIdentity();updateNav();if(view==='account'){creatorBadges.clear();profileSection(area,j);armPortalTimer();return}if(!allowed){creatorBadges.clear();let box=make('div',undefined,'notice');box.append(make('strong',approved?'No Workflow access':'Identity verified'),make('span',approved?'Your current Workflow access is None. Contact the Workflow owner if this is unexpected.':'Your connected account is not yet verified for Workflow access. Wait for setup to complete, then sign in again.'));area.append(box);armPortalTimer();return}
if(view==='select'){creatorBadges.clear();renderWorkflowLanding(area);armPortalTimer();return}area.append(make('p',roleLabel(j),'meta'));if(portalLifecycleScope()!==null&&portalLifecycleMessage)area.append(make('p',portalLifecycleMessage,'notice'));if(workflowView())drawWorkflowFreshness(area);if(view==='overview')renderHome(area,runs,role);else if(view==='resources')renderResources(area);else if(view==='api')renderApiMonitor(area,openApiProviders);else if(view==='assignments')renderAssignments(area,runs);else if(view==='upload'){const node=reusableUpload||make('div',undefined,'upload-view');if(!reusableUpload)area.append(node);uploadUI.mount(node)}else if(view==='users')renderUsers(area);else if(view==='pipeline')universal.render(area);else renderRuns(area,runs);creatorBadges.hydrate(area);armPortalTimer()}
function uptimeEligible(){return portalVisible()&&workspaceRole(workspaceData)==='full'&&(view==='resources'||view==='api'&&Array.from(document.querySelectorAll('#portal-api-monitor details[data-api-provider][open]')).some(node=>node.dataset?.apiProvider==='uptimerobot'&&visiblePollPanel(node)))}
function cancelUptimeRead(force=false){if(uptimeFlight&&(force||!uptimeEligible())){const f=uptimeFlight;uptimeFlight=null;f.controller.abort()}}
function clearUptimeMonitor(){cancelUptimeRead(true);uptimeData=null;uptimeOwner=null;uptimeCheckedAt=0}
async function readUptimeMonitor(force=false){
 if(!uptimeEligible()||uptimeFlight||(!force&&uptimeOwner===workspaceData.email&&Date.now()-uptimeCheckedAt<UPTIME_CACHE_MS))return false;
 const email=workspaceData.email,epoch=workspaceRefreshEpoch,route=workflowReadEpoch,controller=new AbortController(),f={controller};uptimeFlight=f;renderWorkspace();let timer;
 const owns=()=>uptimeFlight===f&&!controller.signal.aborted&&workspaceRefreshEpoch===epoch&&workflowReadEpoch===route&&workspaceData?.email===email&&uptimeEligible();
 try{const result=await Promise.race([request('/api/uptime-monitor',undefined,controller.signal),new Promise((_,reject)=>{timer=setTimeout(()=>{controller.abort();reject(Error('Uptime request timed out'))},15000)})]);if(!owns())return false;
 if(result.r.status===401){showAuth();return false}if(result.r.status===403){clearUptimeMonitor();void refresh();return false}
 uptimeData=normalizeUptimeMonitor(result.r.ok?result.j:null);uptimeOwner=email;uptimeCheckedAt=Date.now();return true
 }catch{if(owns()||uptimeFlight===f&&workspaceRefreshEpoch===epoch&&workflowReadEpoch===route&&workspaceData?.email===email&&uptimeEligible()){uptimeData=normalizeUptimeMonitor(null);uptimeOwner=email;uptimeCheckedAt=Date.now()}return false}
 finally{if(timer)clearTimeout(timer);if(uptimeFlight===f){uptimeFlight=null;if(workspaceRefreshEpoch===epoch&&workflowReadEpoch===route&&workspaceData?.email===email&&uptimeEligible())renderWorkspace()}}
}
function resourceEligible(force=false){return workspaceRole(workspaceData)==='full'&&['resources','api','overview'].includes(view)&&document.visibilityState==='visible'&&(typeof navigator==='undefined'||navigator.onLine!==false)&&visiblePollPanel(resourcePanelElement)&&(view!=='api'||force||Array.from(document.querySelectorAll('#portal-api-monitor details[data-api-provider][open]')).some(el=>el.dataset?.apiProvider!=='uptimerobot'&&visiblePollPanel(el)))}
function resourceScope(){return JSON.stringify([workspaceRefreshEpoch,workspaceData?.email||'',view==='api'?'api':'resources'])}
function cancelResourceRead(force=false){if(resourceController&&(force||!resourceEligible(resourceControllerExplicit)))resourceController.abort()}
async function readVisibleResources(force=false){
 if(!resourceEligible(force)||resourceBusy)return true;resourceBusy=true;const controller=new AbortController();resourceController=controller;resourceControllerExplicit=force;resourceLoadState='loading';const at=workspaceRefreshEpoch,viewEpoch=workflowReadEpoch,requestedView=view,email=workspaceData.email,owns=()=>at===workspaceRefreshEpoch&&viewEpoch===workflowReadEpoch&&workspaceRole(workspaceData)==='full'&&workspaceData?.email===email&&view===requestedView&&!controller.signal.aborted&&resourceEligible(force)&&document.visibilityState==='visible'&&(typeof navigator==='undefined'||navigator.onLine!==false);
 try{const usage=await request(requestedView==='api'?'/api/api-monitor':'/api/resources',undefined,controller.signal);if(!owns())return false;if(usage.r.status===401){showAuth();return false}if(usage.r.status===403){resourceData=apiData=null;workspaceData=null;clearAssignmentPlan();clearUserAdmin();clearProfile();closePopovers();updateNav();if(!fullRefreshFlight)void refresh();else $('workspace-content').textContent='Access changed. Refresh to retry.';return false}
 if(usage.r.ok&&['ok','pending'].includes(usage.j?.status)){const old=requestedView==='api'?apiData:resourceData,changed=JSON.stringify(old)!==JSON.stringify(usage.j);if(requestedView==='api')apiData=usage.j;else resourceData=usage.j;resourceLoadState='ready';if(changed)renderWorkspace();return true}resourceData=apiData=null;resourceLoadState='unavailable';renderWorkspace();return false
 }catch{if(owns()){resourceData=apiData=null;resourceLoadState='unavailable';renderWorkspace()}return false}finally{if(resourceController===controller){resourceController=null;resourceBusy=false}}
}
function resourceLane(){return view==='api'?'api':'resources'}
async function scheduleVisibleResources(force=false){const lane=resourceLane(),scope=resourceScope(),outcome=await scheduled.run(lane,{eligible:resourceEligible(force)&&!resourceBusy,scope,interval:lane==='api'?120000:30000,backoff:60000,force,task:()=>readVisibleResources(force)});if(scope===resourceScope()&&Number.isFinite(outcome.nextAt))resourceDeadlines.set(lane,{scope,nextAt:outcome.nextAt});armPortalTimer();return outcome}
function showWorkspace(j){if(workspaceRole(j)!=='full'||uptimeOwner&&uptimeOwner!==j.email)clearUptimeMonitor();const entering=$('workspace').hidden;if(entering||!workspaceData||workspaceData.email!==j.email||workspaceRole(workspaceData)!==workspaceRole(j)||workspaceData.status!==j.status||ownerAdminCap(workspaceData)!==ownerAdminCap(j))desktopNavigation.reset();workspaceData=j;workflowReadFailed=false;workflowReadNextAt=Date.now()+WORKFLOW_READ_MS;if(workspaceRole(j)!=='full')resourceData=apiData=null;if(!ownerAdminCap(j))clearUserAdmin();document.title='Pidailey Workflow';$('session-check').hidden=true;$('auth').hidden=true;$('workspace').hidden=false;$('menu').hidden=false;$('workspace-tools').hidden=false;document.body.classList.add('signed-in');if(entering&&view==='select'&&document.body.classList.contains('pidailey-desktop-compact')&&approvedMode()){universal.setVideo();view='runs'}profileState='loading';renderWorkspace();if(entering){const intro=document.querySelector?.('.intro');if(intro)intro.hidden=true;transitionView($('workspace-content'))}}
function showAuth(){desktopNavigation.reset();uploadUI.reset();visualQuality.reset();clearUptimeMonitor();cancelResourceRead(true);portalLifecycle.reset();portalLifecycleMessage='';if(typeof creatorRefreshPoll!=='undefined')creatorRefreshPoll.pause();universal.reset();workspaceEtag=null;clearPortalTimer();const entering=$('auth').hidden;workspaceRefreshEpoch++;workflowReadEpoch++;workflowReadFailed=false;workspaceData=null;resourceData=apiData=null;clearAssignmentPlan();clearUserAdmin();filter='';view='select';$('nav-search').value='';clearProfile();closePopovers();updateNav();closeNav();$('workspace-content').replaceChildren();$('workspace').hidden=true;$('workspace-tools').hidden=true;$('session-check').hidden=true;$('auth').hidden=false;$('menu').hidden=true;document.body.classList.remove('signed-in');authUI.reset();if(entering)transitionView($('auth'),true)}
$('menu').onclick=()=>{closePopovers();openNav()};$('drawer-close').onclick=()=>{closePopovers();closeNav();$('menu').focus({preventScroll:true})};$('drawer-backdrop').onclick=()=>{closePopovers();closeNav();$('menu').focus({preventScroll:true})};
document.addEventListener('keydown',e=>{if(workflowDrawerKey(e))return;if(e.key==='Escape'){let opened=popovers.find(([,panel])=>!$(panel).hidden);if(opened){closePopovers();$(opened[0]).focus();return}if($('menu').getAttribute('aria-expanded')==='true'){closeNav();$('menu').focus({preventScroll:true})}}else if(e.key==='Tab'&&$('menu').getAttribute('aria-expanded')==='true'){const items=Array.from($('nav-drawer').querySelectorAll?.('button:not([disabled]),a[href],input:not([disabled]),select:not([disabled])')||[]).filter(el=>!el.closest?.('[hidden]')&&(!el.getClientRects||el.getClientRects().length));const first=items[0],last=items.at(-1);if(first&&e.shiftKey&&document.activeElement===first){e.preventDefault();last.focus()}else if(last&&!e.shiftKey&&document.activeElement===last){e.preventDefault();first.focus()}}else if((e.metaKey||e.ctrlKey)&&String(e.key).toLowerCase()==='k'&&!$('workspace').hidden){e.preventDefault();if(narrow.matches)openNav();$('nav-search').focus()}});
document.addEventListener('click',e=>{workflowDrawerOutside(e);if(e.target?.nodeType)for(const [toggle,panel] of popovers)if(!$(panel).hidden&&!$(panel).contains(e.target)&&!$(toggle).contains(e.target)){$(panel).hidden=true;$(toggle).setAttribute('aria-expanded','false')}});
for(const b of document.querySelectorAll('.nav-item[data-view]'))b.onclick=()=>setView(b.dataset.view);
$('nav-search').oninput=updateNav;$('open-settings').onclick=()=>setView('account');
async function refresh(){if(fullRefreshFlight?.epoch===workspaceRefreshEpoch)return fullRefreshFlight.promise;const task=refreshAccountWorkspace(),flight={epoch:workspaceRefreshEpoch,promise:task};fullRefreshFlight=flight;try{return await task}finally{if(fullRefreshFlight===flight)fullRefreshFlight=null;armPortalTimer()}}
function sessionCheckError(text){$('session-check-status').textContent=text;$('session-check-retry').hidden=false}
async function refreshAccountWorkspace(){desktopNavigation.reset();uploadUI.reset();const boot=$('auth').hidden&&$('workspace').hidden;if(boot){$('session-check-status').textContent='Connecting to Pidailey Workflow…';$('session-check-retry').hidden=true;}cancelUptimeRead(true);cancelResourceRead(true);const cached=workspaceData&&profileState==='ready'&&view!=='account'?{email:workspaceData.email,profile:profileData}:null;closeNav();clearPortalTimer();if(typeof creatorRefreshPoll!=='undefined')creatorRefreshPoll.pause();workspaceEtag=null;workflowReadEpoch++;workflowReadFailed=false;const at=++workspaceRefreshEpoch;resourceData=apiData=null;resourceLoadState='idle';workspaceData=null;clearAssignmentPlan();clearUserAdmin();clearProfile();closePopovers();updateNav();if(!$('workspace').hidden)$('workspace-content').textContent='Refreshing access…';try{const {r,j}=await request('/api/workspace',undefined,boot&&typeof AbortSignal!=='undefined'?AbortSignal.timeout(15000):undefined);if(at!==workspaceRefreshEpoch)return;if(r.ok){showWorkspace(j);workspaceEtag=readWorkspaceTag(r);let profileTask;if(cached&&cached.email===j.email&&cached.profile){profileData=cached.profile;profileState='ready';updateIdentity()}else profileTask=loadProfile(at);if(resourceEligible(true))await scheduleVisibleResources(true);if(view==='resources')await readUptimeMonitor(true);await profileTask;return}if(r.status===401||r.status===403){showAuth();return}if(!$('workspace').hidden)$('workspace-content').textContent='Workspace temporarily unavailable.';else if(boot)sessionCheckError('Workspace temporarily unavailable.');else message('Workspace temporarily unavailable.')}catch{if(at!==workspaceRefreshEpoch)return;if(!$('workspace').hidden)$('workspace-content').textContent='Connection interrupted. Refresh to retry.';else if(boot)sessionCheckError('Connection interrupted.');else message('Connection interrupted. Try again.')}}

$('refresh').onclick=()=>{portalLifecycle.invalidate();return view==='pipeline'?(universal.isVideo()?refreshWorkflowSaved(true):universal.refresh()):refresh()};

async function signOut(){desktopNavigation.reset();uploadUI.reset();clearUptimeMonitor();cancelResourceRead(true);if(typeof creatorRefreshPoll!=='undefined')creatorRefreshPoll.pause();workspaceEtag=null;clearPortalTimer();closeNav();workspaceRefreshEpoch++;workflowReadEpoch++;workflowReadFailed=false;resourceData=apiData=null;workspaceData=null;clearAssignmentPlan();clearUserAdmin();clearProfile();closePopovers();updateNav();$('workspace-content').textContent='Signing out…';try{const {r}=await request('/api/auth/logout',{});if(r.ok){showAuth();await authUI.readiness()}else $('workspace-content').textContent='Logout unavailable. Please retry.'}catch{$('workspace-content').textContent='Logout unavailable. Please retry.'}}
for(const id of ['logout','logout-top','switch-account'])$(id).onclick=signOut;

function readWorkspaceTag(r){const v=r.headers?.get?.('etag');return typeof v==='string'&&/^"[a-zA-Z0-9:_-]{1,128}"$/.test(v)?v:null}
function portalVisible(){return document.visibilityState==='visible'&&(typeof navigator==='undefined'||navigator.onLine!==false)&&!$('workspace').hidden}
function clearPortalTimer(){if(portalTimer!==null&&typeof clearTimeout==='function')clearTimeout(portalTimer);portalTimer=null;portalTimerDue=0}
function dueResource(){const deadline=resourceDeadlines.get(resourceLane());return deadline?.scope===resourceScope()?deadline.nextAt:0}
function armPortalTimer(){
 if(typeof setTimeout!=='function'||!portalVisible()){clearPortalTimer();return}
 const due=[];if(workflowPollEligible()&&!workflowReadBusy)due.push(workflowReadNextAt);
 const creatorDue=typeof creatorRefreshPoll!=='undefined'?creatorRefreshPoll.due():null;if(Number.isFinite(creatorDue))due.push(creatorDue);
 if(canAdminUsers()&&!userAdminBusy)due.push(userAdminLastAt+30000);
 if(resourceEligible()&&!resourceBusy)due.push(dueResource());
 if(!due.length){clearPortalTimer();return}
 const next=Math.max(Date.now(),Math.min(...due));if(portalTimer!==null&&portalTimerDue===next)return;clearPortalTimer();portalTimerDue=next;
 portalTimer=setTimeout(()=>{portalTimer=null;portalTimerDue=0;kickPortalReads()},Math.max(0,next-Date.now()));
}
function kickPortalReads(){
 if(!portalVisible()){clearPortalTimer();return}
 if(workflowPollEligible()&&!workflowReadBusy&&Date.now()>=workflowReadNextAt)void refreshWorkflowSaved();
 if(canAdminUsers()&&!userAdminBusy&&Date.now()-userAdminLastAt>=30000)void loadUsers();
 if(resourceEligible()&&!resourceBusy&&Date.now()>=dueResource())void scheduleVisibleResources();if(uptimeEligible())void readUptimeMonitor();
 if(typeof creatorRefreshPoll!=='undefined')void creatorRefreshPoll.tick();
 armPortalTimer()
}
function pausePortalReads(){uploadUI.reset();cancelUptimeRead(true);cancelResourceRead(true);portalLifecycle.reset();clearPortalTimer();if(typeof creatorRefreshPoll!=='undefined')creatorRefreshPoll.pause(Boolean(universal.pauseCreatorRefresh?.()));creatorBadges.clear();workflowReadEpoch++;if(view==='assignments'&&assignmentPhase!=='saving'){abortAssignmentRead();assignmentEpoch++;assignmentReadBusy=false;assignmentOpenId=null;assignmentReviewTarget=null;if(reservedDraftRun(assignmentRun)){pendingAssignmentChoices.clear();assignmentPlan=null;assignmentPhase='idle'}else if(assignmentPlan){assignmentPlan={...assignmentPlan,fresh:false,manual_available:false};assignmentPhase='ready';if(pendingAssignmentChoices.size)assignmentMessage='Refresh plan and review staged choices before committing.'}else assignmentPhase='idle';}if(canAdminUsers()){clearUserAdmin();$('workspace-content').textContent='Users will refresh when you return.'}}
function resumePortalReads(){if(!portalVisible())return;portalLifecycle.sync();if(assignmentVisible()&&assignmentRun||canAdminUsers()||view==='upload')renderWorkspace();kickPortalReads()}
window.addEventListener('offline',pausePortalReads);window.addEventListener('online',resumePortalReads);
function portalMonitorViewportChanged(){cancelResourceRead();cancelUptimeRead();if(uptimeEligible())void readUptimeMonitor();armPortalTimer()}
document.addEventListener('toggle',e=>{if(e.target?.matches?.('details[data-api-provider]'))portalMonitorViewportChanged()},true);
window.addEventListener('scroll',portalMonitorViewportChanged,{passive:true});
window.addEventListener('pagehide',()=>{uploadUI.reset();cancelResourceRead(true);cancelUptimeRead(true)});
window.addEventListener('resize',()=>armPortalTimer());
document.addEventListener('visibilitychange',()=>{if(document.visibilityState==='hidden'){closeWorkflowDrawer(false);closeNav();pausePortalReads()}else resumePortalReads()});
document.addEventListener('error',creatorBadges.error,true);
const authUI=createPortalAuth({$,request,message,onSuccess:async()=>{workspaceRefreshEpoch++;$('auth').hidden=true;$('session-check').hidden=false;$('session-check-retry').hidden=true;await checkInitialSession()},transitionView});authUI.reset();document.title='Pidailey Workflow';function checkInitialSession(){return refresh().then(()=>{if(!$('auth').hidden)return authUI.readiness();if(!$('workspace').hidden)kickPortalReads()})}$('session-check-retry').onclick=checkInitialSession;checkInitialSession();