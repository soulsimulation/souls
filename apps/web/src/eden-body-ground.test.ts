// #5916: on Eden the page rests feet and lying bodies only on the world's own published ground (publishedGroundSampler,
// what WorldEdenExpansion passes to setHumanGround); with none, the world's height for the body is the only support.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {publishedGroundSampler} from './WorldPublishedGround.ts';
import type {SceneInfo} from './WorldGeometry.ts';
import {HumanViews,setHumanGround,type SampledHuman} from '../../../mars/viewer/app/engine-view/humans.ts';
import {templateFromGltf} from '../../../mars/viewer/app/engine-view/people.ts';

async function template(){
  const loader=new GLTFLoader();
  loader.register(()=>({name:'ground-test-material',loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const root=fileURLToPath(new URL('../../../mars/viewer/public/modular/environment/',import.meta.url));
  const read=async(name:string)=>{const b=await readFile(root+name);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const mesh=await read('animated-casual.mesh.glb'),clips=await read('clips-ual.glb');mesh.animations=clips.animations;
  return templateFromGltf('casual',mesh);
}
/** A published terrain grid rising k per metre along x (or z): what the world itself says the ground is. */
function slope(axis:'x'|'z',k=.1){
  const columns=41,rows=41,origin:[number,number]=[-20,-20];
  const heightMetres=Array.from({length:rows},(_,j)=>Array.from({length:columns},(_,i)=>k*(axis==='x'?origin[0]+i:origin[1]+j)));
  return publishedGroundSampler({scene:null,shore:{metadata:{terrain:{originXZ:origin,spacingMetres:1,columns,rows,heightMetres}}}} as unknown as Pick<SceneInfo,'scene'|'shore'>);
}
const clearance=(points:{p:[number,number,number];part:string}[],ground:(x:number,z:number)=>number|null,keep:(p:[number,number,number],part:string)=>boolean)=>{
  let low=Infinity;for(const {p,part} of points)if(keep(p,part))low=Math.min(low,p[1]-(ground(p[0],p[2])??0));return low;
};
/** The lowest clearance over the ground in each 20 cm along the body (x from the body point). */
const profile=(points:{p:[number,number,number]}[],ground:(x:number,z:number)=>number|null,x0:number)=>{
  const bins=new Map<number,number>();for(const {p} of points){const b=Math.round((p[0]-x0)*5),c=p[1]-(ground(p[0],p[2])??0);bins.set(b,Math.min(bins.get(b)??Infinity,c));}return bins;
};

test('a body lying on a published slope rests along it as on flat ground: nothing sinks, neither end floats',async()=>{
  const views=new HumanViews();views.setTemplates([await template()]);
  try{
    for(const activity of ['lie','nap']){
      const lying=(ground:(x:number,z:number)=>number|null)=>{setHumanGround(ground);
        views.setFrame([{id:'lying',p:[2,ground(2,0)!,0],yaw:0,walk:0,walkDist:0,activity,activityAge:6}],10);views.render(1);
        return profile(views.meshPoints('lying',1),ground,2);};
      const flat=lying(slope('x',0));
      for(const k of [.1,-.1]){
        const on=lying(slope('x',k));
        for(const [b,c] of on){
          assert.ok(c>=-.03,`${activity} on ${k}: ${(b/5).toFixed(1)} m along, ${c.toFixed(3)} m under the published ground`);
          const f=flat.get(b);if(f!==undefined)assert.ok(Math.abs(c-f)<=.03,`${activity} on ${k}: ${(b/5).toFixed(1)} m along rests ${c.toFixed(3)} m over the ground, ${f.toFixed(3)} on flat ground`);
        }
      }
    }
  }finally{views.clear();setHumanGround(null);}
});

test('a standing foot on a published slope sits on that ground',async()=>{
  const views=new HumanViews();views.setTemplates([await template()]);const ground=slope('z');setHumanGround(ground);
  try{
    const at:[number,number,number]=[0,ground(0,0)!,0];
    views.setFrame([{id:'stand',p:at,yaw:0,walk:0,walkDist:0,activity:'idle',activityAge:3}],10);views.render(1);
    const points=views.meshPoints('stand',1);
    for(const side of [-1,1]){
      const foot=clearance(points,ground,(p,part)=>part==='foot'&&Math.sign(p[2]-at[2])===side);
      assert.ok(foot>=-.006&&foot<=.03,`foot ${side}: ${foot.toFixed(3)} m from the published ground`);
    }
  }finally{views.clear();setHumanGround(null);}
});

test('with no published ground nothing is lifted beyond the world height',async()=>{
  const views=new HumanViews();views.setTemplates([await template()]);setHumanGround(()=>null);
  try{
    const top=.5,flat=()=>top;
    views.setFrame([{id:'box',p:[0,top,0],yaw:0,walk:0,walkDist:0,activity:'idle',activityAge:3}],10);views.render(1);
    const feet=clearance(views.meshPoints('box',1),flat,(_p,part)=>part==='foot');
    assert.ok(feet>=-.006&&feet<=.03,`feet ${feet.toFixed(3)} m from the world height`);
    views.setFrame([{id:'box',p:[0,top,0],yaw:0,walk:0,walkDist:0,activity:'lie',activityAge:6}],20);views.render(1);
    const lying=clearance(views.meshPoints('box',1),flat,()=>true);
    assert.ok(lying>=-.03&&lying<=.08,`lying body ${lying.toFixed(3)} m from the world height`);
  }finally{views.clear();setHumanGround(null);}
});
