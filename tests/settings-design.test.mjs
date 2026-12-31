// Regression contract for the bundled, scriptless desktop-settings redesign.
// Runs directly in the stage with the existing native source as read-only
// baseline, or from tests/ in the desktop repository.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,existsSync} from 'node:fs';
import {resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import vm from 'node:vm';

const root = process.argv[2] ? resolve(process.argv[2]) : fileURLToPath(new URL('..',import.meta.url));
const native = existsSync(resolve(root,'src-tauri/src/desktop_panel.rs')) ? root : resolve(root,'../../integrated');
const html=readFileSync(resolve(root,'frontend/desktop-settings.html'),'utf8');
const css=readFileSync(resolve(root,'frontend/desktop-settings.css'),'utf8');
const panel=readFileSync(resolve(native,'src-tauri/src/desktop_panel.rs'),'utf8').replace(/\r\n/g,'\n');
const config=JSON.parse(readFileSync(resolve(native,'src-tauri/tauri.conf.json'),'utf8'));
const sha=s=>createHash('sha256').update(s).digest('hex');
const names=['settings','sdk','notifications','downloads','about','palette','diagnostics'];
const actions={
  settings:['startup-enable','startup-disable','resource-standard','resource-saving','appearance-oled','appearance-contrast'],
  sdk:['sdk-detect','sdk-check-version','sdk-check-latest','terminal'],
  notifications:['notification-enable','notification-remember','notification-resume','notification-disable','notification-forget','notification-clear','notification-open-workflow','notification-open-console'],
  downloads:['download_allow_next','download_cancel_approval','download_open_folder','download_refresh','browser'],
  about:['release_notes','feedback_draft'],
  palette:['workflow','console','refresh','browser','terminal','notification_toggle','retry_connection','downloads','about','settings'],
  diagnostics:['retry_connection']
};
const prefix='/desktop-panel-action/';
const sorted=x=>[...x].sort();
function sliceBetween(text,start,end){
  const a=text.indexOf(start); assert.notEqual(a,-1,start);
  const b=text.indexOf(end,a+start.length); assert.notEqual(b,-1,end);
  return text.slice(a,b);
}
const nativeAction=sliceBetween(panel,'fn action_url(', '#[derive(Clone, Debug, Default, Serialize)]');
const renderer=sliceBetween(panel,'pub fn update(', 'pub fn is_open(');

// Intentionally small, strict HTML structure reader for this fixed offline
// document. It checks balanced nesting and quoted attributes rather than
// pretending to implement a full browser DOM; no external packages required.
function parse(markup) {
  const voidTags=new Set(['area','base','br','col','embed','hr','img','input','link','meta','param','source','track','wbr']);
  const document={tag:'#document',attrs:new Map(),children:[],parent:null,text:''};
  const stack=[document];
  const tokens=markup.match(/<!--[\s\S]*?-->|<!doctype[^>]*>|<\/?[A-Za-z][\w:-]*(?:"[^"]*"|'[^']*'|[^"'<>])*>|[^<]+/gi)||[];
  assert.equal(tokens.join(''),markup,'unparsed markup, malformed tag, or raw <');
  for(const token of tokens){
    const current=stack.at(-1);
    if(token.startsWith('<!--')||/^<!doctype/i.test(token)) continue;
    if(!token.startsWith('<')) { current.text+=token; continue; }
    if(token.startsWith('</')){
      const close=token.slice(2,-1).trim().toLowerCase();
      assert.equal(close,current.tag,'mismatched HTML closing tag');
      stack.pop(); continue;
    }
    const open=/^<([\w:-]+)([\s\S]*?)(\/?)>$/.exec(token); assert(open,token);
    const [,rawTag,attrsText,selfClosing]=open; const tag=rawTag.toLowerCase();
    const attrs=new Map();
    const attrRe=/\s+([\w:.-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>]+)))?/gy;
    let pos=0;
    while(pos<attrsText.length){
      if(/^\s*$/.test(attrsText.slice(pos))) break;
      attrRe.lastIndex=pos; const m=attrRe.exec(attrsText);
      assert(m,'invalid attribute in '+tag+': '+attrsText.slice(pos));
      const name=m[1].toLowerCase(); assert(!attrs.has(name),'duplicate '+name+' on '+tag);
      attrs.set(name,m[2]??m[3]??m[4]??''); pos=attrRe.lastIndex;
    }
    const node={tag,attrs,children:[],parent:current,text:''};
    current.children.push(node);
    if(!voidTags.has(tag)&&!selfClosing) stack.push(node);
  }
  assert.equal(stack.length,1,'unclosed HTML elements');
  return document;
}
const doc=parse(html);
function walk(node){return node.children.flatMap(child=>[child,...walk(child)]);}
const all=walk(doc);
const one=(nodes,msg)=>{assert.equal(nodes.length,1,msg);return nodes[0];};
const byId=id=>one(all.filter(n=>n.attrs.get('id')===id),'ID '+id);
const ancestors=n=>{const out=[];for(let p=n.parent;p;p=p.parent)out.push(p);return out;};
const textOf=node=>[node.text,...node.children.map(textOf)].join(' ').replace(/\s+/g,' ').trim();
const get=(n,a)=>n.attrs.get(a);
const hrefs=nodes=>nodes.filter(n=>n.attrs.has('href')).map(n=>get(n,'href'));

