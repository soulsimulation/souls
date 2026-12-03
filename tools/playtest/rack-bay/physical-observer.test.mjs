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

test('final physical verdict includes faults from the post-seat held interval', async () => {
  const {physicalPass} = await import('./physical-observer.mjs');
  assert.equal(physicalPass([{proved:true,faults:[]}]),true);
  assert.equal(physicalPass([{proved:true,faults:[]},{proved:true,faults:[{category:'unsupported-part'}]}]),false);
  assert.equal(physicalPass([{proved:false,faults:[]}]),false);
  assert.equal(physicalPass([]),false);
});

test('post-seat faults retain category and reason in the final verdict', async () => {
  const {physicalVerdict} = await import('./physical-observer.mjs');
  const fault={category:'soul-stuck',reason:'body.pose-not-supported'};
  assert.deepEqual(physicalVerdict([{proved:true,faults:[fault]}]),{proved:true,pass:false,faults:[fault]});
});
