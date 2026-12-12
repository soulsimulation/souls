// Looks T4 (garments.ts), CPU proof: every garment option composes on both frames; cuts add no triangles and change only the
// slot and role bytes (and the pulled-in positions) of the intended vertices; layers recolour bare skin; skirts and tunics stay
// within budget; the heaviest garment combination is no heavier than today's heaviest look; old keys are unchanged.
// Run: node apps/web/test/humanoid-garments.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');
const L={...await import('../src/humanoid/look.ts'),...await import('../src/humanoid/look-seeded.ts')};
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const P=k=>L.HUMANOID_PARAMS[k].values,geos=look=>kit['geometries'](L.resolveLook(look)),tris=g=>g.index.count/3;
const OPTIONS=['sleeves','hem','legs','feet','legFit','skirt','pattern','bottomPattern'];
// every option composes on both frames, as one draw
for(const frame of P('frame'))for(const k of OPTIONS)for(const v of P(k)){const t=await kit.template({frame,top:'tank',bottom:'jeans',[k]:v});let draws=0;t.gltf.scene.traverse(o=>{if(o.isMesh)draws++;});assert.equal(draws,1,`${frame} ${k}=${v}`);}
ok('every garment option composes on both frames as one draw',true,OPTIONS.map(k=>`${k}:${P(k).length}`).join(' '));
// old looks keep their keys: every new key at its default is dropped from the key
const seeded=Object.fromEntries(Object.entries(L.appearanceFromSeed(42)).filter(([k])=>!L.GARMENT_KEYS.includes(k)));
for(const look of [{preset:'casual'},{hat:'cap',top1:'#356477'},seeded])assert.equal(L.lookKey({...look,sleeves:'auto',hem:'auto',legs:'auto',feet:'shoes',legFit:'regular',skirt:'none',bottomPattern:'plain'}),L.lookKey(look));
ok('new keys at their defaults keep old template keys',L.lookKey({preset:'casual'})==='humanoid2-7c80d101236c2406');
// repaint cuts: same triangles; a triangle either keeps its vertices' bytes, or every vertex became skin (slot 0, role 1)
// and is weighted to the cut limb; nothing else changes
const rig=await kit.rig('masc'),names=rig.names;
function cutCheck(before,after,bones,label){
 assert.equal(tris(after),tris(before),label+': no triangle added');
 const B=before.attributes,A=after.attributes;let cut=0;
 for(let t=0;t<before.index.count;t+=3){const a=[0,1,2].map(k=>after.index.getX(t+k)),b=[0,1,2].map(k=>before.index.getX(t+k));
  const same=a.every((i,k)=>[0,1,2,3].every(c=>A.hinfo.getComponent(i,c)===B.hinfo.getComponent(b[k],c))&&[0,1,2].every(c=>A.position.getComponent(i,c)===B.position.getComponent(b[k],c)));
  if(same)continue;cut++;
  for(const [k,i] of a.entries()){assert.equal(A.hinfo.getX(i),0,label+' slot');assert.equal(A.hinfo.getY(i),1,label+' role');
   for(let c=0;c<4;c++)assert.equal(A.skinIndex.getComponent(i,c),B.skinIndex.getComponent(b[k],c),label+' weights kept');
   let best=0,bw=-1;for(let c=0;c<4;c++){const w=B.skinWeight.getComponent(b[k],c);if(w>bw){bw=w;best=B.skinIndex.getComponent(b[k],c);}}assert.ok(bones.test(names[best]),label+' cut bone '+names[best]);}}
 return cut;}
const base={frame:'masc',top:'shirt',bottom:'jeans',shoes:'boots'},[,top0,bottom0,shoes0]=await geos(base);
for(const [k,v,part,bones] of [['sleeves','short',1,/^(UpperArm|LowerArm)[LR]$/],['sleeves','none',1,/^(UpperArm|LowerArm)[LR]$/],['hem','crop',1,/^(Body|Hips|Abdomen|Torso|Chest)$/],['legs','knee',2,/^(UpperLeg|LowerLeg)[LR]$/],['legs','shorts',2,/^(UpperLeg|LowerLeg)[LR]$/],['feet','bare',3,/^(LowerLeg|Foot|Toe)[LR]?$/]]){
 const g=(await geos({...base,[k]:v}))[part];const n=cutCheck([null,top0,bottom0,shoes0][part],g,bones,`${k}=${v}`);ok(`${k}=${v} repaints only its limb, adds nothing`,n>0,`${n} triangles to skin`);}
