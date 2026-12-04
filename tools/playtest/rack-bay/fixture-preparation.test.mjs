import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {fixtureCaptureInput, fixtureReceipt} from './fixture-preparation.mjs';
import {v1BuildPlan} from './v1-build-plan.mjs';
import {encode} from '../../../apps/web/src/v2-engine/source/profile.ts';

const sha=bytes=>createHash('sha256').update(bytes).digest();
const id='39'.repeat(16)+'.1';
function input() {
  const selection=v1BuildPlan('single_bay'),facts=Buffer.from('{}'),entries=new Map([['selected.json',selection.bytes]]);
  const pins=['test:pin'],header=new Map([[6,pins]]);
  const boot=new Map([[1,Buffer.from('souls/public-boot/1')],[2,sha(facts)],[3,pins],[4,[[Buffer.from('selected.json'),sha(selection.bytes)]]]]);
  const events=[{op:'baseline',header:Buffer.from(encode(header)).toString('hex'),baseline:'00'}];
  return {events,boot,facts,entries,catalogue:null,descriptors:'bound descriptors',anchorBody:id,ground:id,planId:id,stocks:[['frame_1',id]],selection};
}
test('preparation forwards exact public bytes and selected entry without reconstructing a pose',()=>{
  const source=input(),result=fixtureCaptureInput(source);
  assert.equal(result.events,source.events);
  assert.deepEqual(result.plan,source.selection.plan);
  assert.equal(result.configuration.catalogueAbsent,true);
  assert.equal(result.configuration.descriptors,source.descriptors);
  assert.deepEqual(Object.keys(result.stocks[0]).sort(),['id','place']);
});
test('preparation refuses changed source bytes, another plan revision and a replacement baseline',()=>{
  const changed=input();changed.entries.set('selected.json',Buffer.from('{}'));
  assert.throws(()=>fixtureCaptureInput(changed),/entry fingerprint/);
  const other=input();other.selection={...other.selection,pin:{...other.selection.pin,sha256:'0'.repeat(64)}};
  assert.throws(()=>fixtureCaptureInput(other),/exact selected revision/);
  const replaced=input();replaced.events.push(replaced.events[0]);
  assert.throws(()=>fixtureCaptureInput(replaced),/one complete setup/);
});
test('native source mismatch fails even when a query reports proved',()=>{
  const pin={sourceHead:'1'.repeat(40),sha256:'2'.repeat(64),engineHead:'3'.repeat(40),geometrySources:{solid:'a',scene:'b'}};
  assert.throws(()=>fixtureReceipt({proved:true,geometrySources:{solid:'wrong',scene:'b'}},pin),/source mismatch/);
  const refused=fixtureReceipt({proved:false,unproved:'blocked',geometrySources:pin.geometrySources},pin);
  assert.equal(refused.proved,false);assert.equal(refused.unproved,'blocked');
});
