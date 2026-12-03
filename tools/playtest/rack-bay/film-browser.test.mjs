import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';

for (const name of ['follow-runtime.mjs','build-runtime.mjs']) {
  test(`${name} uses the explicit local bundled-browser admission`, () => {
    const source=readFileSync(new URL(name,import.meta.url),'utf8');
    assert.ok(/launchFilmBrowser\(REPO_ROOT, opt\('browser-cache'\)\)/.test(source), 'explicit bundled-browser admission missing');
    assert.doesNotMatch(source,/chromium\.launch\(\{headless: true\}\)/);
    assert.match(source,/browser-backend\.json/);
  });
}

import {mkdirSync, mkdtempSync, writeFileSync, rmSync} from 'node:fs';
import {resolve, join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {launchFilmBrowser, filmBrowserBackend} from './film-browser.mjs';
const root=resolve(fileURLToPath(new URL('../../../',import.meta.url)));
test('launch selects full bundled Chromium after explicit cache admission, never default registry', async t => {
  mkdirSync(join(root,'.local'),{recursive:true});
  const dir=mkdtempSync(join(root,'.local/film-browser-test-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const cache=join(dir,'browsers'),tmp=join(dir,'tmp'),exe=join(cache,'chromium');
  mkdirSync(cache);mkdirSync(tmp);writeFileSync(exe,'fixture');
  const env={TMPDIR:tmp};let launched;
  const load=async()=>{assert.equal(env.PLAYWRIGHT_BROWSERS_PATH,cache);return{chromium:{executablePath:()=>exe,launch:async options=>{launched=options;return 'owned-browser';}}};};
  assert.equal(await launchFilmBrowser(root,cache,{env,load}),'owned-browser');
  assert.equal(launched.channel,'chromium');assert.equal(launched.headless,true);
  const foreign=join(dir,'outside-cache');writeFileSync(foreign,'fixture');
  await assert.rejects(launchFilmBrowser(root,cache,{env,load:async()=>({chromium:{executablePath:()=>foreign,launch:()=>assert.fail('must not launch')}})}),/outside its explicit cache/);
  await assert.rejects(launchFilmBrowser(root,undefined,{env,load}));
  await assert.rejects(launchFilmBrowser(root,cache,{env:{},load:()=>assert.fail('missing temporary directory must not import')}));
});
test('backend evidence contains only category and availability', async () => {
  const original=globalThis.document;
  try {
    for (const [renderer,backend] of [['ANGLE Metal: synthetic device','metal'],['ANGLE SwiftShader Device','software'],['unclassified','unknown']]) {
      globalThis.document={createElement:()=>({getContext:()=>({getExtension:name=>name==='WEBGL_debug_renderer_info'?{UNMASKED_RENDERER_WEBGL:1}:null,getParameter:()=>renderer})})};
      assert.deepEqual(await filmBrowserBackend({evaluate:fn=>fn()}),{webgl:true,backend});
    }
    globalThis.document={createElement:()=>({getContext:()=>null})};
    assert.deepEqual(await filmBrowserBackend({evaluate:fn=>fn()}),{webgl:false,backend:'unknown'});
  } finally {globalThis.document=original;}
});
