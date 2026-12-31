import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const src=name=>readFileSync(new URL(`../src-tauri/src/${name}.rs`,import.meta.url),'utf8');
test('focus-loss and close invalidate only pending review without blocking event thread',()=>{
 const window=src('local_workspace_window'), bridge=src('local_workspace_bridge');
 assert.match(window,/WindowEvent::Focused\(false\)\|WindowEvent::Resized\(_\)\|WindowEvent::CloseRequested\{\.\.\}\|WindowEvent::Destroyed/);
 assert.match(window,/bridge\.invalidate_server_lifecycle_review\(\)/);
 const handler=bridge.split('fn invalidate_server_lifecycle_review(&self){')[1].split('pub fn new(')[0];
 assert.match(handler,/lifecycle_visibility\.invalidate\(\)/);assert.match(handler,/inner\.try_lock\(\)/);
 assert.doesNotMatch(handler,/\.lock\(|\.send\(|\.await|\.verify\(|\.logout\(|cancel_mcp\(/);
 assert.match(handler,/auth\.discard_server_lifecycle_review\(\)/);
});
test('both native commands capture exact focus epoch before dispatch and recheck before mutation',()=>{
 const bridge=src('local_workspace_bridge'), auth=src('desktop_auth'), contract=src('server_lifecycle');
 for(const command of ['prepare','confirm']){
  const code=bridge.split(`pub async fn native_server_lifecycle_${command}(`)[1].split('#[tauri::command]')[0];
  assert.ok(code.indexOf('lifecycle_visibility.capture()')<code.indexOf('require_visible(&window)'));
  assert.match(code,/window\.is_focused\(\)\.unwrap_or\(false\)/);
  assert.match(code,/lifecycle_visibility\.matches\(epoch\)/);
  assert.match(code,new RegExp(`auth\\.${command}_server_lifecycle\\(request,&bridge.lifecycle_visibility,epoch\\)`));
 }
 const confirm=auth.split('pub fn confirm_server_lifecycle(')[1].split('pub fn discard_server_lifecycle_review')[0];
 assert.ok(confirm.indexOf('lifecycle_pending.take()')<confirm.indexOf('confirmed_body'));
 assert.ok(confirm.lastIndexOf('pending.matches_visibility(fence,epoch)')<confirm.indexOf('self.client.post'));
 assert.ok(confirm.lastIndexOf('pending.matches_visibility(fence,epoch)')>confirm.indexOf('self.verify()?'));
 assert.match(contract,/self\.visibility_epoch==epoch&&fence\.matches\(epoch\)/);
 assert.match(contract,/v\.checked_add\(1\)/);
});
