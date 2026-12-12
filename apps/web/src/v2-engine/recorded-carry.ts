// One native pose history for loads and contacts. No clock, inferred travel heading, movement or scene ownership.
import type {NodeRec,PartRec,SnapshotRec,SampleRec} from './source/source.ts';
import type {CarryChange,CarryGrips,CrewMember,Q4,V3} from './source/carry-record.ts';
export type NativePose={p:V3;q:Q4}; // world metres, unit quaternion [w,x,y,z]
type Timed<T>={at:number;value:T};
/** A removed frame's last record, and its samples from `start` (the last it had before the part that removed it). */
type Kept={from:number;until:number;start:number;frame:string;record:Timed<NodeRec|null>;samples:SampleRec[]};
function putSample(list:SampleRec[],sample:SampleRec){let i=list.findIndex(s=>s[3]>=sample[3]);if(i<0)i=list.length;if(list[i]?.[3]===sample[3])list[i]=sample;else list.splice(i,0,sample);}
// Public kind fields may contain exact i64 big integers; JSON serialization is not node equality.
const same=(a:unknown,b:unknown):boolean=>{if(a===b)return true;if(!a||!b||typeof a!=='object'||typeof b!=='object'||Array.isArray(a)!==Array.isArray(b))return false;if(a instanceof Uint8Array||b instanceof Uint8Array)return a instanceof Uint8Array&&b instanceof Uint8Array&&a.length===b.length&&a.every((v,i)=>v===b[i]);const x=a as Record<string,unknown>,y=b as Record<string,unknown>,keys=Object.keys(x);return keys.length===Object.keys(y).length&&keys.every(k=>Object.hasOwn(y,k)&&same(x[k],y[k]));};
const Q=2**30;
const norm=(q:Q4):Q4=>{const n=Math.hypot(...q);if(!Number.isFinite(n)||n<.5)throw Error('carry-pose: invalid quaternion');return q.map(x=>x/n)as Q4;};
export const rotate=(q:Q4,p:V3):V3=>{const[w,x,y,z]=q,[a,b,c]=p,tx=2*(y*c-z*b),ty=2*(z*a-x*c),tz=2*(x*b-y*a);return[a+w*tx+y*tz-z*ty,b+w*ty+z*tx-x*tz,c+w*tz+x*ty-y*tx];};
const mul=(a:Q4,b:Q4):Q4=>[a[0]*b[0]-a[1]*b[1]-a[2]*b[2]-a[3]*b[3],a[0]*b[1]+a[1]*b[0]+a[2]*b[3]-a[3]*b[2],a[0]*b[2]-a[1]*b[3]+a[2]*b[0]+a[3]*b[1],a[0]*b[3]+a[1]*b[2]-a[2]*b[1]+a[3]*b[0]];
export function slerp(a:Q4,b:Q4,t:number):Q4{a=norm(a);b=norm(b);let d=a.reduce((s,x,i)=>s+x*b[i],0);if(d<0){b=b.map(x=>-x)as Q4;d=-d;}if(d>.9995)return norm(a.map((x,i)=>x+(b[i]-x)*t)as Q4);const angle=Math.acos(Math.min(1,d)),s=Math.sin(angle),u=Math.sin((1-t)*angle)/s,v=Math.sin(t*angle)/s;return a.map((x,i)=>x*u+b[i]*v)as Q4;}
export const worldPoint=(pose:NativePose,p:V3):V3=>rotate(pose.q,p.map(x=>x/1e6)as V3).map((x,i)=>x+pose.p[i])as V3;
function put<T>(list:Timed<T>[],at:number,value:T){let i=list.findIndex(x=>x.at>=at);if(i<0)i=list.length;if(list[i]?.at===at)list[i]={at,value};else list.splice(i,0,{at,value});}
function at<T>(list:Timed<T>[]|undefined,time:number):T|undefined{if(!list)return;for(let i=list.length-1;i>=0;i--)if(list[i].at<=time)return list[i].value;}
function lastAt<T>(list:Timed<T>[]|undefined,time:number,accept?:(row:Timed<T>)=>boolean):Timed<T>|undefined{if(list)for(let i=list.length-1;i>=0;i--)if(list[i].at<=time&&(!accept||accept(list[i])))return list[i];}
function putGrips(list:Timed<CarryGrips>[],at:number,value:CarryGrips){let i=list.findIndex(r=>r.at>at);if(i<0)i=list.length;const prior=list[i-1];if(prior?.at===at&&same(prior.value,value))return;list.splice(i,0,{at,value});}
export type DrawingAssignment={order:[number,number];source:'historical-boundary'|'current-sample-cosmetic';chosenAt:number};
export type CarryObservation={grips:CarryGrips;members:CrewMember[]|null;pose:NativePose|null;at:number};
export class RecordedCarry{
 error:string|null=null;
 readonly nodes=new Map<string,NodeRec>();
 private records=new Map<string,Timed<NodeRec|null>[]>();
 private poseStarts=new WeakMap<NodeRec,number>();
 private samples=new Map<string,SampleRec[]>();
 private members=new Map<string,Timed<CrewMember[]>[]>();
 private grips=new Map<string,Timed<CarryGrips>[]>();
 private orders=new WeakMap<CarryGrips,Map<string,[number,number]|null>>();
 private sampledFrom=new WeakMap<CarryGrips,CarryGrips>();
 private floor=-Infinity;
 private drawingOrders=new WeakMap<CarryGrips,Map<string,Map<number,DrawingAssignment>>>();
 private drawingBarriers=new Map<string,Timed<number>[]>();
 private drawingEpochs=new Map<string,Timed<number>[]>();
 private drawingSerial=0;
 private drawingTo:number|null=null;
 private drawingGaps:{from:number;to:number}[]=[];
 private breakDrawing(id:string,time:number){if(!Number.isFinite(time))return;const h=this.drawingBarriers.get(id)??[];put(h,time,++this.drawingSerial);this.drawingBarriers.set(id,h);}
 private changedMembers(crew:string,members:CrewMember[],time:number){for(const m of at(this.members.get(crew),time)??[])if(!members.some(n=>n.body===m.body&&same(n,m)))this.breakDrawing(m.body,time);}
 /** A page source handoff discards cosmetic choices; recorded native history remains separate. */
 resetDrawingAssignments(){this.drawingOrders=new WeakMap();}

