// Local boot's public appearance half. The native decoder names kinds; no current-build/plain-name alias.
import {createHash} from 'node:crypto';
import {readFileSync,readdirSync,lstatSync,writeFileSync,mkdirSync,existsSync,statSync,chownSync,renameSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {defSchema,hashOf,coreLibrary} from '../../packages/world-compiler/src/index.ts';
import {isMain} from '../lib/is-main.mjs';
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const fail=why=>{throw Error('canonical-appearance.'+why);};
// A kind's entry is small; a world's boot facts and kinds are not (Eden-2026's facts are 12.4 MB), so they have their own bound.
const ENTRY_MAX=8*1024*1024;
export const WORLD_SOURCE_MAX=256*1024*1024;
export const readSource=(file,max=WORLD_SOURCE_MAX)=>{const s=lstatSync(file);if(!s.isFile()||s.isSymbolicLink()||s.size>max)fail('source');return readFileSync(file);};
const read=readSource;
const plain=full=>full.split('@')[0];
const native=/^[a-z][a-z0-9-]*:[a-z][a-z0-9_]*@1220[a-f0-9]{64}$/;
/** Pure projection used by ordinary boot and source controls. editKinds is the existing pinned replica export. `unheld`,
 *  when given, collects the kinds the world pins at a revision whose definition no one here holds (no row, a stand-in). */
export function canonicalAppearance({world,stream,facts,kinds,entries,editKinds,unheld}) {
  if(!/^[a-z0-9][a-z0-9-]{0,62}$/.test(world)||!/^\/s\/[A-Za-z0-9._/-]+\/$/.test(stream)||stream.split('/').some(p=>p==='.'||p==='..'))fail('world');
  const f=JSON.parse(facts),named=JSON.parse(editKinds(kinds)),rows=[];
  const definitions=new Map((f.ground?.defs??[]).map(row=>[row.ref,JSON.parse(row.body)]));
  const byEntry=new Map();
  for(const bytes of entries){const entry=JSON.parse(bytes);if(entry?.format!=='souls-entry/1'||typeof entry.kind!=='string')continue;const old=byEntry.get(entry.kind);if(old)fail('entry-ambiguous');byEntry.set(entry.kind,{entry,sha256:sha(bytes)});}
  for(const [name,{entry,sha256}]of byEntry){
    const grips=Object.values(entry.points??{}).filter(p=>p?.role==='grip');
    if(grips.length!==1||!entry.looks?.shape?.shapes?.length)continue;
    const candidates=Object.entries(named).filter(([full])=>plain(full)===name&&native.test(full));
    if(candidates.length!==1)continue; // Two native revisions cannot be bound by a plain entry.
    const [kind,rules]=candidates[0],matches=[];
    const slots=Object.entries(rules.slots??{}).map(([n,allowed])=>{if(!/^[1-9][0-9]*$/.test(n)||!Array.isArray(allowed)||allowed.some(x=>typeof x!=='string'))fail('slots');return `${n}: ${JSON.stringify(allowed)}`;}).join(',');
    if(!Array.isArray(rules.admits)||rules.admits.some(x=>typeof x!=='string'))fail('admission');
    // The kind line the world pins for this name with def hash `hash`, as import-eden (a template's def) or worldd (an
    // entry's made kind) writes it; the native decoder must name it `kind`.
    const names=hash=>Object.hasOwn(JSON.parse(editKinds(`{1: ${JSON.stringify(name)}, 2: "thing", 6: {${slots}}, 11: ${JSON.stringify(rules.admits)}, 19: ${JSON.stringify(hash)}}`)),kind);
    const projection={format:'souls-entry/1',kind:name,owner:'thing',state:entry.state??{},points:entry.points,geometry:entry.geometry??{},looks:{shape:entry.looks.shape,...(entry.looks.table?{table:entry.looks.table}:{})}};
    const entryText=JSON.stringify(projection);
    const relevant=hash=>typeof hash==='string'&&/^[a-f0-9]{64}$/.test(hash)&&names(hash);
    for(const source of f.kinds??[]){
      // A definition is its revision: the one this world pins is its own (ground.defs), else the core library's revision
      // of that exact hash. The library's current revision under the same ref is another definition (#6798: Eden pins an
      // older core-sack@1 whose bytes its facts, exported before #5575, do not carry). It speaks only when the world
      // pins it, and then the recorded hash is damaged. A pinned revision no one holds the bytes of supplies no row.
      let stored=definitions.get(source.ref)??coreLibrary().get(`sha:${source.hash}`);
      if(!stored){
        const current=coreLibrary().get(source.ref);
        if(!current||!relevant(current.hash)){if(current&&relevant(source.hash))unheld?.push({kind,ref:source.ref,sha256:source.hash});continue;}
        stored=current;
      }
      // An old world's unrelated core ref may now resolve to another revision. It cannot supply this row.
      // Check both recorded hashes: a damaged source hash must not hide a matching stored definition (or vice versa).
      if(!relevant(source.hash)&&!relevant(stored.hash))continue;
      const checked=defSchema.safeParse(stored);
      const invalid=why=>fail(`stored-def (${name}: ${why})`);
      if(!checked.success)invalid('schema');
      const {budget,...hashable}=checked.data;
      if(stored.hash!==source.hash)invalid('source hash');
      if(hashOf(hashable)!==source.hash)invalid('body hash');
      if(stored.ref!==source.ref)invalid('ref');
      // This is import-eden's record, admitted/named by the SAME native decoder. Never infer core/name aliases.
      if(!names(source.hash))continue;
      const origins=(f.things??[]).filter(t=>t.ref===source.ref&&t.def===source.ref).map(t=>t.id);
      if(!origins.length||origins.some(x=>typeof x!=='string'||!x))continue;
      matches.push({kind,sourceEntry:{kind:name,sha256},sourceDef:{ref:source.ref,sha256:source.hash},origins,entry:projection,entrySHA256:sha(entryText)});
    }
    if(matches.length>1)fail('definition-ambiguous');if(matches.length)rows.push(matches[0]);
    // #7092: a kind the world pins for its entry alone (worldd `with_entry_kinds`: no template thing, no def; its made
    // kind, `19: sha256("souls/made/<kind>")`). A thing of it is only ever placed live; it is drawn from this entry.
    else if(names(sha(`souls/made/${name}`)))rows.push({kind,sourceEntry:{kind:name,sha256},entry:projection,entrySHA256:sha(entryText)});
  }
  if(rows.length>1024)fail('limit');
  return {format:'souls-canonical-appearance/1',world,stream,sources:{facts:sha(facts),kinds:sha(kinds)},rows};
}
/** Reads only the run's actual boot facts/kinds/entries. No auth, world command, or model generation. `worldDir` is the
 *  world's own folder (world.kinds, entries/): a local run's `<directory>/world`, a placed world's folder on a host. */
export async function publishCanonicalAppearance({world,stream,directory,pkg,out,worldDir=join(directory,'world'),factsFile=join(directory,'genesis.facts.json')}) {
  const wire=await import(pathToFileURL(join(pkg,'replica.js')).href);
  wire.initSync({module:readFileSync(join(pkg,'replica_bg.wasm'))});
  const files=[];const walk=dir=>{for(const name of readdirSync(dir).sort()){const p=join(dir,name),s=lstatSync(p);if(s.isSymbolicLink())fail('source');if(s.isDirectory())walk(p);else if(name.endsWith('.json')){if(files.length>=2048)fail('limit');files.push(read(p,ENTRY_MAX));}}};walk(join(worldDir,'entries'));
  const unheld=[],data=canonicalAppearance({world,stream,facts:read(factsFile).toString(),kinds:read(join(worldDir,'world.kinds')).toString(),entries:files,editKinds:wire.editKinds,unheld});
  const bytes=Buffer.from(JSON.stringify(data)),sha256=sha(bytes);if(bytes.length>8*1024*1024)fail('limit');mkdirSync(out,{recursive:true});const file=resolve(out,`${sha256}.json`);
  // Named by its hash: the same projection published again (a release run twice) keeps the file it already wrote.
  if(!existsSync(file)||sha(read(file,8*1024*1024))!==sha256)writeFileSync(file,bytes,{flag:existsSync(file)?'w':'wx'});
  return {file,sha256,world,stream,rows:data.rows.length,unheld};
}
/** The release's step (release.sh `appearance binding`): each world of the launcher's cutover binding (one world's, or
 *  `souls/cutover-binding/2`) gets the canonical appearance of the world its route's stream names (`/s/w/<name>/…`, the
 *  folder `<worlds>/<name>` place-world.sh placed: its facts.json, world.kinds and entries/), read with the replica the
 *  page loads (the binding's clientDir), as old-page.mjs binds a local run's. The file goes in `out` by its hash; the
 *  binding's `appearance` names it, so cutover.mjs gives the page `v2Appearance`. A world it cannot read keeps its
 *  binding as it is and says why; the file is rewritten (same mode and owner) only when a world's appearance changed. */
export async function bindServedAppearance({binding:file,worlds,out,log=()=>{}}) {
  const binding=JSON.parse(readFileSync(file,'utf8')),rows=Array.isArray(binding?.worlds)?binding.worlds:[binding];let changed=0;
  for(const row of rows){
    const slug=row?.canonicalSlug;
    try{
      const stream=JSON.parse(read(row.routesFile,32*1024*1024)).worlds?.[slug]?.stream,name=/^\/s\/w\/([A-Za-z0-9._-]+)\//.exec(stream??'')?.[1];
      if(!name||name==='.'||name==='..')fail('stream');
      const dir=join(worlds,name),{rows:count,unheld,...a}=await publishCanonicalAppearance({world:slug,stream,worldDir:dir,factsFile:join(dir,'facts.json'),pkg:row.clientDir,out});
      // A kind pinned at a revision whose definition no one holds keeps its stand-in; the log names it.
      const kept=unheld.length?`; stand-ins for ${unheld.map(u=>`${u.ref} ${u.sha256.slice(0,12)}…`).join(', ')}: their pinned revision's definition is not held`:'';
      if(row.appearance?.sha256===a.sha256&&row.appearance.file===a.file&&row.appearance.stream===a.stream){log(`appearance: ${slug} already has ${a.sha256.slice(0,12)}… (${count} kinds${kept})`);continue;}
      row.appearance=a;changed++;log(`appearance: ${slug} bound to ${a.sha256.slice(0,12)}… (${count} kinds drawn from their entries${kept})`);
    }catch(e){log(`appearance: ${slug} keeps its binding: ${e.code??e.message}`);}
  }
  if(changed){const st=statSync(file),tmp=`${file}.appearance.new`;writeFileSync(tmp,JSON.stringify(binding,null,2)+'\n',{mode:st.mode&0o777});if(process.getuid?.()===0)chownSync(tmp,st.uid,st.gid);renameSync(tmp,file);}
  return {changed};
}
if(isMain(import.meta.url)){
  const argv=process.argv.slice(2),flag=k=>{const i=argv.indexOf(`--${k}`);return i>=0?argv[i+1]:undefined;};
  if(argv[0]!=='bind'||!flag('binding')||!flag('worlds')||!flag('out')){console.error('canonical-appearance bind --binding <file> --worlds <folder of world folders> --out <folder>');process.exit(2);}
  await bindServedAppearance({binding:flag('binding'),worlds:flag('worlds'),out:flag('out'),log:console.log});
}