// layers: long sleeves on the short-sleeved shirt and long legs on shorts recolour bare skin in place (no triangle added)
{const g=(await geos({...base,sleeves:'long'}))[1],skin=x=>{let n=0;for(let i=0;i<x.attributes.hinfo.count;i++)if(x.attributes.hinfo.getX(i)<=1)n++;return n;};
 ok('long sleeves on a short-sleeved top cover the forearm in cloth, no triangle added',tris(g)===tris(top0)&&skin(g)<skin(top0)-300,`${skin(top0)} -> ${skin(g)} skin vertices`);
 const beach=(await geos({frame:'masc',bottom:'beach'}))[2],long=(await geos({frame:'masc',bottom:'beach',legs:'long'}))[2];
 ok('long legs on shorts cover the shins, no triangle added',tris(long)===tris(beach)&&skin(long)<skin(beach)-300,`${skin(beach)} -> ${skin(long)}`);}
// skirts and tunic: at most 400 triangles added per look (they drop the bottom's triangles they cover)
{let worst=0,where='';for(const frame of P('frame'))for(const bottom of P('bottom'))for(const skirt of P('skirt'))for(const hem of ['auto','tunic']){
  const b0=tris((await geos({frame,bottom}))[2]),b=tris((await geos({frame,bottom,skirt,hem}))[2]);if(b-b0>worst){worst=b-b0;where=`${frame}/${bottom}/${skirt}/${hem}`;}}
 ok('skirts and tunic add at most 400 triangles to any look',worst<=400,`worst +${worst} (${where})`);}
// budget: the heaviest garment combination ≤ today's heaviest (top with the heaviest props; bottom + shoes)
for(const frame of P('frame')){let today=0,now=0,nw='';
 for(const top of P('top'))for(const sleeves of P('sleeves'))for(const hem of ['auto','crop']){const t=tris((await geos({frame,top,bag:'backpack',gloves:'gloves',scarf:'scarf',sleeves,hem}))[1]);if(sleeves==='auto'&&hem==='auto')today=Math.max(today,t);if(t>now){now=t;nw=`${top}/${sleeves}`;}}
 ok(`${frame}: heaviest garment top ≤ today's heaviest top`,now<=today,`${now} vs ${today} (${nw})`);
 today=0;now=0;for(const bottom of P('bottom'))for(const shoes of P('shoes'))for(const [feet,legs,skirt,hem] of [['shoes','auto','none','auto'],['sandals','long','mini','tunic'],['bare','shorts','maxi','tunic'],['bare','long','knee','auto'],['sandals','knee','none','tunic']]){
  const [,,b,s]=await geos({frame,bottom,shoes,feet,legs,skirt,hem}),t=tris(b)+tris(s);if(feet==='shoes')today=Math.max(today,t);if(t>now){now=t;nw=[bottom,shoes,feet,legs,skirt,hem].join('/');}}
 ok(`${frame}: heaviest garment bottom + shoes ≤ today's heaviest`,now<=today,`${now} vs ${today} (${nw})`);}