test('markup retains the exact existing ID inventory, heading bindings, live region, and initial section state',()=>{
  const ids=all.filter(n=>n.attrs.has('id')).map(n=>get(n,'id'));
  const expected=names.flatMap(k=>['nav-'+k,'section-'+k,'title-'+k,k+'-summary']);
  assert.deepEqual(sorted(ids),sorted(expected));
  for(const name of names){
    const n=byId('nav-'+name), s=byId('section-'+name), h=byId('title-'+name), p=byId(name+'-summary');
    assert.equal(n.tag,'a');
    assert.equal(get(n,'href'),prefix+name);
    assert(ancestors(n).some(x=>x.tag==='nav'),'nav anchor in sidebar');
    assert.equal(get(n,'aria-current'),name==='settings'?'page':undefined);
    assert.equal(s.tag,'section'); assert.equal(get(s,'aria-labelledby'),'title-'+name);
    assert.equal(s.attrs.has('hidden'),name!=='settings');
    assert(ancestors(h).includes(s)); assert.match(h.tag,/^h[1-6]$/);
    assert(ancestors(p).includes(s)); assert.equal(p.tag,'pre');
    assert.equal(get(p,'role'),'status'); assert.equal(get(p,'aria-live'),'polite');
    assert.equal(textOf(p),'Loading local state…');
  }
});

test('no action added, removed, duplicated or moved between sections; fixed native command names only',()=>{
  const expected=['desktop-settings.css',...names.map(k=>prefix+k),...Object.values(actions).flatMap(a=>a.map(x=>prefix+x))];
  assert.deepEqual(sorted(hrefs(all)),sorted(expected));
  for(const name of names){
    const group=walk(byId('section-'+name));
    assert.deepEqual(sorted(hrefs(group)),sorted(actions[name].map(x=>prefix+x)),name);
  }
  for(const a of all.filter(n=>n.tag==='a')){
    const href=get(a,'href');
    assert.match(href,/^\/desktop-panel-action\/[a-z_-]+$/);
    assert(nativeAction.includes('"'+href.split('/').at(-1)+'" =>'),href);
    assert(textOf(a).length||get(a,'aria-label'),'nonempty action accessible name');
    assert(!a.attrs.has('target'),'no new-window action link');
    assert(!a.attrs.has('download'),'no download attribute');
    assert(!a.attrs.has('tabindex'),'no custom keyboard ordering');
  }
  // Exact audited action/router contract, even if a candidate tries to add a
  // new command not represented in the document.
  assert.equal(sha(nativeAction),'48182704d4171d85944355721f944c54c0f654b6ddea01c4e38693ee1527d28d');
});

