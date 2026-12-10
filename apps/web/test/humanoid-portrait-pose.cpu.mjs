// humanoid@2 CPU portrait, posed and turned (#7422): with yaw 0 and no clip the three presets' portrait, full and side
// renders are today's bytes (their sha256 as recorded before the pose option existed), so AUTO_PORTRAIT_STYLE and stored
// portraits do not change; a yaw or a clip changes the picture. Run: node apps/web/test/humanoid-portrait-pose.cpu.mjs
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';import {createHash} from 'node:crypto';
const ROOT=new URL('../../../',import.meta.url).pathname,M=ROOT+'mars/viewer/';
{const {registerHooks,createRequire}=await import('node:module');const esbuild=createRequire(new URL('../package.json',import.meta.url))('esbuild');
 registerHooks({load(url,ctx,next){if(url.startsWith('file://'+ROOT)&&url.endsWith('.ts')&&!url.includes('/node_modules/')){const src=readFileSync(new URL(url),'utf8');return {format:'module',source:esbuild.transformSync(src,{loader:'ts',format:'esm'}).code,shortCircuit:true};}return next(url,ctx);}});}
const {GLTFLoader}=await import('three/addons/loaders/GLTFLoader.js');
const {HumanoidKit}=await import('../src/humanoid/compose.ts');const {humanoidPortraitPNG}=await import('../src/humanoid/portrait.ts');
const kit=new HumanoidKit(new GLTFLoader(),'/modular/humanoid/',async url=>{const b=readFileSync(M+'public'+url);return b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength);});
const sha=b=>createHash('sha256').update(b).digest('hex'),ok=(name,v,detail='')=>{assert.ok(v,name+' '+detail);console.log('ok',name,detail);};
const TODAY={
 casual:{portrait:'52aeb7e7a3efb43032afddc24fb7a06dea2212a021a173cb8f9d1e3d927b2c63',full:'08a2d90f17519a9f3f9063d153444cbbdbd6e8eaf541a185ebe8c89014cc3b89',side:'f2b3c03625f1706d341fd78c7bbba873c532f86744dee722dfa1ffedf7f9ae78'},
 // casual side moved on purpose: the kit's `short` lost its false ponytail (hair.ts KIT_HAIR_TRIM); portrait and full keep their bytes
 punk:{portrait:'1c210415f06ed4d65b028cd6e55652bf3ce0c4d11c5f4fc233f1e8a901ad631d',full:'5987d318f609667e8c3f3289d1a228261a73e3624f089bd4cb3679a94c9845c8',side:'e251b65d589d1adbe1ffe94d42ef3239347011bb0e356d78582c741f6ac6b8a0'},
 woman:{portrait:'ae683065f015eb4151eb8142f82c500e499edec799c87c9e6cbc88d2174b4ea5',full:'65d6172b7201f4845e1768b39e5b743dc1cd0ddb06dbf8ff7ce5e9da8ddf2a10',side:'586cd6681445114a6b766efae53e9a8f61e441b0750f4f3e93cd78eea5da4ce7'},
};
for(const [preset,views] of Object.entries(TODAY))for(const [view,hash] of Object.entries(views)){
 const plain=sha(await humanoidPortraitPNG(kit,{preset},256,view)),zero=sha(await humanoidPortraitPNG(kit,{preset},256,view,'',{yaw:0}));
 ok(`${preset} ${view}: yaw 0 is today's bytes`,plain===hash&&zero===hash,plain.slice(0,12));}
const base=sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full'));
ok('yaw 35 turns the view',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{yaw:35}))!==base);
ok('a clip poses the body',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{clip:'Sitting_Idle_Loop',time:1}))!==base);
await assert.rejects(humanoidPortraitPNG(kit,{preset:'casual'},64,'full','',{clip:'NoSuchClip'}),/no clip NoSuchClip/);ok('an unknown clip is refused by name',true);
