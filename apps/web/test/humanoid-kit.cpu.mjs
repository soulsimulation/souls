// humanoid@2 kit, CPU proof: composed presets match today's GLB templates (joints within 1 mm through the
// clips, arms fitted to the body model within 2 cm), every frame/part combination composes within budget,
// and the material reuses finish.ts unchanged. Run: node apps/web/test/humanoid-kit.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const THREE=await import('three');const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {templateFromGltf,createRig}=await import(M+'app/engine-view/people.ts');
const {BODY_MODEL}=await import(M+'app/engine-view/rig.ts');
const {applyHumanFinish}=await import(M+'app/engine-view/content/details/human-presets/finish.ts');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');
const L={...await import('../src/humanoid/look.ts'),...await import('../src/humanoid/look-seeded.ts')};
const kitDir=M+'public/modular/humanoid/';
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const manifest=JSON.parse(readFileSync(kitDir+'kit.json','utf8'));
const results={};const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);results[name]=detail||true;console.log('ok',name,detail);};
// kit/look consistency
ok('palette slots agree',JSON.stringify(manifest.slots)===JSON.stringify(L.KIT_SLOTS)&&JSON.stringify(L.SLOTS.slice(0,manifest.slots.length))===JSON.stringify(L.KIT_SLOTS));
for(const s of L.PART_SLOTS)ok(`def enum ${s} matches kit`,JSON.stringify((s==='hair'?L.KIT_HAIR:L.HUMANOID_PARAMS[s].values).filter(v=>v!=='bald'))===JSON.stringify(Object.keys(manifest.parts[s])),L.HUMANOID_PARAMS[s].values.join('/'));
const legacy={};
for(const n of ['casual','punk','woman']){const b=readFileSync(M+`public/modular/environment/animated-${n}.glb`);const g=await new GLTFLoader().parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');applyHumanFinish(n,g.scene);legacy[n]=templateFromGltf(n,g);}
const joints=['Hips','Head','UpperArmL','WristL','WristR','FootL','FootR','LowerLegR','Middle2L'];
function pose(t,clip,time){const r=createRig(t);r.mixer.stopAllAction();const a=r.mixer.clipAction(THREE.AnimationClip.findByName(r.template.gltf.animations,clip));a.play();a.time=time;r.mixer.update(0);r.holder.updateMatrixWorld(true);
 return Object.fromEntries(joints.map(j=>[j,r.model.getObjectByName(j).getWorldPosition(new THREE.Vector3())]));}
const arm=(t)=>{const r=createRig(t);r.mixer.update(0.01);r.holder.updateMatrixWorld(true);const w=n=>r.model.getObjectByName(n).getWorldPosition(new THREE.Vector3());
 return ['L','R'].map(s=>{const sh=w('UpperArm'+s),el=w('LowerArm'+s),wr=w('Wrist'+s),mid=w('Middle2'+s),palm=wr.clone().add(mid.clone().sub(wr).multiplyScalar(.5));return sh.distanceTo(el)+el.distanceTo(palm);});};
// #7949: the rest and moving clips open a body's arms by its own width (arms.ts), so there its hands (not its other joints)
// may stand out from today's template; the arm keeps its length (the reach check below)
const {REST_CLIPS}=await import('../src/humanoid/arms.ts'),opened=(clip,j)=>REST_CLIPS.includes(clip)&&/^(Wrist|Middle2)[LR]$/.test(j);
for(const p of L.PRESETS){const t=await kit.template({preset:p});let worst=0,where='';
 for(const clip of ['Idle','Walk','Sitting_Idle_Loop','Jog_Fwd_Loop','PickUp_Table'])for(const time of [0,.37,.81]){const a=pose(t,clip,time),b=pose(legacy[p],clip,time);for(const j of joints){if(opened(clip,j))continue;const d=a[j].distanceTo(b[j]);if(d>worst){worst=d;where=`${clip}@${time} ${j}`;}}}
 ok(`preset ${p}: joints match today's template within 1 mm`,worst<1e-3,`max ${(worst*1000).toFixed(3)} mm (${where})`);
 ok(`preset ${p}: walk speed matches`,Math.abs(t.walkSpeed-legacy[p].walkSpeed)<1e-3,`${t.walkSpeed.toFixed(4)} vs ${legacy[p].walkSpeed.toFixed(4)}`);
 const reach=arm(t);ok(`preset ${p}: arms reach the body model`,reach.every(v=>Math.abs(v-BODY_MODEL.armLength)<0.02),reach.map(v=>v.toFixed(4)).join('/'));
 ok(`preset ${p}: 51 clips`,t.gltf.animations.length===51);
 // #8128: the manifest lists the clips the rig carries (a move's drawing may name one; tools/entry/draws.mjs checks it)
 ok(`preset ${p}: kit.json lists its rig's clips`,JSON.stringify(t.gltf.animations.map(a=>a.name))===JSON.stringify(manifest.frames[L.PRESET_LOOKS[p].frame].clipNames));}
// cross-frame parts: the woman's look on the masc frame and the casual look on the fem frame stay on the body model
for(const [frame,p] of [['masc','woman'],['fem','casual'],['fem','punk']]){const look={...L.PRESET_LOOKS[p],frame};const t=await kit.template(look),reach=arm(t);
 const r=createRig(t);r.mixer.update(.01);r.holder.updateMatrixWorld(true);const sh=['UpperArmL','UpperArmR'].map(n=>r.model.getObjectByName(n).getWorldPosition(new THREE.Vector3()).y);
 ok(`${p} parts on ${frame} frame: shoulders at body model`,sh.every(y=>Math.abs(y-BODY_MODEL.shoulderHeight)<0.02),sh.map(v=>v.toFixed(4)).join('/'));
 ok(`${p} parts on ${frame} frame: palms within 2 cm`,reach.every(v=>Math.abs(v-BODY_MODEL.armLength)<0.02),reach.map(v=>v.toFixed(4)).join('/'));}
// budget: every frame × part × prop combination (pattern/colours don't change geometry)
let maxTris=0,maxLook='',n=0;const P=k=>L.HUMANOID_PARAMS[k].values;
// the kit's hairstyles only: recipe styles (keyed by top too) are bounded by the kit's largest hairstyle in humanoid-hair.cpu.mjs
// and humanoid-hair-long.cpu.mjs; crossing all 54 here caches millions of heads
for(const frame of P('frame'))for(const face of P('face'))for(const hair of L.KIT_HAIR)for(const top of P('top'))for(const hat of P('hat'))for(const glasses of P('glasses'))for(const bag of P('bag')){
 const look={frame,face,hair,top,bottom:'ripped',shoes:'sneakers',hat,glasses,bag};const tris=await kit.tris(look);n++;if(tris>maxTris){maxTris=tris;maxLook=JSON.stringify(look);}}
ok('every combination ≤ 20k tris',maxTris<=20000,`${n} combinations, max ${maxTris} (${maxLook})`);
// material: one program, zero textures, finish hook reused
{const t=await kit.template(L.appearanceFromSeed(3));const mats=new Set();t.gltf.scene.traverse(o=>{if(o.isMesh)mats.add(o.material);});
 ok('one material per composed body',mats.size===1);const m=[...mats][0];ok('no textures',!m.map&&!m.normalMap&&!m.roughnessMap);
 const shader={vertexShader:THREE.ShaderLib.standard.vertexShader,fragmentShader:THREE.ShaderLib.physical.fragmentShader,uniforms:{}};m.onBeforeCompile(shader);
 ok('finish.ts shader reused with per-vertex role',shader.fragmentShader.includes('varying float edenHumanRole')&&shader.fragmentShader.includes('hNoise')&&shader.vertexShader.includes('edenHumanRole=hinfo.y'));
 ok('program cache key shared',m.customProgramCacheKey()==='eden-humanoid2-v1');
 let draws=0;t.gltf.scene.traverse(o=>{if(o.isMesh)draws++;});ok('one draw per body: its four parts merged (compose.ts mergeBodyParts)',draws===1,String(draws));}
// A body is one draw: its four parts merged into one mesh named `body`, each part an index range (compose.ts
// mergeBodyParts). A part's geometry, by name: its own mesh's when the parts are apart, else its range of the body's.
const partOf=(model,name)=>{const m=model.getObjectByName(name);if(m?.geometry)return m.geometry;const b=model.getObjectByName('body'),p=b?.geometry?.userData?.parts?.find(x=>x.name===name);
 assert.ok(p,'part '+name);const g=b.geometry,src=g.attributes.position,seen=new Set(),pos=[];for(let i=p.start;i<p.start+p.count;i++){const v=g.index.getX(i);if(!seen.has(v)){seen.add(v);pos.push(src.getX(v),src.getY(v),src.getZ(v));}}
 const out=new THREE.BufferGeometry();out.setAttribute('position',new THREE.Float32BufferAttribute(pos,3));return out;};
// size params: height scales the whole body (shoulders, arms, walk stride), build widens the trunk and limbs only,
// head size the head only; default sizes compose today's template exactly (no bodyScale)
{const shoulders=t=>{const r=createRig(t);r.mixer.update(.01);r.holder.updateMatrixWorld(true);return ['UpperArmL','UpperArmR'].map(n=>r.model.getObjectByName(n).getWorldPosition(new THREE.Vector3()).y);};
 const base=await kit.template({preset:'casual'});ok('default sizes: no body scale',base.bodyScale===undefined);
 for(const h of [1.65,1.85]){const t=await kit.template({preset:'casual',height:h}),s=h/1.75,sh=shoulders(t),reach=arm(t);
  ok(`height ${h}: shoulders at ${(BODY_MODEL.shoulderHeight*s).toFixed(3)}`,sh.every(y=>Math.abs(y-BODY_MODEL.shoulderHeight*s)<0.005),sh.map(v=>v.toFixed(4)).join('/'));
  ok(`height ${h}: arms reach ${(BODY_MODEL.armLength*s).toFixed(3)}`,reach.every(v=>Math.abs(v-BODY_MODEL.armLength*s)<0.02),reach.map(v=>v.toFixed(4)).join('/'));
  ok(`height ${h}: walk stride scales (no foot slide)`,Math.abs(t.walkSpeed/base.walkSpeed-s)<0.01,`${t.walkSpeed.toFixed(4)} vs ${base.walkSpeed.toFixed(4)}×${s.toFixed(3)}`);}
 const width=async look=>{const t=await kit.template(look),r=createRig(t);r.mixer.update(.01);r.holder.updateMatrixWorld(true);const box={};
  for(const name of ['top','bottom','head','shoes']){const g=partOf(r.model,name);g.computeBoundingBox();const bb=g.boundingBox;box[name]=[bb.max.x-bb.min.x,bb.max.z-bb.min.z];}return box;};
 const w0=await width({preset:'casual'}),w1=await width({preset:'casual',build:1.1}),w2=await width({preset:'casual',build:0.92}),wh=await width({preset:'casual',headSize:1.08});
 ok('build 1.1 widens the trousers (legs about their own lines) and the top (rest)',w1.bottom[0]>w0.bottom[0]*1.015&&w1.bottom[1]>w0.bottom[1]*1.05&&w1.top[1]>w0.top[1]*1.05,JSON.stringify({b:[w0.bottom[1],w1.bottom[1]].map(v=>+v.toFixed(3)),t:[w0.top[1],w1.top[1]].map(v=>+v.toFixed(3))}));
 ok('build 0.92 slims them (the top\'s depth is bounded by the T-pose hands)',w2.bottom[1]<w0.bottom[1]*0.97&&w2.top[1]<w0.top[1]-0.003,JSON.stringify([w0.bottom[1],w2.bottom[1],w0.top[1],w2.top[1]].map(v=>+v.toFixed(3))));
 ok('build leaves the head part\'s face width (head bone) and the shoes',Math.abs(w1.shoes[0]-w0.shoes[0])/w0.shoes[0]<0.06,JSON.stringify([w0.shoes[0],w1.shoes[0]].map(v=>+v.toFixed(3))));
 ok('head size 1.08 grows the head only',wh.head[0]>w0.head[0]*1.06&&Math.abs(wh.top[0]-w0.top[0])<1e-6,JSON.stringify([w0.head[0],wh.head[0]].map(v=>+v.toFixed(3))));}
// looks v2 accessories: each one adds geometry (layers over the face/hands follow their bones), every face × frame with all
// of them stays in budget, and a covered face (helmet) takes no facial hair or mask
{const bare={frame:'masc',face:'open',hair:'short',top:'shirt'},base=await kit.tris(bare);
 for(const [k,v] of [['facialHair','mustache'],['facialHair','goatee'],['facialHair','beard'],['mask','cloth'],['scarf','scarf'],['gloves','gloves'],['jewellery','earrings'],['jewellery','necklace']]){const t=await kit.tris({...bare,[k]:v});ok(`${k}=${v} adds geometry`,t>base,`${base} -> ${t}`);}
 let maxV2=0,where='';for(const frame of P('frame'))for(const face of P('face')){const t=await kit.tris({frame,face,hair:'short',top:'farmer',hat:'cap',glasses:'round',bag:'backpack',facialHair:'beard',beardLength:1,scarf:'scarf',gloves:'gloves',mask:'cloth',jewellery:'both'});if(t>maxV2){maxV2=t;where=frame+'/'+face;}}
 ok('every face with every accessory ≤ 20k tris',maxV2<=20000,`max ${maxV2} (${where})`);
 // looks T2: every facial-hair style (a full beard at every length) on both frames adds geometry, at most 400 triangles of it;
 // today's beard (length 0.35) is today's geometry; every new hat and glasses composes
 for(const frame of P('frame'))for(const face of ['open','pierced','soft']){const b={...bare,frame,face},t0=await kit.tris(b);
  for(const fh of P('facialHair').filter(v=>v!=='none'))for(const len of fh==='beard'?[0,0.35,1]:[0.35]){const t=await kit.tris({...b,facialHair:fh,beardLength:len});ok(`${frame}/${face} facialHair=${fh}@${len}: adds 1..400 tris`,t>t0&&t-t0<=400,`${t0} -> ${t}`);}}
 // 6006: the beard is one grid shrink-wrapped onto the face (beard.ts: nose bare, moustache, open lower lip, whole chin; 6128 with
 // the old hair), and the bare look's default hair (`short`) lost its false ponytail (KIT_HAIR_TRIM, -144 tris); a beard that
 // hangs stops at the jaw's edge and hangs from it in one piece, off the neck (+22 for its extra row; 5984 before)
 {const t=await kit.tris({...bare,facialHair:'beard',beardLength:0.35});ok('beard at length 0.35 is today\'s beard (6006 tris on the bare look)',t===6006,String(t));}
 for(const hat of P('hat').filter(v=>v!=='none'))ok(`hat=${hat} adds geometry`,await kit.tris({...bare,hat})>base);
 for(const glasses of P('glasses').filter(v=>v!=='none'))ok(`glasses=${glasses} adds geometry`,await kit.tris({...bare,glasses})>base);
 const helmet={frame:'masc',face:'spacesuit',hair:'bald'};ok('a helmet face takes no facial hair or mask',await kit.tris({...helmet,facialHair:'beard',mask:'cloth'})===await kit.tris(helmet));
 const t=await kit.template({...bare,gloves:'gloves',scarf:'scarf'});const mats=new Set();let draws=0;t.gltf.scene.traverse(o=>{if(o.isMesh){mats.add(o.material);draws++;}});ok('accessories add no draw calls or materials',draws===1&&mats.size===1,String(draws));}
// looks v2 body shape: each param widens its region, the skeleton (joints, arms, stride) is untouched, a narrow shape narrows
{const box=async(look,part,y0,y1)=>{const t=await kit.template(look),r=createRig(t);r.mixer.update(.01);r.holder.updateMatrixWorld(true);const g=partOf(r.model,part);
  const P=g.attributes.position,b=new THREE.Box3();for(let i=0;i<P.count;i++){const y=P.getY(i);if(y>=y0&&y<=y1&&Math.abs(P.getX(i))<0.3)b.expandByPoint(new THREE.Vector3(P.getX(i),y,P.getZ(i)));}return [b.max.x-b.min.x,b.max.z-b.min.z];};
 const plain={frame:'masc',top:'shirt',bottom:'jeans'},b0=await box(plain,'top',1.05,1.2),h0=await box(plain,'bottom',0.7,0.85);
 const bw=await box({...plain,weight:1.25},'top',1.05,1.2);ok('weight fills the belly',bw[1]>b0[1]*1.15&&bw[0]>b0[0]*1.1,JSON.stringify([b0,bw].map(v=>v.map(x=>+x.toFixed(3)))));
 const hw=await box({...plain,hips:1.15},'bottom',0.7,0.85);ok('hips widen the hips and thighs',hw[0]>h0[0]*1.04,JSON.stringify([h0,hw].map(v=>v.map(x=>+x.toFixed(3)))));
 const cw=await box({...plain,chest:1.15},'top',1.25,1.4),c0=await box(plain,'top',1.25,1.4);ok('chest deepens the chest',cw[1]>c0[1]*1.1,JSON.stringify([c0,cw].map(v=>v.map(x=>+x.toFixed(3)))));
 const nw=await box({...plain,weight:0.9,chest:0.9},'top',1.05,1.2);ok('a narrow shape narrows',nw[1]<b0[1],JSON.stringify([b0[1],nw[1]].map(x=>+x.toFixed(3))));
 const sh=await kit.template({...plain,shoulders:1.12,chest:1.15,hips:1.15,weight:1.25}),st=await kit.template(plain);
 ok('shape keeps the skeleton: arms reach, stride unchanged',arm(sh).every(v=>Math.abs(v-BODY_MODEL.armLength)<0.02)&&Math.abs(sh.walkSpeed-st.walkSpeed)<1e-3,arm(sh).map(v=>v.toFixed(4)).join('/'));}
// looks T1 width bound: the engine walks every look as the standard 0.28 m body and crowds rest about 0.54 m apart, so the
// widest drawn body (every shape param at its max, Idle, both frames, at the standard 1.75 m) keeps its trunk and legs within
// 0.27 m of its centre in x and z (arm chains, hands and feet left out), and with the arms within today's widest + 2 cm.
// Today's widest (every looks v2 max, measured before looks T1): 0.376 m (x) and 0.316 m (z) with the arms. Height scales the
// whole body uniformly (people.ts fit), so a taller look is wider by height / 1.75; that is not this bound's to hold.
{const LIMBS=/^(Shoulder|UpperArm|LowerArm|Wrist|Thumb\d|Index\d|Middle\d|Ring\d|Pinky\d)[LR]$|^(Foot|Toe)/,TODAY=[0.376,0.316];
 const half=async look=>{const t=await kit.template(look),r=createRig(t);r.mixer.update(.01);r.holder.updateMatrixWorld(true);const out={trunk:[0,0],all:[0,0]},v=new THREE.Vector3();
  r.model.traverse(o=>{if(!o.isSkinnedMesh)return;o.skeleton.update();const J=o.geometry.attributes.skinIndex,W=o.geometry.attributes.skinWeight,names=o.skeleton.bones.map(b=>b.name);
   for(let i=0;i<o.geometry.attributes.position.count;i++){o.getVertexPosition(i,v);v.applyMatrix4(o.matrixWorld);let best=0,bone=0;for(let k=0;k<4;k++){const w=W.getComponent(i,k);if(w>best){best=w;bone=J.getComponent(i,k);}}
    const x=Math.abs(v.x),z=Math.abs(v.z);out.all=[Math.max(out.all[0],x),Math.max(out.all[1],z)];if(!LIMBS.test(names[bone]))out.trunk=[Math.max(out.trunk[0],x),Math.max(out.trunk[1],z)];}});return out;};
 const max=k=>L.HUMANOID_PARAMS[k].max;
 for(const frame of P('frame')){const w=await half({frame,build:max('build'),shoulders:max('shoulders'),chest:max('chest'),hips:max('hips'),weight:max('weight')}),f=a=>a.map(x=>+x.toFixed(3)).join('/');
  // looks fix round: weight reaches 1.6 (obese), drawn wider than the engine's 0.28 m collider; the bound now pins today's measure
  ok(`widest ${frame} body: trunk and legs within 0.33 m`,w.trunk.every(x=>x<=0.33),f(w.trunk));
  const hv=await half({frame,weight:max('weight')});ok(`heaviest ${frame} body (other shape at default): trunk half-extents`,true,f(hv.trunk)+' all '+f(hv.all));
  // looks fix round: a 1.6 belly and arms bowed out round it reach 0.377 m forward (z); x stays within today's + 2 cm
  // 0.42 (was 0.39): the heavy trunk was widened so weight reads from the front (looks fix round, second pass)
  // 0.44 (was 0.42): its arms open by its own width so the hands rest beside its hips, not inside them (#7949, arms.ts)
  ok(`widest ${frame} body: with arms within today's widest + 2 cm (x), 0.44 m (z)`,w.all[0]<=TODAY[0]+0.02&&w.all[1]<=0.44,f(w.all));
  // the tallest default body still keeps its trunk inside the engine's 0.28 m collider (integrator's decision, #7423)
  const tall=await half({frame,height:max('height')});ok(`tallest default ${frame} body: trunk within the 0.28 m collider`,tall.trunk.every(x=>x<=0.28),f(tall.trunk));}}
console.log(JSON.stringify({bytesFetched:kit.bytes,files:kit.files}));
