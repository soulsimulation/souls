import {test} from 'node:test';
import assert from 'node:assert/strict';
import {appendFileSync,readFileSync,readdirSync} from 'node:fs';
import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import {registerHooks} from 'node:module';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {WorldModel,coreLibrary} from '@souls/world-compiler';
import {TakePeople} from '../../../../mars/viewer/app/engine-view/take-replay.ts';
import {HumanViews,setHumanGround} from '../../../../mars/viewer/app/engine-view/humans.ts';
import {templateFromGltf} from '../../../../mars/viewer/app/engine-view/people.ts';
import {CHARACTER_WIRE} from '../../../../mars/viewer/app/engine-view/character-wire.ts';
import type {HeldPicture} from '../../../../mars/viewer/app/engine-view/held-projection.ts';
import type {Arm} from '../../../../mars/viewer/app/engine-view/rig.ts';
import type {Take} from '../../../../mars/viewer/engine/take/types.ts';
import {chunkOf} from './takes.ts';
import {gestureFrom,type Gesture} from './take-gestures.ts';
import {CreatorKinds,setHeldKinds} from './creator-kinds.ts';
import '../gen-mesh/kit.mesh.ts';

// E309 (#5439): a thing resting on an open palm while its holder gestures. It stays level and in the hand, every gesture
// stays visible, and nothing jumps, whatever cuts the gesture off. The gestures are read from content/moves. Nothing here
// is imported that only this change has, so the same file measures the code before it (with the same bowl revision).
// HELD_GESTURE_OUT=<file> appends every measurement as JSON lines. HELD_GESTURE_PART=<test name> runs only that part.
// The idle's own gestures follow the page clock: this body has none from 57.5 to 77 s (QUIET + t), so what moves is the
// gesture, and it looks around, a hand raised, from 84.3 to 94.4 s (GLANCE + t).
const Q=2**30,id='holder',G0=2_000_000,QUIET=62,GLANCE=85,DEG=180/Math.PI,UP=new THREE.Vector3(0,1,0);
const RIGS=['woman','casual'] as const,HANDS=['left','right'] as const,POSTURES=['stand','seat'] as const,THINGS=['bowl','tray'] as const;
type Rig=typeof RIGS[number];type Hand=typeof HANDS[number];type Posture=typeof POSTURES[number];type Thing=typeof THINGS[number];
const native={body:'native-holder',kindHash:'ab'.repeat(32),resources:[['souls:hand-left',2,7],['souls:hand-right',2,4]] as const};
const note=(row:object)=>{if(process.env.HELD_GESTURE_OUT)appendFileSync(process.env.HELD_GESTURE_OUT,JSON.stringify(row)+'\n');};
const resource=(hand:Hand)=>'souls:hand-'+hand,other=(hand:Hand):Hand=>hand==='left'?'right':'left';
const V=(x=0,y=0,z=0)=>new THREE.Vector3(x,y,z),at=(o:THREE.Object3D)=>V().setFromMatrixPosition(o.matrixWorld);
const tick=(t:number)=>Math.round(t/50_000)*50_000;

// ---- the gestures the page draws, from content/moves: each with the recorded hand where the page follows one, and a
// partner where the move meets one (its content names a contact)
type Move={move:string;claims:string[];contact?:string;phases:Record<string,number>};
type Act={name:string;make:(start:number)=>Gesture;partner:boolean;seconds:number};
const MOVES=readdirSync(new URL('../../../../content/moves/',import.meta.url)).sort().map(f=>JSON.parse(readFileSync(new URL('../../../../content/moves/'+f,import.meta.url),'utf8')) as Move);
function acts(hand:Hand):Act[]{
  return MOVES.flatMap(m=>{
    const record=(start:number,limb:Hand|null,aimed:boolean)=>{let t=start;const ends=Object.values(m.phases).map(d=>t+=d),partner=m.contact!==undefined;
      return gestureFrom({name:'souls:'+m.move,start,ends,run:m.move+start,...(limb?{limbs:[resource(limb)]}:{}),...(m.contact?{contact:m.contact}:{}),...(partner?{target:'partner-node'}:aimed?{target:'post'}:{})},aimed?[3600,1300,4600]:null);};
    const plain=record(0,null,false);if(!plain)return [];
    const act=(name:string,limb:Hand|null,aimed:boolean):Act=>({name,make:s=>record(s,limb,aimed)!,partner:m.contact!==undefined,seconds:plain.end/1e6});
    const byHand=record(0,hand,true)!,follows=!!(byHand.point||byHand.press);
    return follows?[...(byHand.press?[]:[act(m.move,null,false)]),act(m.move+' (holding hand)',hand,true),act(m.move+' (free hand)',other(hand),true)]:[act(m.move,null,false)];
  });
}

// ---- the page's own drawing of one recorded body
type Layer={heldPicture(entry:unknown,mode?:unknown):HeldPicture|null;dispose():void};
let layer:Layer,templates:Record<Rig,ReturnType<typeof templateFromGltf>>,ready:Promise<void>|undefined;
const setup=()=>ready??=(async()=>{
  const dir=fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/',import.meta.url));
  const manifest=JSON.parse(readFileSync(new URL('../../../../tools/assets/manifest.json',import.meta.url),'utf8'));
  const loader=new GLTFLoader(),load=async(file:string)=>{const bytes=await readFile(dir+'/'+file),pin=manifest.files.find((f:{path:string})=>f.path==='mars/viewer/public/modular/environment/'+file);assert(pin);assert.equal(createHash('sha256').update(bytes).digest('hex'),pin.sha256);return loader.parseAsync(bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.byteLength) as ArrayBuffer,'');};
  (globalThis as {location?:unknown}).location??=new URL('http://offline.invalid/w/fixture');
  const index=new URL('../gen-mesh/index.ts',import.meta.url).href,hook=registerHooks({load(url,context,next){return url===index?{format:'module',shortCircuit:true,source:"export {meshFor} from './registry.ts';"}:next(url,context);}});
  const {WorldEntityLayer}=await import('../WorldEntityLayer.ts').finally(()=>hook.deregister());
  const made=new WorldEntityLayer(p=>p),world=new WorldModel({constants:{ground:'land'},seed:'held-gesture'});world.library=coreLibrary();(made as unknown as {model:WorldModel}).model=world;layer=made as unknown as Layer;
  const bowl=JSON.parse(readFileSync(new URL('../../../../content/kinds/food/soup_bowl.json',import.meta.url),'utf8')),tray=structuredClone(bowl);
  // the test tray: a 300 by 200 by 20 mm slab, gripped in the middle of its underside, with no bite
  tray.kind='eden:test_tray';tray.points={grip:{role:'grip',at_mm:[0,0,0]}};tray.geometry={bounds_mm:[300,20,200]};
  tray.looks.model='look:test_tray';tray.looks.shape={...tray.looks.shape,shapes:[{kind:'box',at:[0,10,0],size:[300,20,200],tint:'shell'}]};
  const side=structuredClone(bowl);side.points.grip.at_mm=[120,60,0];
  const kinds=new CreatorKinds(),entry=(k:object)=>new TextEncoder().encode(JSON.stringify(k));
  kinds.apply([{id:'entry:side',kind:'souls:kind',parent:null,defines:'eden:soup_bowl@bb',entry:entry(side)},{id:'entry:bowl',kind:'souls:kind',parent:null,defines:'eden:soup_bowl@aa',entry:entry(bowl)},{id:'entry:tray',kind:'souls:kind',parent:null,defines:'eden:test_tray@aa',entry:entry(tray)}],[]);
  setHeldKinds(kinds);setHumanGround(()=>0);
  templates={} as typeof templates;
  for(const rig of RIGS){const wire=CHARACTER_WIRE[rig],mesh=await load(wire.mesh);mesh.animations=(await load(wire.clips)).animations;templates[rig]=templateFromGltf(rig,mesh);}
})();

