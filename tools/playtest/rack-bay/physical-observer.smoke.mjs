// Scoped integration smoke using a native-produced public fixture and prebuilt observer.
// First run the incremental native test with RACK_OBSERVER_FIXTURE=1 into a local log.
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync,mkdirSync} from 'node:fs';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
import {decode,encode} from '../../../apps/web/src/v2-engine/source/profile.ts';
import {localOutputPath} from './input-path.mjs';
import {startPublicObserver,invariantFields} from './physical-observer.mjs';

const root=resolve(import.meta.dirname,'../../..');
const [fixtureLog,executable]=process.argv.slice(2);
if(!fixtureLog||!executable)throw new Error('native fixture log and prebuilt observer required');
const line=readFileSync(localOutputPath(root,fixtureLog),'utf8').split('\n').find(s=>s.startsWith('RACK_PUBLIC_FIXTURE:'));
if(!line)throw new Error('native public fixture missing');
const fixture=JSON.parse(line.slice('RACK_PUBLIC_FIXTURE:'.length));
const output=localOutputPath(root,join(root,'.local/5737-observer/adapter-smoke'));
const worldDir=join(output,'world');
mkdirSync(join(worldDir,'entries'),{recursive:true});
const hash=b=>createHash('sha256').update(b).digest();
const facts=Buffer.from('{}'),catalogue=Buffer.from(fixture.catalogue),manifest=[];
let serial=0;
for(const entry of Object.values(fixture.entries)) {
  const name=`entry-${serial++}.json`,bytes=Buffer.from(JSON.stringify(entry));
  writeFileSync(join(worldDir,'entries',name),bytes);
  manifest.push([Buffer.from(name),hash(bytes)]);
}
const header=decode(Buffer.from(fixture.header,'hex'));
const boot=new Map([[1,Buffer.from('souls/public-boot/1')],[2,hash(facts)],[3,header.get(6)],[4,manifest],[7,hash(catalogue)]]);
writeFileSync(join(worldDir,'boot'),encode(boot));
if(typeof fixture.descriptors!=='string')throw Error('native fixture descriptor missing');
writeFileSync(join(worldDir,'world.kinds'),fixture.descriptors);
writeFileSync(join(worldDir,'facts.json'),facts);
writeFileSync(join(worldDir,'bodies.json'),catalogue);
const env={BRAIN_MODE:'fake',DATA_DIR:output,TMPDIR:output,SOULS_HOME:output};
const open=()=>startPublicObserver({root,executable,worldDir,output,anchorBody:fixture.anchor,env});
const baseline={op:'baseline',header:fixture.header,baseline:fixture.baseline};
let observer=open();
try {
  const first=await observer.observe([baseline]);
  assert.equal(first.proved,true);assert.deepEqual(first.faults,[]);console.log('baseline passed');
  const changed=await observer.observe([{op:'part',bytes:fixture.part,deferred:true},{op:'verify'}]);
  assert.equal(changed.proved,true);
  assert.equal(invariantFields(changed).stuck.length,1);console.log('incremental fault passed');
  await assert.rejects(observer.observe([{op:'part',bytes:'00',deferred:false}]));
  await assert.rejects(observer.observe([]),/public observer process failed/);
} finally {await observer.close();}
// Both complete public states must survive one drain, even when the final state is clean.
observer=open();
try {
  await observer.observe([baseline,{op:'measurement-start'}]);
  const batch=await observer.observe([baseline,{op:'part',bytes:fixture.part,deferred:true},{op:'verify'},baseline]);
  assert.equal(batch.proved,true);
  assert.equal(invariantFields(batch).stuck.length,1,'repaired final state must not erase earlier fault');
  assert.equal(batch.observations.length,3,'inspect complete baseline/Part boundaries only');
  assert.ok(batch.observations.every(sample=>sample.phase==='measurement'));
} finally {await observer.close();}
observer=open();
try {
  const missing={...baseline,baseline:fixture.beforeAnchor};
  const setup=await observer.observe([missing,baseline]);
  assert.equal(setup.proved,false);
  assert.equal(setup.observations[0].phase,'setup');
  assert.match(setup.observations[0].unproved,/anchor missing/);
  assert.equal(setup.observations[1].proved,true);
  const gate=await observer.observe([{op:'measurement-start'}]);
  assert.equal(gate.proved,true);assert.deepEqual(gate.faults,[]);
  const measured=await observer.observe([missing,baseline]);
  assert.equal(measured.proved,false);
  assert.equal(measured.observations[0].phase,'measurement');
} finally {await observer.close();}
observer=open();
try {
  await observer.observe([{...baseline,baseline:fixture.beforeAnchor}]);
  await assert.rejects(observer.observe([{op:'measurement-start'}]),/setup physical gate refused/);
} finally {await observer.close();}
// Fingerprint failure must propagate before accepting physical state.
writeFileSync(join(worldDir,'bodies.json'),Buffer.from('{}'));
observer=open();
try {await assert.rejects(observer.observe([baseline]),/catalogue fingerprint mismatch/);}
finally {await observer.close();writeFileSync(join(worldDir,'bodies.json'),catalogue);}
console.log('PASS: native baseline, incremental physical fault, poisoned-stream refusal, and boot fingerprint refusal');
