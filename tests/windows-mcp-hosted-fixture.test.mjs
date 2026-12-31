import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
const read=p=>readFileSync(new URL('../'+p,import.meta.url),'utf8');
test('Windows companion uses exactly source-pinned bundled CPython closure',()=>{
 const rt=read('src-tauri/src/local_runtime_windows.rs').split('fn verified_test_python')[1];
 assert.match(rt,/candidate\.canonicalize\(\).*expected\.canonicalize\(/);
 assert.match(rt,/verify_dir\(&root,PYTHON_PIN,Some\(PYTHON_SIZES\),34\)/);
 assert.match(rt,/windows_directory\(\)\?/);
 const native=read('src-tauri/src/desktop_mcp_windows.rs').split('fn windows_actual_python_companion_both_modes')[1];
 assert.match(native,/verified_test_python\(&candidate\)/);
 assert.match(native,/\.arg\("-I"\)\.arg\("-B"\)\.arg\(&script\)/);
 assert.match(native,/\.env_clear\(\)\.env\("SystemRoot",&windows\)\.env\("WINDIR",&windows\)/);
 assert.doesNotMatch(native,/\.env\("PYTHONPATH"|\.env\("PATH"/);
 assert.match(native,/child\.try_wait\(/);
 assert.match(native,/seen\.get\(\)/);
});
test('isolated test Python source path derived from trusted fixture, never argv or PYTHONPATH',()=>{
 for(const name of ['test_windows_pipe_candidate.py','windows_pipe_fixture_client.py']){
  const s=read('local-mcp/tests/'+name);
  assert.match(s,/sys\.flags.isolated and sys\.flags.no_site and sys\.flags.dont_write_bytecode/);
  assert.match(s,/Path\(__file__\)\.resolve\(strict=True\)\.parent\.parent\/"src"/);
  assert.match(s,/Path\(sys.executable\)\.resolve\(strict=True\)!=_expected_python\.resolve\(strict=True\)/);
  assert.match(s,/sys\.path.insert\(0,str\(_source\)\)/);
  assert.doesNotMatch(s,/sys\.path\.insert\(0,.*(?:argv|environ)/);
 }
});
test('only explicit Windows CI step invokes actual ignored native fixture and pure tests under env-clear',()=>{
 const ci=read('.github/workflows/desktop-build.yml').split('- name: Verify test-only Windows MCP named-pipe companion')[1].split('- name: Build native installer')[0];
 assert.match(ci,/if: runner.os == 'Windows'/);
 assert.match(ci,/Resolve-Path 'src-tauri\/windows-python\/python.exe'/);
 assert.match(ci,/Resolve-Path 'local-mcp\/tests\/test_windows_pipe_candidate.py'/);
 assert.match(ci,/\$start\.Environment\.Clear\(\)/);
 assert.match(ci,/ArgumentList.Add\('-I'\)/);
 assert.match(ci,/ArgumentList.Add\('-B'\)/);
 assert.match(ci,/WaitForExit\(30000\)/);
 assert.match(ci,/desktop_mcp_windows::windows_actual_python_companion_both_modes -- --ignored --exact/);
 const native=read('src-tauri/src/desktop_mcp_windows.rs');
 assert.match(native,/#\[ignore="requires explicitly authorized interactive Windows native target"\]fn windows_real_child_fixed_both_modes/);
 assert.match(native,/#\[ignore="requires explicitly authorized interactive Windows native target"\]fn windows_rejected_or_cancelled_peer_never_dispatches/);
 assert.match(native,/#\[ignore="requires explicit trusted local Windows Python test interpreter"\]\s*fn windows_actual_python_companion_both_modes/);
});

test('separate exact-main-SHA Windows native QA requires actual ignored fixture pass without release activation',()=>{
 const workflow=read('.github/workflows/windows-native-qa.yml');
 const ci=workflow.split('- name: Verify exact real Windows SDK and MCP native fixture')[1].split('- name: Verify lockfiles remain unchanged')[0];
 assert.match(workflow,/runs-on: windows-2022/);
 assert.match(workflow,/expected_commit_sha:/);
 assert.match(ci,/Resolve-Path 'src-tauri\/windows-python\/python.exe'/);
 assert.match(ci,/Resolve-Path 'local-mcp\/tests\/test_windows_pipe_candidate.py'/);
 assert.match(ci,/\$start\.Environment\.Clear\(\)/);
 assert.match(ci,/ArgumentList.Add\('-I'\)/);assert.match(ci,/ArgumentList.Add\('-B'\)/);
 assert.match(ci,/WaitForExit\(30000\)/);
 assert.match(ci,/RunExactFixture 'desktop_mcp_windows::windows_actual_python_companion_both_modes'/);
 assert.match(ci,/-- --ignored --exact --list/);
 assert.match(ci,/Required exact native fixture did not execute successfully/);
});
