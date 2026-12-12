import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync,writeFileSync,mkdirSync,mkdtempSync,rmSync,existsSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {pathToFileURL} from 'node:url';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {execFileSync} from 'node:child_process';
import {coreLibrary,defSchema,hashOf} from '../../packages/world-compiler/src/index.ts';
import {canonicalAppearance,bindServedAppearance} from './canonical-appearance.mjs';
const sha=b=>createHash('sha256').update(b).digest('hex');
export const KIND='eden:soup_bowl@12207564419b011f4ce981686d39b826d5d31c2efb240185c0fead65f515f3cd162f';
export function appearanceFixture(){
 const entry=JSON.parse(readFileSync(new URL('../../content/kinds/food/soup_bowl.json',import.meta.url),'utf8'));
 const template=JSON.parse(readFileSync(new URL('../../worlds/templates/shared-camp-meal.json',import.meta.url),'utf8'));
 const source=template.batches.flatMap(b=>b.ops).find(op=>op.op==='define'&&op.def.name==='core-soup_bowl').def;
 const parsed=defSchema.parse(source),{budget,...body}=parsed;
 const stored={...parsed,hash:hashOf(body),ref:'core-soup_bowl@1',by:'test',born:0};
 assert.equal(stored.hash,'559a63921da3d3856ccc070141f13cbcdde5caaa3aa4dbb5fbcc97b47ec7e14d');
 const line=`{1: "eden:soup_bowl", 2: "thing", 6: {}, 11: ["thing"], 19: "${stored.hash}"}`;
 // Independent, exact retained native decoder answer. Never accepts a reconstructed different source/record.
 const editKinds=text=>JSON.stringify(text===line?{[KIND]:{admits:['thing'],slots:{}}}:{});
 const facts=JSON.stringify({ground:{defs:[{ref:stored.ref,body:JSON.stringify(stored)}]},kinds:[{ref:stored.ref,hash:stored.hash}],things:[{id:'e_bowl0001',ref:stored.ref,def:stored.ref}]});
 return {input:{world:'meal',stream:'/s/meal/',facts,kinds:line,entries:[JSON.stringify(entry)],editKinds},entry,stored,line};
}
test('actual boot entry and exact import record project only appearance, state fields and grip',()=>{
 const f=appearanceFixture(),p=canonicalAppearance(f.input);assert.equal(p.rows.length,1);const row=p.rows[0];
 assert.equal(row.kind,KIND);assert.deepEqual(row.entry.points,f.entry.points);assert.deepEqual(row.entry.state,f.entry.state);
 assert.equal(row.sourceEntry.sha256,sha(f.input.entries[0]));assert.equal(row.sourceDef.sha256,f.stored.hash);
 assert.equal(row.entry.forms,undefined);assert.equal(row.entry.text,undefined);assert.equal(row.entrySHA256,sha(JSON.stringify(row.entry)));
 const bad=structuredClone(JSON.parse(f.input.facts));bad.kinds[0].hash='a'.repeat(64);
 assert.throws(()=>canonicalAppearance({...f.input,facts:JSON.stringify(bad)}),/stored-def/);
 const changed=appearanceFixture();changed.input.editKinds=text=>text===changed.line?JSON.stringify({[KIND]:{admits:['thing'],slots:{}}}):'{}';
 const unrelated=JSON.parse(changed.input.facts);const def=JSON.parse(unrelated.ground.defs[0].body);def.description='unrelated';const {hash,ref,by,born,budget,...part}=def;def.hash=hashOf(part);unrelated.ground.defs[0].body=JSON.stringify(def);unrelated.kinds[0].hash=def.hash;
 assert.equal(canonicalAppearance({...changed.input,facts:JSON.stringify(unrelated)}).rows.length,0,'same ref/name with a different StoredDef never aliases the actual native revision');
});
test('ambiguous native revisions/entries and malformed world stay unsupported',()=>{
 const f=appearanceFixture();assert.throws(()=>canonicalAppearance({...f.input,world:'../meal'}),/world/);
 assert.throws(()=>canonicalAppearance({...f.input,entries:[...f.input.entries,...f.input.entries]}),/entry-ambiguous/);
 const editKinds=()=>JSON.stringify({[KIND]:{admits:['thing']},[KIND.replace(/.$/,'e')]:{admits:['thing']}});
 assert.equal(canonicalAppearance({...f.input,editKinds}).rows.length,0);
});
test('an unrelated stale core revision cannot suppress an exact bowl appearance (#6798)',()=>{
 const f=appearanceFixture(),facts=JSON.parse(f.input.facts);
 const other=coreLibrary().all().find(d=>d.hash!==f.stored.hash);
 assert.ok(other);
 facts.kinds.unshift({ref:other.ref,hash:'a'.repeat(64)});
 assert.deepEqual(canonicalAppearance({...f.input,facts:JSON.stringify(facts)}).rows,canonicalAppearance(f.input).rows);
});
test('every potentially matching definition still refuses corrupted identity, body or schema (#6798)',()=>{
 const cases={
  'source hash':(facts,stored)=>{facts.kinds[0].hash='a'.repeat(64);},
  'stored hash':(facts,stored)=>{stored.hash='a'.repeat(64);},
  'body hash':(facts,stored)=>{stored.description='damaged';},
  ref:(facts,stored)=>{stored.ref='another@1';},
  schema:(facts,stored)=>{stored.make={kind:'invalid'};},
 };
 for(const [name,damage]of Object.entries(cases)){
  const f=appearanceFixture(),facts=JSON.parse(f.input.facts),stored=JSON.parse(facts.ground.defs[0].body);
  damage(facts,stored);facts.ground.defs[0].body=JSON.stringify(stored);
  assert.throws(()=>canonicalAppearance({...f.input,facts:JSON.stringify(facts)}),/canonical-appearance\.stored-def \(eden:soup_bowl: /,name);
 }
});
// #6798: production Eden pins core-sack@1 at the revision it was imported with; its facts (exported before #5575) do not
// carry those bytes, and the core library holds another revision under that ref. A world beside its soup bowl, as stored.
const SACK='eden:sack@1220'+'b'.repeat(64);
function sackWorld(pinned){
 const f=appearanceFixture(),facts=JSON.parse(f.input.facts),sackEntry=readFileSync(new URL('../../content/kinds/storage/sack.json',import.meta.url),'utf8');
 const sackLine=`{1: "eden:sack", 2: "thing", 6: {}, 11: ["thing"], 19: "${pinned}"}`;
 facts.kinds.push({ref:'core-sack@1',hash:pinned});facts.things.push({id:'e_sack0001',ref:'core-sack@1',def:'core-sack@1'});
 const world=`${f.line}\n${sackLine}`,answer={[f.line]:{[KIND]:{admits:['thing'],slots:{}}},[sackLine]:{[SACK]:{admits:['thing'],slots:{}}},[world]:{[KIND]:{admits:['thing'],slots:{}},[SACK]:{admits:['thing'],slots:{}}}};
 return {...f.input,facts:JSON.stringify(facts),kinds:world,entries:[...f.input.entries,sackEntry],editKinds:text=>JSON.stringify(answer[text]??{})};
}
const olderRevision=ref=>{const {hash,ref:r,by,born,budget,...rest}=coreLibrary().get(ref),{budget:b,...body}=defSchema.parse({...rest,description:`${rest.description} (an older revision)`});return hashOf(body);};
test('a pinned older revision of a core ref, whose bytes no one holds, binds the world without it: its kind keeps its stand-in (#6798)',()=>{
 const older=olderRevision('core-sack@1');assert.notEqual(older,coreLibrary().get('core-sack@1').hash);
 const input=sackWorld(older),unheld=[],p=canonicalAppearance({...input,unheld});
 assert.deepEqual(p.rows.map(r=>r.kind),[KIND],'the bowl is drawn from its entry; the sack is not drawn from bytes of another revision');
 assert.deepEqual(unheld,[{kind:SACK,ref:'core-sack@1',sha256:older}]);
});
test('a pinned current core revision is found by its hash and checked; a damaged recorded hash still refuses (#6798)',()=>{
 const current=coreLibrary().get('core-sack@1'),unheld=[],p=canonicalAppearance({...sackWorld(current.hash),unheld});
 const sack=p.rows.find(r=>r.kind===SACK);
 assert.deepEqual(sack.sourceDef,{ref:'core-sack@1',sha256:current.hash});assert.deepEqual(sack.origins,['e_sack0001']);assert.deepEqual(unheld,[]);
 // the world pins the library's current revision, but its facts record another hash: damaged, refused as before
 const input=sackWorld(current.hash),facts=JSON.parse(input.facts);facts.kinds.at(-1).hash=olderRevision('core-sack@1');
 assert.throws(()=>canonicalAppearance({...input,facts:JSON.stringify(facts)}),/canonical-appearance\.stored-def \(eden:sack: source hash\)/);
});
// #7092: the revisions worldd pins for Eden's apple and carry weight, which no template thing uses (its made kinds).
const MADE={'eden:apple':'eden:apple@1220719d3cb2cac5d634863941cd4a248f3e3d448a33ca336c3cd4aad399467dad6a','eden:carry_weight':'eden:carry_weight@1220bc4d04e1c706fb94bf9ae83b3c9c81caaf232e4206ba35a490ed965722f6a829'};
const madeLine=name=>`{1: ${JSON.stringify(name)}, 2: "thing", 6: {}, 11: ["thing"], 19: "${sha(`souls/made/${name}`)}"}`;
function madeFixture(){
 const entries=['food/apple','exercise/carry_weight'].map(f=>readFileSync(new URL(`../../content/kinds/${f}.json`,import.meta.url),'utf8'));
 const pinned=Object.fromEntries(Object.values(MADE).map(k=>[k,{admits:['thing'],slots:{}}]));
 const editKinds=text=>JSON.stringify(text==='world kinds'?pinned:Object.fromEntries(Object.entries(MADE).filter(([n])=>text===madeLine(n)).map(([,k])=>[k,pinned[k]])));
 return {world:'eden',stream:'/s/eden/',facts:JSON.stringify({ground:{defs:[]},kinds:[],things:[]}),kinds:'world kinds',entries,editKinds};
}
test('#7092: a kind the world pins for its entry alone (its made kind) is bound by that revision, with no def and no origins',()=>{
 const input=madeFixture(),p=canonicalAppearance(input);
 assert.deepEqual(p.rows.map(r=>r.kind).sort(),Object.values(MADE).sort());
 for(const row of p.rows){const entry=JSON.parse(input.entries.find(e=>JSON.parse(e).kind===row.sourceEntry.kind));
  assert.equal(row.sourceDef,undefined);assert.equal(row.origins,undefined);
  assert.deepEqual(row.entry.points,entry.points);assert.deepEqual(row.entry.looks.shape,entry.looks.shape);assert.equal(row.entrySHA256,sha(JSON.stringify(row.entry)));}
 // a revision of that name the world pins otherwise (a template's def, a kind a creator defined) is not its made kind
 const other={...input,editKinds:text=>text==='world kinds'?input.editKinds(text):'{}'};
 assert.equal(canonicalAppearance(other).rows.length,0,'no made kind: no row, the hand keeps its stand-in');
 const unrelated=coreLibrary().all()[0];
 const stale={...input,facts:JSON.stringify({ground:{defs:[]},kinds:[{ref:unrelated.ref,hash:'a'.repeat(64)}],things:[]})};
 assert.deepEqual(canonicalAppearance(stale).rows,p.rows,'an unrelated stale core revision cannot suppress made kinds');
});
test('existing pinned native editKinds accepts the exact import identity (optional decoder integration)',{skip:!process.env.SOULS_REPLICA_PKG?'Native decoder package absent; pure recorded-answer controls still run. Set SOULS_REPLICA_PKG for actual decoder integration.':false},async()=>{
 const pkg=process.env.SOULS_REPLICA_PKG,wire=await import(pathToFileURL(join(pkg,'replica.js')).href);wire.initSync({module:readFileSync(join(pkg,'replica_bg.wasm'))});
 const f=appearanceFixture();assert.equal(canonicalAppearance({...f.input,editKinds:wire.editKinds}).rows[0].kind,KIND);
 for(const [name,kind] of Object.entries(MADE))assert.ok(Object.hasOwn(JSON.parse(wire.editKinds(madeLine(name))),kind),`${name}: the made line is the world's pin`);
});
test('an exported world keeps each own def as stored: its body hashes to the hash its kind row names (mars-camp stair)',async()=>{
 const {execFileSync}=await import('node:child_process'),{mkdtempSync,rmSync}=await import('node:fs'),{tmpdir}=await import('node:os');
 const root=new URL('../../',import.meta.url).pathname,dir=mkdtempSync(join(tmpdir(),'appearance-export-')),out=join(dir,'facts.json');
 try{
  execFileSync(process.execPath,['v2/tools/import-eden/export/export.ts','--template','worlds/templates/mars-camp.json','--out',out],{cwd:root,timeout:60000,stdio:'pipe'});
  const f=JSON.parse(readFileSync(out,'utf8')),kinds=new Map(f.kinds.map(k=>[k.ref,k.hash]));
  assert.ok(f.ground.defs.some(r=>r.ref==='mars-lookout-stair@1'));
  for(const row of f.ground.defs){const stored=JSON.parse(row.body),{budget,...body}=defSchema.parse(stored);
   assert.equal(hashOf(body),stored.hash,`${row.ref}: body hashes to its stored hash`);if(kinds.has(row.ref))assert.equal(kinds.get(row.ref),stored.hash,row.ref);}
 }finally{rmSync(dir,{recursive:true,force:true});}
});
test('every world template boots through the appearance check: its exported facts are read and every kind passes stored-def (Eden-2026 is 12 MB)',async()=>{
 const {execFileSync}=await import('node:child_process'),{mkdtempSync,rmSync,readdirSync}=await import('node:fs'),{tmpdir}=await import('node:os');
 const {readSource}=await import('./canonical-appearance.mjs');
 const root=new URL('../../',import.meta.url).pathname,dir=mkdtempSync(join(tmpdir(),'appearance-templates-')),f=appearanceFixture();
 const names=readdirSync(join(root,'worlds/templates')).filter(n=>n.endsWith('.json')&&JSON.parse(readFileSync(join(root,'worlds/templates',n),'utf8')).schema==='genesis/1');
 assert.ok(names.includes('eden-2026.json')&&names.includes('mars-camp.json'),names.join(' '));
 try{for(const n of names){
  const out=join(dir,n);execFileSync(process.execPath,['v2/tools/import-eden/export/export.ts','--template',join('worlds/templates',n),'--out',out],{cwd:root,timeout:120000,stdio:'pipe'});
  const facts=readSource(out).toString(),named=JSON.stringify({[KIND]:{admits:['thing'],slots:{}}});
  // Check all freshly exported definitions explicitly, including ones irrelevant to the fixture's exact native kind.
  const source=JSON.parse(facts),defs=new Map(source.ground.defs.map(d=>[d.ref,JSON.parse(d.body)]));
  for(const kind of source.kinds){
   const stored=defs.get(kind.ref)??coreLibrary().get(kind.ref);assert.ok(stored,kind.ref);
   const {budget,...body}=defSchema.parse(stored);
   assert.equal(stored.ref,kind.ref);assert.equal(stored.hash,kind.hash);assert.equal(hashOf(body),kind.hash);
  }
  const p=canonicalAppearance({...f.input,world:'w',stream:'/s/w/',facts,kinds:'kinds',editKinds:t=>t==='kinds'?named:'{}'});
  assert.equal(p.sources.facts,sha(facts),n);
 }}finally{rmSync(dir,{recursive:true,force:true});}
});
test('the release binds each served world of the cutover binding to its placed folder\'s appearance, once (#6798)',async()=>{
 const f=appearanceFixture(),tmp=mkdtempSync(join(tmpdir(),'bind-appearance-'));
 try{
  const pkg=join(tmp,'client'),worlds=join(tmp,'worlds'),name='a'.repeat(32)+'-'+'b'.repeat(32)+'-1',placed=join(worlds,name),out=join(tmp,'appearance');
  mkdirSync(pkg,{recursive:true});mkdirSync(join(placed,'entries/food'),{recursive:true});
  // The page's replica, answering this world's kinds line as the native decoder does.
  writeFileSync(join(pkg,'replica.js'),`const line=${JSON.stringify(f.line)};export function initSync(){}export function editKinds(t){return JSON.stringify(t===line?{${JSON.stringify(KIND)}:{admits:['thing'],slots:{}}}:{});}`);
  writeFileSync(join(pkg,'replica_bg.wasm'),'');
  writeFileSync(join(placed,'facts.json'),f.input.facts);writeFileSync(join(placed,'world.kinds'),f.line);writeFileSync(join(placed,'entries/food/soup_bowl.json'),f.input.entries[0]);
  const stream=`/s/w/${name}/views/`,routes=join(tmp,'routes.json'),file=join(tmp,'binding.json');
  writeFileSync(routes,JSON.stringify({schema:'souls/world-routes/1',worlds:{meal:{stream,canonical:true},lab:{stream:'/s/w/gone/views/',canonical:true}}}));
  writeFileSync(file,JSON.stringify({schema:'souls/cutover-binding/2',worlds:[{oldWorldId:'meal-1',canonicalSlug:'meal',routesFile:routes,clientDir:pkg},{oldWorldId:'lab-1',canonicalSlug:'lab',routesFile:routes,clientDir:pkg}]}));
  const lines=[],first=await bindServedAppearance({binding:file,worlds,out,log:l=>lines.push(l)});
  assert.equal(first.changed,1);
  const [meal,lab]=JSON.parse(readFileSync(file,'utf8')).worlds,bytes=readFileSync(meal.appearance.file);
  assert.deepEqual({...meal.appearance,file:undefined},{file:undefined,sha256:sha(bytes),world:'meal',stream});
  assert.equal(meal.appearance.file,join(out,`${sha(bytes)}.json`));
  const served=JSON.parse(bytes);assert.equal(served.stream,stream);assert.equal(served.rows.length,1);assert.equal(served.rows[0].kind,KIND);assert.deepEqual(served.rows[0].origins,['e_bowl0001']);
  assert.equal(lab.appearance,undefined,'a world with no placed folder keeps its binding');
  assert.match(lines.join('\n'),/appearance: meal bound to [0-9a-f]{12}… \(1 kinds drawn from their entries\)\nappearance: lab keeps its binding: ENOENT/);
  // again, as the CLI the release runs: the same file, the binding not rewritten
  const again=execFileSync(process.execPath,[new URL('./canonical-appearance.mjs',import.meta.url).pathname,'bind','--binding',file,'--worlds',worlds,'--out',out],{encoding:'utf8'});
  assert.match(again,/appearance: meal already has/);
  assert.equal(JSON.parse(readFileSync(file,'utf8')).worlds[0].appearance.sha256,sha(bytes));
  // A damaged matching definition never replaces the last valid binding or publishes a partial appearance.
  const kept=readFileSync(file),bad=JSON.parse(f.input.facts),stored=JSON.parse(bad.ground.defs[0].body);
  stored.description='damaged';bad.ground.defs[0].body=JSON.stringify(stored);
  writeFileSync(join(placed,'facts.json'),JSON.stringify(bad));
  const refused=[];assert.equal((await bindServedAppearance({binding:file,worlds,out,log:l=>refused.push(l)})).changed,0);
  assert.deepEqual(readFileSync(file),kept);
  assert.match(refused[0],/keeps its binding: canonical-appearance\.stored-def \(eden:soup_bowl: body hash\)/);
 }finally{rmSync(tmp,{recursive:true,force:true});}
});
