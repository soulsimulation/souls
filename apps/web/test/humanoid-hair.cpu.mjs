// Looks T3, CPU proof for recipe hairstyles (hair.ts): every style × texture × frame composes within the kit's largest
// hairstyle (3,124 triangles, counted after texture), merges into the head (one draw, one material), drops its cap and
// fringe under a hat, and closes the open back of a women's-pack face. Run: node apps/web/test/humanoid-hair.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');
const L=await import('../src/humanoid/look.ts');const H=await import('../src/humanoid/hair.ts');const {LONG_STYLES,HAIR_DESCRIPTIONS:LONG_DESCRIPTIONS}=await import('../src/humanoid/hair-long.ts');
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const manifest=JSON.parse(readFileSync(M+'public/modular/humanoid/kit.json','utf8'));
const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const KIT_MAX=Math.max(...Object.values(manifest.parts.hair).map(p=>p.tris));
const recipes=L.HUMANOID_PARAMS.hair.values.filter(v=>!L.KIT_HAIR.includes(v));
ok('every recipe style in the enum has a recipe and a description',recipes.length>=12&&recipes.every(s=>H.HAIR_STYLES[s]&&H.HAIR_DESCRIPTIONS[s]||LONG_STYLES[s]&&LONG_DESCRIPTIONS[s]),recipes.join('/'));
ok('the kit\'s hairstyles are unchanged and come before bald',L.KIT_HAIR.length===19&&L.KIT_HAIR.at(-1)==='bald');
// budget: style × texture × frame, on a full-skull face and an open-backed one
let max=0,where='';
for(const frame of ['masc','fem'])for(const face of ['open','woman-punk','soft'])for(const hair of recipes)for(const hairTexture of H.HAIR_TEXTURES){
 const look={frame,face,hair,hairTexture},bald=await kit.tris({frame,face,hair:'bald'}),t=await kit.tris(look)-bald;if(t>max){max=t;where=`${frame}/${face}/${hair}/${hairTexture}`;}
 assert.ok(t>0,`${where} adds hair`);}
ok(`every style × texture × frame ≤ ${KIT_MAX} tris (the kit's largest hairstyle)`,max<=KIT_MAX,`max ${max} (${where})`);
// the heaviest look stays the heaviest: a recipe style never makes a look heavier than the same look with the kit's largest hair
{const base={frame:'masc',face:'farmer',top:'farmer',hat:'none',glasses:'round',bag:'backpack',facialHair:'beard',scarf:'scarf',gloves:'gloves',jewellery:'both'};
 const heavy=await kit.tris({...base,hair:'adventurer'});let worst=0;for(const hair of recipes)worst=Math.max(worst,await kit.tris({...base,hair,hairTexture:'coily'}));
 ok('no recipe look heavier than the same look with the kit\'s heaviest hair',worst<=heavy,`${worst} ≤ ${heavy}`);}
// one draw, one material, palette hair slot
{const t=await kit.template({hair:'afro',hairTexture:'coily'});let draws=0;const mats=new Set();t.gltf.scene.traverse(o=>{if(o.isMesh){draws++;mats.add(o.material);}});
 ok('a recipe style merges into the body (one draw, one material)',draws===1&&mats.size===1);}
// under a hat the cap and fringe are left out (until T2's hat table); an open-backed face keeps its skin band
{const t=async l=>kit.tris(l);
 for(const hat of ['cap','beanie','sunhat'])ok(`under a ${hat}, crop draws no cap`,await t({hair:'crop',hat})===await t({hair:'bald',hat}));
 const shellBald=await t({frame:'fem',face:'woman-punk',hair:'bald',hat:'beanie'}),shellCrop=await t({frame:'fem',face:'woman-punk',hair:'crop',hat:'beanie'});
 ok('an open-backed face under a hat keeps the skin band over the back of its head',shellCrop>shellBald,`${shellBald} -> ${shellCrop}`);}
// texture changes geometry (not the triangle count) and old looks keep their keys
{const g=async l=>{const t=await kit.template(l);let p;t.gltf.scene.traverse(o=>{if(o.isMesh)p=o.geometry.attributes.position.array;});return p;};
 const a=await g({hair:'crop'}),b=await g({hair:'crop',hairTexture:'curly'});
 ok('texture moves the hair, keeps the triangle count',a.length===b.length&&a.some((v,i)=>v!==b[i]));
 ok('a kit hairstyle ignores texture (recipe styles only)',(await kit.tris({hair:'short',hairTexture:'coily'}))===(await kit.tris({hair:'short'})));}
console.log('humanoid-hair: all ok');
