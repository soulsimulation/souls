import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {fixtureCaptureInput, fixtureReceipt} from './fixture-preparation.mjs';
import {v1BuildPlan} from './v1-build-plan.mjs';
import {libraryKinds} from '../../entry/plan.mjs';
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
function published(source, plan) {
  const bytes=Buffer.from(JSON.stringify(plan,null,1)+'\n');
  source.entries.set('selected.json',bytes);
  source.boot.set(4,[[Buffer.from('selected.json'),sha(bytes)]]);
  return bytes;
}
test('native serialization preserves the whole selected plan and both byte identities',()=>{
  const source=input();
  const reversed=Object.fromEntries(Object.entries(source.selection.plan).reverse());
  const bytes=published(source,reversed),result=fixtureCaptureInput(source);
  assert.notEqual(sha(bytes).toString('hex'),source.selection.pin.sha256);
  assert.deepEqual(result.planProvenance,{authoredSha256:source.selection.pin.sha256,
    publishedSha256:sha(bytes).toString('hex'),publishedEntry:'selected.json'});
  assert.deepEqual(result.plan,source.selection.plan);
});
test('boot-bound plan mutations and changed authored revisions remain refused',()=>{
  for(const mutate of [
    plan=>{plan.title='changed';},
    plan=>{plan.kind='mars:other_revision';},
    plan=>{plan.unrecognized_contract={required:true};},
    plan=>{plan.prerequisites={flat_site:false};},
    plan=>{Object.values(plan.slots)[0].at_mm[0]+=1;},
  ]) {
    const source=input(),plan=structuredClone(source.selection.plan);
    mutate(plan);published(source,plan);
    assert.throws(()=>fixtureCaptureInput(source),/exact selected revision/);
  }
  const source=input();
  source.selection={...source.selection,bytes:Buffer.from(JSON.stringify(source.selection.plan))};
  assert.throws(()=>fixtureCaptureInput(source),/exact selected revision/);
  const changed=input();changed.selection.plan=structuredClone(changed.selection.plan);
  changed.selection.plan.unrecognized_contract=true;
  assert.throws(()=>fixtureCaptureInput(changed),/exact selected revision/);
});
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

test('boot-bound loaded material revisions must match the selected checkout before joining',()=>{
  const source=input();
  const accepted={kind:'mars:deck_beam',state:{member_stand_mm:{default:850},member_across_mm:{default:450}}};
  source.materialEntries={'mars:deck_beam':accepted};
  const publish=entry=>{const bytes=Buffer.from(JSON.stringify(entry));source.entries.set('beam.json',bytes);source.boot.set(4,[...source.boot.get(4).filter(([name])=>name.toString()!=='beam.json'),[Buffer.from('beam.json'),sha(bytes)]]);};
  publish({...accepted,state:{member_stand_mm:{default:760}}});
  assert.throws(()=>fixtureCaptureInput(source),/loaded material revision differs/);
  publish(accepted);
  assert.deepEqual(fixtureCaptureInput(source).materialProvenance['mars:deck_beam'],{publishedSha256:sha(Buffer.from(JSON.stringify(accepted))).toString('hex')});
});

test('timber shade guards every boot-bound material revision before the original joins', () => {
  const selection = v1BuildPlan('timber_shade'), kinds = libraryKinds();
  const materials = Object.fromEntries([...new Set(Object.values(selection.plan.slots).flatMap(s => s.kinds))]
    .map(kind => [kind, kinds.get(kind)]));
  assert.deepEqual(Object.keys(materials), ['mars:timber_bent', 'mars:timber_rail', 'mars:shade_cloth']);
  for (const changed of [null, ...Object.keys(materials)]) {
    const source = input();
    source.selection = selection;
    published(source, selection.plan);
    source.materialEntries = materials;
    for (const [kind, entry] of Object.entries(materials)) {
      const loaded = structuredClone(entry);
      if (kind === changed) loaded.state.carry_crew.default += 1;
      const name = `${kind.split(':')[1]}.json`, bytes = Buffer.from(JSON.stringify(loaded));
      source.entries.set(name, bytes);
      source.boot.set(4, [...source.boot.get(4), [Buffer.from(name), sha(bytes)]]);
    }
    if (changed) assert.throws(() => fixtureCaptureInput(source), /loaded material revision differs/, changed);
    else assert.deepEqual(Object.keys(fixtureCaptureInput(source).materialProvenance), Object.keys(materials));
  }
});