// patterns: the top's id plus 16 × the bottom's, existing ids unchanged
ok('pattern ids: existing kept, bottom ×16',L.paletteOf(L.resolveLook({pattern:'checks'})).pattern===2&&L.paletteOf(L.resolveLook({pattern:'knit',bottomPattern:'floral'})).pattern===3+16*4);
// looks T7 overshirt: an open shirt over every top in top2, by repainting only (same triangles), the front strip left as the top
{const T1=L.SLOTS.indexOf('top1'),T2=L.SLOTS.indexOf('top2'),slots=g=>{const H=g.attributes.hinfo,I=g.index,c={t1:0,t2:0};for(let t=0;t<I.count;t+=3){const s=H.getX(I.getX(t));if(s===T1)c.t1++;else if(s===T2)c.t2++;}return c;};
 let n=0;for(const frame of P('frame'))for(const top of P('top')){const [,a]=await geos({frame,top}),[,b]=await geos({frame,top,overshirt:'open'}),ca=slots(a),cb=slots(b);
  assert.equal(tris(b),tris(a),`${frame}/${top}: overshirt adds no triangle`);assert.ok(cb.t2>=ca.t2&&cb.t1+cb.t2===ca.t1+ca.t2,`${frame}/${top}: only top1 turns top2`);
  if(ca.t1>50){assert.ok(cb.t2>ca.t2&&cb.t1>0,`${frame}/${top}: an open front stays top1 (${cb.t1} of ${ca.t1})`);n++;}}
 ok('overshirt: every top repainted, same triangles, front strip kept',n>10,`${n} tops with top1 cloth`);
 ok('overshirt none keeps old keys',L.lookKey({overshirt:'none',top:'tank'})===L.lookKey({top:'tank'}));}
// #7929: a skirt or tunic hem meets the body at the waist for every body (slim to heavy, both frames): in each of its 16
// directions the top ring stands at most 2 cm (past a tunic's 1.2 cm layer) off the body's outline (top and bottom as shaped, before the hem drops what it covers, cut by planes within 2 cm
// of the ring's: a top's hem hanging over the waistband counts as the body)
{const BODIES=[{shoulders:0.95,chest:0.93,hips:0.94,weight:0.86,build:0.94},{},{shoulders:1.06,chest:1.15,hips:1.2,weight:1.6,build:1.1}];let worst=0,where='';
 for(const frame of P('frame'))for(const body of BODIES)for(const [skirt,hem] of [['midi','auto'],['mini','auto'],['none','tunic']]){
  const look={frame,top:'tank',bottom:'slacks',legs:'shorts',...body},[,top,b]=await geos({...look,skirt,hem}),plain=(await geos(look))[2],start=plain.attributes.position.count;
  const B=b.attributes.position,ring=Array.from({length:16},(_,k)=>start+k),y=B.getY(start),R=await kit.rig(frame),cz=R.joints[R.names.indexOf('Hips')].z,pts=[];
  for(const g of [top,plain]){const Q=g.attributes.position,I=g.index;for(let t=0;t<I.count;t+=3){const v=[0,1,2].map(k=>I.getX(t+k));
   for(const h of [-0.02,-0.01,0,0.01,0.02])for(let e=0;e<3;e++){const i=v[e],j=v[(e+1)%3],yi=Q.getY(i)-y-h,yj=Q.getY(j)-y-h;if(yi*yj>0||yi===yj)continue;const u=yi/(yi-yj);pts.push([Q.getX(i)+(Q.getX(j)-Q.getX(i))*u,Q.getZ(i)+(Q.getZ(j)-Q.getZ(i))*u-cz]);}}}
  for(const i of ring){const a=Math.atan2(B.getX(i),B.getZ(i)-cz),r=Math.hypot(B.getX(i),B.getZ(i)-cz);let br=0;for(const [x,z] of pts){let d=Math.abs(Math.atan2(x,z)-a);d=Math.min(d,2*Math.PI-d);if(d<Math.PI/16)br=Math.max(br,Math.hypot(x,z));}
   const gap=r-br-(hem==='tunic'?0.012:0);if(gap>worst){worst=gap;where=`${frame}/${JSON.stringify(body)}/${skirt}/${hem}`;}}}
 ok('a hem meets the waist on every body (no gap)',worst<=0.02,`worst ${(worst*100).toFixed(1)} cm (${where})`);}
