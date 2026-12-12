// #6672: a light a Soul switches on gets its pool on the night map, and loses it when switched off. #6678: a light standing
// on an upper storey paints its pool on its storey's layer, from its floor up, so the storeys below keep their own.
import test from 'node:test';import assert from 'node:assert/strict';import * as THREE from 'three';import {GodWorldLiving} from './world-env.ts';

type E={id:string;def:string;state?:Record<string,unknown>;in:{parent:string};p:[number,number,number]};
function world(entities:E[],floors:THREE.Object3D[]=[]){
 const map=new Map(entities.map(e=>[e.id,e])),defs:Record<string,unknown>={lamp:{tags:['lighting'],components:{light:{color:'#ffd99a',range:3,on:true}}},desk:{tags:[],components:{}}};
 const model={entities:map,state:{},constants:{extent:200},ground:()=>({extent:[-100,-100,100,100]}),resolvedDef:(ref:string)=>defs[ref],
  worldPose:(e:E)=>{let x=0,y=0,z=0;for(let c:E|undefined=e;c;c=map.get(c.in.parent)){x+=c.p[0];y+=c.p[1];z+=c.p[2];}return{x,y,z,yaw:0,s:1};}};
 const layer={active:true,seq:0,group:new THREE.Group(),model,groundAt:()=>0};for(const f of floors)layer.group.add(f);layer.group.updateMatrixWorld(true);
 const living=new GodWorldLiving(layer);
 const pools=()=>(living as unknown as {sourcePools:{x:number;z:number;base?:number;layer?:number}[]}).sourcePools;
 const halos=()=>living.group.userData.edenLightSources as unknown[]|undefined;
 let now=1000;const step=()=>{layer.seq++;now+=600;living.update(now,0);};
 return {map,living,pools,halos,step};
}

test('a switched-on light gets a pool where it stands, and switching it off removes it',()=>{
 const desk:E={id:'desk',def:'desk',in:{parent:'world'},p:[4,0,-2]},lamp:E={id:'lamp',def:'lamp',state:{on:false},in:{parent:'desk'},p:[-.4,.75,-.1]};
 const w=world([desk,lamp]);w.step();
 assert.equal(w.living.lights,0,'off: no pool');
 lamp.state={on:true};w.step();
 assert.equal(w.living.lights,1);assert.deepEqual(w.pools().map(s=>[+s.x.toFixed(2),+s.z.toFixed(2)]),[[3.6,-2.1]],'on: one pool at the lamp');
 desk.p=[10,0,5];w.step();
 assert.deepEqual(w.pools().map(s=>[+s.x.toFixed(2),+s.z.toFixed(2)]),[[9.6,4.9]],'set down elsewhere: the pool is where it stands now');
 lamp.state={on:false};w.step();
 assert.equal(w.living.lights,0,'off again: the pool is gone');
 w.living.dispose();
});

test('two lamps stacked on two storeys: each pool lights its own floor, on its own layer; the halo is kept',()=>{
 const ground:E={id:'d0',def:'desk',in:{parent:'world'},p:[0,0,0]},upper:E={id:'d1',def:'desk',in:{parent:'world'},p:[0,3,0]};
 const below:E={id:'l0',def:'lamp',state:{on:true},in:{parent:'d0'},p:[0,.75,0]},above:E={id:'l1',def:'lamp',state:{on:true},in:{parent:'d1'},p:[0,.75,0]};
 const w=world([ground,upper,below,above]);w.step();
 const pools=()=>w.pools().map(s=>({layer:s.layer??0,base:s.base}));
 assert.deepEqual(pools(),[{layer:0,base:0},{layer:1,base:3}],'the ground lamp on the ground layer; the upstairs lamp on a storey layer from its floor (3 m) up');
 assert.deepEqual((w.halos() as number[][]).map(h=>h[1]),[0,3],'both bulbs keep their halo, each on its own storey');
 below.state={on:false};w.step();
 assert.deepEqual(pools(),[{layer:1,base:3}],'switching the ground lamp off leaves only the upstairs pool, which lights nothing under 3 m');
 above.state={on:false};below.state={on:true};w.step();
 assert.deepEqual(pools(),[{layer:0,base:0}],'the upstairs lamp off: no pool upstairs');
 w.living.dispose();
});

