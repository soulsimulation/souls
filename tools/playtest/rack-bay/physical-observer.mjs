import {accessSync,constants,statSync,readFileSync,openSync,closeSync} from 'node:fs';
import {join} from 'node:path';
import {spawn} from 'node:child_process';
import {createInterface} from 'node:readline';
import {decode,encode} from '../../../apps/web/src/v2-engine/source/profile.ts';
import {localOutputPath} from './input-path.mjs';
import {verifyPublicSupport,publicEntryName} from './public-support.mjs';

export function observerExecutable(root,path) {
  try {const file=localOutputPath(root,path); if(!statSync(file).isFile())throw Error(); accessSync(file,constants.R_OK|constants.X_OK);return file;}
  catch {throw new Error('prebuilt public observer executable required in ignored local storage');}
}
export function invariantFields(result) {
  if (!result?.proved) return {unsupported:[],stuck:[],landedOn:[],unproved:[result?.unproved??'public invariants unproved']};
  return {unsupported:result.faults.filter(f=>f.category==='unsupported-part'),stuck:result.faults.filter(f=>f.category==='soul-stuck'),landedOn:result.faults.filter(f=>f.category==='part-on-soul'),unproved:[]};
}
function supportAt(root,dir,header) {
  const read=name=>readFileSync(localOutputPath(root,join(dir,name)));
  const boot=decode(read('boot')),entries=new Map();
  if(!(boot instanceof Map)||!Array.isArray(boot.get(4)))throw new Error('public boot entry manifest missing');
  for(const [bytes] of boot.get(4)) {
    const name=Buffer.from(bytes).toString('utf8');
    if(!publicEntryName(name))throw new Error('public entry name invalid');
    entries.set(name,read(join('entries',name)));
  }
  return {...verifyPublicSupport({header,boot,facts:read('facts.json'),entries,catalogue:boot.has(7)?read('bodies.json'):null}),descriptors:read('world.kinds').toString('utf8')};
}
const idBytes = id => {
  const m=/^([a-f0-9]{32})[.-]([0-9]+)$/.exec(id);
  if(!m)throw new Error('public setup anchor id invalid');
  return Buffer.from(encode([Buffer.from(m[1],'hex'),BigInt(m[2])])).toString('hex');
};
export function startPublicObserver({root,executable,worldDir,output,anchorBody,env}) {
  const errorFd=openSync(localOutputPath(root,join(output,'observer.stderr.log')),'a');
  let child;
  try {child=spawn(observerExecutable(root,executable),['--public-stream'],{env,stdio:['pipe','pipe',errorFd]});} finally {closeSync(errorFd);}
  let pending=null,failed=null,configured=false,pins=null,phase='setup';
  const fail=()=>{failed=new Error('public observer process failed');pending?.reject(failed);pending=null;};
  child.once('error',fail);child.once('exit',fail);child.stdin.on('error',fail);
  const lines=createInterface({input:child.stdout});
  lines.on('line',line=>{const request=pending;pending=null;if(!request){fail();return;}try{request.resolve(JSON.parse(line));}catch{request.reject(new Error('public observer reply invalid'));}});
  const ask=async message=>{
    if(failed)throw failed;
    if(pending)throw new Error('public observer commands must be sequential');
    const response=new Promise((resolve,reject)=>{const timeout=setTimeout(()=>{fail();child.kill();},30_000);pending={resolve:v=>{clearTimeout(timeout);resolve(v);},reject:e=>{clearTimeout(timeout);reject(e);}};});
    child.stdin.write(`${JSON.stringify(message)}\n`);
    return response;
  };
  return {
    async observe(events) {
      const observations=[];
      for(const [index,event] of events.entries()) {
        if(event.op==='measurement-start') {
          if(!configured || phase!=='setup')throw Error('measurement boundary requires configured setup');
          const gate=await ask({op:'inspect'});
          if(!physicalPass([gate]))throw Error('measurement setup physical gate refused');
          phase='measurement';
          observations.push({index,op:event.op,phase,...gate});
          continue;
        }
        if(event.op==='baseline') {
          const header=decode(Buffer.from(event.header,'hex'));
          if(!configured) {
            const support=supportAt(root,worldDir,header);pins=JSON.stringify(header.get(6));
            const answer=await ask({op:'configure',...support,catalogueAbsent:support.catalogue===null,entry:{body:idBytes(anchorBody)}});
            if(!answer.accepted)throw new Error(answer.unproved??'public support configuration refused');
            configured=true;
          } else if(JSON.stringify(header.get(6))!==pins)throw new Error('public kind pins changed during capture');
        }
        if(!configured)throw new Error('public baseline not captured');
        const answer=await ask(event);if(!answer.accepted)throw new Error(answer.unproved??'public stream refused');
        // Each accepted Part is atomic. Never inspect changes inside a Part or
        // coalesce a bad state with a later repair before retaining its verdict.
        if(event.op==='baseline'||event.op==='part')
          observations.push({index,op:event.op,phase,...await ask({op:'inspect'})});
      }
      if(!configured)return {proved:false,faults:[],unproved:'public baseline not captured'};
      if(!observations.length)observations.push({index:null,op:'current',phase,...await ask({op:'inspect'})});
      return {proved:observations.every(sample=>sample.proved===true),
        faults:observations.flatMap(sample=>sample.faults??[]),
        unproved:observations.filter(sample=>!sample.proved).map(sample=>sample.unproved),observations};
    },
    async close(){child.stdin.end();lines.close();if(child.exitCode==null)child.kill();},
  };
}

export const physicalPass = samples => samples.length > 0 && samples.every(sample => sample.proved === true && Array.isArray(sample.faults) && sample.faults.length === 0);

export function physicalVerdict(samples) {
  return {proved:samples.length>0 && samples.every(sample=>sample.proved===true),
    pass:physicalPass(samples),faults:samples.flatMap(sample=>sample.faults??[])};
}

// Setup evidence is retained separately; only an explicit clean current-state
// gate changes the measurement phase. No time or identifier heuristic is used.
export async function beginPhysicalMeasurement({observer,capture,retain,saveSetup}) {
  const events=capture.drain();
  for(const event of events)retain(event);
  const setup=await observer.observe(events);
  saveSetup(setup);
  const marker={op:'measurement-start'};
  const gate=await observer.observe([marker]);
  retain(marker);
  return {setup,gate,marker};
}