type Case={rig:Rig;posture:Posture;hand:Hand;thing:Thing|'side'|null};
type Extra={gestures?:Gesture[];partner?:boolean;samples?:object[];seatMoves?:object[];held?:object[];consumes?:object[];seconds?:number;clock?:number};
const held=(c:{thing:Thing|'side'|null},hand:Hand,soup=2)=>({id:'thing',kind:c.thing==='tray'?'eden:test_tray@aa':c.thing==='side'?'eden:soup_bowl@bb':'eden:soup_bowl@aa',parent:native.body,slot:hand==='left'?7:4,pos:[0,0,0],rot:[Q,0,0,0],fields:{28:soup}});
const seat={height:465,lie:false,heading:.7},P=[2000,0,3000],ahead=(m:number)=>[Math.round(P[0]+1000*m*Math.cos(.7)),0,Math.round(P[2]+1000*m*Math.sin(.7))];
type Wrist={extension:number;ulnar:number;bend:number;twist:number;forearm:number};
const WRIST=['extension','ulnar','bend','twist','forearm'] as const;
type Snap={drawn:boolean;hand:Hand|null;tilt:number;thing:THREE.Vector3[];arm:THREE.Vector3[];free:THREE.Vector3[];head:THREE.Vector3[];palm:THREE.Vector3;freePalm:THREE.Vector3;rigid:number[]|null;pitch:number;yaw:number};
const PARTS=['thing','arm','free','head'] as const;
class Play{
  people:TakePeople;c:Case;clock:number;
  private bound=new Map<Arm,ReturnType<Play['bind']>>();
  constructor(c:Case,extra:Extra={}){
    this.c=c;this.clock=extra.clock??QUIET;const base=[{at:0,p:P,...(c.posture==='seat'?{seat}:{})}];
    const look={family:'humanoid',model:c.rig,params:{},nativeBody:native.body,nativeKindHash:native.kindHash,nativeResources:native.resources};
    const body={entity:id,node:'holder-node',soul:'soul',name:'Holder',heading:.7,samples:extra.samples??base,look,gestures:extra.gestures??[],...(extra.seatMoves?{seatMoves:extra.seatMoves}:{}),...(extra.consumes?{consumes:extra.consumes}:{}),
      heldEntries:extra.held??[{observedAt:0,entries:[]},...(c.thing?[{observedAt:500_000,entries:[held(c,c.hand)]}]:[])]};
    const partner={entity:'partner',node:'partner-node',soul:'soul-2',name:'Partner',heading:.7+Math.PI,samples:[{at:0,p:ahead(.7)}],look:{...look,nativeBody:'native-partner'}};
    const bodies=extra.partner?[body,partner]:[body];
    this.people=new TakePeople(chunkOf(bodies as never,0,{rulesVersion:'held-gesture',datetime:null},Math.ceil((extra.seconds??8)*20)).take as unknown as Take,{heldPicture:(e,mode)=>layer.heldPicture(e,mode)});
    this.people.setTemplates([templates[c.rig]]);this.people.setBodyTemplates(new Map([[c.rig,templates[c.rig]]]));
  }
  dispose(){this.people.dispose();}
  private bind(h:THREE.Object3D,arm:Arm){
    // the hand's frame and the bones' bind poses, once: F wrist to middle knuckle, A index to little knuckle, N palm side
    let skinned:THREE.SkinnedMesh|undefined;
    h.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!skinned&&m.isSkinnedMesh&&[arm.upper,arm.lower,arm.hand,arm.fingers[1],arm.fingers[5],arm.fingers[13]].every(b=>m.skeleton.bones.includes(b as THREE.Bone)))skinned=m;});
    assert(skinned,'a skin that binds the whole arm');const sk=skinned.skeleton;
    const bind=(b:THREE.Object3D)=>sk.boneInverses[sk.bones.indexOf(b as THREE.Bone)].clone().invert(),place=(m:THREE.Matrix4)=>V().setFromMatrixPosition(m);
    const hand=place(bind(arm.hand)),F=place(bind(arm.fingers[5])).sub(hand).normalize(),A=place(bind(arm.fingers[13])).sub(place(bind(arm.fingers[1])));
    A.addScaledVector(F,-A.dot(F)).normalize();const N=V().crossVectors(F,A).multiplyScalar(arm.side>0?-1:1),f0=hand.clone().sub(place(bind(arm.lower))).normalize();
    const turn=(m:THREE.Matrix4)=>new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().extractRotation(m)),rel=(p:THREE.Object3D,b:THREE.Object3D)=>turn(bind(p)).invert().multiply(turn(bind(b))).invert();
    const inBone=(b:THREE.Object3D)=>f0.clone().applyQuaternion(turn(bind(b)).invert());
    return {F,A,N,f0,turn,hand:turn(bind(arm.hand)).invert(),wrist:rel(arm.lower,arm.hand),fore:rel(arm.upper,arm.lower),wristAxis:inBone(arm.hand),foreAxis:inBone(arm.lower)};
  }
  parts(){
    const views=(this.people as unknown as {humans:HumanViews}).humans,v=(views as unknown as {views:Map<string,{arms:Arm[];spine?:{head?:THREE.Object3D}}>}).views.get(id)!;
    const arm=(hand:Hand)=>v.arms.find(a=>a.side===(hand==='left'?1:-1))!;
    const picture=(views as unknown as {heldPictures:Map<string,Map<string,{picture:HeldPicture;hand:Hand}>>}).heldPictures.get(id)?.get('thing');
    return {h:this.people.bodyObject(id)!,arm,head:v.spine!.head!,picture};
  }
  show(t:number){this.people.show(t,this.clock+t);const p=this.parts();p.h.updateMatrixWorld(true);p.picture?.picture.object.updateMatrixWorld(true);return p;}
  /** Every part against the shoulder (the head against its own place), so a move of the whole body is not a step of one. */
  snap(t:number,hand:Hand=this.c.hand):Snap{
    const {h,arm,head,picture}=this.show(t),mine=arm(hand),free=arm(other(hand)),turned=h.getWorldQuaternion(new THREE.Quaternion()).invert();
    const points=(a:Arm,list:THREE.Object3D[])=>{const s=at(a.upper);return list.map(o=>at(o).sub(s));},o=picture?.picture.object;
    const arms=(a:Arm)=>points(a,[a.lower,a.hand,a.fingers[7]??a.fingers[5],a.fingers[1],a.fingers[13],a.thumb[a.thumb.length-1]??a.hand]);
    const palm=(a:Arm)=>a.hand.localToWorld(a.palmLocal.clone()).sub(at(a.upper)).applyQuaternion(turned);
    const gaze=V(1,0,0).applyQuaternion(turned.clone().multiply(head.getWorldQuaternion(new THREE.Quaternion())));
    const local=o?mine.hand.matrixWorld.clone().invert().multiply(o.matrixWorld):null;
    return {drawn:!!o,hand:picture?.hand??null,tilt:o?UP.clone().transformDirection(o.matrixWorld).angleTo(UP)*DEG:NaN,
      thing:o?[V(),V(.12,0,0),V(0,.1,0)].map(p=>o.localToWorld(p).sub(at(arm(picture!.hand).upper))):[],arm:arms(mine),free:arms(free),
      head:[V(.1,0,0),V(0,.1,0)].map(p=>p.applyQuaternion(head.getWorldQuaternion(new THREE.Quaternion())).add(at(head)).sub(at(h))),
      palm:palm(mine),freePalm:palm(free),rigid:local?local.elements.slice():null,pitch:Math.asin(Math.max(-1,Math.min(1,gaze.y)))*DEG,yaw:Math.atan2(-gaze.z,gaze.x)*DEG};
  }
  /** Degrees from the rig's bind pose (neutral: the hand and forearm as bound), at the moment last shown. extension: the
   * hand bent to its back is positive, to its palm (flexion) negative. ulnar: to the little finger positive, to the thumb
   * negative. bend: the whole angle, never signed. twist and forearm: the hand within the forearm and the forearm within
   * the upper arm, turned about the forearm's own axis, elbow to wrist, right-handed. */
  wrist(hand:Hand=this.c.hand):Wrist{
    const {h,arm}=this.parts(),a=arm(hand);if(!this.bound.has(a))this.bound.set(a,this.bind(h,a));const b=this.bound.get(a)!,q=b.turn(a.hand.matrixWorld).multiply(b.hand);
    const bent=(f:THREE.Vector3,F:THREE.Vector3,A:THREE.Vector3,N:THREE.Vector3)=>({extension:Math.atan2(f.dot(N),f.dot(F))*DEG,ulnar:-Math.asin(Math.max(-1,Math.min(1,f.dot(A))))*DEG});
    const f=at(a.hand).sub(at(a.lower)).normalize(),rest=bent(b.f0,b.F,b.A,b.N),now=bent(f,...([b.F,b.A,b.N].map(v=>v.clone().applyQuaternion(q)) as [THREE.Vector3,THREE.Vector3,THREE.Vector3]));
    const about=(r:THREE.Quaternion,parent:THREE.Object3D,bone:THREE.Object3D,axis:THREE.Vector3)=>{const d=r.clone().multiply(b.turn(parent.matrixWorld).invert().multiply(b.turn(bone.matrixWorld)));let x=2*Math.atan2(d.x*axis.x+d.y*axis.y+d.z*axis.z,d.w);if(x>Math.PI)x-=2*Math.PI;if(x<-Math.PI)x+=2*Math.PI;return x*DEG;};
    return {extension:now.extension-rest.extension,ulnar:now.ulnar-rest.ulnar,bend:f.clone().applyQuaternion(q.clone().invert()).angleTo(b.f0)*DEG,twist:about(b.wrist,a.lower,a.hand,b.wristAxis),forearm:about(b.fore,a.upper,a.lower,b.foreAxis)};
  }
  /** Every bone outside the holding arm, exactly. */
  rest(t:number,hand:Hand=this.c.hand){
    const {h,arm}=this.show(t),mine=new Set<THREE.Object3D>();arm(hand).upper.traverse(o=>mine.add(o));const out=new Map<string,number[]>();
    h.traverse(o=>{if((o as THREE.Bone).isBone&&!mine.has(o))out.set(o.name,o.matrixWorld.elements.slice());});return out;
  }
}
const apart=(a:THREE.Vector3[],b:THREE.Vector3[])=>a.length===b.length?Math.max(0,...a.map((p,i)=>p.distanceTo(b[i]))):0;
type Steps=Record<typeof PARTS[number],number>;
// A thing the world moves from one hand to the other is drawn in the new hand at once: the world's step, not the page's.
const gap=(k:typeof PARTS[number],a:Snap,b:Snap)=>k==='thing'&&a.hand!==b.hand?0:apart(a[k],b[k]);
const between=(a:Snap,b:Snap):Steps=>Object.fromEntries(PARTS.map(k=>[k,gap(k,a,b)])) as Steps;
/** What moves between 0.05 us before and after `t` (s), and the largest such step found anywhere in [from, to]: every
 * part's fastest 10 ms is halved down to 0.1 us, so a jump at a time nobody listed is found too. */