// #7940: seated, a hem drapes: every hem vertex lies within 9 cm of the body (2 cm off it, and a maxi's flare at its hem) (lap, thighs, shins, or across between the
// legs), and none hangs below the seat's top (the lowest point of the seated hips and thighs) other than along the shins
// and calves; slim and heavy, midi, maxi and tunic
{const {createRig}=await import(M+'app/engine-view/people.ts'),THREE=await import('three');
 const BODIES=[{shoulders:0.95,chest:0.93,hips:0.94,weight:0.86,build:0.94},{shoulders:1.06,chest:1.15,hips:1.2,weight:1.6,build:1.1}];let far=0,low=0,fw='',lw='';
 for(const frame of P('frame'))for(const body of BODIES)for(const [skirt,hem] of [['midi','auto'],['maxi','auto'],['none','tunic']]){
  const look={frame,top:'tank',bottom:'slacks',legs:'shorts',...body},[head,top,b,shoes]=await geos({...look,skirt,hem}),plain=(await geos(look))[2];
  const t=await kit.template({...look,skirt,hem}),r=createRig(t),clip=THREE.AnimationClip.findByName(t.gltf.animations,'Sitting_Idle_Loop');
  r.mixer.stopAllAction();const act=r.mixer.clipAction(clip);act.reset().setEffectiveWeight(1).play();act.time=0.5;r.mixer.update(0);r.holder.updateMatrixWorld(true);
  let mesh;r.holder.traverse(o=>{if(o.isSkinnedMesh)mesh=o;});const n0=head.attributes.position.count+top.attributes.position.count,h0=n0+plain.attributes.position.count,h1=n0+b.attributes.position.count,s1=h1+shoes.attributes.position.count;
  const at=i=>mesh.getVertexPosition(i,new THREE.Vector3()).applyMatrix4(mesh.matrixWorld),pts=[];
  // the body as points along its edges (2 cm apart): the top, the bottom (not the hem) and the shoes
  // (the bottom's own triangles, with those the hem covers: its vertices are still in the merged body at the same places)
  for(const [g,o] of [[top,head.attributes.position.count],[plain,n0],[shoes,h1]])for(let k=0;k<g.index.count;k+=3){const v=[0,1,2].map(j=>g.index.getX(k+j)+o);
   for(let e=0;e<3;e++){const a=at(v[e]),c=at(v[(e+1)%3]),m=Math.max(1,Math.ceil(a.distanceTo(c)/0.02));for(let s=0;s<m;s++)pts.push(a.clone().lerp(c,s/m));}}
  // and the span between the legs (each bottom vertex with its mirror image across the body's middle, joined): a hem
  // hung across spread knees lies there, as cloth does, and is not standing off the body
  {const P=plain.attributes.position,key=(x,y,z)=>[x,y,z].map(v=>Math.round(v*200)).join(','),by=new Map();for(let i=0;i<P.count;i++)by.set(key(P.getX(i),P.getY(i),P.getZ(i)),i);
   for(let i=0;i<P.count;i++){if(P.getX(i)<0.02)continue;const j=by.get(key(-P.getX(i),P.getY(i),P.getZ(i)));if(j===undefined)continue;const a=at(n0+i),c=at(n0+j);for(const f of [0.25,0.5,0.75])pts.push(a.clone().lerp(c,f));}}
  const knee=['L','R'].map(s=>r.model.getObjectByName('LowerLeg'+s).getWorldPosition(new THREE.Vector3())),kneeY=Math.max(...knee.map(k=>k.y)),kneeX=Math.min(...knee.map(k=>k.x));
  let seat=Infinity;for(const p of pts)if(p.y>kneeY-0.15&&p.x<kneeX-0.1)seat=Math.min(seat,p.y);
  for(let i=h0;i<h1;i++){const p=at(i);let d=Infinity;for(const q of pts)d=Math.min(d,p.distanceTo(q));
if(d>far){far=d;fw=`${frame}/${body.weight}/${skirt}/${hem}`;}if(p.y<seat){let back=Infinity;for(const q of pts)if(Math.abs(q.y-p.y)<0.04&&Math.abs(q.z-p.z)<0.2)back=Math.min(back,q.x);
    // under the seat's top, a hem may hang beside or behind the shins and calves it follows, never farther back (into the chair)
    if(p.x<back-0.03&&seat-p.y>low){low=seat-p.y;lw=`${frame}/${body.weight}/${skirt}/${hem}`;}}}}
 ok('seated, a hem drapes over the lap and shins',far<=0.09,`farthest ${(far*100).toFixed(1)} cm off the body (${fw})`);
 ok('seated, no hem hangs below the seat',low<=0.01,`lowest ${(low*100).toFixed(1)} cm under the seat's top (${lw})`);}
