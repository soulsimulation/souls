// Looks T7, CPU proof for two-tone hair (hair-tone.ts): every tone on kit and recipe hairstyles, both frames, keeps the
// triangle count, puts some (never all, never none) of the hair in the hair2 slot, never blends two slots in a triangle,
// and leaves facial hair alone. Run: node apps/web/test/humanoid-hair-tone.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+M)&&url.endsWith('.ts')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');
const L=await import('../src/humanoid/look.ts');
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const HAIR=[L.SLOTS.indexOf('hair'),L.SLOTS.indexOf('hairShade')],HAIR2=L.SLOTS.indexOf('hair2'),BEARD=L.SLOTS.indexOf('beard');
const head=async look=>(await kit['geometries'](L.resolveLook(look)))[0];
function count(g){const H=g.attributes.hinfo,I=g.index;const c={hair:0,hair2:0,beard:0,mixed:0};
 for(let t=0;t<I.count;t+=3){const s=[0,1,2].map(k=>H.getX(I.getX(t+k)));if(s[0]!==s[1]||s[1]!==s[2]){c.mixed++;continue;}if(HAIR.includes(s[0]))c.hair++;else if(s[0]===HAIR2)c.hair2++;else if(s[0]===BEARD)c.beard++;}return c;}
const tones=L.HUMANOID_PARAMS.hairTone.values.filter(t=>t!=='solid');let checked=0;const share={};
for(const frame of ['masc','fem'])for(const hair of ['short','bob','mohawk','woman-formal','crop','afro','long-straight','curly-shoulder','braid','locs','messy-bun']){
 const base={frame,face:frame==='fem'?'soft':'open',hair,facialHair:frame==='masc'?'beard':'none'},solid=await head(base),s0=count(solid);
 assert.equal(s0.hair2,0,`${hair}: solid has no hair2`);
 for(const hairTone of tones){
  const g=await head({...base,hairTone,hair2:'#ddc28e'}),c=count(g);
  assert.equal(g.index.count,solid.index.count,`${frame}/${hair}/${hairTone}: triangle count unchanged`);
  assert.equal(c.mixed,s0.mixed,`${frame}/${hair}/${hairTone}: no triangle blends two slots`);
  assert.equal(c.beard,s0.beard,`${frame}/${hair}/${hairTone}: facial hair untouched`);
  assert.equal(c.hair+c.hair2,s0.hair,`${frame}/${hair}/${hairTone}: only hair is repainted`);
  assert.ok(c.hair2>0&&c.hair>0,`${frame}/${hair}/${hairTone}: some hair in each tone (${c.hair2}/${s0.hair})`);
  (share[hairTone]??=[]).push(c.hair2/s0.hair);checked++;
 }}
ok('every tone keeps the triangle count, repaints only hair, and splits it',true,`${checked} looks; hair2 share ${Object.entries(share).map(([t,v])=>`${t} ${(Math.min(...v)*100).toFixed(0)}-${(Math.max(...v)*100).toFixed(0)} %`).join(', ')}`);
ok('a solid look is the same geometry as before (no hair2 slot)',count(await head({hair:'short'})).hair2===0);
console.log('humanoid-hair-tone: all ok');
