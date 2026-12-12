// #7453: a body on a line of holds, on the production rigs: at each of the world's contacts each hand and foot is drawn on
// the hold the world names (hold-line-pose.ts), beside it by the listed stand-in only.
import test from'node:test';import assert from'node:assert/strict';import{readFile}from'node:fs/promises';import{fileURLToPath}from'node:url';import{createHash}from'node:crypto';import*as THREE from'three';import{GLTFLoader}from'three/addons/loaders/GLTFLoader.js';
import{CHARACTER_WIRE,CHARACTER_CLIPS}from'./character-wire.ts';import{templateFromGltf}from'./people.ts';import{HumanViews,setHumanGround}from'./humans.ts';
const dir=process.env.HUMAN_RIG_DIR??fileURLToPath(new URL('../../public/modular/environment/',import.meta.url));
async function template(name:'woman'|'casual'){const loader=new GLTFLoader(),wire=CHARACTER_WIRE[name];const load=async(file:string,hash:string)=>{const b=await readFile(dir+'/'+file);assert.equal(createHash('sha256').update(b).digest('hex'),hash);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};const mesh=await load(wire.mesh,wire.meshSHA256);mesh.animations=(await load(wire.clips,CHARACTER_CLIPS[wire.clips].sha256)).animations;return templateFromGltf(name,mesh);}
import{holdLinePose,limbAt,type HoldLineTake}from'./hold-line-pose.ts';
// A leaning ladder of seven holds 0.3 m apart into a place, world metres, facing +x; the world glides the body through
// each hold in turn, one a second. Its contacts as the world writes them for this line (v2/crates/sim/src/slots/holds.rs
// `contacts`, a standard body going up, standing at the top, printed from the engine after #7502): each leg takes each
// hold in turn; each hand the highest point in reach above the feet (0.6 to 1.4 m), and lets go when none is.
const S=10_000_000,N=7;
const holds=Array.from({length:N},(_,k)=>[2.2+.08*k,.3*(k+1),0]as[number,number,number]),top:[number,number,number]=[2.2+.08*N+.3,.3*(N+1),0];
const line:[number,number,number][]=[...holds,top];
const contacts:[number,string,number|null][]=[[10000000,"souls:hand-left",3],[10000000,"souls:hand-right",2],[11000000,"souls:leg-left",0],[11000000,"souls:hand-right",4],[12000000,"souls:leg-right",1],[12000000,"souls:hand-left",5],[13000000,"souls:leg-left",2],[13000000,"souls:hand-right",6],[14000000,"souls:leg-right",3],[15000000,"souls:leg-left",4],[15000000,"souls:hand-left",null],[16000000,"souls:leg-right",5],[16000000,"souls:hand-right",null],[17000000,"souls:leg-left",6],[18000000,"souls:leg-left",7],[18000000,"souls:leg-right",7]];
/** A hold less than this (m) above the body's feet is out of a body's reach even crouched; the world names none (#7502). */
const LOW=.25;
const holdsRec:HoldLineTake={from:S,to:S+(N+1)*1e6,keep:false,line,contacts};
// #7525: the same line with a grip 0.9 m over the place, 0.1 m ahead (the ladder's rails): the line is the
// holds, the grip, then the place; the hands take the grip as it comes in reach and hold it while the body stands at
// the top (printed from the engine after #7525).
const grip:[number,number,number]=[top[0]+.1,top[1]+.9,0];
const gripContacts:[number,string,number|null][]=[[10000000,"souls:hand-left",3],[10000000,"souls:hand-right",2],[11000000,"souls:leg-left",0],[11000000,"souls:hand-right",4],[12000000,"souls:leg-right",1],[12000000,"souls:hand-left",5],[13000000,"souls:leg-left",2],[13000000,"souls:hand-right",6],[14000000,"souls:leg-right",3],[15000000,"souls:leg-left",4],[15000000,"souls:hand-left",null],[16000000,"souls:leg-right",5],[16000000,"souls:hand-right",null],[17000000,"souls:leg-left",6],[17000000,"souls:hand-left",7],[17000000,"souls:hand-right",7],[18000000,"souls:leg-left",8],[18000000,"souls:leg-right",8]];
const gripRec:HoldLineTake={from:S,to:S+(N+1)*1e6,keep:true,line:[...holds,grip,top],contacts:gripContacts};
/** Where the world has the body (its feet's point) at µs t: from the floor at the foot through each hold, one a second. */
function bodyAt(t:number):[number,number,number]{const pts:[number,number,number][]=[[2.1,0,0],...holds,top];const s=Math.max(0,Math.min(N+1,(t-S)/1e6)),k=Math.min(N,Math.floor(s)),f=s-k,a=pts[k],b=pts[k+1];return[a[0]+(b[0]-a[0])*f,a[1]+(b[1]-a[1])*f,a[2]+(b[2]-a[2])*f];}
test('each hand and foot is drawn on the hold the world names at each contact',async ctx=>{
 setHumanGround(()=>0);try{for(const[what,rec]of[['holds',holdsRec],['grip',gripRec]]as const)for(const model of ['woman','casual']as const){const t=await template(model),v=new HumanViews();v.setTemplates([t]);v.setBodyTemplates(new Map([[model,t]]));
  const contacts=rec.contacts,last=S+(N+1)*1e6;
  // each contact's frame, and with a grip two frames after the last while the body stands at the top holding it
  let worstHand=0,worstFoot=0,low=0,onGrip=0,time=100;const checks=new Set([...contacts.map(c=>c[0]),...(rec.keep?[last+5e5,last+1e6]:[])]);
  // 60 fps from half a second before the first contact to its last; checked at each contact's frame
  for(let us=S-5e5;us<=last+(rec.keep?1e6:0)+1;us+=1e6/60){time+=1/60;const at=Math.round(us),p=bodyAt(at);
   v.setFrame([{id:'climber',bodyModel:model,p,yaw:0,walk:1,walkDist:0,activity:'climb-up',restAge:0,holdLine:rec,holdTime:at}],time);v.render(1);
   const near=[...checks].find(c=>Math.abs(c-at)<1e6/120);if(near===undefined)continue;
   const pose=holdLinePose(rec,near,p,0)!,d=v.bones("climber").climber;if(process.env.DBG)console.log(JSON.stringify({near,frame:d.frame,arms:d.arms.map(a=>({s:a.side,src:a.source,palm:a.palm,t:a.target})),feet:d.feet,soles:d.soles,ph:pose.hands}));
   for(const side of ['left','right']as const){const i=side==='left'?0:1;
    const hand=limbAt(rec,`souls:hand-${side}`,near,'hand');if(hand?.planted&&hand.p[1]<p[1]+LOW){low++;}else if(hand?.planted){const q=pose.hands[i]!,palm=new THREE.Vector3();assert(v.palmOf('climber',side,palm));worstHand=Math.max(worstHand,palm.distanceTo(new THREE.Vector3(...q)));if(hand.p===rec.line[N]&&what==='grip')onGrip++;}
    if(limbAt(rec,`souls:leg-${side}`,near,'foot')?.planted){const q=pose.feet![i].p,a=d.feet[i];worstFoot=Math.max(worstFoot,Math.hypot(a[0]-q[0],d.soles[i]-q[1],a[2]-q[2]));}}}
  ctx.diagnostic(JSON.stringify({what,model,worstHandM:+worstHand.toFixed(4),worstFootM:+worstFoot.toFixed(4),handsOnHoldsBelowReach:low,palmsOnGrip:onGrip}));
  if(what==='grip')assert(onGrip>=6,`${model}: both palms on the grip at the top (${onGrip} checks)`);
  assert(worstHand<=.03,`${model}: a palm ${worstHand.toFixed(4)} m from the hold the world names`);
  assert.equal(low,0,`${model}: the world names no hold out of a hand's reach below`);
  assert(worstFoot<=.05,`${model}: a foot ${worstFoot.toFixed(4)} m from the hold the world names`);
  v.clear();}}finally{setHumanGround(null);}});
