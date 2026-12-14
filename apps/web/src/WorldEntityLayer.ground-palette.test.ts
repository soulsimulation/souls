// #8148 A2: the stream's change of the open ground's palette (a world diff's `state.ground`, world-state.ts) redraws the
// layer's ground in the new colours, with no reload; its undo draws the default ground again.
import test from 'node:test';import assert from 'node:assert/strict';import * as THREE from 'three';import {registerHooks} from 'node:module';
import {WorldModel,coreLibrary} from '@souls/world-compiler';
import {groundBaseFor} from './gen-mesh/ground-palette.ts';
import {WorldState,type LayerLike} from './v2-engine/world-state.ts';

test('a world diff that names a new ground palette redraws the ground in it, and an empty one in the default',async()=>{
 (globalThis as {location?:unknown}).location??=new URL('http://offline.invalid/w/fixture');
 const index=new URL('./gen-mesh/index.ts',import.meta.url).href;
 const hook=registerHooks({load(url,ctx,next){return url===index?{format:'module',shortCircuit:true,source:"export {meshFor} from './registry.ts';"}:next(url,ctx);}});
 const {WorldEntityLayer}=await import('./WorldEntityLayer.ts').finally(()=>hook.deregister());
 const model=new WorldModel({constants:{ground:'land',extent:120},seed:'ground-palette'});model.library=coreLibrary();
 const layer=new WorldEntityLayer(p=>p),inner=layer as unknown as {model:WorldModel;seq:number;rebuildTerrain:()=>void};inner.model=model;layer.active=true;inner.seq=0;
 inner.rebuildTerrain();
 // the colour most of the level ground takes: the palette's base, a little noise aside
 const ground=()=>{const c=new THREE.Color(),seen=new Map<string,number>();for(const m of layer.terrainMeshes()){const a=(m as THREE.Mesh).geometry.getAttribute('color');for(let i=0;i<a.count;i+=7){c.setRGB(a.getX(i),a.getY(i),a.getZ(i));const k=c.getHexString();seen.set(k,(seen.get(k)??0)+1);}}
  return [...seen].sort((a,b)=>b[1]-a[1])[0]?.[0];};
 const near=(hex:string|undefined,want:string)=>{const a=new THREE.Color('#'+hex),b=new THREE.Color(want);return Math.abs(a.r-b.r)+Math.abs(a.g-b.g)+Math.abs(a.b-b.b)<0.15;};
 assert.ok(layer.terrainMeshes().length>0,'the ground is drawn');
 assert.ok(near(ground(),groundBaseFor('grass')),`grass before: ${ground()}`);
 const diff=(seq:number,g:{palette?:string})=>({type:'edge',kind:'world-diff',seq,by:'engine',diff:{upserts:[],removes:[],defs:[],tiles:[],world:{ground:g}}});
 layer.applyEdge([diff(1,{palette:'desert'})]);
 assert.equal((model.state as {ground?:{palette?:string}}).ground?.palette,'desert');
 assert.ok(near(ground(),groundBaseFor('desert')),`desert after the diff: ${ground()}`);
 layer.applyEdge([diff(1,{palette:'desert'}),diff(2,{})]);
 assert.ok(near(ground(),groundBaseFor('grass')),`the default again after the undo: ${ground()}`);
 // #8295: the same layer as a captured desert scene, with a stream whose open ground names no palette (field 103 unset)
 inner.model.state={...model.state,ground:{palette:'desert'}} as typeof model.state;inner.rebuildTerrain();
 const world=new WorldState(),drawn=layer as unknown as LayerLike;
 const says=(palette?:string)=>{world.receive({t:'part',p:{number:1,from:0,to:0,samples:[],removed:[],nodes:[{id:'g.1',kind:'eden:ground@ab',parent:'w.1',tiles:[],...(palette?{groundPalette:palette}:{})}]}} as never);const d=world.next(drawn,0);if(d)layer.applyEdge([d]);};
 says();
 assert.ok(near(ground(),groundBaseFor('desert')),`the captured desert is kept: ${ground()}`);
 says('souls:snow');
 assert.ok(near(ground(),groundBaseFor('snow')),`a creator's snow over it: ${ground()}`);
 says();
 assert.ok(near(ground(),groundBaseFor('desert')),`the captured desert again after its undo: ${ground()}`);
});
