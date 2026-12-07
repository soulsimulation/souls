// #6672: a light a Soul switches on gets its pool on the night map, and loses it when switched off; a light standing on
// an upper storey (its holder well above the ground) paints no pool on the storeys below it, so they keep their own.
import test from 'node:test';import assert from 'node:assert/strict';import * as THREE from 'three';import {GodWorldLiving} from './world-env.ts';

type E={id:string;def:string;state?:Record<string,unknown>;in:{parent:string};p:[number,number,number]};
function world(entities:E[],floors:THREE.Object3D[]=[]){
 const map=new Map(entities.map(e=>[e.id,e])),defs:Record<string,unknown>={lamp:{tags:['lighting'],components:{light:{color:'#ffd99a',range:3,on:true}}},desk:{tags:[],components:{}}};
 const model={entities:map,state:{},constants:{extent:200},ground:()=>({extent:[-100,-100,100,100]}),resolvedDef:(ref:string)=>defs[ref],
  worldPose:(e:E)=>{let x=0,y=0,z=0;for(let c:E|undefined=e;c;c=map.get(c.in.parent)){x+=c.p[0];y+=c.p[1];z+=c.p[2];}return{x,y,z,yaw:0,s:1};}};
 const layer={active:true,seq:0,group:new THREE.Group(),model,groundAt:()=>0};for(const f of floors)layer.group.add(f);layer.group.updateMatrixWorld(true);
 const living=new GodWorldLiving(layer);
 const pools=()=>(living as unknown as {sourcePools:{x:number;z:number}[]}).sourcePools;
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

test('a light on an upper storey paints no pool over the room below; its halo is kept',()=>{
 const ground:E={id:'d0',def:'desk',in:{parent:'world'},p:[0,0,0]},upper:E={id:'d1',def:'desk',in:{parent:'world'},p:[0,3,0]};
 const below:E={id:'l0',def:'lamp',state:{on:true},in:{parent:'d0'},p:[0,.75,0]},above:E={id:'l1',def:'lamp',state:{on:true},in:{parent:'d1'},p:[0,.75,0]};
 const w=world([ground,upper,below,above]);w.step();
 assert.equal(w.living.lights,1,'only the ground storey lamp paints the map');
 assert.equal(w.halos()?.length,2,'both bulbs keep their halo');
 below.state={on:false};w.step();
 assert.equal(w.living.lights,0,'switching the ground lamp off leaves no pool there');
 w.living.dispose();
});

test('a light standing on an upper floor paints no pool; one standing high over open ground still does',()=>{
 // an upstairs floor slab (top at 3 m) under one lamp; a tall lamp whose light stands 6 m up with nothing under it
 const slab=new THREE.Mesh(new THREE.BoxGeometry(6,.2,6),new THREE.MeshBasicMaterial());slab.position.set(0,2.9,0);
 const upstairs:E={id:'up',def:'lamp',state:{on:true},in:{parent:'world'},p:[0,3,0]},tall:E={id:'tall',def:'lamp',state:{on:true},in:{parent:'world'},p:[20,6,0]};
 const w=world([upstairs,tall],[slab]);w.step();
 assert.deepEqual(w.pools().map(s=>s.x),[20],'only the lamp over open ground paints the map');
 assert.equal(w.halos()?.length,2);
 w.living.dispose();
});
