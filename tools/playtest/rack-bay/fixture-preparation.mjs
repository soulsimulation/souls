// Observe committed creator setup before joins; never simulate or repair a placement.
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {execFileSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import {isDeepStrictEqual} from 'node:util';
import {decode, encode} from '../../../apps/web/src/v2-engine/source/profile.ts';
import {localOutputPath} from './input-path.mjs';
import {verifyPublicSupport, publicEntryName} from './public-support.mjs';
import {libraryKinds} from '../../entry/plan.mjs';

const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const sources = {solid:'v2/crates/replica/src/kinds/solid.rs',scene:'v2/crates/sim/src/ground/scene.rs'};
const id = value => {
  const match = /^([a-f0-9]{32})[.-]([0-9]+)$/.exec(String(value));
  if (!match) throw Error('fixture public id invalid');
  return Buffer.from(encode([Buffer.from(match[1],'hex'),BigInt(match[2])])).toString('hex');
};
export function fixtureReaderPin({root, file, executable, engineHead}) {
  const pin = JSON.parse(readFileSync(localOutputPath(root,file)));
  if (pin.format !== 'rack-fixture-reader/1' || !/^[a-f0-9]{40}$/.test(pin.sourceHead) || !/^[a-f0-9]{40}$/.test(engineHead)
      || !/^[a-f0-9]{64}$/.test(pin.sha256) || sha(readFileSync(localOutputPath(root,executable))) !== pin.sha256)
    throw Error('fixture reader artifact pin mismatch');
  const geometrySources = Object.fromEntries(Object.entries(sources).map(([key,path]) => [key,sha(execFileSync('git',['show',`${engineHead}:${path}`],{cwd:root}))]));
  const readerSources = Object.fromEntries(Object.entries(sources).map(([key,path]) => [key,sha(execFileSync('git',['show',`${pin.sourceHead}:${path}`],{cwd:root}))]));
  if (JSON.stringify(geometrySources) !== JSON.stringify(readerSources)) throw Error('fixture reader and engine geometry sources differ');
  return {...pin, engineHead, geometrySources};
}
export function fixtureCaptureInput({events, boot, facts, entries, catalogue, descriptors, anchorBody, ground, planId, stocks, selection, materialEntries = {}}) {
  if (!Array.isArray(events) || events[0]?.op !== 'baseline' || events.filter(e => e.op === 'baseline').length !== 1)
    throw Error('fixture requires one complete setup public capture');
  const header = decode(Buffer.from(events[0].header,'hex'));
  const support = verifyPublicSupport({header,boot,facts,entries,catalogue});
  const materialProvenance={};
  for (const [kind,expected] of Object.entries(materialEntries)) {
    if (!isDeepStrictEqual(support.entries[kind],expected)) throw Error('fixture loaded material revision differs from selected checkout');
    const loaded=[...entries].find(([,bytes])=>JSON.parse(Buffer.from(bytes).toString('utf8')).kind===kind);
    materialProvenance[kind]={publishedSha256:sha(loaded[1])};
  }
  const {pin,plan} = selection;
  const selected = [...entries].filter(([,bytes]) => JSON.parse(Buffer.from(bytes).toString('utf8')).kind === pin.kind);
  if (sha(selection.bytes) !== pin.sha256 || !isDeepStrictEqual(JSON.parse(Buffer.from(selection.bytes).toString('utf8')),plan)
      || selected.length !== 1 || !isDeepStrictEqual(support.entries[pin.kind],plan)
      || Object.keys(plan.slots).length !== pin.count)
    throw Error('fixture public plan differs from exact selected revision');
  // Seeding serializes the entry again. Bind the authored bytes separately from
  // the exact native bytes already verified against the captured public boot.
  const planProvenance={authoredSha256:pin.sha256,publishedSha256:sha(selected[0][1]),publishedEntry:selected[0][0]};
  if (typeof descriptors !== 'string' || !descriptors.trim()) throw Error('fixture public descriptors missing');
  return {mode:'fixture',materialProvenance,configuration:{op:'configure',...support,catalogueAbsent:catalogue==null,descriptors,entry:{body:id(anchorBody)}},
    events,ground:id(ground),planId:id(planId),plan,planProvenance,stocks:stocks.map(([place,node])=>({place,id:id(node)}))};
}
export function fixtureReceipt(result, pin) {
  if (JSON.stringify(result?.geometrySources) !== JSON.stringify(pin.geometrySources)) throw Error('fixture executable geometry source mismatch');
  return {...result, reader:{sourceHead:pin.sourceHead,sha256:pin.sha256},engineHead:pin.engineHead};
}
export function checkPreparedFixture({root,executable,pin,worldDir,output,events,anchorBody,ground,planId,stocks,selection,env}) {
  const read = name => readFileSync(localOutputPath(root,join(worldDir,name)));
  const boot=decode(read('boot')),entries=new Map();
  if (!(boot instanceof Map) || !Array.isArray(boot.get(4))) throw Error('fixture public boot manifest missing');
  for (const [bytes] of boot.get(4)) {
    const name=Buffer.from(bytes).toString('utf8');
    if (!publicEntryName(name)) throw Error('fixture public entry name invalid');
    entries.set(name,read(join('entries',name)));
  }
  const kinds=libraryKinds(root);
  const input=fixtureCaptureInput({events,boot,facts:read('facts.json'),entries,catalogue:boot.has(7)?read('bodies.json'):null,
    descriptors:read('world.kinds').toString('utf8'),anchorBody,ground,planId,stocks,selection,
    materialEntries:Object.fromEntries([...new Set(Object.values(selection.plan.slots).flatMap(slot=>slot.kinds??[]))].map(kind=>{
      const entry=kinds.get(kind);
      if(!entry)throw Error('fixture selected material entry missing');
      return [kind,entry];
    }))});
  writeFileSync(localOutputPath(root,join(output,'fixture-input.json')),JSON.stringify(input));
  if (sha(readFileSync(localOutputPath(root,executable))) !== pin.sha256) throw Error('fixture reader changed after startup pin');
  const result=JSON.parse(execFileSync(executable,[],{cwd:root,env,input:JSON.stringify(input),encoding:'utf8',timeout:30_000,maxBuffer:64*1024*1024}));
  const receipt={...fixtureReceipt(result,pin),planPin:selection.pin,planProvenance:input.planProvenance,materialProvenance:input.materialProvenance,
    publicSupport:{boot:sha(read('boot')),facts:sha(read('facts.json')),descriptors:sha(read('world.kinds')),
      entries:Object.fromEntries([...entries].map(([name,bytes])=>[name,sha(bytes)]))}};
  writeFileSync(localOutputPath(root,join(output,'fixture-preparation.json')),JSON.stringify(receipt,null,2));
  if (receipt.proved !== true) throw Error(`fixture preparation unproved: ${receipt.unproved ?? 'native verdict missing'}`);
  return receipt;
}