function stepsOf(play:Play,from:number,to:number,edges:number[]){
  const out={thing:0,arm:0,free:0,head:0},where={thing:0,arm:0,free:0,head:0},most={thing:0,arm:0,free:0,head:0},mostAt={thing:0,arm:0,free:0,head:0};
  const take=(t:number,s:Steps)=>{for(const k of PARTS)if(s[k]>out[k]){out[k]=s[k];where[k]=t;}};
  for(const t of edges)take(t,between(play.snap(t-5e-8),play.snap(t+5e-8)));
  let last=play.snap(from),free50:THREE.Vector3[]=[last.freePalm],hand50=0;
  for(let i=1;from+i*.01<=to+1e-9;i++){const t=from+i*.01,now=play.snap(t),d=between(last,now);for(const k of PARTS)if(d[k]>most[k]){most[k]=d[k];mostAt[k]=t;}
    free50.push(now.freePalm);if(free50.length>6)free50.shift();hand50=Math.max(hand50,free50[0].distanceTo(now.freePalm));last=now;}
  for(const k of PARTS){if(most[k]<.012)continue;let a=mostAt[k]-.01,b=mostAt[k],A=play.snap(a),B=play.snap(b);
    while(b-a>1.2e-7){const m=(a+b)/2,M=play.snap(m);if(gap(k,A,M)>=gap(k,M,B)){b=m;B=M;}else{a=m;A=M;}}
    const d=gap(k,A,B);if(d>out[k]){out[k]=d;where[k]=b;}}
  return {step:out,where,most,hand50};
}
const um=(m:number)=>+(m*1e6).toFixed(2),mm=(m:number)=>+(m*1e3).toFixed(2),round=(x:number)=>+x.toFixed(2);
const cases=(things:readonly Thing[]=THINGS)=>RIGS.flatMap(rig=>POSTURES.flatMap(posture=>HANDS.flatMap(hand=>things.map(thing=>({rig,posture,hand,thing})))));
const label=(c:Case)=>[c.rig,c.posture,c.hand,c.thing].join(' ');
const report=(bad:string[])=>assert.equal(bad.length,0,bad.length+' faults: '+bad.slice(0,15).join('; ')+(bad.length>15?'; and '+(bad.length-15)+' more':''));
const ratios=new Map<string,string[]>();
const part=(name:string,list:Case[],run:(c:Case,bad:string[],ratio:string[])=>void)=>{
  if(process.env.HELD_GESTURE_PART&&process.env.HELD_GESTURE_PART!==name)return;
  for(const c of list){if(process.env.HELD_GESTURE_CASE&&!label(c).startsWith(process.env.HELD_GESTURE_CASE))continue;
    test('E309 '+name+': '+label(c),async()=>{await setup();const bad:string[]=[],ratio:string[]=[];run(c,bad,ratio);ratios.set(label(c),ratio);report(bad);});}
};

