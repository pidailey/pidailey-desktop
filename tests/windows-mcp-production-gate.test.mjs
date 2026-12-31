import test from 'node:test';import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8').replace(/\r\n/g,'\n');
test('production-capable native adapter compiles on Windows but release feature and review gate remain closed',()=>{
 const win=read('src-tauri/src/desktop_mcp_windows.rs');
 assert.match(read('src-tauri/src/main.rs'),/#\[cfg\(target_os="windows"\)\]\s*mod desktop_mcp_windows/);
 assert.match(read('src-tauri/Cargo.toml'),/windows-mcp-reviewed = \[\]/);
 assert.match(win,/const REVIEWED_WINDOWS_TARGET_QA:bool=false/);
 assert.match(win,/cfg!\(feature="windows-mcp-reviewed"\)&&REVIEWED_WINDOWS_TARGET_QA/);
 assert.match(win,/pub\(crate\) fn bind_release\(\).*\n\s*if !release_enabled\(\)\{return Err\(denied\(\)\)\}/);
 assert.match(win,/#\[cfg\(test\)\]fn bind\(\)/);
 assert.match(win,/FIRST_INSTANCE\|OVERLAPPED_FLAG,REJECT_REMOTE,1/);
 assert.match(win,/!approve\(&view,deadline\)/);
 assert.match(win,/identity\(raw\(&h\)\)\?!=\*expected/);
 assert.match(win,/valid_image_path\(&path\)/);
 assert.match(win,/TOKEN_IS_APP_CONTAINER:u32=29/);
 assert.match(win,/GetTokenInformation\(raw\(&h\),TOKEN_IS_APP_CONTAINER.*container!=0/);
 for(const name of ['desktop_mcp_broker.rs','desktop_mcp_agent_broker.rs'])assert.match(read('src-tauri/src/'+name),/#\[cfg\(target_os="windows"\)\]\s*pub\(crate\) fn serve_windows/);
});
test('both native pairing modes share transport and authorization; Windows path never treated as filesystem',()=>{
 const s=read('src-tauri/src/desktop_mcp_external.rs');
 assert.match(s,/PendingExternal::bind_release\(\)/);
 assert.match(s,/PendingExternal::bind\(&path\)/);
 for(const [k,v] of [['platform','windows'],['transport','windows_pipe'],['pipeName','endpoint']])assert.match(s,new RegExp('view\\["'+k+'"\\]=serde_json::json!\\('+ (v==='endpoint'?v:'"'+v+'"')+'\\)'));
 for(const name of ['local_mcp_pair.rs','local_agent_pair.rs']){
  const p=read('src-tauri/src/'+name);assert.match(p,/desktop_mcp_external::bind_native\(/);assert.match(p,/desktop_mcp_external::project_endpoint\(/);assert.match(p,/desktop_mcp_external::supported\(\)/);assert.match(p,/mcp_mode.lock\(/);
 }
 const b=read('src-tauri/src/local_workspace_bridge.rs');
 assert.match(b,/output\["mcpTransport"\]=json!\(transport\)/);assert.match(b,/transport.is_some\(\) && full && local_runtime_process::agent_runtime_available/);
 assert.match(b,/if cancel.load\(Ordering::Acquire\)\|\|!grant.matches_principal\(&p\)/);
});
test('companion accepts only explicit fixed Windows pipe branch and release pins still empty',()=>{
 const root='local-mcp/src/pidailey_local_mcp/';
 const w=read(root+'windows_pipe_candidate.py');
 assert.match(w,/_TRUSTED_RELEASE_HASHES: frozenset\[str\] = frozenset\(\)/);
 assert.match(w,/if not _TRUSTED_RELEASE_HASHES:raise Unavailable\(\)/);
 assert.match(w,/TOKEN_IS_APP_CONTAINER = 29/);
 assert.match(w,/self.token_info\(token,TOKEN_IS_APP_CONTAINER.*container.value!=0:raise Unavailable\(\)/);
 for(const n of ['__main__.py','agent_main.py']){
  const p=read(root+n);
  assert.match(p,/sys.argv\[1\]\s*==\s*"--pipe"\s*and\s*sys.platform\s*==\s*"win32"/);
  assert.match(p,/connect_approved_pipe\(sys.argv\[2\]\)/);
  assert.match(p,/from_approved_path\(sys.argv\[2\]\)/);
 }
});

test('read-only native callback rechecks live identity and cancellation after worker before metadata return',()=>{
 const bridge=read('src-tauri/src/local_workspace_bridge.rs');
 const fn=bridge.slice(bridge.indexOf('pub(crate) fn read_mcp'),bridge.indexOf('pub async fn native_session_resume'));
 assert.equal((fn.match(/auth.verify_principal\(\)/g)||[]).length,2);
 assert.equal((fn.match(/cancel.load\(Ordering::Acquire\)/g)||[]).length,4);
 assert.match(fn,/let result=local_runtime_process::call[\s\S]*let current=auth.verify_principal\(\)/);
 assert.match(fn,/\&sdk_identity\(&current\)!=expected/);
 assert.match(read('src-tauri/src/local_mcp_pair.rs'),/read_mcp\(&app,&read_expected,op,&read_cancel\)/);
});
