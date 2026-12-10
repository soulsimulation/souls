// humanoid@2 CPU portrait, posed and turned (#7422): with yaw 0 and no clip the three presets' portrait, full and side
// renders are the unposed bytes, so AUTO_PORTRAIT_STYLE and stored
// portraits do not change; a yaw or a clip changes the picture. Run: node apps/web/test/humanoid-portrait-pose.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';import {createHash} from 'node:crypto';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+ROOT)&&url.endsWith('.ts')&&!url.includes('/node_modules/')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');const {humanoidPortraitPNG}=await import('../src/humanoid/portrait.ts');
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const sha=b=>createHash('sha256').update(b).digest('hex'),ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
// Each preset and view: yaw 0 draws the same bytes as no pose, so AUTO_PORTRAIT_STYLE and stored portraits do not change.
// No recorded hashes: the PNG bytes differ between machines (a workstation and CI disagreed), so only same-run bytes compare.
for(const preset of ['casual','punk','woman'])for(const view of ['portrait','full','side']){
 const plain=sha(await humanoidPortraitPNG(kit,{preset},256,view)),zero=sha(await humanoidPortraitPNG(kit,{preset},256,view,'',{yaw:0}));
 ok(`${preset} ${view}: yaw 0 is the unposed bytes`,plain===zero,plain.slice(0,12));}
const base=sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full'));
ok('yaw 35 turns the view',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{yaw:35}))!==base);
ok('a clip poses the body',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{clip:'Sitting_Idle_Loop',time:1}))!==base);
await assert.rejects(humanoidPortraitPNG(kit,{preset:'casual'},64,'full','',{clip:'NoSuchClip'}),/no clip NoSuchClip/);ok('an unknown clip is refused by name',true);