// #7940: standing and mid-stride, a midi or maxi covers the knees: at each knee vertex's height, the vertex lies inside the
// hem's cross-section there (its 16 columns cut at that height); slim and heaviest bodies, both frames
{const {createRig}=await import(M+'app/engine-view/people.ts'),THREE=await import('three');
 const BODIES=[{shoulders:0.95,chest:0.93,hips:0.94,weight:0.86,build:0.94},{shoulders:1.06,chest:1.15,hips:1.2,weight:1.6,build:1.1}];let out=0,total=0,where='';
 for(const frame of P('frame'))for(const body of BODIES)for(const skirt of ['midi','maxi'])for(const [pose,time] of [['stand',0.4],['walk',0.3],['walk',0.75]]){
  const look={frame,top:'tank',bottom:'slacks',legs:'shorts',...body},[head,top,b]=await geos({...look,skirt}),plain=(await geos(look))[2],rig=await kit.rig(frame);
  const t=await kit.template({...look,skirt}),r=createRig(t);if(pose==='walk'){r.idle.setEffectiveWeight(0);r.walk.setEffectiveWeight(1);r.walk.time=time;}else r.idle.time=time;r.mixer.update(0);r.holder.updateMatrixWorld(true);
  let mesh;r.holder.traverse(o=>{if(o.isSkinnedMesh)mesh=o;});const n0=head.attributes.position.count+top.attributes.position.count,h0=n0+plain.attributes.position.count,h1=n0+b.attributes.position.count,N=16,rings=(h1-h0)/N;
  const at=i=>mesh.getVertexPosition(i,new THREE.Vector3()).applyMatrix4(mesh.matrixWorld),hem=Array.from({length:rings},(_,q)=>Array.from({length:N},(_,k)=>at(h0+q*N+k)));
  const knee=rig.joints[rig.names.indexOf('LowerLegL')].y,PP=plain.attributes.position,legs=new Set(['UpperLegL','UpperLegR','LowerLegL','LowerLegR'].map(n=>rig.names.indexOf(n)));
  for(let i=0;i<PP.count;i++){if(Math.abs(PP.getY(i)-knee)>0.05)continue;let bw=-1,bb=0;for(let c=0;c<4;c++){const w=plain.attributes.skinWeight.getComponent(i,c);if(w>bw){bw=w;bb=plain.attributes.skinIndex.getComponent(i,c);}}if(!legs.has(bb))continue;
   const p=at(n0+i),poly=[];for(let k=0;k<N;k++)for(let q=1;q<rings;q++){const a=hem[q-1][k],c=hem[q][k];if((a.y-p.y)*(c.y-p.y)<=0&&a.y!==c.y){const u=(a.y-p.y)/(a.y-c.y);poly.push([a.x+(c.x-a.x)*u,a.z+(c.z-a.z)*u]);break;}}
   if(poly.length<N)continue;total++;let inside=false;for(let k=0,j=N-1;k<N;j=k++){const [xi,zi]=poly[k],[xj,zj]=poly[j];if((zi>p.z)!==(zj>p.z)&&p.x<(xj-xi)*(p.z-zi)/(zj-zi)+xi)inside=!inside;}
   if(!inside){out++;where=`${frame}/${body.weight}/${skirt}/${pose}@${time}`;}}}
 ok('standing and mid-stride, a midi or maxi covers the knees',out===0&&total>100,`${out} of ${total} knee vertices outside the hem${where?' ('+where+')':''}`);}
