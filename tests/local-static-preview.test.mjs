import {readFileSync,readdirSync,lstatSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {join,relative} from 'node:path';
import test from 'node:test';import assert from 'node:assert/strict';
const root=fileURLToPath(new URL('../frontend/',import.meta.url));
const bundle=fileURLToPath(new URL('../src-tauri/local-workflow-static/',import.meta.url)),mraw=readFileSync(join(bundle,'manifest.json')),m=JSON.parse(mraw);
const sha=b=>createHash('sha256').update(b).digest('hex');
function walk(p){return readdirSync(p).flatMap(n=>{const f=join(p,n),st=lstatSync(f);assert.equal(st.isSymbolicLink(),false);if(st.isDirectory())return walk(f);assert.equal(st.isFile(),true);return [relative(bundle,f).replaceAll('\\','/')]})}
test('private bundled frontend remains exactly pinned and nonactivated',()=>{
 assert.equal(sha(mraw),'563eb2fa067c142f3988d896ce94b0f73d91403568d1624b9d736d4488468636');
 assert.equal(m.activation,false);assert.equal(m.entry,'/index.html');assert.deepEqual(m.server_routes_not_implemented,['/api/*','/login','/healthz']);
 assert.equal(Object.keys(m.files).length,16);
 const names=[];
 for(const [path,meta] of Object.entries(m.files)){
  assert.equal(path,'/'+meta.file);assert.ok(!meta.file.includes('..')&&!meta.file.startsWith('/'));assert.doesNotMatch(path,/^\/(api|login|healthz)(\/|$)/);
  const bytes=readFileSync(join(bundle,meta.file));assert.equal(bytes.length,meta.bytes);assert.equal(sha(bytes),meta.sha256);names.push(meta.file)
 }
 assert.deepEqual(walk(bundle).sort(),[...names,'manifest.json'].sort());
 const config=JSON.parse(readFileSync(new URL('../src-tauri/tauri.conf.json',import.meta.url),'utf8'));
 assert.equal(config.build.frontendDist,'../frontend');assert.deepEqual(config.bundle.resources,['local-workflow-static/','local-runtime/']);
 assert.ok(!readdirSync(root).some(x=>x.startsWith('workflow-desktop')))
});
test('startup uses actual transparent brand asset, no false percentage or loading text',()=>{
 assert.equal(sha(readFileSync(join(root,'brand-mark.png'))),'0718fc26dd8b3586948533706535361babd386c79e32e8369d22a042f41eeda8');
 const splash=readFileSync(join(root,'splash.html'),'utf8');assert.match(splash,/src="brand-mark.png"/);assert.match(splash,/role="progressbar" aria-label="Starting Pidailey"/);assert.doesNotMatch(splash,/Opening workspace|aria-valuenow|<script/);
});
test('existing startup still points to remote service, no native local bridge activated',()=>{
 const main=readFileSync(new URL('../src-tauri/src/main.rs',import.meta.url),'utf8');
 const idle=readFileSync(new URL('../src-tauri/src/startup_idle.rs',import.meta.url),'utf8');
 assert.doesNotMatch(main+idle,/workflow-desktop-manifest|workflow-desktop\/index\.html|register_uri_scheme_protocol/);
 assert.match(main,/WebviewUrl::App\("splash\.html"\.into\(\)\)/);
});

test('checkout preserves byte-pinned preview assets and Rust table is test-only',()=>{
 const attrs=readFileSync(new URL('../.gitattributes',import.meta.url),'utf8');
 assert.match(attrs,/^src-tauri\/local-workflow-static\/\*\* -text$/m);
 assert.match(attrs,/^src-tauri\/src\/local_workflow_static\.rs -text$/m);
 const main=readFileSync(new URL('../src-tauri/src/main.rs',import.meta.url),'utf8');
 assert.match(main,/#\[cfg\(test\)\]\r?\nmod local_workflow_static;/);
 assert.equal((main.match(/mod local_workflow_static;/g)||[]).length,1);
 assert.doesNotMatch(main,/local_workflow_static::|register_uri_scheme_protocol/);
});

test('local runtime package matches byte-pinned resource allowlist, no caches',()=>{
 const runtime=fileURLToPath(new URL('../src-tauri/local-runtime/',import.meta.url));
 const manifest=readFileSync(join(runtime,'RUNTIME-SHA256SUMS'),'utf8');const expected=[];
 for(const line of manifest.trimEnd().split('\n')){const [hash,name]=line.split('  ');assert.match(hash,/^[0-9a-f]{64}$/);assert(name&&!name.includes('..'));assert.equal(sha(readFileSync(join(runtime,name))),hash);expected.push(name);}
 function walkRuntime(p){return readdirSync(p).flatMap(n=>{const f=join(p,n),st=lstatSync(f);assert(!st.isSymbolicLink());if(st.isDirectory())return walkRuntime(f);assert(st.isFile());return [relative(runtime,f).replaceAll('\\','/')];});}
 assert.deepEqual(walkRuntime(runtime).sort(),[...expected,'RUNTIME-SHA256SUMS'].sort());
 assert.match(readFileSync(new URL('../.gitattributes',import.meta.url),'utf8'),/^src-tauri\/local-runtime\/\*\* -text$/m);
});
