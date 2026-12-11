// #5775: on a new-engine world the engine holds a hovering body's pose at its hover height (the kind's `hover`, B12),
// while this page lifts a floater from its ground point itself, and hangs its label and ring at the pose. Every body
// preset is checked here: from the pose the engine gives it, the page's ground point is the Soul's ground point and the
// drawn body stands on it, at rest, walking and seated.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import * as recorded from '../../../mars/viewer/app/engine-view/recorded-body.ts';
import {FloaterView} from '../../../mars/viewer/app/engine-view/floaters.ts';
import {FLOATER_MODELS} from '../../../mars/viewer/engine/bodies/models.ts';
import {CREATURE_IDS,creatureBody} from '../../../mars/viewer/engine/bodies/creatures.ts';

// The released catalogue's hover per preset (mm), as `v2/tools/import-body/presets.ts` measures it: the 13 Little
// Martian scans and the ghost are rigid and hover; the rigged and the creature presets stand.
const HOVER:Record<string,number>={verdelis:1191,kalama:1245,kweku:1234,mycos:1212,ada:1200,shuijing:1245,nyx:1232,'green-patterns-blue':1221,
 chebel:1216,'colors-lemuet':1210,'crystal-freeman':1240,'dark-blue':1229,'green-brains-out':1235,pip:0,monster:0,ghost:1100,centaur:0,duck:0,snail:0,dog:0};
const ceramic=(model:string)=>({family:'floater',type:'ceramic',model,modelUrl:`/world-assets/littlemartians/characters/${model}.glb`,radius:.35,hoverHeight:1.45});
/** Each preset's old-page record as the catalogue gives it (presets.ts legacyBody(preset, hover)). */
const PRESETS:[string,Record<string,unknown>][]=[
 ...FLOATER_MODELS.map(m=>[m.id,ceramic(m.id)] as [string,Record<string,unknown>]),
 ['pip',{family:'humanoid',type:'humanoid',modelUrl:'/v1/edge/body/assets/pip.glb'}],['monster',{family:'humanoid',type:'humanoid',modelUrl:'/v1/edge/body/assets/monster.glb'}],
 ['ghost',ceramic('ghost')],['centaur',{family:'humanoid',type:'humanoid',modelUrl:'/v1/edge/body/assets/centaur.glb'}],
 ...CREATURE_IDS.map(id=>[id,creatureBody(id) as Record<string,unknown>] as [string,Record<string,unknown>]),
].map(([id,body])=>[id,HOVER[id]?{...body,poseLift:HOVER[id]/1000}:body]);

test('the catalogue has all 20 presets, each with its hover',()=>{
 assert.equal(PRESETS.length,20);
 for(const [id] of PRESETS)assert.ok(id in HOVER,id);
});

const ground=(x:number)=>[x,0.4,-3] as const;   // a ground point off the origin, on raised ground
const phases=[{name:'at rest',activity:'idle',speed:0},{name:'walking',activity:'walk',speed:1.2}];

test('every preset is drawn on its ground point, centred on its ring and label, at rest and walking',()=>{
 const root=new THREE.Group(),never={loadAsync:()=>new Promise(()=>{})};
 const view=new FloaterView(root,{baseUrl:'/world-assets/littlemartians/characters',loader:never as never});
 const off:string[]=[];
 for(const phase of phases)PRESETS.forEach(([id,body],i)=>{
  const g=ground(i*2.5),hover=HOVER[id]/1000;
  // the engine's pose: its support height above the ground point (v2/crates/sim walk/town.rs adds it to every point)
  const entities:Record<string,{p:readonly number[];yaw:number;pitch:number;roll:number;activity:string;speed:number;state:Record<string,unknown>}>={
   [id]:{p:[g[0],g[1]+hover,g[2]],yaw:0,pitch:0,roll:0,activity:phase.activity,speed:phase.speed,state:{}}};
  const groundPoses=(recorded as {groundPoses?:typeof recorded.groundPoses}).groundPoses??((e:typeof entities)=>e);
  const e=groundPoses(entities,{[id]:{body}})[id]!;
  // the ring and the name plate stand on the pose the page draws from (LiveWorld: ring.position, plateAnchor)
  const ring=e.p;
  if(Math.abs(ring[1]-g[1])>0.01||Math.hypot(ring[0]-g[0],ring[2]-g[2])>0.01)off.push(`${id} ${phase.name}: ring ${(ring[1]-g[1]).toFixed(2)} m above its ground point`);
  if(body.family!=='floater')return;   // rigged presets: the person renderer draws the model's feet at the pose
  view.add(id,body as never);
  view.setPose(id,{...e,p:[e.p[0],e.p[1],e.p[2]]},100,0.05);
  const holder=view.object(id)!;holder.updateWorldMatrix(true,true);
  const box=new THREE.Box3().setFromObject(holder),c=box.getCenter(new THREE.Vector3());
  const creature=body.type==='creature';
  // a scan hovers with its centre at hoverHeight over the ground point (the engine's own centre: hover + half its
  // height, import-body.ts RIGID_HOVER), give or take its bob; a creature stands on it
  const want=creature?g[1]:g[1]+(body.hoverHeight as number),got=creature?holder.position.y:c.y;
  if(Math.abs(got-want)>0.15)off.push(`${id} ${phase.name}: drawn ${(got-want).toFixed(2)} m from where it belongs`);
  if(Math.hypot(c.x-g[0],c.z-g[2])>0.45)off.push(`${id} ${phase.name}: drawn ${Math.hypot(c.x-g[0],c.z-g[2]).toFixed(2)} m aside`);
 });
 view.dispose();
 assert.deepEqual(off,[]);
});

test('a seated body keeps its seat: the pose of a body on a slot is not lowered',()=>{
 for(const [id,body] of PRESETS){
  const seat=[1,0.45,2];
  const e=recorded.groundPoses({[id]:{p:seat,activity:'sit',state:{}}},{[id]:{body}})[id]!;
  assert.deepEqual(e.p,seat,id);
 }
});

test('records without a lift, and odd lifts, change nothing',()=>{
 for(const body of [null,{family:'floater',radius:.35,hoverHeight:1.45},{family:'floater',poseLift:-1},{family:'floater',poseLift:'1'},{family:'floater',poseLift:9},{family:'floater',poseLift:Number.NaN}]){
  const e={p:[0,1.2,0],state:{}},out=recorded.groundPoses({a:e},{a:{body}});
  assert.equal(out.a,e);
 }
});

test('#5979: the take\'s inSlot, not the activity\'s name, says the pose is at the seat',()=>{
 const body={family:'floater',poseLift:1.2},at=(activity:string,inSlot:boolean)=>recorded.groundPoses({a:{p:[0,1.4,0],activity,state:{inSlot}}},{a:{body}}).a!.p[1];
 assert.equal(at('sit',true),1.4);                          // in the seat: the pose is the seat's
 assert.ok(Math.abs(at('sit',false)-0.2)<1e-9);            // a sit drawn before contact: the world still holds it at its hover
 assert.equal(at('eat',true),1.4);                          // a seated gesture is still in the seat
});
