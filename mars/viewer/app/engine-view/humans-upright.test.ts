// #7742: a body the world holds upright off its seat is drawn upright. A rise played over the world's record (P5d,
// #6951) leans out of the seat at the clip's own pace; a long step off (a boat's, at walking pace) is not drawn bent
// forward at seat height for its whole length.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {CHARACTER_WIRE,CHARACTER_CLIPS} from './character-wire.ts';
import {templateFromGltf} from './people.ts';
import {HumanViews,setHumanGround,type SampledHuman} from './humans.ts';
import {STAND_UP} from './posture-transition.ts';

const rigDir=process.env.HUMAN_RIG_DIR??fileURLToPath(new URL('../../public/modular/environment/',import.meta.url));
async function template(name:'woman'|'casual'){
  const loader=new GLTFLoader(),wire=CHARACTER_WIRE[name];
  const load=async(file:string,sha:string)=>{const b=await readFile(rigDir+'/'+file);assert.equal(createHash('sha256').update(b).digest('hex'),sha);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength) as ArrayBuffer,'');};
  const mesh=await load(wire.mesh,wire.meshSHA256);mesh.animations=(await load(wire.clips,CHARACTER_CLIPS[wire.clips].sha256)).animations;
  return templateFromGltf(name,mesh);
}
/** The drawn lean (degrees from upright of the hips-to-head line) and the hips' height over the body point. */
function drawn(root:THREE.Object3D,floor:number){
  root.updateMatrixWorld(true);
  const hip=root.getObjectByName('Hips')!.getWorldPosition(new THREE.Vector3()),head=root.getObjectByName('Head')!.getWorldPosition(new THREE.Vector3());
  return {lean:Math.acos(Math.min(1,(head.y-hip.y)/hip.distanceTo(head)))*180/Math.PI,hips:hip.y-floor};
}

test('#7742: a long step off a seat is drawn upright once the rise clip has run, not bent at seat height to its landing',async t=>{
  // an upper floor (3.3 m, as Eden's radio room); a rise whose contact is at 0.3 s and whose step off lands 3 s later
  const floor=3.3,contact=.3,land=3.3,id='upright-rise';
  setHumanGround(()=>floor);
  try{for(const model of ['woman','casual']as const){
    const tpl=await template(model),v=new HumanViews();v.setTemplates([tpl]);v.setBodyTemplates(new Map([[model,tpl]]));
    const at=(age:number)=>{const h:SampledHuman={id,p:[1,floor,0],yaw:0,walk:0,walkDist:0,bodyModel:model,activity:'idle',activityAge:age,
      seatHeight:.465,postureChange:{from:'sit',to:'idle',age,timing:{start:0,contact,land}}};
      v.setFrame([h],100+age);v.render(1);return drawn(v.bodyObject(id)!,floor);};
    const stand=at(10),risen=contact+.8*STAND_UP,lean:number[]=[];
    for(let age=0;age<=land+.5;age+=.05){
      const d=at(age);lean.push(Math.round(d.lean));
      if(age>=risen+.05){
        assert(d.lean<=stand.lean+5,`${model} at ${age.toFixed(2)} s: drawn ${d.lean.toFixed(1)}° from upright (standing ${stand.lean.toFixed(1)}°)`);
        assert(Math.abs(d.hips-stand.hips)<.05,`${model} at ${age.toFixed(2)} s: hips ${d.hips.toFixed(2)} m, standing ${stand.hips.toFixed(2)} m`);
      }
    }
    assert(Math.max(...lean.slice(0,Math.round(risen/.05)))>15,`${model}: the rise itself still leans out of the seat`);
    t.diagnostic(model+' lean every 0.05 s: '+lean.join(','));
  }}finally{setHumanGround(null);}
});
