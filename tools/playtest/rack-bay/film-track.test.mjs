import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdirSync, mkdtempSync, readFileSync, writeFileSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {livePose} from '../../../apps/web/src/WorldShotTrack.ts';

const root = fileURLToPath(new URL('../../../', import.meta.url));
const sample = (t, x) => ({t, position:[x,4.8,15.1], target:[4,1.1,8.5], fov:45, key:'desired',cut:false,valid:true,readability:1});
const shot = () => ({schema:'souls-shot/1',live:true,seconds:900,aspect:16/9,move:'gentle drift',track:{schema:'mars-camera-track/1',hz:1/900,duration:900,samples:[sample(0,12.7),sample(900,10.8)]}});

test('optional capture track uses the page schema and refuses incomplete or cut coverage before startup', async t => {
  const {readFilmTrack}=await import('./film-track.mjs');
  mkdirSync(join(root,'.local'), {recursive:true});
  const dir=mkdtempSync(join(root,'.local/film-track-test-'));
  t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const file=join(dir,'shot.json');
  assert.equal(readFilmTrack(root,undefined,900),null);
  const value=shot();writeFileSync(file,JSON.stringify(value));
  const loaded=readFilmTrack(root,file,900);
  assert.deepEqual(loaded.shot,value);assert.match(loaded.sha256,/^[a-f0-9]{64}$/);
  assert.equal(livePose(loaded.shot,450).position[0],11.75);
  for(const change of [s=>{s.live=false;},s=>{s.seconds=0;},s=>{s.track.samples[0].cut=true;},s=>{s.track.samples[1].t=899;},s=>{s.track.samples[0].position=[NaN,0,0];}]){
    const bad=shot();change(bad);writeFileSync(file,JSON.stringify(bad));
    assert.throws(()=>readFilmTrack(root,file,900),/film camera track/);
  }
});

test('track is served to the existing page interface and its clock starts only on explicit play', async () => {
  const {routeFilmTrack,startFilmTrack}=await import('./film-track.mjs');
  const track={shot:shot()};let matches,handler,fulfilled,played=0;
  await routeFilmTrack({route:async(match,handle)=>{matches=match;handler=handle;}},track);
  assert.equal(matches(new URL('http://example.test/__rack/shot.json')),true);
  assert.equal(matches(new URL('http://example.test/other')),false);
  await handler({fulfill:async value=>{fulfilled=value;}});
  assert.deepEqual(JSON.parse(fulfilled.body),track.shot);assert.equal(played,0);
  const original=globalThis.window;
  try{
    globalThis.window={__soulsShot:{live:true,play:()=>{played++;return true;}}};
    await startFilmTrack({waitForFunction:async fn=>assert.equal(fn(),true),evaluate:async fn=>fn()});
    assert.equal(played,1);
    globalThis.window.__soulsShot.play=()=>false;
    await assert.rejects(startFilmTrack({waitForFunction:async()=>{},evaluate:async fn=>fn()}),/did not start/);
  }finally{globalThis.window=original;}
});

test('joined recording admits the optional track before startup and plays it after preparation before joining', () => {
  const source=readFileSync(new URL('./build-runtime.mjs',import.meta.url),'utf8');
  assert.ok(source.indexOf('readFilmTrack(REPO_ROOT')<source.indexOf('startLocalPage({'));
  assert.match(source,/await routeFilmTrack\(page, cameraTrack\)/);
  assert.match(source,/cameraTrack \? '&shot=1&track=\/__rack\/shot.json' : ''/);
  assert.match(source,/if \(cameraTrack\) await startFilmTrack\(filmPage\)/);
});
