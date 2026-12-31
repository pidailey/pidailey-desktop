import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
const bytes=p=>readFileSync(new URL('../'+p,import.meta.url));
const read=p=>bytes(p).toString('utf8');
const sha=p=>createHash('sha256').update(bytes(p)).digest('hex');
test('exact website Google Sans asset and private regular face are pinned with OFL',()=>{
  assert.equal(sha('frontend/fonts/google-sans-latin.woff2'),'70ed13275972448c0ae41790dd989c8dda3d04b704bac9608d77de2f60b11117');
  assert.equal(bytes('frontend/fonts/google-sans-latin.woff2').subarray(0,4).toString(),'wOF2');
  assert.equal(sha('frontend/fonts/PidaileyUISans-Regular.ttf'),'e8c9d9fcb57789ddbd4e29f7078c73ba0e18eda41f5a2194ec0ee7b6c9ceef8e');
  assert.equal(bytes('frontend/fonts/PidaileyUISans-Regular.ttf').readUInt32BE(0),0x00010000);
  assert.match(read('frontend/fonts/OFL.txt'),/Google Sans Project Authors[\s\S]+SIL OPEN FONT LICENSE Version 1\.1/);
});
test('local panels use the bundled font exclusively, with self-only CSP',()=>{
  for(const path of ['frontend/desktop-settings.css','frontend/fallback.css']){
    const css=read(path);
    assert.match(css,/font-family:'Google Sans';font-style:normal;font-weight:400 700;font-display:swap;src:url\('fonts\/google-sans-latin\.woff2'\)/);
    assert.match(css,/font-family:\s*'Google Sans',/);
    assert.doesNotMatch(css,/url\(\s*['"]?(?:https?:|\/\/)/i);
  }
  const csp=JSON.parse(read('src-tauri/tauri.conf.json')).app.security.csp;
  assert.match(csp,/font-src 'self';/);
  assert.match(read('frontend/desktop-settings.html'),/font-src 'self';/);
  assert.match(csp,/default-src 'none'/);
  assert.doesNotMatch(csp.replace("http://ipc.localhost",""),/https?:|unsafe-inline|unsafe-eval/);
});
test('Windows caption registers only a fixed embedded process font and frees it',()=>{
  const native=read('src-tauri/src/windows_chrome.rs');
  assert.match(native,/include_bytes!\("\.\.\/\.\.\/frontend\/fonts\/PidaileyUISans-Regular\.ttf"\)/);
  assert.match(native,/CAPTION_FACE: &str = "Pidailey UI Sans"/);
  assert.match(native,/AddFontMemResourceEx\(CAPTION_FONT\.as_ptr\(\)\.cast\(\), CAPTION_FONT\.len\(\) as u32, null_mut\(\), &mut count\)/);
  assert.match(native,/impl Drop for CaptionFont[\s\S]*?RemoveFontMemResourceEx\(self\.0\)/);
  assert.match(native,/if private_font \{ CAPTION_FACE \} else \{ "Segoe UI" \}/);
  assert.match(native,/caption_font:CaptionFont::register\(\)/);
  assert.doesNotMatch(native,/AddFontResource(?:Ex)?[AW]?\(/);
});
