import {readFileSync,readdirSync,lstatSync,existsSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {join,relative} from 'node:path';
import test from 'node:test';import assert from 'node:assert/strict';
const root=fileURLToPath(new URL('../frontend/',import.meta.url));
const sha=b=>createHash('sha256').update(b).digest('hex');
test('retired static website snapshot is absent from both source and installed resource config',()=>{
 for (const f of ['tauri.conf.json','tauri.windows.conf.json']) {const config=JSON.parse(readFileSync(new URL('../src-tauri/'+f,import.meta.url),'utf8'));assert(!config.bundle.resources.includes('local-workflow-static/'));}
 assert(!existsSync(new URL('../src-tauri/local-workflow-static',import.meta.url)));
 assert(!existsSync(new URL('../src-tauri/src/local_workflow_static.rs',import.meta.url)));
});
test('startup uses actual transparent brand asset, no false percentage or loading text',()=>{
 assert.equal(sha(readFileSync(join(root,'brand-mark.png'))),'0718fc26dd8b3586948533706535361babd386c79e32e8369d22a042f41eeda8');
 const splash=readFileSync(join(root,'splash.html'),'utf8');assert.match(splash,/src="brand-mark.png"/);assert.match(splash,/role="progressbar" aria-label="Starting Pidailey"/);assert.doesNotMatch(splash,/Opening workspace|aria-valuenow|<script/);
});
test('sole startup points to the actual bundled workspace, not the inert webpage snapshot',()=>{
 const main=readFileSync(new URL('../src-tauri/src/main.rs',import.meta.url),'utf8');
 const local=readFileSync(new URL('../src-tauri/src/local_workspace_window.rs',import.meta.url),'utf8');
 assert.doesNotMatch(main+local,/WebviewUrl::External|workflow-desktop-manifest|workflow-desktop\/index\.html|register_uri_scheme_protocol/);
 assert.match(main,/local_workspace_window::setup_preview\(app\)/);
 assert.match(local,/WebviewUrl::App\("workflow-local.html"\.into\(\)\)/);
});
test('local runtime package matches byte-pinned resource allowlist, no caches',()=>{
 const runtime=fileURLToPath(new URL('../src-tauri/local-runtime/',import.meta.url));
 const manifest=readFileSync(join(runtime,'RUNTIME-SHA256SUMS'),'utf8');const expected=[];
 for(const line of manifest.trimEnd().split('\n')){const [hash,name]=line.split('  ');assert.match(hash,/^[0-9a-f]{64}$/);assert(name&&!name.includes('..'));assert.equal(sha(readFileSync(join(runtime,name))),hash);expected.push(name);}
 function walkRuntime(p){return readdirSync(p).flatMap(n=>{const f=join(p,n),st=lstatSync(f);assert(!st.isSymbolicLink());if(st.isDirectory())return walkRuntime(f);assert(st.isFile());return [relative(runtime,f).replaceAll('\\','/')];});}
 assert.deepEqual(walkRuntime(runtime).sort(),[...expected,'RUNTIME-SHA256SUMS'].sort());
 assert.match(readFileSync(new URL('../.gitattributes',import.meta.url),'utf8'),/^src-tauri\/local-runtime\/\*\* -text$/m);
});