// ---- the thing against the skin
type Solid={triangles:THREE.Triangle[];box:THREE.Box3};
function solidsOf(object:THREE.Object3D):Solid[]{const solids:Solid[]=[];object.updateMatrixWorld(true);
  object.traverse(o=>{const m=o as THREE.Mesh;if(!m.isMesh||!m.visible||m.userData.shadowProxy)return;
    const triangles:THREE.Triangle[]=[],g=m.geometry,index=g.index,positions=g.getAttribute('position'),n=index?.count??positions.count,box=new THREE.Box3();
    for(let k=0;k+2<n;k+=3){const p=[0,1,2].map(j=>V().fromBufferAttribute(positions as THREE.BufferAttribute,index?index.getX(k+j):k+j).applyMatrix4(m.matrixWorld));for(const q of p)box.expandByPoint(q);triangles.push(new THREE.Triangle(p[0],p[1],p[2]));}
    solids.push({triangles,box});});return solids;}
const RAY=V(1,.371,.293).normalize();
function skinInside(h:THREE.Object3D,object:THREE.Object3D){
  const solids=solidsOf(object),all=new THREE.Box3();for(const s of solids)all.union(s.box);const bones=new Map<string,number>();let count=0;
  h.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!m.isSkinnedMesh||!m.userData.bodyDraw||!m.visible)return;
    const g=m.geometry,index=g.index!,materials=Array.isArray(m.material)?m.material:[m.material],seen=new Set<number>();
    for(const group of g.groups.length?g.groups:[{start:0,count:index.count,materialIndex:0}]){if(!materials[group.materialIndex??0]?.visible)continue;
      for(let i=Math.max(group.start,g.drawRange.start);i<Math.min(group.start+group.count,g.drawRange.start+g.drawRange.count,index.count);i++)seen.add(index.getX(i));}
    const si=g.getAttribute('skinIndex'),sw=g.getAttribute('skinWeight');
    for(const i of seen){const p=m.getVertexPosition(i,V()).applyMatrix4(m.matrixWorld);if(!all.containsPoint(p))continue;
      const ray=new THREE.Ray(p,RAY);
      if(solids.some(s=>{if(!s.box.containsPoint(p))return false;const hits:number[]=[];for(const t of s.triangles){const hit=ray.intersectTriangle(t.a,t.b,t.c,false,V());if(hit){const d=hit.distanceTo(p);if(d>1e-8&&!hits.some(x=>Math.abs(x-d)<1e-8))hits.push(d);}}return hits.length%2===1;})){
        count++;let k=0;for(let j=1;j<4;j++)if(sw.getComponent(i,j)>sw.getComponent(i,k))k=j;const b=m.skeleton.bones[si.getComponent(i,k)].name;bones.set(b,(bones.get(b)??0)+1);}}});
  return {count,bones:Object.fromEntries(bones)};
}

// 1 and 7: level, rigid and clear of the skin through every gesture, and idle, walking and at rest; the wrist is only
// measured (no limit is chosen yet). The second start falls in the idle look-around.
const idle:Act={name:'(none)',make:()=>null as never,partner:false,seconds:1};
part('level and in the hand',cases(),(c,bad)=>{
  for(const act of [idle,...acts(c.hand)])for(const clock of c.thing==='bowl'?[QUIET,GLANCE]:[QUIET]){
    const start=G0,end=start/1e6+act.seconds,seconds=Math.ceil(end+3),gestures=act===idle?[]:[act.make(start)];
    const play=new Play(c,{gestures,partner:act.partner,seconds,clock}),bare=new Play({...c,thing:null},{gestures,partner:act.partner,seconds,clock});
    try{
      let tilt=0,drawn=0,shown=0,worstInside=0,insideAt=0,insideBones={},rigid=0,first:number[]|null=null,thing10=0,palm10=0,last:Snap|null=null;
      const least:Record<string,number>={},peak:Record<string,number>={},peakAt:Record<string,number>={},bareMost:Record<string,number>={},bareLeast:Record<string,number>={};
      for(let i=0;start/1e6-.2+i*.01<=end+2.2;i++){
        const t=start/1e6-.2+i*.01,s=play.snap(t);shown++;
        if(s.drawn){drawn++;tilt=Math.max(tilt,s.tilt);first??=s.rigid;rigid=Math.max(rigid,...s.rigid!.map((x,k)=>Math.abs(x-first![k])));
          const w=play.wrist();for(const k of WRIST){if(!(w[k]<=(peak[k]??-Infinity))){peak[k]=w[k];}if(!(w[k]>=(least[k]??Infinity)))least[k]=w[k];}
          if(w.bend>=peak.bend)peakAt.bend=round(t-start/1e6);
          if(last?.drawn){thing10=Math.max(thing10,apart(last.thing,s.thing));palm10=Math.max(palm10,last.palm.distanceTo(s.palm));}
          if(i%25===0){const {h,picture}=play.parts(),n=skinInside(h,picture!.picture.object);if(n.count>worstInside){worstInside=n.count;insideAt=round(t-start/1e6);insideBones=n.bones;}}
        }
        last=s;
        if(c.thing==='bowl'){bare.snap(t);const w=bare.wrist();for(const k of WRIST){bareMost[k]=Math.max(bareMost[k]??-Infinity,w[k]);bareLeast[k]=Math.min(bareLeast[k]??Infinity,w[k]);}}
      }
      const R=(x:Record<string,number>)=>Object.fromEntries(Object.entries(x).map(([k,v])=>[k,round(v)]));
      note({part:'level',...c,act:act.name,start:clock,drawn,shown,tilt:round(tilt),rigid,inside:worstInside,insideAt,insideBones,thing10:mm(thing10),palm10:mm(palm10),most:R(peak),least:R(least),bendAt:peakAt.bend,emptyMost:R(bareMost),emptyLeast:R(bareLeast)});
      const what=act.name+(clock===GLANCE?' in the look-around':'');
      if(tilt>1)bad.push(what+' tilts '+tilt.toFixed(1)+' degrees');
      if(rigid>1e-6)bad.push(what+' is not rigid in the hand: '+rigid.toExponential(1));
      if(worstInside)bad.push(what+' has '+worstInside+' skin points inside the thing '+JSON.stringify(insideBones));
    }finally{play.dispose();bare.dispose();}
  }
});