test('three stacked storeys keep three layers; side by side on one storey share one',()=>{
 const desks:E[]=[0,3,6].map((y,i)=>({id:'d'+i,def:'desk',in:{parent:'world'},p:[0,y,0]}));desks.push({id:'side',def:'desk',in:{parent:'world'},p:[2,3,0]});
 const lamps:E[]=desks.map(d=>({id:'l'+d.id,def:'lamp',state:{on:true},in:{parent:d.id},p:[0,.75,0]}));
 const w=world([...desks,...lamps]);w.step();
 assert.deepEqual(w.pools().map(s=>[s.layer??0,s.base]),[[0,0],[1,3],[2,6],[1,3]]);
 w.living.dispose();
});

test('a light standing on an upper floor lights from that floor up; one standing high over open ground lights the ground',(t)=>{
 // Exhaust the 3 ms scan budget deterministically: floor discovery is queued, not guaranteed in the first frame.
 let clock=0;t.mock.method(performance,'now',()=>clock+=4);
 // an upstairs floor slab (top at 3 m) under one lamp, and a desk on it (top at 3.75 m) under another; a tall lamp whose
 // light stands 6 m up with nothing under it
 const slab=new THREE.Mesh(new THREE.BoxGeometry(6,.2,6),new THREE.MeshBasicMaterial());slab.position.set(0,2.9,0);
 const desk=new THREE.Mesh(new THREE.BoxGeometry(1,.75,1),new THREE.MeshBasicMaterial());desk.position.set(2,3.375,0);
 const upstairs:E={id:'up',def:'lamp',state:{on:true},in:{parent:'world'},p:[0,3,0]},onDesk:E={id:'desk-lamp',def:'lamp',state:{on:true},in:{parent:'world'},p:[2,3.75,0]};
 const tall:E={id:'tall',def:'lamp',state:{on:true},in:{parent:'world'},p:[20,6,0]};
 const w=world([upstairs,onDesk,tall],[slab,desk]);w.step();
 const probes=()=> (w.living as unknown as {floorProbes:number}).floorProbes;
 assert.equal(probes(),0,'the exhausted scan budget defers floor probes');
 assert.deepEqual(w.pools().map(s=>s.base),[0,0,0],'unprobed lights initially use the ground fallback');
 // Each subsequent frame gets one probe even when its budget expires; all three must finish within three frames.
 for(let frame=1;frame<=3;frame++){w.step();assert.equal(probes(),frame,'one queued floor is probed per frame');}
 assert.deepEqual(w.pools().map(s=>[s.x,s.layer??0,+(s.base??0).toFixed(2)]),[[0,1,3],[2,1,3],[20,0,0]],'upstairs pools start at the floor, the desk lamp\'s too; the lamp over open ground lights the ground');
 assert.equal(w.halos()?.length,3);
 w.living.dispose();
});

test('#7613: many lights standing high over heavy ground are probed for their floor a few a frame, never all in one frame, and still land on their floor',()=>{
 // 50 lamps 3 m up on a slab, over a ground of 180,000 triangles that every probe tests (as Eden's terrain did): the scan
 // probed every lamp's floor at once, and again every 10 s, and the page stood still about a second each time
 const ground=new THREE.Mesh(new THREE.PlaneGeometry(200,200,300,300).rotateX(-Math.PI/2),new THREE.MeshBasicMaterial());
 const slab=new THREE.Mesh(new THREE.BoxGeometry(60,.2,60),new THREE.MeshBasicMaterial());slab.position.set(0,2.9,0);
 let casts=0;const cast=ground.raycast.bind(ground);ground.raycast=(r,out)=>{casts++;cast(r,out);};
 const lamps:E[]=Array.from({length:50},(_,i)=>({id:'l'+i,def:'lamp',state:{on:true},in:{parent:'world'},p:[(i%10)*5-22,3,Math.floor(i/10)*5-10]}));
 const w=world(lamps,[ground,slab]);
 const upstairs=()=>w.pools().filter(s=>s.layer===1&&+(s.base??0).toFixed(2)===3).length;
 w.step();
 assert.ok(casts<50,`the first scan probed ${casts} of 50 floors in one frame`);
 for(let i=0;i<200&&upstairs()<50;i++)w.step();
 assert.equal(upstairs(),50,'each lamp lights from its floor up, once its floor is probed');
 // the 10 s refresh probes them all again, a few a frame, and keeps every pool where it is meanwhile
 let most=0,now=0;const living=w.living as unknown as {update(n:number,d:number):void};
 now=1e6;for(let i=0;i<200;i++){const c=casts;living.update(now+=(i===0?10_001:16),0);most=Math.max(most,casts-c);assert.equal(upstairs(),50);}
 assert.ok(most<50,`the refresh probed at most ${most} floors in one frame`);
 assert.ok((w.living as unknown as {floorProbes:number}).floorProbes>=100,'and it did probe them all again');
 w.living.dispose();
});
