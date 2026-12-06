import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdirSync, mkdtempSync, writeFileSync, rmSync, symlinkSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
const root=fileURLToPath(new URL('../../../',import.meta.url));
const stations=[[-3,0,-5],[-3.5,0,-4.134],[-4.5,0,-4.134],[-5,0,-5]];
const id=n=>[new Uint8Array(16),n];
const body='00000000000000000000000000000000-2',ground='00000000000000000000000000000000-1';
const map=entries=>new Map(entries);
function record() {return map([[1,id(2)],[2,'souls:body@revision'],[3,id(1)],
  [7,map([[2,[1e6,0,3.5e6]],[4,map([[1,1],[2,id(1)],[3,0]])]])],
  [8,map([[1,10],[2,[0,0,0]],[3,[0,0,0]],[4,map([[1,2]])]])]]);}

test('authored starts load the native recipe and reject malformed or foreign inputs before runtime startup',async t=>{
  const {readCrewStarts}=await import('./crew-starts.mjs');
  assert.equal(readCrewStarts(root,undefined,4),null);
  assert.deepEqual(readCrewStarts(root,'tools/playtest/rack-bay/fixtures/native-crew-starts.json',4).stations,stations);
  mkdirSync(join(root,'.local'),{recursive:true});
  const dir=mkdtempSync(join(root,'.local/crew-start-test-'));t.after(()=>rmSync(dir,{recursive:true,force:true}));
  const file=join(dir,'starts.json');
  for(const bad of [null,{},[],stations.slice(1),stations.map((s,i)=>i?s:[-3,1,-5]),stations.map((s,i)=>i?s:['-3',0,-5]),stations.map((s,i)=>i?s:[null,0,-5])]) {
    writeFileSync(file,JSON.stringify(bad));assert.throws(()=>readCrewStarts(root,file,4),/crew starts/);
  }
  writeFileSync(file,'[[1e999,0,0],[0,0,1],[0,0,2],[0,0,3]]');assert.throws(()=>readCrewStarts(root,file,4),/crew starts/);
  assert.throws(()=>readCrewStarts(root,'AGENTS.md',4),/crew starts/);
  symlinkSync(join(root,'AGENTS.md'),join(dir,'link.json'));assert.throws(()=>readCrewStarts(root,join(dir,'link.json'),4),/crew starts/);
  writeFileSync(file,'null');
  const {main}=await import('./build-runtime.mjs');
  await assert.rejects(main(['--crew-starts',file]),/crew starts/);
  await assert.rejects(main(['--crew-starts']),/crew starts/);
});

test('actual public station requires the right body, stopped motion and ground support',async()=>{
  const {crewStation}=await import('./crew-starts.mjs');
  const requested=[1,0,3.5];
  assert.deepEqual(crewStation([record()],body,ground,requested).at,[1,0,3.5]);
  const boundary=record();boundary.get(7).set(2,[1_050_000,0,3.5e6]);
  assert.deepEqual(crewStation([boundary],body,ground,requested).residualUm,[50_000,0,0]);
  boundary.get(7).set(2,[1_050_001,0,3.5e6]);assert.equal(crewStation([boundary],body,ground,requested),null);
  const resting=record();resting.get(8).set(4,map([[1,3],[2,map([[1,1]])]]));
  assert.equal(crewStation([resting],body,ground,requested).stopped,true);
  for(const change of [r=>r.set(1,id(3)),r=>r.set(3,id(3)),r=>r.set(4,1),
    r=>r.get(7).get(4).set(1,0),r=>r.get(7).get(4).set(2,id(3)),r=>r.get(7).get(4).set(3,1),
    r=>r.get(7).set(2,[1e6,1e6,3.5e6]),r=>r.get(7).set(2,[1e6,0,3e6]),
    r=>r.get(8).set(2,[1,0,0]),r=>r.get(8).set(3,[0,1,0]),
    r=>r.get(8).set(4,map([[1,3],[2,map([[1,2]])]])),r=>r.set(8,new Map()),r=>r.set(8,null)]) {
    const r=record();change(r);assert.equal(crewStation([r],body,ground,requested),null);
  }
});

test('captured stopped public pose with no published motion qualifies without inventing velocity',async()=>{
  const {crewStation}=await import('./crew-starts.mjs');
  // Failed setup public stream, replayed through its pinned WASM: identifiers normalized.
  // The exact [1,0,3.5] m position and surface support are present; field 8 is absent.
  const captured=map([[1,id(2)],[2,'souls:body@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb2'],
    [3,id(1)],[5,map([[1,1]])],[6,new Map()],
    [7,map([[2,[1000000,0,3500000]],[3,[0,0,1073741824,0]],[4,map([[1,1],[2,id(1)],[3,0]])]])],
    [9,[]],[10,70]]);
  const observed=crewStation([captured],body,ground,[1,0,3.5]);
  assert.deepEqual(observed?.atUm,[1000000,0,3500000]);
  assert.equal(observed.motion,'not-published');
  captured.set(8,map([[1,10],[2,[1,0,0]],[3,[0,0,0]],[4,map([[1,2]])]]));
  assert.equal(crewStation([captured],body,ground,[1,0,3.5]),null);
});

test('ordinal setup sends only an ordinary prejoin Walk and retains observed pose',async()=>{
  const {positionCrew}=await import('./crew-starts.mjs');
  const calls=[],saved=[];let reads=0;
  const seat={info:()=>({body}),cli:async(...words)=>{calls.push(words);return {ok:true,phase:'done'};}};
  const viewer={until:async predicate=>{assert.equal(predicate(),false);assert.equal(predicate(),true);return true;}};
  const observed=await positionCrew({seat,viewer,read:()=>++reads===1?[]:[record()],ground,row:[4,8.5],station:stations[0],ordinal:1,save:value=>saved.push(value)});
  assert.deepEqual(calls,[['walk','1,3.5','--wait']]);assert.deepEqual(observed.requested,[1,0,3.5]);
  assert.deepEqual(observed.observed.at,[1,0,3.5]);assert.equal(saved.length,1);
  await assert.rejects(positionCrew({seat,viewer:{until:async()=>false},read:()=>[],ground,row:[4,8.5],station:stations[0],ordinal:1,save:()=>{}}),/crew start.*observed/);
  await assert.rejects(positionCrew({seat:{...seat,cli:async()=>({ok:true,phase:'running'})},
    viewer:{until:()=>assert.fail('unfinished Walk must stop setup')},read:()=>assert.fail(),ground,row:[4,8.5],station:stations[0],ordinal:1,save:()=>assert.fail()}),/intent not completed/);
});