test('offline HTML has only fixed local stylesheet and brand asset; no script, inline JS, forms, embeds, or remote references',()=>{
  const refs=all.filter(n=>n.attrs.has('src')).map(n=>get(n,'src'));
  assert.deepEqual(refs,['icon.png']);
  for(const n of all){
    assert(!['script','iframe','frame','frameset','form','input','button','object','embed','base','audio','video','foreignobject','style'].includes(n.tag),'unexpected '+n.tag);
    for(const [k,v] of n.attrs) {
      assert(!/^on/i.test(k),'inline event handler');
      assert(k!=='style','inline style');
      assert(!['srcset','ping','action','formaction','poster','data','srcdoc','xlink:href'].includes(k),'new external asset channel '+k);
    }
  }
  const style=one(all.filter(n=>n.tag==='link'&&get(n,'rel')==='stylesheet'),'one stylesheet');
  assert.equal(get(style,'href'),'desktop-settings.css');
  const csp=one(all.filter(n=>n.tag==='meta'&&get(n,'http-equiv')?.toLowerCase()==='content-security-policy'),'explicit local CSP');
  const expected="default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; script-src 'none'; connect-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";
  assert.equal(get(csp,'content'),expected);
  assert.equal(get(one(all.filter(n=>n.tag==='meta'&&get(n,'name')==='referrer'),'no-referrer meta'),'content'),'no-referrer');
  assert(!all.some(n=>n.tag==='meta'&&get(n,'http-equiv')?.toLowerCase()==='refresh'));
  assert.match(config.app.security.csp,/default-src 'none'/);
  assert.match(config.app.security.csp,/font-src 'self'/);
  assert.doesNotMatch(config.app.security.csp.replace("http://ipc.localhost",""),/https?:|unsafe-inline|unsafe-eval/);
});

