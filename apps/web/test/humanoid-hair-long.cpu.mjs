// #7425 part B: the recipe styles' pieces (hair-long.ts: fall, knots, locs) on the CPU. Every style composes on both
// frames within the hairstyle budget (3,124 triangles with part A's cap and fringe, hair.ts), in kit format, bound to
// Head, Neck and Chest only, is seeded in both frames (fem more), drops its top under a hat, and in walking and sitting poses keeps what hangs below the neck
// out of the torso (checked in the chest's own frame). Run: node apps/web/test/humanoid-hair-long.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const THREE=await import('three');const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {createRig}=await import(M+'app/engine-view/people.ts');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');
const {LONG_STYLES}=await import('../src/humanoid/hair-long.ts');
const L={...await import('../src/humanoid/look.ts'),...await import('../src/humanoid/look-seeded.ts')};
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const manifest=JSON.parse(readFileSync(M+'public/modular/humanoid/kit.json','utf8'));
const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const ids=Object.keys(LONG_STYLES),hairEnum=L.HUMANOID_PARAMS.hair.values,BUDGET=3124;
ok('every recipe style is a hair value after the kit hairstyles',ids.every(id=>hairEnum.indexOf(id)>hairEnum.indexOf('bald'))&&!ids.some(id=>manifest.parts.hair[id]),`${ids.length} styles`);
ok('each style has a description',ids.every(id=>LONG_STYLES[id].description.length>8));
// #7546: three in four seeded looks take a recipe style, so about half of fem looks wear a long one (was 15–40 %)
{const n={masc:0,fem:0},of={masc:0,fem:0},seen=new Set();for(let s=1;s<=3000;s++){const l=L.appearanceFromSeed(s);of[l.frame]++;if(ids.includes(l.hair)){n[l.frame]++;seen.add(l.hair);}}
 const fem=n.fem/of.fem,masc=n.masc/of.masc;ok('seeded looks pick long styles, fem more than masc',fem>0.35&&fem<0.65&&masc>0.03&&masc<0.15&&seen.size===ids.length,`fem ${(fem*100).toFixed(1)} %, masc ${(masc*100).toFixed(1)} %, ${seen.size} styles seen`);}
// budget: the style's pieces with part A's cap and fringe (the look against the same look bald) fit the largest kit hairstyle
const SLOT_HAIR=L.SLOTS.indexOf('hair');let worst=0,where='';const perStyle={};
for(const frame of ['masc','fem'])for(const id of ids){
  const base={frame,face:frame==='fem'?'soft':'open',hair:'bald',top:'shirt'},with_=await kit.tris({...base,hair:id}),pieces=with_-await kit.tris(base);
  perStyle[id]=Math.max(perStyle[id]??0,pieces);if(pieces>worst){worst=pieces;where=`${id}/${frame}`;}
  const hat=await kit.tris({...base,hair:id,hat:'beanie'})-await kit.tris({...base,hat:'beanie'});
  assert.ok(hat<=pieces,`${id}/${frame}: a hat never adds hair (${hat} > ${pieces})`);
}
ok(`every style with its cap ≤ ${BUDGET} tris`,worst<=BUDGET,`max ${worst} (${where}); pieces: ${ids.map(id=>id+' '+perStyle[id]).join(', ')}`);
ok('a hat drops a top knot',await kit.tris({hair:'top-knot',hat:'beanie'})-await kit.tris({hair:'bald',hat:'beanie'})<perStyle['top-knot']);
// kit format and binding, and the poses
const fr=manifest.frames.fem,frameBones=new Set([fr.index.head,fr.index.chest]);
let posedWorst=0,posedWhere='',checked=0;
for(const frame of ['fem','masc'])for(const id of ['long-straight','very-long','curly-shoulder','half-up','ponytail-low','braids-two','braid','locs','mullet']){
  const t=await kit.template({frame,face:frame==='fem'?'soft':'open',hair:id,top:'shirt'}),mesh=(()=>{let m;t.gltf.scene.traverse(o=>{if(o.isSkinnedMesh)m=o;});return m;})();
  const g=mesh.geometry,P=g.attributes.position,H=g.attributes.hinfo,J=g.attributes.skinIndex,W=g.attributes.skinWeight,parts=g.userData.parts,I=g.index;
  const names=mesh.skeleton.bones.map(b=>b.name),neckY=manifest.frames[frame].joints.neck[1],allowed=new Set(['Head','Neck','Chest'].map(n=>names.indexOf(n)));
  // hanging hair: hair-slot vertices of the head part below the neck
  const head=new Set(),top=new Set();for(let k=parts[0].start;k<parts[0].start+parts[0].count;k++){const v=I.getX(k);if(H.getX(v)===SLOT_HAIR&&P.getY(v)<neckY-0.01)head.add(v);}
  for(let k=parts[1].start;k<parts[1].start+parts[1].count;k++){const v=I.getX(k);if(Math.abs(P.getX(v))<0.22&&P.getY(v)>1.0)top.add(v);}
  for(const v of head){let sum=0;for(let c=0;c<4;c++){const w=W.getComponent(v,c);sum+=w;if(w>0)assert.ok(allowed.has(J.getComponent(v,c)),`${id}: bound to ${names[J.getComponent(v,c)]}`);}assert.ok(Math.abs(sum-1)<0.01,`${id}: weights sum ${sum}`);}
  for(const [clip,time] of [['Idle',0.01],['Walk',0.2],['Walk',0.6],['Sitting_Idle_Loop',0.5],['Sitting_Idle_Loop',1.5]]){
    const r=createRig(t);r.mixer.stopAllAction();const a=r.mixer.clipAction(THREE.AnimationClip.findByName(r.template.gltf.animations,clip));a.play();a.time=time;r.mixer.update(0);r.holder.updateMatrixWorld(true);
    let m;r.model.traverse(o=>{if(o.isSkinnedMesh)m=o;});m.skeleton.update();
    const chest=r.model.getObjectByName('Chest'),inv=chest.matrixWorld.clone().invert(),pose=v=>m.localToWorld(m.getVertexPosition(v,new THREE.Vector3())).applyMatrix4(inv);
    const body=[...top].map(pose),hair=[...head].map(pose);
    // in the chest's frame, a hair vertex is inside the torso when torso vertices lie both behind and in front of it
    // (within 2 cm sideways and vertically, across the body's thin axis)
    const ax=(()=>{const b=new THREE.Box3().setFromPoints(body).getSize(new THREE.Vector3());return ['x','y','z'].filter(k=>k!=='y').sort((p,q)=>b[p]-b[q])[0];})(),side=ax==='z'?'x':'z';
    let inside=0;for(const h of hair){let lo=Infinity,hi=-Infinity;for(const b of body)if(Math.abs(b[side]-h[side])<0.02&&Math.abs(b.y-h.y)<0.02){lo=Math.min(lo,b[ax]);hi=Math.max(hi,b[ax]);}if(h[ax]>lo+0.004&&h[ax]<hi-0.004)inside++;}
    checked+=hair.length;const f=inside/Math.max(1,hair.length);if(f>posedWorst){posedWorst=f;posedWhere=`${id}/${frame} ${clip}@${time}: ${inside}/${hair.length}`;}
  }
}
ok('walking and sitting: hanging hair stays out of the torso (≤ 2 % of vertices)',posedWorst<=0.02,`worst ${posedWhere||'none'} (${checked} vertex poses)`);
void frameBones;
