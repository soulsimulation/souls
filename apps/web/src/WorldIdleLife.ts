import * as THREE from 'three';
import {turn,UP} from '../../../mars/viewer/app/engine-view/rig.ts';
/** Idle life for Souls: render-time additive bone motion so bodies never look
 * frozen. Breathing (torso pitch), slow weight shifts (hips roll), heads that
 * turn toward the nearest Soul nearby, and nods/torso sway while speaking.
 * Applied after the rig has posed the body and undone right after render, so
 * replay, recorded poses and simulation are never changed. */
export type IdleSoul={id:string;root:THREE.Object3D|null;p:readonly [number,number,number];yaw:number;activity:string;speaking:boolean;attention?:readonly string[];
  /** PERF-PASSES: the body is wholly outside the view this frame: its own offsets are skipped (nobody sees them); it still
   *  counts as a neighbour others look at. */
  offscreen?:boolean;
  /** Native palms own the complete supporting chain, including torso breathing. */
  contactOwned?:boolean;
  /** The body is in a seat, whatever gesture it plays (P5e D4); without it, `sit` in the activity says so. */
  seated?:boolean};
type Bones={head?:THREE.Object3D;torso?:THREE.Object3D;hips?:THREE.Object3D;abdomen?:THREE.Object3D};
const RIGID=/walk|run|swim|tread|wade|sleep|lie|prone|climb|carry|ride|dance/;
/** Hash a Soul id to a stable phase in [0,1). */
export const phaseOf=(id:string)=>{let h=2166136261;for(let i=0;i<id.length;i++){h^=id.charCodeAt(i);h=Math.imul(h,16777619);}return (h>>>0)/4294967296;};
/** Relative head yaw (radians, engine convention: yaw 0 faces +X) toward the nearest Soul within `range`, clamped. */
export function lookTarget(self:IdleSoul,others:readonly IdleSoul[],range=6,limit=1.05):number{return lookChoice(self,others,range,limit).yaw;}
/** lookTarget's yaw and the Soul it turns toward (null when none). */
export function lookChoice(self:IdleSoul,others:readonly IdleSoul[],range=6,limit=1.05):{yaw:number;soul:IdleSoul|null}{
 let best=Infinity,ang=0,soul:IdleSoul|null=null;
 for(const o of others){if(o.id===self.id||self.attention?.length&&!self.attention.includes(o.id))continue;const dx=o.p[0]-self.p[0],dz=o.p[2]-self.p[2],d=Math.hypot(dx,dz);if(d<.4||d>range||d>=best)continue;
  let a=Math.atan2(dz,dx)-self.yaw;a=Math.atan2(Math.sin(a),Math.cos(a));if(Math.abs(a)>limit+.6)continue;best=d;ang=Math.max(-limit,Math.min(limit,a));soul=o;}
 return {yaw:ang,soul};
}
/** How far a seated Soul lifts its head to look at `o`'s face (radians, 0–0.45; P5e D5): from about its own eyes
 * (1.1 m over its root) to `o`'s (1.5 m standing, 1.1 m seated), less the 0.19 rad the seated pose bows the head. */
export function liftTo(self:IdleSoul,o:IdleSoul):number{
 const seated=o.seated??/sit/.test(o.activity),d=Math.hypot(o.p[0]-self.p[0],o.p[2]-self.p[2]);
 return Math.max(0,Math.min(.45,Math.atan2((o.p[1]+(seated?1.1:1.5))-(self.p[1]+1.1),d)+.19));
}
/** Relative head yaw (radians, clamped) toward the nearest Soul standing in front of a seated body and facing it, such
 * as a speaker at a lectern, and how far the seated body lifts its head to its face; null when there is none. Seated
 * and rigid (walking, lying…) Souls never count. */
export function facedBy(self:IdleSoul,others:readonly IdleSoul[],limit=1.05):{yaw:number;lift:number}|null{
 let best=Infinity,ang:{yaw:number;lift:number}|null=null;
 for(const o of others){if(o.id===self.id||(o.seated??/sit/.test(o.activity))||RIGID.test(o.activity))continue;
  const dx=o.p[0]-self.p[0],dz=o.p[2]-self.p[2],d=Math.hypot(dx,dz);if(d<.4||d>12||d>=best||Math.abs(o.p[1]-self.p[1])>=.75)continue;
  let a=Math.atan2(dz,dx)-self.yaw;a=Math.atan2(Math.sin(a),Math.cos(a));if(Math.abs(a)>limit)continue;
  // Its own forward (engine yaw 0 faces +X) within 0.6 rad of the way to the sitter.
  let f=Math.atan2(-dz,-dx)-o.yaw;f=Math.atan2(Math.sin(f),Math.cos(f));if(Math.abs(f)>.6)continue;
  best=d;ang={yaw:Math.max(-limit,Math.min(limit,a)),lift:liftTo(self,o)};}
 return ang;
}
/** Page FPS: the frame's Souls on a square grid of `cell` metres, so a search within `cell` metres of a point reads the
 *  3×3 cells around it instead of every Soul (each head's nearest-Soul search was O(n²) a frame: 250,000 distance checks
 *  with 500 Souls). `around` gives the candidates in the souls' own order, so lookTarget picks exactly as over every Soul. */
