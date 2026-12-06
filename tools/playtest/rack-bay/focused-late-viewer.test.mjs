import {test} from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {mkdirSync,mkdtempSync,readFileSync,rmSync,writeFileSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {v2Switch} from '../../world-launcher/v2-switch.mjs';
import {captureLateViewer, openCurrentPage, verifyFiles} from './focused-late-viewer.mjs';

test('late viewer opens after Take and Put starts only inside the recording', async () => {
  const events=[];
  const result=await captureLateViewer({
    take:async()=>{events.push('take');return {ok:true};},
    put:async()=>{events.push('put');return {ok:true};},
    pause:async()=>{},capture:async options=>{
      events.push('open');assert.deepEqual(events,['take','open']);
      assert.equal(options.speed,1);options.onPlay();await options.until;
      return {speed:1};
    }, options:{url:'https://example.invalid/review/',out:'unused'},
  });
  assert.deepEqual(events,['take','open','put']);assert.equal(result.speed,1);
});

test('refused Take never opens a viewer', async () => {
  let opened=false;
  await assert.rejects(captureLateViewer({take:async()=>({ok:false}),put:async()=>({ok:true}),capture:async()=>{opened=true;}}),/Take refused/);
  assert.equal(opened,false);
});

test('a Put refusal stays failed after the recorder closes', async () => {
  await assert.rejects(captureLateViewer({take:async()=>({ok:true}),put:async()=>({ok:true,phase:'refused'}),pause:async()=>{},capture:async o=>{o.onPlay();await o.until;return{};}}),/Put refused/);
});

test('a recorder that never starts cannot claim a completed action', async () => {
  await assert.rejects(captureLateViewer({take:async()=>({ok:true}),put:async()=>({ok:true}),capture:async()=>({})}),/recording never started/);
});

test('artifact verification refuses empty, escaping and changed file pins', () => {
  assert.throws(()=>verifyFiles('.',{}),/missing/);
  assert.throws(()=>verifyFiles('.',{'../outside':'a'.repeat(64)}),/path/);
  assert.throws(()=>verifyFiles('.',{'package.json':'a'.repeat(64)}),/changed/);
});


test('current page preserves the native nested stream and matching canonical appearance', async t => {
  mkdirSync('.local',{recursive:true});
  const dir=mkdtempSync(resolve('.local/focused-route-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const webDir=join(dir,'web'),clientDir=join(dir,'client'),worldDir=join(dir,'world');
  for(const path of [webDir,clientDir,worldDir])mkdirSync(path);
  const digest=value=>createHash('sha256').update(value).digest('hex');
  writeFileSync(join(webDir,'index.html'),'current page');
  for(const name of ['replica.js','replica_bg.wasm'])writeFileSync(join(clientDir,name),'fixture');
  const stream='/s/w/review/views/public-stream/',route={stream,history:'/s/w/review/history/',canonical:false};
  writeFileSync(join(worldDir,'routes.json'),JSON.stringify({schema:'souls/world-routes/1',worlds:{review:route}}));
  const manifest=join(dir,'manifest.json'),bytes=JSON.stringify({sourceHead:'page-source',files:{'index.html':digest('current page')}});
  writeFileSync(manifest,bytes);
  const appearance={file:join(dir,'appearance.json'),sha256:digest('appearance'),world:'review',stream};
  const opened=await openCurrentPage({openLauncher:async()=>({close:async()=>{}}),v2Switch,
    world:{world:'review',dir:worldDir},dir:join(dir,'page'),webDir,clientDir,port:9000,
    manifest,manifestSha256:digest(bytes),sourceHead:'page-source',appearance});
  assert.equal(opened.route.stream,stream);
  assert.equal(opened.route.history,route.history);
  assert.equal(opened.route.canonical,true);
  const binding=JSON.parse(readFileSync(opened.binding));
  assert.equal(binding.appearance.stream,opened.route.stream);
  assert.equal(JSON.parse(readFileSync(join(worldDir,'routes.json'))).worlds.review.stream,stream);
});
