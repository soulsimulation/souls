import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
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
import {headAxesOf,mouthOf} from '../../../../mars/viewer/app/engine-view/held-hold.ts';
import type {HeldPicture} from '../../../../mars/viewer/app/engine-view/held-projection.ts';
import type {Arm} from '../../../../mars/viewer/app/engine-view/rig.ts';
import type {Take} from '../../../../mars/viewer/engine/take/types.ts';
import {chunkOf} from './takes.ts';
import {CreatorKinds,setHeldKinds} from './creator-kinds.ts';
import '../gen-mesh/kit.mesh.ts';

// E309 (#5439): the soup bowl rests on an open, upturned palm, rigid in the hand, and is sipped at the mouth.
// Harness after humans-canonical-grasp.test.ts (rigs woman and casual, standing and seated at 465 mm, both hands).
const Q=2**30,id='holder',nativeHands={body:'native-holder',kindHash:'ab'.repeat(32),resources:[['souls:hand-left',2,7],['souls:hand-right',2,4]] as const};
type Row={p:THREE.Vector3;bone:string};
const skin=(holder:THREE.Object3D)=>{
  holder.updateMatrixWorld(true);const rows:Row[]=[];
  holder.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!m.isSkinnedMesh||!m.userData.bodyDraw||!m.visible)return;
    const g=m.geometry,index=g.index!,materials=Array.isArray(m.material)?m.material:[m.material],seen=new Set<number>();
    for(const group of g.groups.length?g.groups:[{start:0,count:index.count,materialIndex:0}]){
      if(!materials[group.materialIndex??0]?.visible)continue;
      for(let i=Math.max(group.start,g.drawRange.start);i<Math.min(group.start+group.count,g.drawRange.start+g.drawRange.count,index.count);i++)seen.add(index.getX(i));
    }
    const si=g.getAttribute('skinIndex'),sw=g.getAttribute('skinWeight');
    for(const i of seen){const weights=[sw.getX(i),sw.getY(i),sw.getZ(i),sw.getW(i)],bones=[si.getX(i),si.getY(i),si.getZ(i),si.getW(i)];const k=weights.indexOf(Math.max(...weights));rows.push({p:m.getVertexPosition(i,new THREE.Vector3()).applyMatrix4(m.matrixWorld),bone:m.skeleton.bones[bones[k]].name});}
  });assert(rows.length>3000);return rows;
};
const maxStep=(a:Row[],b:Row[])=>{assert.equal(a.length,b.length);let max=0;for(let i=0;i<a.length;i++)max=Math.max(max,a[i].p.distanceTo(b[i].p));return max;};
type Solid={triangles:THREE.Triangle[];box:THREE.Box3};
function solidsOf(object:THREE.Object3D):Solid[]{
  const solids:Solid[]=[];object.updateMatrixWorld(true);
  object.traverse(o=>{const m=o as THREE.Mesh;if(!m.isMesh||!m.visible||m.userData.shadowProxy)return;
    const triangles:THREE.Triangle[]=[],g=m.geometry,index=g.index,positions=g.getAttribute('position'),n=index?.count??positions.count;
    for(let k=0;k+2<n;k+=3){const p=[0,1,2].map(j=>new THREE.Vector3().fromBufferAttribute(positions,index?index.getX(k+j):k+j).applyMatrix4(m.matrixWorld));triangles.push(new THREE.Triangle(p[0],p[1],p[2]));}
    solids.push({triangles,box:new THREE.Box3().setFromObject(m)});
  });return solids;
}
const RAY=new THREE.Vector3(1,.371,.293).normalize();
function depthInside(solids:Solid[],point:THREE.Vector3){
  let worst=0;const ray=new THREE.Ray(point,RAY);
  for(const solid of solids){if(!solid.box.containsPoint(point))continue;
    const hits:number[]=[];let depth=Infinity;
    for(const t of solid.triangles){const hit=ray.intersectTriangle(t.a,t.b,t.c,false,new THREE.Vector3());if(hit){const d=hit.distanceTo(point);if(d>1e-8&&!hits.some(h=>Math.abs(h-d)<1e-8))hits.push(d);}
      const c=t.closestPointToPoint(point,new THREE.Vector3()).distanceTo(point);if(c<depth)depth=c;}
    if(hits.length%2===1)worst=Math.max(worst,depth);
  }return worst;
}
const surface=(solids:Solid[],p:THREE.Vector3)=>{let d=Infinity;for(const s of solids)for(const t of s.triangles)d=Math.min(d,t.closestPointToPoint(p,new THREE.Vector3()).distanceTo(p));return d;};
const bodyTriangles=(holder:THREE.Object3D)=>{const out:{t:THREE.Triangle;bone:string}[]=[];holder.updateMatrixWorld(true);holder.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!m.isSkinnedMesh||!m.userData.bodyDraw||!m.visible)return;const g=m.geometry,index=g.index!,si=g.getAttribute('skinIndex'),sw=g.getAttribute('skinWeight'),materials=Array.isArray(m.material)?m.material:[m.material];const bone=(i:number)=>{const w=[sw.getX(i),sw.getY(i),sw.getZ(i),sw.getW(i)],b=[si.getX(i),si.getY(i),si.getZ(i),si.getW(i)];return m.skeleton.bones[b[w.indexOf(Math.max(...w))]].name;};for(const group of g.groups.length?g.groups:[{start:0,count:index.count,materialIndex:0}]){if(!materials[group.materialIndex??0]?.visible)continue;for(let k=Math.max(group.start,g.drawRange.start);k+2<Math.min(group.start+group.count,g.drawRange.start+g.drawRange.count,index.count);k+=3){const ids=[0,1,2].map(n=>index.getX(k+n)),p=ids.map(i=>m.getVertexPosition(i,new THREE.Vector3()).applyMatrix4(m.matrixWorld));out.push({t:new THREE.Triangle(p[0],p[1],p[2]),bone:bone(ids[0])});}}});return out;};
function crossings(body:{t:THREE.Triangle;bone:string}[],solids:Solid[]){
  const bounds=solids.flatMap(s=>s.triangles.map(t=>({t,box:new THREE.Box3().setFromPoints([t.a,t.b,t.c])})));const all=new THREE.Box3();for(const b of bounds)all.union(b.box);const per:{bone:string;centre:number[]}[]=[];
  const crosses=(a:THREE.Triangle,b:THREE.Triangle)=>{const normal=b.getNormal(new THREE.Vector3());for(const [p,q]of [[a.a,a.b],[a.b,a.c],[a.c,a.a]]){const da=p.clone().sub(b.a).dot(normal),db=q.clone().sub(b.a).dot(normal);if(da*db>=-1e-14)continue;const direction=q.clone().sub(p),length=direction.length(),hit=new THREE.Ray(p,direction.divideScalar(length)).intersectTriangle(b.a,b.b,b.c,false,new THREE.Vector3());if(hit&&hit.distanceTo(p)<length-1e-7&&hit.distanceTo(p)>1e-7)return true;}return false;};
  for(const {t,bone} of body){const box=new THREE.Box3().setFromPoints([t.a,t.b,t.c]);if(!box.intersectsBox(all))continue;if(bounds.some(b=>box.intersectsBox(b.box)&&(crosses(t,b.t)||crosses(b.t,t))))per.push({bone,centre:t.getMidpoint(new THREE.Vector3()).toArray()});}return per;
}
// How the wrist is bent, in degrees from the rig's own bind pose, and how far the hand and the forearm are turned about
// the forearm. f is elbow to wrist; F, A, N are held-hold.ts's hand frame. Extension (the hand bent to its back) and
// ulnar deviation (to the little finger) are positive. F, A, N are fixed in the wrist bone (its bind pose), so the
// fingers' own motion is never read as the wrist's.
type Wrist={extension:number;ulnar:number;bend:number;twist:number;forearm:number};
const DEG=180/Math.PI,twistAbout=(q:THREE.Quaternion,axis:THREE.Vector3)=>{let a=2*Math.atan2(q.x*axis.x+q.y*axis.y+q.z*axis.z,q.w);if(a>Math.PI)a-=2*Math.PI;if(a<-Math.PI)a+=2*Math.PI;return a*DEG;};
function wristOf(arm:Arm,holder:THREE.Object3D):Wrist{
  let skinned:THREE.SkinnedMesh|undefined;holder.updateMatrixWorld(true);
  holder.traverse(o=>{const m=o as THREE.SkinnedMesh;if(!skinned&&m.isSkinnedMesh&&[arm.upper,arm.lower,arm.hand,arm.fingers[1],arm.fingers[5],arm.fingers[13]].every(b=>m.skeleton.bones.includes(b as THREE.Bone)))skinned=m;});
  assert(skinned,'a skin that binds the whole arm');const sk=skinned.skeleton;
  const bind=(b:THREE.Object3D)=>sk.boneInverses[sk.bones.indexOf(b as THREE.Bone)].clone().invert();
  const at=(m:THREE.Matrix4)=>new THREE.Vector3().setFromMatrixPosition(m),turnOf=(m:THREE.Matrix4)=>new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().extractRotation(m));
  const bent=(f:THREE.Vector3,F:THREE.Vector3,A:THREE.Vector3,N:THREE.Vector3)=>({extension:Math.atan2(f.dot(N),f.dot(F))*DEG,ulnar:-Math.asin(Math.max(-1,Math.min(1,f.dot(A))))*DEG});
  const hand=at(bind(arm.hand)),F=at(bind(arm.fingers[5])).sub(hand).normalize(),A=at(bind(arm.fingers[13])).sub(at(bind(arm.fingers[1])));
  A.addScaledVector(F,-A.dot(F)).normalize();const N=new THREE.Vector3().crossVectors(F,A).multiplyScalar(arm.side>0?-1:1);
  const f0=hand.clone().sub(at(bind(arm.lower)));assert(f0.length()>1e-6);f0.normalize();const rest=bent(f0,F,A,N);
  const was=turnOf(bind(arm.hand)).invert(),q=turnOf(arm.hand.matrixWorld).multiply(was);
  for(const v of [F,A,N])v.applyQuaternion(q);
  const f=at(arm.hand.matrixWorld).sub(at(arm.lower.matrixWorld));assert(f.length()>.1,'forearm '+f.length());f.normalize();
  const now=bent(f,F,A,N),straight=f.clone().applyQuaternion(q.clone().invert()); // the forearm as the hand sees it
  // each bone's turn from its bind pose within its parent bone, about the forearm's own axis
  const turned=(b:THREE.Object3D,parent:THREE.Object3D,axis:THREE.Vector3)=>{
    const rel=(p:THREE.Matrix4,c:THREE.Matrix4)=>turnOf(p).invert().multiply(turnOf(c));
    return twistAbout(rel(bind(parent),bind(b)).invert().multiply(rel(parent.matrixWorld,b.matrixWorld)),axis);};
  const inBone=(b:THREE.Object3D)=>f0.clone().applyQuaternion(turnOf(bind(b)).invert());
  return {extension:now.extension-rest.extension,ulnar:now.ulnar-rest.ulnar,bend:straight.angleTo(f0)*DEG,twist:turned(arm.hand,arm.lower,inBone(arm.hand)),forearm:turned(arm.lower,arm.upper,inBone(arm.lower))};
}
const shown=(w:Wrist)=>JSON.stringify(Object.fromEntries(Object.entries(w).map(([k,v])=>[k,+v.toFixed(1)])));
// A loaded open palm's natural range, in degrees (#5439): the active limits are about 70 extension, 20 radial and 35
// ulnar; a held load sits inside them, a flexed wrist cannot carry one, and near full extension less deviation is left.
// Past 70 of twist the wrist skin wrings (there are no twist bones); the forearm's own turn ends at about 90. The body
// idles while it sips, so every idle moment keeps IDLE_MARGIN to spare. On the way up and down each angle stays between
// the carry's and the full sip's, SLACK either side, so the wrist never flicks past both; they are the same body's at the
// same instant, because the idle turns the body during a raise and a viewer sees one body at one instant.
const NATURAL={extension:[-5,55],ulnar:[-15,25],bend:[0,58],twist:[-70,70],forearm:[-90,90]} as const,IDLE_MARGIN=3,SLACK=5;
const ANGLES=['extension','ulnar','bend','twist','forearm'] as const;
const outside=(at:string,w:Wrist,range:(k:typeof ANGLES[number])=>readonly number[])=>ANGLES.flatMap(k=>{const [lo,hi]=range(k);return w[k]>=lo&&w[k]<=hi?[]:[at+' '+k+' '+w[k].toFixed(1)+' outside '+lo.toFixed(1)+' to '+hi.toFixed(1)];});