 /** #5584: each thing that left a frame removed in the same part, with that frame's last record, from the part's start
  *  until it left. In between the record places that thing alone (nothing else in the frame, and nothing on the
  *  thing), and of the hands on it only those the world says still hold it are drawn: no fade of a hold that ended
  *  (nor a hand on its way from one to another load), none reaching early. */
 private kept=new Map<string,Kept>();
 private keptAt(id:string,time:number){const k=this.kept.get(id);return k&&time>=k.from&&time<k.until?k:undefined;}
 /** What places thing `id` at `time`: also from its frame's last sample before the part, which its next ones follow. */
 private placing(id:string,time:number){const k=this.kept.get(id);return k&&time>=k.start&&time<k.until?k:undefined;}
 /** Whether a node is a body, or a frame it is in, at any depth, is one. */
 private inBody(id:string){for(let n=this.nodes.get(id),depth=0;n&&depth<=32;depth++){if(this.isBody(n))return true;n=n.parent===null?undefined:this.nodes.get(n.parent);}return false;}
 /** #5568: ids that ever had a load kind in a kept revision, so a frame's carry page reads those, not every node. */
 private loadIds=new Set<string>();
 private readonly isLoad:(kind:string)=>boolean;
 private readonly isBody:(n:NodeRec)=>boolean;
 /** `isBody`: whether a node is a body, whose pose is never composed through a removed frame. */
 constructor(isLoad:(kind:string)=>boolean=()=>false,isBody:(n:NodeRec)=>boolean=n=>!!n.soul){this.isLoad=isLoad;this.isBody=isBody;}
 private index(n:NodeRec){if(!this.loadIds.has(n.id)&&this.isLoad(n.kind))this.loadIds.add(n.id);}
 /** The load kinds changed (a new part kind was defined): index the kept revisions again. */
 reindex(){this.loadIds.clear();for(const r of this.records.values())for(const x of r)if(x.value)this.index(x.value);}
 receive(m:{t:'part';p:PartRec}|{t:'snapshot';s:SnapshotRec}|{t:string}){
  if(m.t!=='part'&&m.t!=='snapshot')return;
  if(m.t==='snapshot'){this.drawingOrders=new WeakMap();this.drawingBarriers.clear();this.drawingEpochs.clear();this.drawingGaps=[];this.drawingTo=null;this.error=null;this.floor=-Infinity;this.orders=new WeakMap();this.sampledFrom=new WeakMap();this.poseStarts=new WeakMap();this.kept.clear();this.nodes.clear();this.records.clear();this.loadIds.clear();this.samples.clear();this.members.clear();this.grips.clear();}
  const p='p'in m?m.p as PartRec:null,s='s'in m?m.s as SnapshotRec:p!;
  const time=p?.from??-Infinity;
  if(p){if(this.drawingTo!==null&&p.from>this.drawingTo){this.drawingGaps.push({from:this.drawingTo,to:p.from});this.breakDrawing('*',p.from);}this.drawingTo=Math.max(this.drawingTo??p.to,p.to);}
  else for(const n of s.nodes)if(n.at!==null&&Number.isFinite(n.at))this.drawingTo=Math.max(this.drawingTo??n.at,n.at);

  // #5584: a removed frame is gone from the part's start, but its last record and samples are kept for each thing that
  // leaves it in the same part, until it has left: a crew's node goes with its last member as its load comes to rest.
  // Not for a frame that is a body or in one: what a body holds is not drawn from here. Nothing else has the samples.
  if(p&&s.removed.length){const gone=new Set(s.removed);for(const n of s.nodes){const frame=this.nodes.get(n.id)?.parent;
   if(frame==null||frame===n.parent||!gone.has(frame)||this.isBody(n)||this.inBody(frame))continue;
   const until=p.carryChanges?.find(c=>c.node===n.id&&c.pose)?.at??p.to,record=this.records.get(frame)?.at(-1);
   if(until>time&&record?.value){const last=this.samples.get(frame)?.at(-1),samples=last?[last]:[];
    for(const s of p.removedSamples??[])if(s[0]===frame)putSample(samples,s);
    this.kept.set(n.id,{from:time,until,start:Math.min(time,last?.[3]??time),frame,record,samples});}}}
  for(const id of s.removed){this.breakDrawing(id,time);this.nodes.delete(id);const r=this.records.get(id)??[];put(r,time,null);this.records.set(id,r);}
  for(const n of s.nodes){const old=this.nodes.get(n.id),r=this.records.get(n.id)??[];this.nodes.set(n.id,n);
   // Snapshot/as-at state is never dated at a future bundle motion. Live changes with exact transfers below override it.
   const effective=old?(p?.to??time):p?time:n.at??time;
   if(p&&(!old&&this.records.has(n.id)||old&&(old.kind!==n.kind||old.soul!==n.soul)))this.breakDrawing(n.id,effective);
   if(this.grips.has(n.id)&&(n.carryField==='absent'||n.carryField==='invalid'))this.breakDrawing(n.id,effective);
   if(!old){const epochs=this.drawingEpochs.get(n.id)??[];put(epochs,effective,++this.drawingSerial);this.drawingEpochs.set(n.id,epochs);}
   const exactTransfer=p?.carryChanges?.some(c=>c.node===n.id&&c.pose);
   const poseChanged=!old||JSON.stringify([old.parent,old.slot,old.pos,old.rot])!==JSON.stringify([n.parent,n.slot,n.pos,n.rot]);
   if(!exactTransfer&&(!old||!same(old,n))){
    // Metadata has its own boundary (slot points, kind/origin), but cannot restart an existing motion track.
    const prior=this.record(n.id,effective);this.poseStarts.set(n,poseChanged?effective:prior?this.poseStarts.get(prior)??r.at(-1)?.at??effective:effective);put(r,effective,n);this.index(n);
   }this.records.set(n.id,r);
   if(n.crewMembers){this.changedMembers(n.id,n.crewMembers,effective);const h=this.members.get(n.id)??[];put(h,effective,n.crewMembers);this.members.set(n.id,h);}
   // A part's as-at state has its own boundary. Live snapshots currently expose no cutoff clock.
   if(n.carryGrips&&!p?.carryChanges?.some(c=>c.node===n.id&&c.grips)){const h=this.grips.get(n.id)??[];
    putGrips(h,p?effective:n.carryGrips.sinceUs,n.carryGrips);this.grips.set(n.id,h);}
  }
  if(!p)return;
  if(p.carryError)this.error=p.carryError;
  for(const sample of p.samples){const list=this.samples.get(sample[0])??[];putSample(list,sample);this.samples.set(sample[0],list);}
  for(const c of p.carryChanges??[])this.change(c);
  if(p.to>p.from)this.trim(p.to-30000000);
 }
 private change(c:CarryChange){
  if(c.members){this.changedMembers(c.node,c.members,c.at);const h=this.members.get(c.node)??[];put(h,c.at,c.members);this.members.set(c.node,h);}
  if(c.grips){const h=this.grips.get(c.node)??[];putGrips(h,c.at,c.grips);this.grips.set(c.node,h);}
  if(c.pose){const n=this.nodes.get(c.node),h=this.records.get(c.node)??[];if(n){const value={...n,...c.pose};this.poseStarts.set(value,c.at);put(h,c.at,value);this.index(value);this.records.set(c.node,h);}}
 }
 private record(id:string,time:number,kept?:Kept):NodeRec|null|undefined{return kept?.frame===id&&time>=kept.from?kept.record.value:at(this.records.get(id),time);}
 nodeAt(id:string,time:number){return this.record(id,time)??null;}
 *nodesAt(time:number){for(const id of this.records.keys()){const node=this.record(id,time);if(node)yield node;}}
 /** The nodes at `time` that have a load kind, and those of `also` (ids), each once: `nodesAt` narrowed by the index. */
 *loadNodesAt(time:number,also:ReadonlySet<string>=new Set()){for(const id of this.loadIds){const node=this.record(id,time);if(node&&(also.has(id)||this.isLoad(node.kind)))yield node;}
  for(const id of also){if(this.loadIds.has(id))continue;const node=this.record(id,time);if(node)yield node;}}
 hasSamples(id:string){if(this.samples.get(id)?.length)return true;for(const k of this.kept.values())if(k.frame===id&&k.samples.length)return true;return false;}
 localPose(id:string,time:number,kept?:Kept){
  if(time<this.floor)return null;const n=this.record(id,time,kept);if(!n)return null;
  let p=n.pos,q=n.rot,parent=n.parent,slot=n.slot;
  const samples=kept?.frame===id?kept.samples:this.samples.get(id);let before=-1;if(samples)for(let i=samples.length-1;i>=0;i--)if(samples[i][3]<=time){before=i;break;}
  let recordAt=-Infinity;const revisions=this.records.get(id);if(revisions)for(let i=revisions.length-1;i>=0;i--)if(revisions[i].at<=time){recordAt=revisions[i].at;break;}
  recordAt=this.poseStarts.get(n)??(kept?.frame===id?kept.record.at:recordAt);
  if(samples&&before>=0&&samples[before][3]>=recordAt){const a=samples[before],b=samples[before+1];if(!a[7])return null;
   parent=a[1];slot=a[2];p=[a[4],a[5],a[6]];q=a[7];
   if(b&&b[1]===parent&&b[2]===slot){if(!b[7])return null;const u=(time-a[3])/(b[3]-a[3]);p=p.map((x,i)=>x+([b[4],b[5],b[6]][i]-x)*u)as V3;q=slerp(q,b[7],u).map(x=>x*Q)as Q4;}
  }
  try{return{parent,slot,p:p.map(x=>x/1e6)as V3,q:norm(q.map(x=>x/Q)as Q4)};}catch{return null;}
 }
 /** A slot translates in its parent's axes; it does not add the slot metadata's display yaw. */
 pose(id:string,time:number,seen=new Set<string>(),kept=seen.size?undefined:this.placing(id,time)):NativePose|null{
  if(seen.has(id)||seen.size>=32)return null;seen.add(id);const local=this.localPose(id,time,kept);if(!local)return null;
  if(local.parent===null)return{p:local.p,q:local.q};
  const up=this.record(local.parent,time,kept);if(!up)return null;
  if(local.slot!==null){const point=up.slots?.find(s=>s[0]===local.slot);if(!point)return null;for(let k=0;k<3;k++)local.p[k]+=point[k+1]/1000;}
  const base=this.pose(local.parent,time,seen,kept);if(!base)return null;const r=rotate(base.q,local.p);return{p:r.map((x,i)=>x+base.p[i])as V3,q:norm(mul(base.q,local.q))};
 }
 /** Raw, independently composable native brackets for the final-draw oracle. No drawn matrices enter this value. */
 evidence(id:string,time:number){
  const frames:{id:string;record:NodeRec;recordAt:number;bracket:SampleRec[];slotPoint:number[]|null}[]=[],seen=new Set<string>(),kept=this.placing(id,time);
  for(let key:string|null=id;key!==null;){if(seen.has(key)||seen.size>=32)return null;seen.add(key);
   const list=this.records.get(key);let r:Timed<NodeRec|null>|undefined;if(list)for(let i=list.length-1;i>=0;i--)if(list[i].at<=time){r=list[i];break;}if(kept?.frame===key&&time>=kept.from)r=kept.record;if(!r?.value)return null;
   const n:NodeRec=r.value,ss:SampleRec[]=kept?.frame===key?kept.samples:this.samples.get(key)??[];let k=-1;for(let i=ss.length-1;i>=0;i--)if(ss[i][3]<=time){k=i;break;}
   const bracket:SampleRec[]=k<0?[]:ss.slice(k,k+2),poseAt:number=this.poseStarts.get(n)??r.at,use:boolean=!!bracket.length&&bracket[0][3]>=poseAt,parent:string|null=use?bracket[0][1]:n.parent,slot:number|null=use?bracket[0][2]:n.slot;
   const up=parent===null?null:this.record(parent,time,kept),slotPoint=slot===null?null:up?.slots?.find(s=>s[0]===slot)??null;
   if(slot!==null&&!slotPoint)return null;
   frames.push({id:key,record:n,recordAt:Number.isFinite(poseAt)?poseAt:Number.MIN_SAFE_INTEGER,bracket,slotPoint});key=parent;
  }return{source:'native-records',at:time,frames};
 }
 /** Contacts slide only between samples of the same native assignment and phase. At a shared timestamp the first
  * endpoint closes the incoming interval and the last endpoint owns the outgoing interval, in native entry order. */
 private sampledGrips(h:Timed<CarryGrips>[]|undefined,time:number):CarryGrips|undefined{
  if(!h)return;let i=h.length-1;while(i>=0&&h[i].at>time)i--;if(i<0)return;
  const a=h[i],b=h[i+1],g=a.value,next=b?.value;
  if(!b||time===a.at||g.phase==='souls:released'||g.untilUs!==undefined&&b.at>g.untilUs||!next||g.crew!==next.crew||g.load!==next.load||g.phase!==next.phase||g.sinceUs!==next.sinceUs||g.holds.length!==next.holds.length)return g;
  const pairs=g.holds.map(hold=>next.holds.find(other=>other.body===hold.body&&other.grip===hold.grip&&same(other.gripUm,hold.gripUm)));
  if(pairs.some(p=>!p))return g;
  const u=(time-a.at)/(b.at-a.at),value={...g,holds:g.holds.map((hold,i)=>({...hold,handsUm:hold.handsUm.map((point,j)=>point.map((x,k)=>x+(pairs[i]!.handsUm[j][k]-x)*u)as V3)as[V3,V3]}))};
  this.sampledFrom.set(value,g);return value;
 }
 observations(time:number):CarryObservation[]{if(this.error)return[];const out:CarryObservation[]=[];for(const[id,h]of this.grips){const g=this.sampledGrips(h,time);if(g&&(g.phase!=='souls:released'||time-g.sinceUs<300000))out.push({grips:g,members:at(this.members.get(id),time)??null,pose:g.phase==='souls:released'&&this.keptAt(g.load,time)?null:this.pose(g.load,time),at:time});}return out;}
 /** Upcoming validated assignments can prepare on the page's existing behind-native clock, never become active early. */
 preparing(time:number){const out:{grips:CarryGrips;holds:CarryGrips['holds']}[]=[];for(const h of this.grips.values()){
  const next=h.find(r=>r.at>time&&r.value.phase!=='souls:released');if(!next||next.at-time>300000||this.keptAt(next.value.load,time))continue;
  const prior=at(h,time),holds=next.value.holds.filter(hold=>!prior||prior.phase==='souls:released'||prior.load!==next.value.load||!prior.holds.some(p=>p.body===hold.body&&p.grip===hold.grip&&same(p.gripUm,hold.gripUm)));
  // A hand still letting go of a load that is only kept has no place to come from, as with no kept frame: it waits.
  if(holds.length)out.push({grips:next.value,holds:holds.filter(hold=>{const was=this.releaseBefore(hold.body,time);
   return!was||was.sinceUs+300000<=next.value.sinceUs-300000||!this.keptAt(was.load,time);})});}return out;
 }
 /** Last recorded loss of this body's assignment, including removal from a continuing crew. */
 releaseBefore(body:string,time:number){let result:CarryGrips|null=null;for(const h of this.grips.values()){for(let i=0;i<h.length&&h[i].at<=time;i++){const r=h[i],holds=r.value.holds.filter(p=>p.body===body);let g:CarryGrips|null=null;if(r.value.phase==='souls:released'&&holds.length)g={...r.value,holds};else if(!holds.length&&i>0){const old=h[i-1].value,removed=old.holds.filter(p=>p.body===body);if(removed.length)g={...old,phase:'souls:released',sinceUs:r.at,untilUs:undefined,holds:removed};}if(g&&(!result||g.sinceUs>result.sinceUs))result=g;}}return result;}
 contactStates(time:number){
  const ids=new Set([...this.grips.keys(),...this.members.keys()]);return[...ids].map(crew=>{const node=this.record(crew,time),grips=this.sampledGrips(this.grips.get(crew),time)??null,members=at(this.members.get(crew),time)??null;
   return{crew,at:time,field:node?.carryField??(grips?'valid' as const:'unknown' as const),grips,members};});
 }
 phaseHistory(crew:string,time:number){return(this.grips.get(crew)??[]).filter(r=>r.at<=time).map(r=>r.value);}
 /** The first body `is` accepts that is in an unreleased, unexpired hold at `time`: the world keeps it turned to its hold. */
 holder(time:number,is:(body:string)=>boolean):string|null{for(const h of this.grips.values()){const g=at(h,time);if(!g||g.phase==='souls:released'||g.untilUs!==undefined&&time>=g.untilUs)continue;for(const hold of g.holds)if(is(hold.body))return hold.body;}return null;}
 /** `holder`, or a body that let go and still stands where it did: until it steps away the world's turn is its facing
  *  (drawn by its last step instead, the front carrier of a set-down load spun round as it let go). */
 facing(time:number,is:(body:string)=>boolean):string|null{const held=this.holder(time,is);if(held)return held;
  for(const h of this.grips.values())for(const r of h){if(r.at>time)break;for(const hold of r.value.holds){if(!is(hold.body))continue;
   const release=this.releaseBefore(hold.body,time),then=release?this.pose(hold.body,release.sinceUs):null,now=then?this.pose(hold.body,time):null;
   return then&&now&&Math.hypot(now.p[0]-then.p[0],now.p[2]-then.p[2])<.02?hold.body:null;}}return null;}
 /** Owner barriers use public intervals, not the previous rendered frame or mutable adapter flags. */
 ownedBetween(body:string,from:number,to:number){for(const h of this.grips.values())for(let i=0;i<h.length;i++){const g=h[i].value;if(!g.holds.some(hold=>hold.body===body))continue;const end=g.phase==='souls:released'?g.sinceUs+300000:Math.min(h[i+1]?.at??Infinity,g.untilUs??Infinity)+300000;if(g.sinceUs-300000<=to&&end>=from)return true;}return false;}
 /** A member removed from field 6 releases its previous hands at that exact public boundary. This is depiction only;
  * independent field-4 membership and the active contact interval remain unchanged. */
 retiring(time:number):CarryGrips[]{const out:CarryGrips[]=[];for(const h of this.grips.values()){let i=h.length-1;while(i>=0&&h[i].at>time)i--;if(i<1||time-h[i].at>=300000)continue;const now=h[i],before=h[i-1].value;if(now.value.phase==='souls:released'||this.keptAt(before.load,time))continue;const holds=before.holds.filter(old=>!now.value.holds.some(next=>next.body===old.body));if(holds.length)out.push({...before,phase:'souls:released',sinceUs:now.at,untilUs:undefined,holds});}return out;}
 /** Recorded points are assigned once from the native boundary body facing, never from the current drawn facing. */
 anatomical(g:CarryGrips,body:string):[number,number]|null{
  g=this.sampledFrom.get(g)??g;const hold=g.holds.find(h=>h.body===body);if(!hold)return null;
  const cached=this.orders.get(g);if(cached?.has(body))return cached.get(body)!;
  // Follow only this uninterrupted assignment. A released/missing body ends it, even when a later grip is identical.
  const history=this.grips.get(g.crew)??[];let index=history.findIndex(r=>r.value===g);if(index<0)index=history.findIndex(r=>r.at===g.sinceUs);
  let first=g,firstAt=index>=0?history[index].at:g.sinceUs;for(let i=index-1;i>=0;i--){const prior=history[i].value;if(prior.phase==='souls:released'||prior.load!==g.load||!prior.holds.some(h=>h.body===body&&h.grip===hold.grip&&same(h.gripUm,hold.gripUm)))break;first=prior;firstAt=history[i].at;}
  const inherited=this.orders.get(first);if(inherited?.has(body)){const order=inherited.get(body)!;let cache=this.orders.get(g);if(!cache)this.orders.set(g,cache=new Map());cache.set(body,order);return order;}
  const pose=this.pose(g.load,firstAt),person=this.pose(body,firstAt);if(!pose||!person)return null;
  const points=first.holds.find(h=>h.body===body)!.handsUm.map(p=>worldPoint(pose,p)),right=rotate(person.q,[0,0,1]);
  const d=points[1].map((v,i)=>v-points[0][i]);const dot=d.reduce((s,v,i)=>s+v*right[i],0);
  // The native pair is deliberately unlabelled. At a boundary tie either bijection is valid: choose native order
  // deterministically, then keep it for the uninterrupted assignment. This is a drawing choice, not native L/R.
  const order:[number,number]=dot>=0?[0,1]:[1,0];let cache=this.orders.get(g);if(!cache)this.orders.set(g,cache=new Map());cache.set(body,order);return order;
 }
 /** Listed stand-in: native Hold publishes two unlabelled points (back/front or lower/upper), not anatomical
  * left/right. Prefer the recorded boundary drawing choice. A late join may choose a cosmetic bijection at the
  * current depicted sample; this is neither native limb identity nor recovery of the original facing. No pose or
  * contact is invented, and future preparation never uses this fallback. */
 drawingAssignment(g:CarryGrips,body:string,time:number,allowCurrent=true):DrawingAssignment|null{
  if(!Number.isSafeInteger(time))return null;
  const source=this.sampledFrom.get(g)??g,hold=g.holds.find(h=>h.body===body),history=this.grips.get(g.crew)??[];
  if(!hold||!Number.isSafeInteger(g.sinceUs)||!g.crew||!g.load||!body||!hold.grip||!Array.isArray(hold.gripUm)||hold.gripUm.length!==3||hold.gripUm.some(x=>!Number.isFinite(x))||!Array.isArray(hold.handsUm)||hold.handsUm.length!==2||hold.handsUm.some(p=>!Array.isArray(p)||p.length!==3||p.some(x=>!Number.isFinite(x)))){this.breakDrawing(body,time);return null;}
  let index=history.findIndex(r=>r.value===source);if(index<0)index=history.findIndex(r=>r.at===g.sinceUs);
  if(index<0)return null;
  let first=source,firstAt=history[index].at,historicalFirst=source;
  for(let i=index-1;i>=0;i--){const prior=history[i].value;
   if(prior.phase==='souls:released'||prior.load!==g.load||!prior.holds.some(h=>h.body===body&&h.grip===hold.grip&&same(h.gripUm,hold.gripUm)))break;
   historicalFirst=prior;
  }
  for(let i=index-1;i>=0;i--){const prior=history[i].value;
   if(prior.phase==='souls:released'||prior.load!==g.load||prior.untilUs!==undefined&&prior.untilUs<history[i+1].at||!prior.holds.some(h=>h.body===body&&h.grip===hold.grip&&same(h.gripUm,hold.gripUm)))break;
   first=prior;firstAt=history[i].at;
  }
  const retained=this.keptAt(g.load,time),keptCrew=retained?.frame===g.crew?retained:undefined;
  const ids=new Set(['*',body,g.load,g.crew,...(this.evidence(body,time)?.frames.map(f=>f.id)??[]),...(this.evidence(g.load,time)?.frames.map(f=>f.id)??[])]);
  let barrier=0,broken=false;for(const id of ids){const epoch=lastAt(this.drawingEpochs.get(id),time);if(epoch){barrier=Math.max(barrier,epoch.value);if(epoch.at>firstAt)broken=true;}const h=this.drawingBarriers.get(id),b=lastAt(h,time,r=>!(id===g.crew&&keptCrew&&r.at===keptCrew.from));if(b){barrier=Math.max(barrier,b.value);if(b.at>=firstAt)broken=true;}}
  // An explicit release fade may retain its historical drawing choice across the membership loss that caused it.
  // This grants neither active ownership nor access to a cosmetic choice after release.
  const releaseFade=g.phase==='souls:released'&&g.sinceUs<=time&&time<g.sinceUs+300000;
  const historical=(releaseFade||!broken&&historicalFirst===first)?this.anatomical(g,body):null;
  if(!allowCurrent||g.phase==='souls:released')return historical?{order:historical,source:'historical-boundary',chosenAt:firstAt}:null;
  if(this.error)return null;
  const active=this.sampledGrips(history,time),members=at(this.members.get(g.crew),time);
  // Existing per-load retained context can place a historical hold until its exact transfer, even though its
  // crew has left the draw list. Cosmetic fallback still requires the current crew record.
  const crew=this.record(g.crew,time)??(historical&&keptCrew?keptCrew.record.value:null),personNode=this.record(body,time);
  const valid=crew&&crew.carryField!=='absent'&&crew.carryField!=='invalid'&&personNode&&this.isBody(personNode)&&active&&(this.sampledFrom.get(active)??active)===source&&Number.isSafeInteger(g.sinceUs)&&g.sinceUs<=time&&(g.untilUs===undefined||Number.isSafeInteger(g.untilUs)&&time<g.untilUs)&&members?.filter(m=>m.body===body).length===1&&g.holds.filter(h=>h.body===body).length===1&&this.record(g.load,time);
  const pair=hold.handsUm;
  const pose=this.pose(g.load,time),person=this.pose(body,time);
  if(!valid||!pose||!person||[...pose.p,...pose.q,...person.p,...person.q].some(x=>!Number.isFinite(x))){this.breakDrawing(body,time);return null;}
  if(historical)return{order:historical,source:'historical-boundary',chosenAt:firstAt};
  if(this.drawingGaps.some(gap=>gap.from<time&&time<gap.to))return null;
  let byBody=this.drawingOrders.get(first);if(!byBody)this.drawingOrders.set(first,byBody=new Map());
  let choices=byBody.get(body);if(!choices)byBody.set(body,choices=new Map());
  const prior=choices.get(barrier);if(prior)return time<prior.chosenAt?null:prior;
  const points=pair.map(p=>worldPoint(pose,p)),right=rotate(person.q,[0,0,1]),dot=points[1].reduce((sum,v,i)=>sum+(v-points[0][i])*right[i],0);
  const chosen:DrawingAssignment={order:dot>=0?[0,1]:[1,0],source:'current-sample-cosmetic',chosenAt:time};choices.set(barrier,chosen);return chosen;
 }
 private trim(floor:number){
  if(floor<=this.floor)return;
  // Resolve continuous assignments while their actual boundary context is present, before retaining only the live
  // playback horizon. The history reader has a separate window recording; it never guesses older poses from this one.
  for(const h of this.grips.values())for(const r of h)for(const hold of r.value.holds)this.anatomical(r.value,hold.body);
  const trim=<T>(h:Timed<T>[])=>{let k=0;while(k+1<h.length&&h[k+1].at<=floor)k++;if(k)h.splice(0,k);};
  for(const[id,h]of this.records){trim(h);if(h.length===1&&h[0].value===null&&h[0].at<floor){this.records.delete(id);this.loadIds.delete(id);this.samples.delete(id);this.members.delete(id);this.grips.delete(id);this.drawingBarriers.delete(id);this.drawingEpochs.delete(id);}}
  for(const[id,k]of this.kept)if(k.until<floor)this.kept.delete(id);
  for(const h of this.samples.values()){let k=0;while(k+1<h.length&&h[k+1][3]<=floor)k++;if(k)h.splice(0,k);}
  this.drawingGaps=this.drawingGaps.filter(gap=>gap.to>=floor);
  for(const h of this.drawingBarriers.values())trim(h);
  for(const h of this.drawingEpochs.values())trim(h);
  for(const h of this.members.values())trim(h);for(const h of this.grips.values())if(h.at(-1)?.value.phase==='souls:released'&&h.at(-1)!.at<floor)h.splice(0,h.length-1);this.floor=floor;
 }

}