// 2: nothing steps: a whole gesture, two in a row, one starting in another's return, and each change without a gesture
type Change={name:string;extra:(t:number,c:Case,act:Act|null)=>Extra;alone?:boolean;both?:boolean};
const walkFrom=(t:number,c:Case)=>c.posture==='seat'?[{at:0,p:P,seat},{at:t,p:P},{at:t+400_000,p:P},{at:t+2_400_000,p:ahead(2.4)}]:[{at:0,p:P},{at:t,p:P},{at:t+2_000_000,p:ahead(2.4)}];
const swapPosture=(t:number,c:Case)=>c.posture==='seat'
  ?{samples:[{at:0,p:P,seat},{at:t+500_000,p:P}],seatMoves:[{kind:'rise',start:t,contact:t+500_000,end:t+800_000}]}
  :{samples:[{at:0,p:P},{at:t+600_000,p:P,seat}],seatMoves:[{kind:'sit',start:t,contact:t+600_000,end:t+1_000_000}]};
const first=(c:Case)=>[{observedAt:0,entries:[]},{observedAt:500_000,entries:[held(c,c.hand)]}];
const CHANGES:Change[]=[
  {name:'walk start',extra:(t,c)=>({samples:walkFrom(t,c)})},
  {name:'walk stop',alone:true,extra:(t,c)=>({samples:[{at:0,p:ahead(-2)},{at:t-1_500_000,p:ahead(-2)},{at:t,p:P}]})},
  {name:'sit or rise',extra:(t,c)=>swapPosture(t,c)},
  {name:'sit or rise at once',extra:(t,c)=>({samples:c.posture==='seat'?[{at:0,p:P,seat},{at:t,p:P}]:[{at:0,p:P},{at:t,p:P,seat}]})},
  {name:'lie down',extra:(t,c)=>({samples:[{at:0,p:P,...(c.posture==='seat'?{seat}:{})},{at:t,p:P,seat:{height:465,lie:true,heading:.7}}]})},
  {name:'the thing leaves',extra:(t,c)=>({held:[...first(c),{observedAt:t,entries:[]}]})},
  {name:'the thing arrives',extra:(t,c)=>({held:[{observedAt:0,entries:[]},{observedAt:t,entries:[held(c,c.hand)]}]})},
  {name:'the thing changes hands',both:true,extra:(t,c)=>({held:[...first(c),{observedAt:t,entries:[held(c,other(c.hand))]}]})},
  {name:'another thing takes its place',extra:(t,c)=>({held:[...first(c),{observedAt:t,entries:[held({thing:c.thing==='bowl'?'tray':'bowl'},c.hand)]}]})},
  {name:'its soup changes',extra:(t,c)=>({held:[...first(c),{observedAt:t,entries:[held(c,c.hand,1)]}]})},
  {name:'a second thing in the other hand',both:true,extra:(t,c)=>({held:[...first(c),{observedAt:t,entries:[held(c,c.hand),{...held(c,other(c.hand)),id:'second'}]}]})},
  {name:'a consume move',extra:(t,c)=>({consumes:[{name:'souls:consume@1',body:native.body,target:'thing',run:'meal',limbs:[resource(c.hand),'souls:voice'],contact:'bite',start:t,ends:[t+800_000,t+2_000_000,t+2_600_000]}]})},
];
// The arm and the thing step no more than the same body's empty-handed arm does there (20 um where it does not). The free
// arm, the head and the rest of the body are exactly main's (strays), so any step of theirs is main's.
const limit=(bad:string[],what:string,r:ReturnType<typeof stepsOf>,c:Case,extra:Extra)=>{
  if(r.step.arm<=2e-5&&r.step.thing<=2e-5)return;
  const bare=new Play({...c,thing:null},{...extra,held:undefined});
  try{for(const k of ['arm','thing'] as const){if(r.step[k]<=2e-5)continue;const t=r.where[k],own=between(bare.snap(t-1.2e-7),bare.snap(t+1.2e-7)).arm;
    if(r.step[k]>Math.max(2e-5,own+1e-5))bad.push(what+' steps the '+k+' '+mm(r.step[k])+' mm (empty-handed '+mm(own)+')');}}finally{bare.dispose();}
};
/** The same body and moments with everything it holds held by its side: main's own drawing, which this change leaves
 * alone. Empty hands are not main's drawing of a holder: when a seated press ends, main blends both arms' stored bases,
 * their shoulders too, only for a body that holds something. */
const aside=(c:Case,extra:Extra):[Case,Extra]=>[{...c,thing:'side'},{...extra,...(extra.held?{held:(extra.held as {observedAt:number;entries:object[]}[]).map(h=>({...h,entries:h.entries.map(e=>({...e,kind:'eden:soup_bowl@bb'}))}))}:{})}];
/** The first bone outside the arms that hold something that is not exactly the side-held body's, or '', and a digest of
 * those bones. Through a whole gesture main matches (checked below). When a seated body walks off, or a gesture is cut off
 * by lying down, sitting, rising or a pick-up, main itself draws them a little differently for a thing in another place in
 * the hand, so there the digest is compared with main's, case by case, in two checkouts. */
