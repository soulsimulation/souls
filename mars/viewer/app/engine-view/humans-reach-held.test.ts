// #8439: a hand that holds the thing reaches from where it holds it. A put's reach starts at the carry point the holding
// hand is drawn at (CARRY_HAND), and a take's ends there, never at a hanging hand: the arm and the thing it holds do not
// drop to the side and jump back as the reach begins or ends. An empty hand reaches from hanging, as before.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {templateFromGltf} from './people.ts';
import {CHARACTER_WIRE} from './character-wire.ts';
import {HumanViews, setHumanGround, type SampledHuman} from './humans.ts';

const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../public/modular/environment/', import.meta.url));
async function template(name: string) {
  const loader = new GLTFLoader();
  loader.register(() => ({name:'reach-held-test-material', loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const read = async (file:string) => {const b=await readFile(rigDir+'/'+file);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const wire=CHARACTER_WIRE[name as keyof typeof CHARACTER_WIRE];assert(wire);
  const mesh=await read(wire.mesh), clips=await read(wire.clips);
  mesh.animations=clips.animations;
  return templateFromGltf(name,mesh);
}

const Q=2**30;
const nativeHands={body:'native-body',kind:'souls:body@1',resources:[['souls:hand-left',2,1],['souls:hand-right',2,2]] as const};
/** A cup in the right hand (slot 2), as the world has it from a take's moment to a put's. */
const cup={nativeHands,heldEntries:{observedAt:1,entries:[{id:'cup',kind:'eden:cup@1',parent:'native-body',slot:2,pos:[0,0,0] as const,rot:[Q,0,0,0] as const}]}};
/** The counter's place the world names for the put, in front of the body and below its shoulder. */
const handAt:[number,number,number]=[1.35,.95,-1.45];

test('a holding hand starts its reach where it holds the thing, not hanging; an empty hand from hanging', async t => {
  setHumanGround(()=>0);
  try {
    for(const name of Object.keys(CHARACTER_WIRE)){
      const source=await template(name);
      await t.test(name,()=>{
        const views=new HumanViews();views.setTemplates([source]);
        // the cup's own picture, a small box gripped at its middle (the page's layer gives the real one)
        views.setHeldPictureFactory(()=>{const object=new THREE.Mesh(new THREE.BoxGeometry(.08,.1,.08),new THREE.MeshBasicMaterial());return {object,grip:[0,0,0],bounds:{min:[-.04,-.05,-.04],max:[.04,.05,.04]},dispose(){object.geometry.dispose();}};});
        // the right palm after a few frames of `extra` at age `age`
        const palm=(id:string,extra:Partial<SampledHuman>)=>{
          for(let step=0;step<=6;step++){views.setFrame([{id,p:[1,0,-1],yaw:.4,walk:0,walkDist:0,baseActivity:'idle',restAge:10,activity:'idle',...extra}],40+step*.05);views.render(1);}
          return new THREE.Vector3(...(views.bones()[id].arms as {side:string;palm:number[]}[]).find(a=>a.side==='right')!.palm);
        };
        try {
          const holding=palm('held',{...cup});
          // a reach just begun (its envelope at 0): the holding hand is where it holds the cup; an empty one hangs
          const start=palm('held-reach',{...cup,activity:'reach',activityAge:0,handAt,gestureHand:'right'});
          const hanging=palm('empty',{}), emptyStart=palm('empty-reach',{activity:'reach',activityAge:0,handAt,gestureHand:'right'});
          t.diagnostic(JSON.stringify({name,holding:holding.toArray().map(x=>+x.toFixed(3)),start:start.toArray().map(x=>+x.toFixed(3)),hanging:hanging.toArray().map(x=>+x.toFixed(3))}));
          assert(holding.distanceTo(hanging)>.12,`the carry point is not the hanging hand (${holding.distanceTo(hanging).toFixed(3)} m)`);
          assert(start.distanceTo(holding)<.06,`the reach starts where the hand holds the cup: ${start.distanceTo(holding).toFixed(3)} m away`);
          assert(emptyStart.distanceTo(hanging)<emptyStart.distanceTo(holding)/2,`an empty hand still reaches from hanging: ${emptyStart.distanceTo(hanging).toFixed(3)} m from it, ${emptyStart.distanceTo(holding).toFixed(3)} m from the carry point`);
          // at full reach, holding or not, the palm is drawn at the same place: where the world says
          const out=palm('held-out',{...cup,activity:'reach',activityAge:.5,handAt,gestureHand:'right'}), emptyOut=palm('empty-out',{activity:'reach',activityAge:.5,handAt,gestureHand:'right'});
          assert(out.distanceTo(emptyOut)<.01,`at full reach the holding hand is where an empty one is: ${out.distanceTo(emptyOut).toFixed(3)} m apart`);
        } finally {views.clear();}
      });
    }
  } finally {setHumanGround(null);}
});

test('a put starts and a take ends without the holding arm dropping to the side: frame by frame, as the page draws them', async t => {
  setHumanGround(()=>0);
  try {
    for(const name of Object.keys(CHARACTER_WIRE)){
      const source=await template(name);
      await t.test(name,()=>{
        const views=new HumanViews();views.setTemplates([source]);
        views.setHeldPictureFactory(()=>{const object=new THREE.Mesh(new THREE.BoxGeometry(.08,.1,.08),new THREE.MeshBasicMaterial());return {object,grip:[0,0,0],bounds:{min:[-.04,-.05,-.04],max:[.04,.05,.04]},dispose(){object.geometry.dispose();}};});
        // the right palm, each 20 Hz frame of a run of samples, as the page draws them one after another
        const run=(id:string,frames:Partial<SampledHuman>[])=>frames.map((extra,n)=>{
          views.setFrame([{id,p:[1,0,-1],yaw:.4,walk:0,walkDist:0,baseActivity:'idle',restAge:10,activity:'idle',heldArmKnown:true,...cup,...extra}],40+n*.05);views.render(1);
          return new THREE.Vector3(...(views.bones()[id].arms as {side:string;palm:number[]}[]).find(a=>a.side==='right')!.palm);
        });
        const reach=(age:number)=>({activity:'reach',activityAge:age,handAt,gestureHand:'right' as const});
        const largest=(palms:THREE.Vector3[])=>Math.max(...palms.slice(1).map((p,i)=>p.distanceTo(palms[i])));
        // a put: held at the carry point, then the reach out (the world's place of the thing it puts)
        const put=run('put',[...Array.from({length:10},()=>({})),...Array.from({length:8},(_,n)=>reach(n*.05))]);
        // a take's end: the reach back in, the thing in the hand, then held
        const take=run('take',[...Array.from({length:8},(_,n)=>reach(.85+n*.05)),...Array.from({length:12},()=>({}))]);
        // the hand goes between the carry point and the counter's place, both higher than a hanging hand: it never drops
        const floor=Math.min(put[0].y,handAt[1])-.05;
        t.diagnostic(JSON.stringify({name,floor:floor.toFixed(3),put:{lowest:Math.min(...put.map(p=>p.y)).toFixed(3),step:largest(put).toFixed(3)},take:{lowest:Math.min(...take.map(p=>p.y)).toFixed(3),step:largest(take).toFixed(3)}}));
        for(const [what,palms] of Object.entries({put,take}))palms.forEach((p,n)=>assert(p.y>=floor,`${what}, frame ${n}: the holding palm drops to ${p.y.toFixed(3)} m (it holds at ${put[0].y.toFixed(3)})`));
      } );
    }
  } finally {setHumanGround(null);}
});
