// #7949 (arms.ts), CPU proof: in the rest and walking poses a body's hands rest beside its own hips and thighs and what
// hangs on them, never inside: slim, average and heaviest builds, both frames, in trousers and in a skirt. A hand vertex is
// inside when, at its own height and depth, the body reaches farther out on its side than it does.
// Run: node apps/web/test/humanoid-arms.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const THREE=await import('three');const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');const {createRig}=await import(M+'app/engine-view/people.ts');
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const HAND=/^(Wrist|Thumb\d|Index\d|Middle\d|Ring\d|Pinky\d)([LR])$/,BODY=/^(Hips|Body|Abdomen|UpperLeg[LR]|LowerLeg[LR])$/;
const BUILDS={slim:{shoulders:0.95,chest:0.93,hips:0.94,weight:0.86,build:0.94},average:{},heaviest:{shoulders:1.06,chest:1.2,hips:1.2,weight:1.6,build:1.1}};
let worst=0,where='',hands=0;const t0=performance.now();let composed=0;
for(const frame of ['masc','fem'])for(const [build,shape] of Object.entries(BUILDS))for(const wear of [{bottom:'jeans'},{bottom:'slacks',legs:'shorts',skirt:'midi'}]){
 const look={frame,top:'tank',...wear,...shape},s=performance.now(),t=await kit.template(look);composed+=performance.now()-s;
 const r=createRig(t);let mesh;r.model.traverse(o=>{if(o.isSkinnedMesh)mesh=o;});const J=mesh.geometry.attributes.skinIndex,W=mesh.geometry.attributes.skinWeight,bones=mesh.skeleton.bones;
 const dom=i=>{let b=0,bw=-1;for(let k=0;k<4;k++){const w=W.getComponent(i,k);if(w>bw){bw=w;b=J.getComponent(i,k);}}return bones[b].name;};
 const hand={L:[],R:[]},body=[];for(let i=0;i<J.count;i++){const n=dom(i),h=HAND.exec(n);if(h)hand[h[2]].push(i);else if(BODY.test(n))body.push(i);}
 for(const [clip,times] of [['Idle',[0,0.5,1,1.5]],['Walk',[0,0.4,0.8,1.2]]]){const c=THREE.AnimationClip.findByName(t.gltf.animations,clip);
  for(const time of times){r.mixer.stopAllAction();const a=r.mixer.clipAction(c);a.reset().setEffectiveWeight(1).play();a.time=time;r.mixer.update(0);r.model.updateMatrixWorld(true);
   const pts=body.map(i=>mesh.getVertexPosition(i,new THREE.Vector3()));
   for(const side of ['L','R']){const sign=side==='L'?1:-1;for(const i of hand[side]){const v=mesh.getVertexPosition(i,new THREE.Vector3());let edge=-Infinity;hands++;
    for(const p of pts)if(p.x*sign>0&&Math.abs(p.y-v.y)<0.03&&Math.abs(p.z-v.z)<0.06)edge=Math.max(edge,p.x*sign);
    const d=edge-v.x*sign;if(d>worst){worst=d;where=`${frame}/${build}/${wear.skirt??wear.bottom}/${clip}@${time}`;}}}}}}
ok('hands rest beside the body in the rest and walking poses',worst<=0.003,`deepest ${(worst*100).toFixed(1)} cm inside (${where||'none'}), ${hands} hand vertices posed`);
console.log('compose ms per look (incl. arms)',Math.round(composed/12));