function strays(play:Play,c:Case,extra:Extra,times:number[],both:boolean){
  const main=new Play(...aside(c,extra)),digest=createHash('sha1');let stray='';
  try{for(const t of times){const a=play.rest(t),b=main.rest(t),skip=new Set<string>();if(both){play.parts().arm(other(c.hand)).upper.traverse(o=>skip.add(o.name));}
    for(const [name,m] of a)if(!skip.has(name)){digest.update(name+Buffer.from(new Float64Array(m).buffer).toString('hex'));if(!stray&&m.some((v,k)=>v!==b.get(name)![k]))stray=name+' at '+round(t)+' s';}}}finally{main.dispose();}
  return {stray,rest:digest.digest('hex')};
}
const record=(row:object,r:ReturnType<typeof stepsOf>)=>note({...row,step:Object.fromEntries(PARTS.map(k=>[k,um(r.step[k])])),at:Object.fromEntries(PARTS.map(k=>[k,round(r.where[k])])),fastest10:Object.fromEntries(PARTS.map(k=>[k,mm(r.most[k])])),hand50:mm(r.hand50)});
part('no step',cases(),(c,bad)=>{
  const all=acts(c.hand);
  for(const act of all){
    const end=G0/1e6+act.seconds,again=all.filter(a=>a.seconds<2&&!a.partner);
    const run=(what:string,gestures:Gesture[],to:number,edges:number[],partner=act.partner)=>{const x={gestures,partner,seconds:Math.ceil(to+1)},play=new Play(c,x);
      try{const r=stepsOf(play,G0/1e6-.1,to,edges);record({part:'step',...c,act:act.name,change:what},r);limit(bad,act.name+' '+what,r,c,x);}finally{play.dispose();}};
    run('whole',[act.make(G0)],end+2.2,[G0/1e6,end]);
    if(c.thing==='bowl'){
      run('twice in a row',[act.make(G0),act.make(G0+tick(act.seconds*1e6))],end+act.seconds+2.2,[G0/1e6,end,end+act.seconds]);
      for(const next of again)if(['wave','clap','nod'].includes(next.name)||next.name===act.name){const s=G0+tick(act.seconds*1e6)+300_000;run('then '+next.name+' in its return',[act.make(G0),next.make(s)],s/1e6+next.seconds+1,[G0/1e6,end,s/1e6,s/1e6+next.seconds]);}
    }
  }
  for(const change of CHANGES){const x=change.extra(G0,c,null),play=new Play(c,x);
    try{const r=stepsOf(play,G0/1e6-.1,4.6,[G0/1e6,G0/1e6+.4,G0/1e6+.5,G0/1e6+.6]),{stray,rest}=strays(play,c,x,[1.95,2.05,2.2,2.5,3],!!change.both);record({part:'step',...c,act:'(none)',change:change.name,stray,rest},r);limit(bad,change.name,r,c,x);}finally{play.dispose();}}
});

// 2 and 6: a gesture cut off partway, at a quarter, half and three quarters of it, by everything; played and sought
part('cut off partway',cases(['bowl']),(c,bad)=>{
  const all=acts(c.hand),next=(name:string)=>all.find(a=>a.name===name)!;
  for(const act of all)for(const share of [.25,.5,.75]){
    const T=G0+Math.max(50_000,tick(act.seconds*share*1e6)),t=T/1e6,whole=act.make(G0),cut={...whole,end:T};
    const list:[string,Extra][]=[['its run ends',{gestures:[cut]}],...['wave','clap','nod','bow','point (holding hand)','point (free hand)','press (holding hand)','high_five'].filter(next).map(name=>['another gesture: '+name,{gestures:[cut,next(name).make(T)],partner:next(name).partner}] as [string,Extra]),
      ...CHANGES.filter(x=>!x.alone).flatMap(change=>[['stopped by '+change.name,{gestures:[cut],...change.extra(T,c,act)}],['during it, '+change.name,{gestures:[whole],...change.extra(T,c,act)}]] as [string,Extra][])];
    for(const [what,extra] of list){
      const made={...extra,partner:extra.partner||act.partner,seconds:Math.ceil(t+2)},play=new Play(c,made);
      try{
        const r=stepsOf(play,t-.05,t+.75,[t,t+.4]);
        let sought=0;for(const s of [t+.013,t+.21]){const cold=new Play(c,made);try{play.snap(s-.2);const a=play.snap(s),b=cold.snap(s);for(const k of PARTS)sought=Math.max(sought,a[k].length===b[k].length?apart(a[k],b[k]):Infinity);}finally{cold.dispose();}}
        const {stray,rest}=strays(play,c,made,[t+.02,t+.2,t+.5],CHANGES.some(x=>x.both&&what.endsWith(x.name)));
        record({part:'cut',...c,act:act.name,share,change:what,seek:um(sought),stray,rest},r);
        limit(bad,act.name+' at '+share+' '+what,r,c,made);if(sought>2e-5)bad.push(act.name+' at '+share+' '+what+': a seek is '+mm(sought)+' mm away');
      }finally{play.dispose();}
    }
  }
});

// 3: arriving, leaving and changing hands, with no gesture and 0.2 s into one: level at every 10 ms of the 0.4 s ease,
// and no picture in a hand the thing has left. With no gesture the trace has, every 10 ms: ms, tilt, how far the thing, the
// wrist and the palm moved from the shoulder in the last 10 ms (mm; -1: no thing in this hand then), and the wrist's angles.
part('arriving, leaving and changing hands',cases(),(c,bad)=>{
  const hands:[string,object[],Hand|null][]=[['pick-up',[{observedAt:0,entries:[]},{observedAt:G0,entries:[held(c,c.hand)]}],c.hand],['put-down',[...first(c),{observedAt:G0,entries:[]}],null],['hand change',[...first(c),{observedAt:G0,entries:[held(c,other(c.hand))]}],other(c.hand)]];
  for(const [what,entries,hand] of hands)for(const act of [null,...acts(c.hand).filter(a=>!a.partner&&a.make(0).press===undefined)]){
    const x={held:entries,gestures:act?[act.make(G0-200_000)]:[],seconds:5},play=new Play(c,x);
    try{
      let tilt=0;const tilts:number[]=[],trace:number[][]=[],before=play.snap(G0/1e6-5e-8),r=stepsOf(play,G0/1e6-.05,G0/1e6+.5,[G0/1e6,G0/1e6+.4]);
      for(let i=0;i<=40;i++){const s=play.snap(G0/1e6+i*.01);if(!s.drawn!==!hand){bad.push(what+' '+(act?.name??'alone')+': '+(hand?'nothing':'a picture')+' drawn '+i*10+' ms after');break;}
        if(!act){const own=what==='hand change'?other(c.hand):c.hand,now=G0/1e6+i*.01,p=play.snap(now-.01,own),o=play.snap(now,own),w=play.wrist(own);
          trace.push([i*10,round(o.tilt),o.drawn&&p.drawn&&o.hand===p.hand?mm(o.thing[0].distanceTo(p.thing[0])):-1,mm(o.arm[1].distanceTo(p.arm[1])),mm(o.palm.distanceTo(p.palm)),...WRIST.map(k=>round(w[k]))]);}
        if(hand){if(play.parts().picture!.hand!==hand)bad.push(what+': in the wrong hand');tilt=Math.max(tilt,s.tilt);if(i%5===0)tilts.push(round(s.tilt));}}
      record({part:'hands',...c,act:act?.name??'(none)',change:what,drawnBefore:before.drawn,tilt:round(tilt),tilts,...(act?{}:{trace})},r);
      if(tilt>1)bad.push(what+' '+(act?.name??'alone')+' tilts '+tilt.toFixed(1)+' degrees');limit(bad,what+' '+(act?.name??'alone'),r,c,x);
    }finally{play.dispose();}
  }
});