export class SoulGrid{
 private cells=new Map<number,number[]>();private used:number[][]=[];private idx:number[]=[];private out:IdleSoul[]=[];private souls:readonly IdleSoul[]=[];
 readonly cell:number;
 constructor(cell=6){this.cell=cell;}
 private key(ix:number,iz:number){return (ix+32768)*65536+(iz+32768);}
 build(souls:readonly IdleSoul[]){
  for(const a of this.used)a.length=0;this.used.length=0;this.souls=souls;
  for(let i=0;i<souls.length;i++){const p=souls[i].p,k=this.key(Math.floor(p[0]/this.cell),Math.floor(p[2]/this.cell));let a=this.cells.get(k);if(!a){a=[];this.cells.set(k,a);}if(!a.length)this.used.push(a);a.push(i);}
  if(this.cells.size>4*this.used.length+64)for(const [k,a] of this.cells)if(!a.length)this.cells.delete(k);   // cells the crowd left
 }
 /** The Souls in the 3×3 cells around p, in their order in the last build (the array is reused by the next call). */
 around(p:readonly number[]):readonly IdleSoul[]{
  const ix=Math.floor(p[0]/this.cell),iz=Math.floor(p[2]/this.cell),idx=this.idx;idx.length=0;
  for(let dx=-1;dx<=1;dx++)for(let dz=-1;dz<=1;dz++){const a=this.cells.get(this.key(ix+dx,iz+dz));if(a)for(let j=0;j<a.length;j++)idx.push(a[j]);}
  idx.sort((a,b)=>a-b);const out=this.out;out.length=idx.length;for(let j=0;j<idx.length;j++)out[j]=this.souls[idx[j]];
  return out;
 }
}
/** lookTarget's range, metres: the grid's cell. */
const LOOK_RANGE=6;
export class WorldIdleLife{
 /** `grid: false` searches every Soul for each head, as before (the page's `?idleGrid=0`, an A/B switch). */
 private readonly o:{grid?:boolean};
 constructor(o:{grid?:boolean}={}){this.o=o;}
 private grid=new SoulGrid(LOOK_RANGE);
 private bones=new WeakMap<THREE.Object3D,Bones>();
 private look=new Map<string,number>();
 private bodyLook=new Map<string,number>();
 private lift=new Map<string,number>();
 private saved:{o:THREE.Object3D;q:THREE.Quaternion}[]=[];
 private axis=new THREE.Vector3();
 private find(root:THREE.Object3D):Bones{let b=this.bones.get(root);if(b)return b;b={};
  root.traverse(o=>{if(!(o as THREE.Bone).isBone)return;if(o.name==='Head'&&!b!.head)b!.head=o;else if(o.name==='Torso'&&!b!.torso)b!.torso=o;else if(o.name==='Hips'&&!b!.hips)b!.hips=o;else if(o.name==='Abdomen'&&!b!.abdomen)b!.abdomen=o;});
  this.bones.set(root,b);return b;}
 private keep(o:THREE.Object3D){this.saved.push({o,q:o.quaternion.clone()});}
 /** Call once per frame after people are posed and before renderer.render. */
 apply(souls:readonly IdleSoul[],seconds:number,dt:number,reducedMotion=false){
  const k=1-Math.exp(-3*Math.max(0,Math.min(.1,dt))),grid=this.o.grid!==false;
  if(grid)this.grid.build(souls);
  for(const s of souls){if(!s.root||s.offscreen||s.contactOwned)continue;const b=this.find(s.root),ph=phaseOf(s.id),rigid=RIGID.test(s.activity),amp=reducedMotion?.4:1;
   // Breathing: everyone, always (gentle torso pitch, ~4.5 s, per-Soul phase).
   if(b.torso){this.keep(b.torso);this.axis.set(-Math.sin(s.yaw),0,Math.cos(s.yaw));turn(b.torso,this.axis,.018*amp*Math.sin(seconds*2*Math.PI/(4.2+ph)+ph*6.28));}
   if(rigid){this.look.delete(s.id);this.bodyLook.delete(s.id);this.lift.delete(s.id);continue;}
   const seated=s.seated??s.activity==='sit';
   // A current conversation selects real peers instead of an unrelated nearest passer-by.
   // Only idle standing bodies turn as a whole; supported work/seats retain their recorded orientation.
   const target=s.attention?.length?souls.find(o=>s.attention!.includes(o.id)&&o.id!==s.id&&Math.abs(o.p[1]-s.p[1])<.75&&Math.hypot(o.p[0]-s.p[0],o.p[2]-s.p[2])<=8):null;
   const wrap=(a:number)=>Math.atan2(Math.sin(a),Math.cos(a));
   const want=target&&/^(idle|stand|talk|wait)$/.test(s.activity)?wrap(Math.atan2(target.p[2]-s.p[2],target.p[0]-s.p[0])-s.yaw):0;
   const standing=/^(idle|stand|talk|wait)$/.test(s.activity),bodyCur=this.bodyLook.get(s.id)??0,bodyNext=standing?wrap(bodyCur+wrap(want-bodyCur)*k):0;if(standing)this.bodyLook.set(s.id,bodyNext);else this.bodyLook.delete(s.id);
   if(Math.abs(bodyNext)>.0001){this.keep(s.root);if(s.root.parent)turn(s.root,UP,-bodyNext);else s.root.rotateOnWorldAxis(UP,-bodyNext);}
   const looking={...s,yaw:s.yaw+bodyNext};
   // Weight shift while standing/sitting: slow hips roll about the facing axis.
   const hipsBone=b.hips??b.abdomen;if(hipsBone&&!(s.seated??/sit/.test(s.activity))){this.keep(hipsBone);this.axis.set(Math.cos(s.yaw),0,Math.sin(s.yaw));turn(hipsBone,this.axis,.035*amp*Math.sin(seconds*2*Math.PI/(9+ph*4)+ph*3.1));}
   // Seated bodies keep their assigned forward unless real conversation attention selects a peer, or a Soul stands in
   // front of them facing them (a speaker): then they watch it.
   // Other bodies keep nearest-neighbour attention (among the Souls on the grid's cells around it), except a pointing
   // Soul (it looks where it points); all retain small glances and speaking nods. A seated Soul watching someone lifts
   // its head to that Soul's face (P5e D5).
   if(b.head){this.keep(b.head);const faced=seated&&!s.attention?.length?facedBy(s,souls):null;
    const pointing=s.activity==='point',chosen=pointing||(seated&&!s.attention?.length)?null:lookChoice(looking,grid?this.grid.around(s.p):souls,LOOK_RANGE);
    const want=(pointing?0:seated&&!s.attention?.length?(faced?.yaw??0):chosen!.yaw)+(.12*Math.sin(seconds*.37+ph*9)),cur=this.look.get(s.id)??0,next=cur+(want-cur)*k;this.look.set(s.id,next);
    turn(b.head,UP,-next*.8);if(b.torso){turn(b.torso,UP,-next*.2);}
    // the lift follows the Soul the yaw turned to; a pointing Soul looks where it points (humans.ts), unlifted
    const liftWant=!seated||pointing?0:faced?faced.lift:s.attention?.length&&chosen?.soul?liftTo(s,chosen.soul):0,liftCur=this.lift.get(s.id)??0,liftNext=liftCur+(liftWant-liftCur)*k;
    if(Math.abs(liftNext)>1e-6){this.lift.set(s.id,liftNext);this.axis.set(-Math.sin(s.yaw+next),0,Math.cos(s.yaw+next));turn(b.head,this.axis,liftNext);}else this.lift.delete(s.id);
    if(s.speaking){this.axis.set(-Math.sin(s.yaw),0,Math.cos(s.yaw));turn(b.head,this.axis,.07*amp*Math.sin(seconds*5.3+ph*4));if(b.torso)turn(b.torso,UP,.05*amp*Math.sin(seconds*1.7+ph));}}
  }
 }
 /** Undo this frame's offsets (call right after renderer.render). */
 restore(){for(let i=this.saved.length-1;i>=0;i--){const {o,q}=this.saved[i];o.quaternion.copy(q);}this.saved.length=0;}
 forget(ids:ReadonlySet<string>){for(const id of this.look.keys())if(!ids.has(id))this.look.delete(id);for(const id of this.bodyLook.keys())if(!ids.has(id))this.bodyLook.delete(id);for(const id of this.lift.keys())if(!ids.has(id))this.lift.delete(id);}
}

/** Recent real conversation membership supplies undrawn attention targets. No speech/physics is inferred. */
export function conversationAttention(id:string,speeches:readonly{speaker:string;at:number;channel:{kind:string;members?:readonly string[]}}[],now:number){
 let speech:typeof speeches[number]|undefined;for(const s of speeches)if(s.channel.kind==='conversation'&&s.channel.members?.includes(id)&&now-s.at<20000&&now>=s.at&&(!speech||s.at>speech.at))speech=s;
 return speech?speech.speaker===id?(speech.channel.members??[]).filter(peer=>peer!==id):[speech.speaker]:[];
}
