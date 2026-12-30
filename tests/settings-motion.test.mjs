import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

const read = name => readFileSync(new URL('../'+name, import.meta.url), 'utf8');
const css = read('frontend/desktop-settings.css');
const html = read('frontend/desktop-settings.html');

test('section motion is a one-shot visible-section nudge, never an opacity fade or summary-poll animation', () => {
  assert.match(css, /--motion-section:180ms;/);
  assert.match(css, /@media\(prefers-reduced-motion:no-preference\)\s*\{\s*main\s*>\s*section:not\(\[hidden\]\)\s*\{\s*animation:settings-section-enter var\(--motion-section\) var\(--ease-enter\);\s*\}\s*\}/);
  assert.match(css, /@keyframes settings-section-enter\s*\{\s*from\s*\{transform:translateY\(4px\)\}\s*to\s*\{transform:none\}\s*\}/);
  assert.equal((css.match(/animation:settings-section-enter/g)??[]).length, 1);
  assert.doesNotMatch(css, /animation-iteration-count\s*:\s*infinite|settings-section-enter[^;{}]*\binfinite\b|will-change\s*:/);
  assert.match(css, /\[hidden\]\s*\{display:none!important\}/);
});

test('native section selection, pointer feedback and keyboard focus remain distinct', () => {
  assert.match(css, /nav a\[aria-current="page"\]::before\s*\{opacity:1;transform:none\}/);
  assert.match(css, /@media\(hover:hover\) and \(pointer:fine\)/);
  assert.match(css, /nav a:active:not\(:focus-visible\),\.action:active:not\(:focus-visible\),\.action-link:active:not\(:focus-visible\)\s*\{\s*transform:translateY\(1px\)/);
  assert.match(css, /a:focus-visible,pre\[tabindex\]:focus-visible\s*\{outline:2px solid var\(--focus\);outline-offset:2px\}/);
  assert.match(css, /@media\(forced-colors:active\)\s*\{[\s\S]*?outline-color:Highlight/);
  assert.match(css, /@media\(prefers-reduced-motion:reduce\)\s*\{[\s\S]*?transition:none!important;animation:none!important[\s\S]*?transform:none/);
  assert.doesNotMatch(html, /aria-pressed=|aria-checked=|role=["']switch|\son\w+=/i);
});

test('offline, notification and download statuses stay native text projections, with neutral grouping', () => {
  for (const id of ['notifications-summary','downloads-summary','diagnostics-summary']) {
    assert.match(html, new RegExp('<div class="state-panel state-panel--local-status"><h3>[^<]+</h3><pre id="'+id+'" role="status" aria-live="polite"(?: tabindex="0")?>Loading local state…</pre>'));
  }
  assert.equal((html.match(/class="state-panel state-panel--local-status"/g)??[]).length,3);
  assert.match(css, /\.state-panel--local-status pre\s*\{\s*border-top:1px solid var\(--line\);\s*padding-top:10px;\s*font-variant-numeric:tabular-nums/);
  assert.match(css, /#notifications-summary\s*\{[\s\S]*?max-height:min\(215px,45dvh\);[\s\S]*?overflow:auto;[\s\S]*?overscroll-behavior:contain/);
  assert.match(html, /id="notifications-summary" role="status" aria-live="polite" tabindex="0"/);
  assert.doesNotMatch(html, /<script\b|<input\b|<form\b|<iframe\b/i);
});