const smoothInverse=(s:number)=>{let lo=0,hi=1;for(let i=0;i<60;i++){const m=(lo+hi)/2;if(m*m*(3-2*m)<s)lo=m;else hi=m;}return (lo+hi)/2;};

test('a held bowl rests on an open palm, rigid in the hand, and is sipped at the mouth (E309)',async context=>{
  const dir=fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/',import.meta.url));
  const manifest=JSON.parse(readFileSync(new URL('../../../../tools/assets/manifest.json',import.meta.url),'utf8'));
  const loader=new GLTFLoader(),load=async(file:string)=>{const bytes=await readFile(dir+'/'+file),pin=manifest.files.find((f:{path:string})=>f.path==='mars/viewer/public/modular/environment/'+file);assert(pin);assert.equal(createHash('sha256').update(bytes).digest('hex'),pin.sha256);return loader.parseAsync(bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.byteLength),'');};
  (globalThis as {location?:unknown}).location??=new URL('http://offline.invalid/w/fixture');
  const index=new URL('../gen-mesh/index.ts',import.meta.url).href,hook=registerHooks({load(url,context,next){return url===index?{format:'module',shortCircuit:true,source:"export {meshFor} from './registry.ts';"}:next(url,context);}});
  const {WorldEntityLayer}=await import('../WorldEntityLayer.ts').finally(()=>hook.deregister());
  const layer=new WorldEntityLayer(p=>p),world=new WorldModel({constants:{ground:'land'},seed:'held-hold'});world.library=coreLibrary();(layer as unknown as {model:WorldModel}).model=world;
  const bowl=JSON.parse(readFileSync(new URL('../../../../content/kinds/food/soup_bowl.json',import.meta.url),'utf8')),kinds=new CreatorKinds();const side={...bowl,points:{...bowl.points,grip:{...bowl.points.grip,at_mm:[120,60,0]}}};
  kinds.apply([{id:'entry:side',kind:'souls:kind',parent:null,defines:'eden:soup_bowl@bb',entry:new TextEncoder().encode(JSON.stringify(side))},{id:'entry:bowl',kind:'souls:kind',parent:null,defines:'eden:soup_bowl@aa',entry:new TextEncoder().encode(JSON.stringify(bowl))}],[]);setHeldKinds(kinds);setHumanGround(()=>0);
  try{
    for(const model of ['woman','casual'] as const){
      const wire=CHARACTER_WIRE[model],mesh=await load(wire.mesh);mesh.animations=(await load(wire.clips)).animations;const template=templateFromGltf(model,mesh);
      for(const seated of [false,true])for(const hand of ['left','right'] as const)await context.test(model+' '+(seated?'seat':'stand')+' '+hand,()=>{
        const label=model+' '+(seated?'seat':'stand')+' '+hand,k=hand==='left'?'L':'R';
        const entry={id:'bowl',kind:'eden:soup_bowl@aa',parent:nativeHands.body,slot:hand==='left'?7:4,pos:[0,0,0] as const,rot:[Q,0,0,0] as const,fields:{28:2}};
        const observed=(at:number,soup?:number)=>({observedAt:at,entries:soup===undefined?[]:[{...entry,fields:{28:soup}}]});
        const body=(extra:object)=>({entity:id,soul:'soul',name:'Holder',heading:.7,samples:[{at:0,p:[2000,0,3000] as [number,number,number],...(seated?{seat:{height:465,lie:false,heading:.7}}:{})}],look:{family:'humanoid',model,params:{},nativeBody:nativeHands.body,nativeKindHash:nativeHands.kindHash,nativeResources:nativeHands.resources},...extra});
        const create=(b:object,ticks=60)=>{const p=new TakePeople(chunkOf([b as never],0,{rulesVersion:'held-hold',datetime:null},ticks).take as unknown as Take,{heldPicture:(e,mode)=>layer.heldPicture(e,mode)});p.setTemplates([template]);p.setBodyTemplates(new Map([[model,template]]));return p;};
        const inner=(p:TakePeople)=>{const views=(p as unknown as {humans:HumanViews}).humans,v=(views as unknown as {views:Map<string,{arms:Arm[];spine?:{head?:THREE.Object3D}}>}).views.get(id)!;
          return {h:p.bodyObject(id)!,arm:v.arms.find(a=>a.side===(hand==='left'?1:-1))!,head:v.spine!.head!,picture:(views as unknown as {heldPictures:Map<string,Map<string,{picture:HeldPicture}>>}).heldPictures.get(id)?.get('bowl')?.picture};};
        const physical=(p:TakePeople,what:string)=>{const {h,picture}=inner(p);assert(picture,what+' bowl drawn');const solids=solidsOf(picture.object),rows=skin(h);
          const inside=rows.filter(r=>depthInside(solids,r.p)>0),crossed=crossings(bodyTriangles(h),solids);
          return {solids,rows,inside,crossed,worst:Math.max(0,...inside.map(r=>depthInside(solids,r.p)))*1000,parts:[...new Set([...inside.map(r=>r.bone),...crossed.map(c=>c.bone)])]};};

        // 1 and 2: carrying, against Codex's observations (soup 2, 1, 0, let go, taken again)
        const carry={held:[{at:100000,prop:'plate'},{at:1300000,prop:null},{at:1350000,prop:'plate'}],heldEntries:[observed(0),observed(100000,2),observed(500000,1),observed(800000,0),observed(1300000),observed(1350000,2)]};
        const people=create(body(carry)),empty=create(body({}));
        try{
          for(const t of [.1,.25,.6,.9,1.3,1.4,1.8]){people.show(t,9000+t);empty.show(t,9000+t);const h=people.bodyObject(id)!,base=empty.bodyObject(id)!;
            const chosen=new Set<THREE.Object3D>();h.getObjectByName('UpperArm'+k)!.traverse(o=>chosen.add(o));
            h.traverse(o=>{if((o as THREE.Bone).isBone&&!chosen.has(o))assert.deepEqual(o.matrixWorld.elements,base.getObjectByName(o.name)!.matrixWorld.elements,label+' '+o.name+' unchanged at '+t);});
          }
          const rel:THREE.Matrix4[]=[];
          {people.show(1.8,9001.8);const {h,arm}=inner(people);console.log('wrist',label,'carry',shown(wristOf(arm,h)));}
          for(const t of [.9,1.8]){
            people.show(t,9000+t);const {arm,picture}=inner(people),c=physical(people,label+' carry '+t);
            if(c.inside.length||c.crossed.length)console.log('carry witness',JSON.stringify({label,t,inside:c.inside.length,crossed:c.crossed.length,worst_mm:c.worst,parts:c.parts}));
            assert.equal(c.inside.length,0,label+' '+t+' skin points inside the bowl, worst '+c.worst.toFixed(3)+' mm '+c.parts);
            assert.equal(c.crossed.length,0,label+' '+t+' triangle crossings '+c.parts);
            const touching=c.rows.filter(r=>r.bone.endsWith(k)&&/^(Wrist|Index|Middle|Ring|Pinky|Thumb)/.test(r.bone)&&surface(c.solids,r.p)<.003).length;
            assert.ok(touching>=8,label+' '+t+' hand skin points within 3 mm of the bowl: '+touching);
            const up=new THREE.Vector3(0,1,0).applyQuaternion(picture!.object.getWorldQuaternion(new THREE.Quaternion()));
            assert.ok(up.angleTo(new THREE.Vector3(0,1,0))<Math.PI/180,label+' '+t+' bowl level '+(up.angleTo(new THREE.Vector3(0,1,0))*180/Math.PI).toFixed(3)+' deg');
            rel.push(arm.hand.matrixWorld.clone().invert().multiply(picture!.object.matrixWorld));
            console.log('carry',label,t,'touching',touching);
          }
          {const d=Math.max(...rel[0].elements.map((x,i)=>Math.abs(x-rel[1].elements[i])));assert.ok(d<1e-6,label+' the bowl is rigid in the hand: '+d+' '+JSON.stringify(rel.map(r=>r.elements.map(x=>+x.toFixed(7)))));}
        }finally{people.dispose();empty.dispose();}

        // 3: sipping, from a recorded consume (800, 1200, 600 ms) by this hand of this bowl at its bite point
        const start=2_000_000,resource=hand==='left'?'souls:hand-left':'souls:hand-right';
        const consume={name:'souls:consume@1',body:nativeHands.body,target:'bowl',run:'meal-run',limbs:[resource,'souls:voice'],contact:'bite',start,ends:[start+800_000,start+2_000_000,start+2_600_000]};
        const sipping={heldEntries:[observed(0),observed(100000,2),observed(3_400_000,1)]};
        const sip=create(body({...sipping,consumes:[consume]}));
        try{
          // 4: the elbow and the forearm lift the bowl and the wrist stays in its natural range, raising and lowering;
          // the second sip starts as the idle look-around turns the head furthest
          const unnatural:string[]=[];
          for(const from of [start,8_600_000]){
            const move={...consume,start:from,ends:[from+800_000,from+2_000_000,from+2_600_000]},ticks=from===start?60:300;
            const some=create(body({...sipping,consumes:[move]}),ticks),none=create(body(sipping),ticks),held=create(body({...sipping,consumes:[{...consume,start:1_000_000,ends:[1_800_000,30_000_000,30_600_000]}]}),ticks);
            try{
              const look=(p:TakePeople,t:number)=>{p.show(t,9000+t);const {h,arm}=inner(p);return wristOf(arm,h);};
              [.25,.5,.75,1,.75,.5,.25].forEach((s,i)=>{
                const t=(i<4?from+800_000*smoothInverse(s)+(s===1?200_000:0):from+2_000_000+600_000*smoothInverse(1-s))/1e6,at=label+' sip from '+from/1e6+' s '+(i<4?'up ':'down ')+s;
                const w=look(some,t),c=look(none,t),f=look(held,t);
                console.log('wrist',at,shown(w),'past the carry and the sip by',JSON.stringify(Object.fromEntries(ANGLES.filter(k=>k!=='bend').map(k=>[k,+Math.max(0,Math.min(c[k],f[k])-w[k],w[k]-Math.max(c[k],f[k])).toFixed(1)]))));
                unnatural.push(...outside(at,w,k=>i===3?NATURAL[k]:k==='bend'?[0,Math.max(c.bend,f.bend)+SLACK]:[Math.min(c[k],f[k])-SLACK,Math.max(c[k],f[k])+SLACK]));
              });
            }finally{some.dispose();none.dispose();held.dispose();}
          }
          // the same sip held through the body's idle motion
          const still=create(body({...sipping,consumes:[{...consume,ends:[start+800_000,start+20_800_000,start+21_400_000]}]})),worst:Record<string,number[]>={};
          try{for(let t=2.8;t<22.8;t+=.25){still.show(t,9000+t);const {h,arm}=inner(still),w=wristOf(arm,h);
            for(const k of ANGLES)worst[k]=[Math.min(w[k],worst[k]?.[0]??Infinity),Math.max(w[k],worst[k]?.[1]??-Infinity)];
            unnatural.push(...outside(label+' idle sip '+t,w,k=>k==='bend'?[0,NATURAL.bend[1]-IDLE_MARGIN]:[NATURAL[k][0]+IDLE_MARGIN,NATURAL[k][1]-IDLE_MARGIN]));}
          }finally{still.dispose();}
          console.log('wrist',label,'idle sip, least and most',JSON.stringify(Object.fromEntries(Object.entries(worst).map(([k,v])=>[k,v.map(x=>+x.toFixed(1))]))));
          for(const s of [.25,.5,.75,1]){
            const t=(start+800_000*smoothInverse(s))/1e6+(s===1?.2:0);sip.show(t,9000+t);
            const c=physical(sip,label+' sip '+s);
            if(c.inside.length||c.crossed.length){const w={label,s,inside:c.inside.length,crossed:c.crossed.length,worst_mm:c.worst,parts:c.parts,
              headTriangles:c.crossed.filter(x=>x.bone==='Head').map(x=>inner(sip).head.worldToLocal(new THREE.Vector3(...x.centre)).toArray().map(n=>+n.toFixed(4)))};
              console.log('sip witness',JSON.stringify(w));}
            assert.equal(c.inside.length,0,label+' sip '+s+' skin points inside, worst '+c.worst.toFixed(3)+' mm '+c.parts);
            assert.equal(c.crossed.length,0,label+' sip '+s+' triangle crossings '+c.parts);
            if(s===1){
              const {h,head,picture}=inner(sip),mouth=mouthOf(h,head)!.applyMatrix4(head.matrixWorld),axes=headAxesOf(h,head)!;
              const hF=axes.forward.clone().transformDirection(head.matrixWorld).setY(0).normalize();
              const bite=picture!.object.localToWorld(new THREE.Vector3(-.114,.1,0)),far=picture!.object.localToWorld(new THREE.Vector3(.114,.1,0));
              const gap=bite.distanceTo(mouth)*1000;
              console.log('sip',label,'bite to mouth mm',gap.toFixed(3),'in front mm',(bite.clone().sub(mouth).dot(hF)*1000).toFixed(3));
              assert.ok(gap<=2,label+' bite point '+gap.toFixed(3)+' mm from the mouth');
              assert.ok(bite.clone().sub(mouth).dot(hF)>0,label+' the bite point is outside the head, in front of the mouth');
              assert.ok(bite.y<far.y,label+' near rim down');
            }
          }
          assert.equal(unnatural.length,0,label+' the wrist is unnatural: '+unnatural.slice(0,12).join('; ')+(unnatural.length>12?'; and '+(unnatural.length-12)+' more':''));
        }finally{sip.dispose();}
        const cutAt=start+1_000_000,cut=create(body({...sipping,consumes:[{...consume,ended:{at:cutAt,how:'interrupted'}}]})),plain=create(body(sipping));
        try{
          const at=(s:number)=>{cut.show(s,9000+s);return skin(cut.bodyObject(id)!);};
          const step=maxStep(at(cutAt/1e6-5e-8),at(cutAt/1e6+5e-8));
          assert.ok(step<2e-5,label+' no step at the cut: '+(step*1e6).toFixed(3)+' um');
          const back=(cutAt+300_000)/1e6+1e-6;plain.show(back,9000+back);
          const home=maxStep(at(back),skin(plain.bodyObject(id)!));
          assert.ok(home<1e-6,label+' back in the carry pose 0.3 s after the cut: '+home);
        }finally{cut.dispose();plain.dispose();}

        // 5: a sip from the open palm fades the idle look-around with its own weight and lets it back over GESTURE_FADE;
        // nothing else about idling changes
        if(seated)return;
        const from=8_900_000,ends=[from+800_000,from+2_000_000,from+2_600_000],late={...consume,start:from,ends},glance=300;
        const drawn=(p:TakePeople,t:number)=>{p.show(t,9000+t);const h=p.bodyObject(id)!;h.updateMatrixWorld(true);return h;};
        const turnOf=(p:TakePeople,t:number)=>{const h=drawn(p,t);return h.getWorldQuaternion(new THREE.Quaternion()).invert().multiply(h.getObjectByName('Head')!.getWorldQuaternion(new THREE.Quaternion()));};
        const bare=create(body(sipping),glance),whole=create(body({...sipping,consumes:[late]}),glance),stopAt=from+1_000_000,stopped=create(body({...sipping,consumes:[{...late,ended:{at:stopAt,how:'interrupted'}}]}),glance);
        try{
          const apart=(p:TakePeople,t:number)=>turnOf(p,t).angleTo(turnOf(bare,t))*DEG;
          const most=apart(whole,(from+1_000_000)/1e6);assert.ok(most>10,label+' the sip fades the look-around: '+most.toFixed(2)+' deg');
          const edges:[string,TakePeople,number][]=[['start',whole,from],['at the mouth',whole,ends[0]],['leaving it',whole,ends[1]],['end',whole,ends[2]],['cut',stopped,stopAt],['after the cut',stopped,stopAt+300_000],['back',whole,ends[1]+1_400_000],['back after the cut',stopped,stopAt+1_400_000]];
          for(const [what,p,at] of edges){
            const points=(t:number)=>skin(drawn(p,t)),step=maxStep(points(at/1e6-5e-8),points(at/1e6+5e-8));
            assert.ok(step<2e-5,label+' look-around '+what+': no step, '+(step*1e6).toFixed(3)+' um');
          }
          // eased: one 60 Hz picture after it begins, and one before it is back, the head has hardly left the plain idle's
          for(const [what,p,t] of [['begins',whole,from/1e6+1/60],['ends',whole,ends[1]/1e6+1.4-1/60],['returns after a cut',stopped,stopAt/1e6+1.4-1/60]] as const){
            const off=apart(p,t);assert.ok(off<most*.02,label+' look-around '+what+' gently: '+off.toFixed(3)+' of '+most.toFixed(1)+' deg');}
          let fastest=0;for(const p of [whole,stopped])for(let t=from/1e6-.1,last:THREE.Quaternion|null=null;t<ends[1]/1e6+1.5;t+=1/60){const q=turnOf(p,t).clone();if(last)fastest=Math.max(fastest,q.angleTo(last)*DEG);last=q;}
          console.log('look',label,'faded by',most.toFixed(1),'deg; fastest head turn in one 60 Hz picture',fastest.toFixed(2),'deg');
          // exactly back: fresh takes on both sides, so neither carries another moment's history
          const cutShort={...late,ended:{at:stopAt,how:'interrupted'}};
          for(const [moves,t] of [[[late],from/1e6-.1],[[late],ends[1]/1e6+1.4+1e-6],[[cutShort],stopAt/1e6+1.4+1e-6]] as const){
            const fresh=create(body({...sipping,consumes:moves}),glance),plain=create(body(sipping),glance);
            try{const now=drawn(fresh,t),base=drawn(plain,t);
              now.traverse(o=>{if((o as THREE.Bone).isBone)assert.deepEqual(o.matrixWorld.elements,base.getObjectByName(o.name)!.matrixWorld.elements,label+' '+o.name+' as without a sip at '+t);});
            }finally{fresh.dispose();plain.dispose();}}
          const cold=create(body({...sipping,consumes:[late]}),glance);
          try{const t=from/1e6+.4,seek=skin(drawn(cold,t));drawn(whole,from/1e6);assert.ok(maxStep(seek,skin(drawn(whole,t)))<2e-5,label+' a cold seek draws the same fade');}finally{cold.dispose();}
        }finally{bare.dispose();whole.dispose();stopped.dispose();}
        // not a sip from the open palm: everything but the holding arm is exactly as without a move or a thing
        const offHand={...late,limbs:[hand==='left'?'souls:hand-right':'souls:hand-left','souls:voice']},sideways=[observed(0),{observedAt:100000,entries:[{...entry,kind:'eden:soup_bowl@bb'}]}];
        const others:[string,object][]=[['carried only',{heldEntries:sipping.heldEntries}],['another thing is the target',{...sipping,consumes:[{...late,target:'other'}]}],['the other hand',{...sipping,consumes:[offHand]}],
          ['no contact point',{...sipping,consumes:[{...late,contact:undefined}]}],['a thing held by its side',{heldEntries:sideways,consumes:[late]}]];
        const idle=create(body({}),glance),arm=new Set<string>();drawn(idle,1).getObjectByName('UpperArm'+k)!.traverse(o=>arm.add(o.name));
        try{for(const [what,extra] of others){const p=create(body(extra),glance);
          try{for(const t of [8.9,9.3,9.7,10.3,11.2]){const h=drawn(p,t),base=drawn(idle,t);
            h.traverse(o=>{if((o as THREE.Bone).isBone&&!arm.has(o.name))assert.deepEqual(o.matrixWorld.elements,base.getObjectByName(o.name)!.matrixWorld.elements,label+' '+what+': '+o.name+' as in the plain idle at '+t);});}
          }finally{p.dispose();}}
        }finally{idle.dispose();}
      });
    }
  }finally{setHeldKinds(null);setHumanGround(null);layer.dispose();}
});
