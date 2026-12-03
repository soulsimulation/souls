import assert from 'node:assert/strict';
import test from 'node:test';
import {invariantFields, observerExecutable} from './physical-observer.mjs';
test('unproved public state is never reclassified as a stuck or unsupported fault', () => {
  assert.deepEqual(invariantFields({proved:false,faults:[],unproved:'public part geometry missing'}),{unsupported:[],stuck:[],landedOn:[],unproved:['public part geometry missing']});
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

test('measurement boundary retains setup evidence before allowing measured commands',async()=>{
  const {beginPhysicalMeasurement}=await import('./physical-observer.mjs');
  const calls=[],setup={proved:false,faults:[],unproved:['public physical anchor missing']};
  const observer={async observe(events){calls.push(events);return calls.length===1?setup:{proved:true,faults:[]};}};
  const retained=[],saved=[];
  const result=await beginPhysicalMeasurement({observer,capture:{drain:()=>[{op:'baseline'}]},retain:e=>retained.push(e),saveSetup:s=>saved.push(s)});
  assert.deepEqual(saved,[setup]);assert.equal(result.setup,setup);
  assert.deepEqual(retained,[{op:'baseline'},{op:'measurement-start'}]);
  const refused=[];
  await assert.rejects(beginPhysicalMeasurement({observer:{async observe(events){if(events[0].op==='measurement-start')throw Error('gate refused');return setup;}},capture:{drain:()=>[{op:'baseline'}]},retain:e=>refused.push(e),saveSetup:()=>{}}),/gate refused/);
  assert.deepEqual(refused,[{op:'baseline'}]);
});

test('native final occupancy faults reach the build landing verdict',()=>{
  const fault={category:'part-on-soul',reason:'site.occupied'};
  assert.deepEqual(invariantFields({proved:true,faults:[fault]}).landedOn,[fault]);
});
