// Minimal real-world observer integration: ordinary zero-Soul bootstrap, birth and walk.
// No build activity, creator edits, page recording, or artifact compilation.
import assert from 'node:assert/strict';
import {existsSync,mkdirSync,readFileSync,writeFileSync,appendFileSync} from 'node:fs';
import {join,resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
import {localRuntime,localOutputPath} from './input-path.mjs';
import {localWorldAlias} from './launch-local.mjs';
import {prebuiltArtifacts} from './build-artifacts.mjs';
import {beginPhysicalMeasurement,startPublicObserver,observerExecutable} from './physical-observer.mjs';
import {observePublicStream} from './public-capture.mjs';
import {startWorld,stopWorld} from '../arena/new-engine/world.mjs';
import {pairSeat} from '../arena/new-engine/seat.mjs';
import {streamViewer,closeViewers} from '../observer/new-engine/stream.mjs';

const root=resolve(import.meta.dirname,'../../..');
const [out,bin,pkg,observerBin]=process.argv.slice(2);
const output=localOutputPath(root,out);
if(existsSync(output))throw Error('public smoke output already exists');
const artifacts=prebuiltArtifacts(root,{bin,pkg});
const executable=observerExecutable(root,observerBin);
const {dir,env}=localRuntime(root,output);
Object.assign(process.env,env);
// The API-only fixture never renders this shell; supplying it prevents Vite startup.
const web=join(dir,'web');mkdirSync(web);writeFileSync(join(web,'index.html'),'<!doctype html><title>Public observer fixture</title>');
const bodies=join(dir,'bodies.json');
writeFileSync(bodies,JSON.stringify({format:'souls/bodies/1',bodies:[]}));
let world,seat,capture,observer,alias;
const reports=[];let records=0;
try {
  const {StreamPlayer}=await import(pathToFileURL(join(artifacts.pkg,'replica.js')).href);
  capture=observePublicStream(StreamPlayer);
  const worldDir=join(dir,'run');alias=localWorldAlias(root,worldDir);
  world=await startWorld({facts:join(root,'worlds/templates/empty/facts.json'),bodies,dir:alias.path,readyMs:120_000,
    env:{...env,V2_BIN:artifacts.bin,V2_REPLICA_PKG:artifacts.pkg,V2_WEB:web,V2_SEED_SOULS:'0'}});
  world.dir=worldDir;
  const viewer=await streamViewer({world,pkg:artifacts.pkg});
  seat=await pairSeat({world,dir:join(dir,'seats'),label:'observer',pkg:artifacts.pkg});
  const birth=await seat.join();
  assert.equal(birth.answer.ok,true);assert.ok(birth.body);
  assert.equal(await viewer.until(()=>viewer.bodies().some(b=>b.id===birth.body),10_000),true);
  observer=startPublicObserver({root,executable,worldDir:join(world.dir,'world'),output:dir,anchorBody:birth.body,env});
  const sample=async()=>{
    assert.deepEqual(viewer.errors,[]);
    const events=capture.drain();records+=events.length;
    for(const event of events)appendFileSync(join(dir,'public-capture.jsonl'),JSON.stringify(event)+'\n');
    const result=await observer.observe(events);reports.push(result);
    return result;
  };
  const measurement=await beginPhysicalMeasurement({observer,capture,
    retain:event=>appendFileSync(join(dir,'public-capture.jsonl'),JSON.stringify(event)+'\n'),
    saveSetup:setup=>writeFileSync(join(dir,'physical-setup.json'),JSON.stringify(setup))});
  await sample();
  const before=viewer.parts;
  const beforePosition=viewer.bodies().find(b=>b.id===birth.body).pos;
  const destination=`${beforePosition[0]/1_000_000+1},${beforePosition[2]/1_000_000}`;
  const walked=await seat.cli('walk',destination,'--wait');assert.equal(walked.ok,true);assert.notEqual(walked.phase,'refused');
  assert.equal(await viewer.until(()=>viewer.parts>before && JSON.stringify(viewer.bodies().find(b=>b.id===birth.body)?.pos)!==JSON.stringify(beforePosition),10_000),true);
  await sample();
  const hash=name=>createHash('sha256').update(readFileSync(join(world.dir,'world',name))).digest('hex');
  const report={measurement,records,parts:viewer.parts,boot:hash('boot'),catalogue:hash('bodies.json'),reports};
  writeFileSync(join(dir,'observer-report.json'),JSON.stringify(report,null,2));
  assert.ok(reports.every(r=>r.proved),JSON.stringify(reports));
  assert.ok(reports.every(r=>r.faults.length===0),JSON.stringify(reports));
  console.log(`public world observer: ${records} records, ${reports.length} proved samples`);
} finally {
  await observer?.close();capture?.close();await seat?.stop();closeViewers();
  try{if(world)await stopWorld(world);}finally{alias?.close();}
}
