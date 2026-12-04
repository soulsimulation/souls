import {test} from 'node:test';
import assert from 'node:assert/strict';
import {captureLateViewer, verifyFiles} from './focused-late-viewer.mjs';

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
