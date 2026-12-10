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
 // all moved on purpose in the looks fix round: weight 1 now fills the limbs (compose.ts), the default `short` hair lost its
 // false ponytail (hair.ts KIT_HAIR_TRIM) and the beard was rebuilt (beard.ts)
 casual:{portrait:'65ce5f4b05cf908eb8520a78f62c16e409dab19d30dd0c4afe53aa6fb1ce1f8d',full:'66f2f9f67420e97415c3d0921336d424b0f4a5b7c1bd490bf3674b332f937dce',side:'69fab7b6fde84288d221619039467912571b63329e358edf3be280dd41ab7782'},
 punk:{portrait:'34670ea10a2a366e5105a27d1283655e78ea58daab5cd27cd08563822ce5dea8',full:'ffd7987dc9e517a2d3e95468fbc8de2abcecb75ffdd76198025abb5758f4b876',side:'6a8da61c74bf887f2a1a8f19a40dcf1ee3ec47fc2efdbe77b507435fab0ee047'},
 woman:{portrait:'cc8a0c2e3d9a587e30eea6bd3cd39fb05b9148666159bd041042a8a65a89525a',full:'5786a2e74a70ae791c8a78b597fe02ae1aa0226d8a5f351ffdeb1cb1fef27003',side:'b3d691f3e21deb3aefba7fef12dc0bd63b0a4b65937c74a33de7742961123e71'},
};
for(const [preset,views] of Object.entries(TODAY))for(const [view,hash] of Object.entries(views)){
 const plain=sha(await humanoidPortraitPNG(kit,{preset},256,view)),zero=sha(await humanoidPortraitPNG(kit,{preset},256,view,'',{yaw:0}));
 ok(`${preset} ${view}: yaw 0 is today's bytes`,plain===hash&&zero===hash,plain.slice(0,12));}
const base=sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full'));
ok('yaw 35 turns the view',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{yaw:35}))!==base);
ok('a clip poses the body',sha(await humanoidPortraitPNG(kit,{preset:'casual'},256,'full','',{clip:'Sitting_Idle_Loop',time:1}))!==base);
await assert.rejects(humanoidPortraitPNG(kit,{preset:'casual'},64,'full','',{clip:'NoSuchClip'}),/no clip NoSuchClip/);ok('an unknown clip is refused by name',true);