// 4 and 5: no accepted gesture goes invisible. Every bone outside the holding arm is main's, exactly, and the head turns
// as far as it does empty-handed.
// Where the empty-handed gesture takes the holding arm's palm 0.15 m or more from where the idle body holds it, the palm
// with the thing is, at the gesture's furthest, within a fifth of that travel of where main puts the hand of the same body
// holding a thing by its side (main draws sit-ups and stargaze differently with a thing than without one): so an arm that
// stops making its gesture fails, whatever the other bones do. The ruling's own measure, a palm that goes 0.8 as far from
// its carry, is its own test below.
part('every gesture stays visible',cases(),(c,bad,ratio)=>{
  for(const act of acts(c.hand)){
    const end=G0/1e6+act.seconds,x={gestures:[act.make(G0)],partner:act.partner,seconds:Math.ceil(end+3)};
    const gesture=new Play(c,x),still=new Play(c,{seconds:x.seconds}),empty=new Play({...c,thing:null},x),rest=new Play({...c,thing:null},{seconds:x.seconds}),main=new Play(...aside(c,x));
    try{
      const travel={held:0,empty:0,freeHeld:0,freeEmpty:0},peaks={pitch:[0,0],yaw:[0,0]};let furthest=G0/1e6,peak=G0/1e6,out=0,changed='',hidden=0,n=0,emptyOff=0,emptyBone='';const path:number[][]=[];const digest=createHash('sha1');
      for(let i=0;G0/1e6+i*.02<=end+1e-9;i++){const t=G0/1e6+i*.02,a=gesture.snap(t),b=still.snap(t),d=empty.snap(t),e=rest.snap(t);n++;if(!a.drawn)hidden++;
        travel.held=Math.max(travel.held,a.palm.distanceTo(b.palm));const went=d.palm.distanceTo(e.palm);if(went>travel.empty){travel.empty=went;furthest=t;}
        const all=went+d.freePalm.distanceTo(e.freePalm)+apart(d.head,e.head);if(all>out){out=all;peak=t;}
        travel.freeHeld=Math.max(travel.freeHeld,a.freePalm.distanceTo(b.freePalm));travel.freeEmpty=Math.max(travel.freeEmpty,d.freePalm.distanceTo(e.freePalm));
        for(const k of ['pitch','yaw'] as const){peaks[k][0]=Math.max(peaks[k][0],Math.abs(a[k]-b[k]));peaks[k][1]=Math.max(peaks[k][1],Math.abs(d[k]-e[k]));}}
      for(let i=0;G0/1e6-.1+i*.05<=end+2.2;i++){const t=G0/1e6-.1+i*.05,a=gesture.rest(t),b=main.rest(t),e=empty.rest(t);path.push(gesture.snap(t).palm.toArray().map(x=>mm(x)));
        for(const [name,m] of a){const off=Math.max(...m.map((v,k)=>Math.abs(v-e.get(name)![k])));if(off>emptyOff){emptyOff=off;emptyBone=name+' at '+round(t-G0/1e6)+' s';}digest.update(name+Buffer.from(new Float64Array(m).buffer).toString('hex'));if(!changed&&m.some((v,k)=>v!==b.get(name)![k]))changed=name+' at '+round(t-G0/1e6)+' s';}}
      const off=gesture.snap(furthest).palm.distanceTo(main.snap(furthest).palm);
      note({part:'visible',...c,act:act.name,travel:Object.fromEntries(Object.entries(travel).map(([k,v])=>[k,mm(v)])),off:mm(off),furthest:round(furthest-G0/1e6),peak:round(peak-G0/1e6),head:peaks,hidden:hidden/n,changed,emptyOff:um(emptyOff),emptyBone,path,rest:digest.digest('hex')});
      if(travel.empty>=.15&&travel.held<.8*travel.empty)ratio.push(act.name+': the palm goes '+mm(travel.held)+' of '+mm(travel.empty)+' mm');
      if(travel.empty>=.15&&off>.2*travel.empty)bad.push(act.name+': at its furthest the palm is '+mm(off)+' mm from where main puts it ('+mm(travel.empty)+' mm out)');
      if(changed)bad.push(act.name+' changes '+changed);
      for(const k of ['pitch','yaw'] as const)if(peaks[k][0]!==peaks[k][1])bad.push(act.name+' turns the head '+k+' '+round(peaks[k][0])+' of '+round(peaks[k][1])+' degrees');
    }finally{gesture.dispose();still.dispose();empty.dispose();rest.dispose();main.dispose();}
  }
});

if(!process.env.HELD_GESTURE_PART||process.env.HELD_GESTURE_PART==='every gesture stays visible')for(const c of cases()){if(process.env.HELD_GESTURE_CASE&&!label(c).startsWith(process.env.HELD_GESTURE_CASE))continue;
  test('E309 the palm goes 0.8 of its empty-handed travel from its carry: '+label(c),()=>report(ratios.get(label(c))!));}

// 6: a whole gesture sought cold draws what playing draws
part('a seek draws what playing draws',cases(['bowl']),(c,bad)=>{
  for(const act of acts(c.hand)){
    const x={gestures:[act.make(G0)],partner:act.partner,seconds:Math.ceil(G0/1e6+act.seconds+3)},play=new Play(c,x);let worst=0,when=0;
    try{const times=[.05,.2,.5].map(s=>G0/1e6+s*act.seconds).concat([.013,.2,.6].map(s=>G0/1e6+act.seconds+s)),next=new Map(times.map(t=>[t,0] as const));
      const played=new Map<number,Snap>();for(let t=G0/1e6-.1;t<=times[5]+.01;t+=.01){for(const s of next.keys())if(s<=t&&!played.has(s))played.set(s,play.snap(s));play.snap(t);}
      for(const t of times){const cold=new Play(c,x);try{const a=played.get(t)!,b=cold.snap(t);for(const k of PARTS){const d=a[k].length===b[k].length?apart(a[k],b[k]):Infinity;if(d>worst){worst=d;when=t;}}}finally{cold.dispose();}}
      note({part:'seek',...c,act:act.name,worst:um(worst),at:round(when-G0/1e6)});
      if(worst>2e-5)bad.push(act.name+' is '+mm(worst)+' mm off at '+round(when-G0/1e6)+' s');
    }finally{play.dispose();}
  }
});

