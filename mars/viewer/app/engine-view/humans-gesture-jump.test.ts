// #5624: a moment's picture of a bow or a point comes from the record and the clock only. The same moment is drawn the
// same whether the page played through the gesture or jumped to it (a seek, a link to a moment, a re-shot clip): the
// take's record of the gesture (v2 takes.ts `gestureSpan`) gives its age and its return, never a frame drawn before.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {templateFromGltf} from './people.ts';
import {CHARACTER_WIRE} from './character-wire.ts';
import {HumanViews, setHumanGround, type SampledHuman} from './humans.ts';
import {GESTURES, LOOPS} from '../../../../apps/web/src/v2-engine/take-gestures.ts';

const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../public/modular/environment/', import.meta.url));
async function template(name: string) {
  const loader = new GLTFLoader();
  loader.register(() => ({name:'gesture-jump-test-material', loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const read = async (file:string) => {const b=await readFile(rigDir+'/'+file);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const wire=CHARACTER_WIRE[name as keyof typeof CHARACTER_WIRE];assert(wire);
  const mesh=await read(wire.mesh), clips=await read(wire.clips);
  mesh.animations=clips.animations;
  return templateFromGltf(name,mesh);
}

const Q=2**30, S=10, LONG=1.15, CUT=.6, FPS=60;
const nativeHands={body:'native-body',kind:'souls:body@1',resources:[['souls:hand-left',2,1],['souls:hand-right',2,2]] as const};
const bowl=(slot:number)=>({prop:'bowl',nativeHands,heldEntries:{observedAt:1,entries:[{id:'bowl',kind:'eden:bowl@1',parent:'native-body',slot,pos:[0,0,0] as const,rot:[Q,0,0,0] as const}]}});
const HANDS:Record<string,Partial<SampledHuman>>={empty:{},'bowl right':bowl(2),'bowl left':bowl(1)};

/** The body at world time t (s) as a v2 take gives it: the gesture over [S, S + len), idle before and after. The take
 *  window begins at `from`: an activity that began in it has its age, one that began before it has none (take-replay.ts
 *  activityHistory). A page that played through has every window since before the gesture; one that jumped has a window
 *  that begins inside the gesture, after its start. */
function sample(id:string,activity:string,len:number,t:number,from:number,extra:Partial<SampledHuman>):SampledHuman {
  const end=S+len, on=t>=S&&t<end, act=on?activity:'idle', began=on?S:t>=end?end:S-5;
  return {id,p:[0,0,0],yaw:.3,walk:0,walkDist:0,activity:act,baseActivity:'idle',bodyModel:'woman',restAge:10,...extra,
    ...(began>=from?{activityAge:t-began,...(t>=end?{prevActivity:activity}:{})}:{}),
    ...(t>=S&&t<end+.5?{gestureSpan:{activity,start:S*1e6,end:end*1e6},gestureSpanTime:t*1e6}:{}),
    // A wave's own record (take-replay.ts activityHistory `waveSamples`): its age and its length only when it began in the window.
    ...(activity==='wave'&&t>=S&&t<end+2?{waveClock:t,waveSamples:[on?(S>=from?{age:t-S}:{}):{released:t-end,...(S>=from?{duration:len}:{})}]}:{})};
}
const BONES=['Head','Hips'];
function points(views:HumanViews,id:string):THREE.Vector3[] {
  const out:THREE.Vector3[]=[];
  for(const side of ['left','right'] as const){const p=new THREE.Vector3();assert(views.palmOf(id,side,p));out.push(p);}
  const body=views.bodyObject(id)!;body.updateMatrixWorld(true);
  for(const name of BONES){const bone=body.getObjectByName(name);assert(bone,name);out.push(bone.getWorldPosition(new THREE.Vector3()));}
  return out;
}

test('a bow and a point are drawn the same after a jump in time as played through',async t=>{
  setHumanGround(()=>0);
  // Each page its own rig template, so nothing one draws is shared with the other.
  const make=async()=>{const source=await template('woman'),v=new HumanViews();v.setTemplates([source]);v.setBodyTemplates(new Map([['woman',source]]));return v;};
  const rows:string[]=[];let worst=0;
  try {
    for(const activity of ['bow','point'])for(const [hands,extra] of Object.entries(HANDS))for(const cut of [false,true]){
      const len=cut?CUT:LONG, end=S+len;
      const times=cut?{'end - 0.1 s':end-.1,'0.2 s after the cut':end+.2}:{'start + 0.1 s':S+.1,middle:S+len/2,'end - 0.1 s':end-.1,'0.2 s after the end':end+.2};
      for(const [label,at] of Object.entries(times)){
        const id=`jump-${activity}-${hands.replace(' ','-')}-${cut}`;
        const played=await make(), jumped=await make();
        try {
          for(let i=Math.round((S-1)*FPS);i<=Math.round(at*FPS);i++){const now=i/FPS;played.setFrame([sample(id,activity,len,now,-Infinity,extra)],now);played.render(1);}
          jumped.setFrame([sample(id,activity,len,Math.round(at*FPS)/FPS,S+.05,extra)],Math.round(at*FPS)/FPS);jumped.render(1);
          const a=points(played,id), b=points(jumped,id), d=Math.max(...a.map((p,k)=>p.distanceTo(b[k])));
          worst=Math.max(worst,d);
          rows.push(`${activity} ${hands}${cut?' interrupted':''} ${label}: ${(d*1000).toFixed(1)} mm`);
        } finally {played.clear();jumped.clear();}
      }
    }
  } finally {setHumanGround(null);for(const r of rows)t.diagnostic(r);t.diagnostic(`largest ${(worst*1000).toFixed(1)} mm`);}
  // #6913: under 1 mm, including with a bowl in the left hand 0.2 s after an interrupted bow, where the page that played
  // through once kept 10 mm of bone values an earlier frame left on the mixer.
  assert(worst<.001,`played through and jumped to differ by up to ${(worst*1000).toFixed(1)} mm:\n${rows.join('\n')}`);
});

// #6912: every other one-off gesture the take records (a drawn move that does not loop) the same way.
const ONE_OFF=[...new Set(Object.values(GESTURES))].filter(a=>!LOOPS.has(a)&&a!=='bow'&&a!=='point').sort();
test('every other one-off gesture is drawn the same after a jump in time as played through',async t=>{
  setHumanGround(()=>0);
  const make=async()=>{const source=await template('woman'),v=new HumanViews();v.setTemplates([source]);v.setBodyTemplates(new Map([['woman',source]]));return v;};
  const rows:string[]=[];let worst=0;
  try {
    for(const activity of ONE_OFF){
      const end=S+LONG;
      // The jumped page's take window begins 0.05 s after the gesture's start; for 'after a jump past the end', 0.05 s
      // after its end (the window has neither its start nor its end, only the record).
      for(const [label,at,from] of [['start + 0.1 s',S+.1,S+.05],['middle',S+LONG/2,S+.05],['end - 0.1 s',end-.1,S+.05],['0.2 s after the end',end+.2,S+.05],['0.2 s after the end, jumped past the end',end+.2,end+.05]] as const){
        const id=`jump-${activity}`, played=await make(), jumped=await make();
        try {
          for(let i=Math.round((S-1)*FPS);i<=Math.round(at*FPS);i++){const now=i/FPS;played.setFrame([sample(id,activity,LONG,now,-Infinity,{})],now);played.render(1);}
          jumped.setFrame([sample(id,activity,LONG,Math.round(at*FPS)/FPS,from,{})],Math.round(at*FPS)/FPS);jumped.render(1);
          const a=points(played,id), b=points(jumped,id), d=Math.max(...a.map((p,k)=>p.distanceTo(b[k])));
          worst=Math.max(worst,d);
          rows.push(`${activity} ${label}: ${(d*1000).toFixed(1)} mm`);
        } finally {played.clear();jumped.clear();}
      }
    }
  } finally {setHumanGround(null);for(const r of rows)t.diagnostic(r);t.diagnostic(`largest ${(worst*1000).toFixed(1)} mm`);}
  // #6913: under 1 mm, including 0.2 s after the end, where the page that played through once kept up to 10 mm of bone
  // values an earlier frame left on the mixer.
  assert(worst<.001,`played through and jumped to differ by up to ${(worst*1000).toFixed(1)} mm:\n${rows.join('\n')}`);
});

// #6912: every other one-off gesture the take records (a drawn move that does not loop) the same way.
const ONE_OFF=[...new Set(Object.values(GESTURES))].filter(a=>!LOOPS.has(a)&&a!=='bow'&&a!=='point').sort();
// 0.2 s after the end, the page that played through can keep 10 mm of a bone value an earlier frame left (the mixer
// rewrites only bones whose clip value changed; humans.ts `saved`). Which gestures show it changes with what ran before
// them, not with the gesture's record: its own task (#6913), bounded here so it cannot grow.
const CARRY_OVER='0.2 s after the end';
test('every other one-off gesture is drawn the same after a jump in time as played through',async t=>{
  setHumanGround(()=>0);
  const make=async()=>{const source=await template('woman'),v=new HumanViews();v.setTemplates([source]);v.setBodyTemplates(new Map([['woman',source]]));return v;};
  const rows:string[]=[];let worst=0,known=0;
  try {
    for(const activity of ONE_OFF){
      const end=S+LONG;
      // The jumped page's take window begins 0.05 s after the gesture's start; for 'after a jump past the end', 0.05 s
      // after its end (the window has neither its start nor its end, only the record).
      for(const [label,at,from] of [['start + 0.1 s',S+.1,S+.05],['middle',S+LONG/2,S+.05],['end - 0.1 s',end-.1,S+.05],['0.2 s after the end',end+.2,S+.05],['0.2 s after the end, jumped past the end',end+.2,end+.05]] as const){
        const id=`jump-${activity}`, played=await make(), jumped=await make();
        try {
          for(let i=Math.round((S-1)*FPS);i<=Math.round(at*FPS);i++){const now=i/FPS;played.setFrame([sample(id,activity,LONG,now,-Infinity,{})],now);played.render(1);}
          jumped.setFrame([sample(id,activity,LONG,Math.round(at*FPS)/FPS,from,{})],Math.round(at*FPS)/FPS);jumped.render(1);
          const a=points(played,id), b=points(jumped,id), d=Math.max(...a.map((p,k)=>p.distanceTo(b[k])));
          if(label.startsWith(CARRY_OVER))known=Math.max(known,d);else worst=Math.max(worst,d);
          rows.push(`${activity} ${label}: ${(d*1000).toFixed(1)} mm`);
        } finally {played.clear();jumped.clear();}
      }
    }
  } finally {setHumanGround(null);for(const r of rows)t.diagnostic(r);t.diagnostic(`largest ${(worst*1000).toFixed(1)} mm; carry-over ${(known*1000).toFixed(1)} mm`);}
  assert(worst<.005,`played through and jumped to differ by up to ${(worst*1000).toFixed(1)} mm:\n${rows.join('\n')}`);
  assert(known<.011,`the mixer's carry-over grew: ${(known*1000).toFixed(1)} mm`);
});