test('bundled Google Sans and OFL remain exact; CSS uses no network or imported assets',()=>{
  const font=readFileSync(resolve(native,'frontend/fonts/google-sans-latin.woff2'));
  assert.equal(sha(font),'70ed13275972448c0ae41790dd989c8dda3d04b704bac9608d77de2f60b11117');
  assert.equal(font.subarray(0,4).toString(),'wOF2');
  const urls=[...css.matchAll(/url\(\s*['"]?([^'")\s]+)['"]?\s*\)/gi)].map(m=>m[1]);
  assert.deepEqual(urls,['fonts/google-sans-latin.woff2']);
  assert.match(css,/font-family:\s*'Google Sans'/);
  assert.match(css,/font-family:\s*'Google Sans',/);
  assert.doesNotMatch(css,/@import|expression\s*\(|https?:\/\//i);
  assert.match(readFileSync(resolve(native,'frontend/fonts/OFL.txt'),'utf8'),/Google Sans Project Authors[\s\S]+SIL OPEN FONT LICENSE Version 1\.1/);
});

test('native renderer reducer is byte-pinned, uses text-only summaries and drives visibility, aria-current and contrast',()=>{
  assert.match(renderer,/get_webview_window\(profile\.label\(\)\)/);
  assert.match(renderer,/profile\.page_url\(&u\)/);
  assert.match(renderer,/target\.textContent=data\[key\]\|\|''/);
  assert.doesNotMatch(renderer,/innerHTML|outerHTML|insertAdjacentHTML|fetch\(/);
  const raw=/format!\(r#"([\s\S]*?)"#\)/.exec(renderer)?.[1]; assert(raw);
  assert.equal(sha(raw),'84dcbffd187a764c75a17da576aed429826dc2473da265310bf081831ae9d851');
  const nodes=new Map();
  const build=()=>all.filter(n=>n.attrs.has('id')).forEach(n=>nodes.set(get(n,'id'),{
    textContent:textOf(n), hidden:n.attrs.has('hidden'), attrs:new Map(n.attrs),
    setAttribute(k,v){this.attrs.set(k,v);}, removeAttribute(k){this.attrs.delete(k);}
  }));
  build();
  let contrast=false;
  const document={getElementById:id=>nodes.get(id),body:{classList:{toggle(k,v){assert.equal(k,'high-contrast');contrast=v;}}}};
  const payload=Object.fromEntries(names.map(k=>[k,'<img src=x onerror=alert(1)> '+k]));
  for(const name of names) for(const high_contrast of [false,true]){
    // Convert Rust format escaped braces before inserting the only data placeholder.
    const script=raw.replaceAll('{{','{').replaceAll('}}','}').replace('{encoded}',JSON.stringify([name,{...payload,high_contrast}]));
    vm.runInNewContext(script,{document},{timeout:100});
    assert.equal(contrast,high_contrast);
    for(const k of names){
      assert.equal(nodes.get(k+'-summary').textContent,payload[k]);
      assert.equal(nodes.get('section-'+k).hidden,k!==name);
      assert.equal(nodes.get('nav-'+k).attrs.get('aria-current'),k===name?'page':undefined);
    }
  }
});

function cssBlocks(text){
  // Split top-level/media blocks by balanced braces, for checking declarations.
  const out=[];
  function walkCss(source, media=''){
    for(let i=0;i<source.length;){
      while(i<source.length&&/\s/.test(source[i]))i++;
      if(i===source.length)break;
      const start=source.indexOf('{',i); assert(start>=0,'CSS rule block');
      const selector=source.slice(i,start).trim();
      let j=start+1,depth=1;for(;j<source.length&&depth;j++){if(source[j]==='{')depth++;else if(source[j]==='}')depth--;}
      assert.equal(depth,0,'CSS balanced');
      const body=source.slice(start+1,j-1);
      if(selector.startsWith('@media'))walkCss(body,selector);
      else out.push({selector,body,media});
      i=j;
    }
  }
  walkCss(text.replace(/\/\*[\s\S]*?\*\//g,''));
  return out;
}
const rules=cssBlocks(css);
const hasRule=(predicate,msg)=>assert(rules.some(predicate),msg);
test('accessible keyboard focus, hidden sections and status text remain correctly styled',()=>{
  hasRule(r=>r.selector.includes(':focus-visible')&&r.body.includes('outline'),'visible focus outline');
  hasRule(r=>r.selector.includes('[hidden]')&&/display\s*:\s*none\s*!important/.test(r.body),'hidden sections cannot become visible because of layout CSS');
  hasRule(r=>r.selector.includes('aria-current')&&/color\s*:|background\s*:|border\s*:/.test(r.body),'current navigation visibly distinguishable');
  hasRule(r=>/^pre(?:\s|,|$)|summary/i.test(r.selector)&&/white-space\s*:\s*pre-wrap/.test(r.body)&&/overflow-wrap\s*:\s*(?:anywhere|break-word)/.test(r.body),'summary wraps long status text');
});
test('contrast, reduced motion and narrow viewport layout rules remain present',()=>{
  hasRule(r=>r.selector.includes('.high-contrast')&&/color\s*:|background\s*:|border-color\s*:/.test(r.body),'high contrast visual override');
  hasRule(r=>r.media.includes('prefers-reduced-motion')&&/transition\s*:\s*none/.test(r.body),'reduced motion override');
  hasRule(r=>/max-width\s*:\s*\d+px/.test(r.media)&&/grid-template-columns\s*:\s*(?:1fr|minmax\(0,\s*1fr\))\s*(?:;|$)/.test(r.body),'narrow layout becomes single column');
  assert.doesNotMatch(css,/\bmin-width\s*:\s*[4-9]\d\dpx/i,'no hard minimum width above minimum native window size');
});
