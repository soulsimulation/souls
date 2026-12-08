// #6913: what posing a body costs a frame, per body, on the production `woman` rig (no drawing, no GPU).
//   node mars/viewer/app/engine-view/humans-pose-cost.bench.ts
// Idle bodies empty-handed and holding a bowl, alone and 100 together; 300 frames at 60 fps after 30 to settle,
// median of 3 runs. A steady body's frame must not pay for a mixer reset (see `mixOrder` in humans.ts).
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {templateFromGltf} from './people.ts';
import {CHARACTER_WIRE} from './character-wire.ts';
import {HumanViews, setHumanGround, type SampledHuman} from './humans.ts';

const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../public/modular/environment/', import.meta.url));
async function template(name: keyof typeof CHARACTER_WIRE) {
  const loader = new GLTFLoader();
  loader.register(() => ({name:'pose-cost-material', loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const read = async (file:string) => {const b=await readFile(rigDir+'/'+file);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const wire=CHARACTER_WIRE[name], mesh=await read(wire.mesh), clips=await read(wire.clips);
  mesh.animations=clips.animations;
  return templateFromGltf(name,mesh);
}
const Q=2**30;
const nativeHands={body:'native-body',kind:'souls:body@1',resources:[['souls:hand-left',2,1],['souls:hand-right',2,2]] as const};
const bowl={prop:'bowl',nativeHands,heldEntries:{observedAt:1,entries:[{id:'bowl',kind:'eden:bowl@1',parent:'native-body',slot:2,pos:[0,0,0] as const,rot:[Q,0,0,0] as const}]}};
const CASES:Record<string,Partial<SampledHuman>>={idle:{},'idle holding a bowl':bowl};
setHumanGround(()=>0);
const source=await template('woman');
for(const [name,extra] of Object.entries(CASES))for(const n of [1,100]){
  const runs:number[]=[];
  for(let r=0;r<3;r++){
    const v=new HumanViews();v.setTemplates([source]);v.setBodyTemplates(new Map([['woman',source]]));
    const frame=(t:number)=>Array.from({length:n},(_,i):SampledHuman=>({id:'b'+i,p:[(i%10)*2,0,Math.floor(i/10)*2],yaw:.3,walk:0,walkDist:0,activity:'idle',baseActivity:'idle',bodyModel:'woman',restAge:10+t,...extra}));
    for(let i=0;i<30;i++){v.setFrame(frame(i/60),i/60);v.render(1);}
    const F=300;let posing=0;
    for(let i=30;i<30+F;i++){v.setFrame(frame(i/60),i/60);const t0=performance.now();v.render(1);posing+=performance.now()-t0;}
    runs.push(posing/F/n*1000);v.clear();
  }
  runs.sort((a,b)=>a-b);
  console.log(`${name}, ${n} bod${n===1?'y':'ies'}: ${runs[1].toFixed(1)} µs per body per frame (${(runs[1]*n/1000).toFixed(2)} ms a frame)`);
}
setHumanGround(null);