// 7: the wrist angles on poses anyone can work out: the arm as bound is 0 in all five; then the one joint turned by a known
// angle about a known line reads that angle and leaves the others at 0.
test('E309 the wrist angles are right on poses worked out by hand',async()=>{
  await setup();
  for(const rig of RIGS)for(const hand of HANDS){
    const play=new Play({rig,posture:'stand',hand,thing:null});
    try{
      play.show(3);const {h,arm}=play.parts(),a=arm(hand);let skinned:THREE.SkinnedMesh|undefined;
      h.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!skinned&&m.isSkinnedMesh&&[a.upper,a.lower,a.hand].every(b=>m.skeleton.bones.includes(b as THREE.Bone)))skinned=m;});
      const sk=skinned!.skeleton,bind=(b:THREE.Object3D)=>sk.boneInverses[sk.bones.indexOf(b as THREE.Bone)].clone().invert();
      const asBound=()=>{for(const b of [a.lower,a.hand])new THREE.Matrix4().copy(bind(b.parent!)).invert().multiply(bind(b)).decompose(V(),b.quaternion,V());a.upper.updateMatrixWorld(true);};
      const turn=(b:THREE.Object3D,axis:THREE.Vector3,degrees:number)=>{const up=b.parent!.getWorldQuaternion(new THREE.Quaternion()),q=b.getWorldQuaternion(new THREE.Quaternion());
        b.quaternion.copy(up.invert().multiply(new THREE.Quaternion().setFromAxisAngle(axis,degrees/DEG)).multiply(q));b.updateMatrixWorld(true);};
      const check=(what:string,want:Partial<Wrist>,about=.6)=>{const w=play.wrist(hand);note({part:'angles',rig,hand,what,...w});
        for(const k of WRIST)assert.ok(Math.abs(w[k]-(want[k]??0))<about,[rig,hand,what,k,w[k].toFixed(2),'not',want[k]??0].join(' '));};
      const axes=()=>{const f=at(a.hand).sub(at(a.lower)).normalize(),F=at(a.fingers[5]).sub(at(a.hand)).normalize(),A=at(a.fingers[13]).sub(at(a.fingers[1]));A.addScaledVector(F,-A.dot(F)).normalize();return {f,F,A,N:V().crossVectors(F,A).multiplyScalar(a.side>0?-1:1)};};
      asBound();check('as bound',{});
      const about=(axis:THREE.Vector3)=>axis.clone().normalize();
      asBound();turn(a.hand,axes().f,30);check('the hand turned 30 about the forearm',{twist:30});
      asBound();turn(a.lower,axes().f,50);check('the forearm turned 50 about itself, the hand with it',{forearm:50});
      // bent 40 about the line across the palm, the way that takes the fingers away from the palm's side: to its back
      asBound();{const {F,A,N}=axes(),way=Math.sign(V().crossVectors(about(A),F).dot(N));turn(a.hand,about(A),-40*way);const w=play.wrist(hand);note({part:'angles',rig,hand,what:'bent 40 to its back',...w});
        assert.ok(Math.abs(w.extension-40)<3,rig+' '+hand+' extension '+w.extension);assert.ok(Math.abs(w.bend-40)<3,rig+' '+hand+' bend '+w.bend);}
      // bent 20 about the palm's own line, the way that takes the fingers toward the little finger
      asBound();{const {F,A,N}=axes(),way=Math.sign(V().crossVectors(about(N),F).dot(A));turn(a.hand,about(N),20*way);const w=play.wrist(hand);note({part:'angles',rig,hand,what:'bent 20 to the little finger',...w});
        assert.ok(Math.abs(w.ulnar-20)<3,rig+' '+hand+' ulnar '+w.ulnar);assert.ok(Math.abs(w.bend-20)<3,rig+' '+hand+' bend '+w.bend);}
    }finally{play.dispose();}
  }
});

// 7: the carry itself, with no gesture: the numbers beside the stills (only measured), and the skin inside the thing
part('the plain carry',cases(),(c,bad)=>{
  const list:[string,Extra,number][]=[[c.posture==='seat'?'seated':'standing',{},4],...(c.posture==='seat'?[]:[['walking',{samples:[{at:0,p:P},{at:2e6,p:P},{at:6e6,p:ahead(4.8)}]},3.6]] as [string,Extra,number][])];
  for(const [what,extra,t] of list){const play=new Play(c,extra);
    try{const s=play.snap(t),w=play.wrist(),{h,picture}=play.parts(),n=skinInside(h,picture!.picture.object);
      note({part:'plain',...c,act:what,tilt:round(s.tilt),...Object.fromEntries(WRIST.map(k=>[k,round(w[k])])),inside:n.count,insideBones:n.bones});
      if(s.tilt>1)bad.push(what+' tilts '+round(s.tilt)+' degrees');if(n.count)bad.push(what+' has '+n.count+' skin points inside the thing');
    }finally{play.dispose();}}
});

// the sip is parked (#5607): a recorded consume move of the held thing, by the hand that holds it, draws nothing. Not one
// bone moves, not the thing either, idle, in the look-around and whole, cut or early; the take records exactly that move.
part('a consume move draws nothing',cases(),(c,bad)=>{
  const move=(start:number,extra:object={})=>({name:'souls:consume@1',body:native.body,target:'thing',run:'meal'+start,limbs:[resource(c.hand),'souls:voice'],contact:'bite',start,ends:[start+800_000,start+2_000_000,start+2_600_000],...extra});
  const runs:[string,object[]][]=[['whole',[move(2_000_000),move(8_900_000)]],['cut',[move(2_000_000,{ended:{at:3_000_000,how:'interrupted'}}),move(8_600_000,{ended:{at:9_700_000,how:'claim-taken'}})]],['early',[move(2_000_000),move(3_000_000),move(9_200_000)]],
    ['an old recording, without its hand or point',[move(2_000_000,{limbs:undefined,contact:undefined}),move(8_900_000,{limbs:undefined,contact:undefined})]]];
  const plain=new Play(c,{seconds:14,clock:80});
  try{for(const [what,consumes] of runs){
    const clean=JSON.parse(JSON.stringify(consumes)) as object[],play=new Play(c,{seconds:14,consumes:clean,clock:80});const digest=createHash('sha1');
    try{
      const recorded=(play.people as unknown as {take:Take}).take.changes.filter(x=>x[2]==='consumeMove').map(x=>JSON.parse(JSON.stringify(x[3])));
      if(JSON.stringify(recorded)!==JSON.stringify(clean))bad.push(what+': the take records '+JSON.stringify(recorded[0]).slice(0,200));
      for(const [from,to] of [[1.9,5],[8.5,13.5]])for(let i=0;from+i*.05<=to;i++){const t=from+i*.05,bones=(p:Play)=>{const {h,picture}=p.show(t),out:number[][]=[];h.traverse(o=>{if((o as THREE.Bone).isBone)out.push(o.matrixWorld.elements.slice());});out.push(picture!.picture.object.matrixWorld.elements.slice());return out;};
        const a=bones(play),b=bones(plain);if(a.some((m,k)=>m.some((x,j)=>x!==b[k][j]))){bad.push(what+' moves the body at '+round(t)+' s');break;}
        for(const [name,m] of play.rest(t))digest.update(name+Buffer.from(new Float64Array(m).buffer).toString('hex'));}
      note({part:'consume',...c,act:what,rest:digest.digest('hex'),take:createHash('sha1').update(JSON.stringify(recorded)).digest('hex')});
    }finally{play.dispose();}
  }}finally{plain.dispose();}
});

test.after(()=>{setHeldKinds(null);setHumanGround(null);layer?.dispose();});
