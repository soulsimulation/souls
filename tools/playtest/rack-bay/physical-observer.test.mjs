import assert from 'node:assert/strict';
import test from 'node:test';
import {invariantFields, observerExecutable} from './physical-observer.mjs';
test('unproved public state is never reclassified as a stuck or unsupported fault', () => {
  assert.deepEqual(invariantFields({proved:false,faults:[],unproved:'public part geometry missing'}),{unsupported:[],stuck:[],unproved:['public part geometry missing']});
  const result=invariantFields({proved:true,faults:[{category:'soul-stuck',reason:'off-surface'},{category:'unsupported-part',reason:'support.none'}]});
  assert.equal(result.stuck.length,1); assert.equal(result.unsupported.length,1); assert.deepEqual(result.unproved,[]);
});
test('public observer requires a prebuilt executable, without a build fallback', () => {
  assert.throws(()=>observerExecutable('/fixture',null),/prebuilt public observer/);
  assert.throws(()=>observerExecutable('/fixture','outside'),/prebuilt public observer/);
});
