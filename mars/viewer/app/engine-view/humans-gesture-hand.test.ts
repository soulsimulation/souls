// #6028: a one-hand gesture is drawn on the arm the world's record names, as a point is. A wave or a touch recorded on
// one hand raises that arm and leaves the other down; one whose take names no hand is drawn as it always was.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {templateFromGltf} from './people.ts';
import {CHARACTER_WIRE} from './character-wire.ts';
import {HumanViews, setHumanGround, type SampledHuman} from './humans.ts';
import {WAVE_CLIP_HAND} from './activity-poses.ts';

const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../public/modular/environment/', import.meta.url));
async function template(name: string) {
  const loader = new GLTFLoader();
  loader.register(() => ({name:'gesture-hand-test-material', loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const read = async (file:string) => {const b=await readFile(rigDir+'/'+file);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const wire=CHARACTER_WIRE[name as keyof typeof CHARACTER_WIRE];assert(wire);
  const mesh=await read(wire.mesh), clips=await read(wire.clips);
  mesh.animations=clips.animations;
  return {template:templateFromGltf(name,mesh),waveClip:!!THREE.AnimationClip.findByName(mesh.animations,'Wave')};
}

type Arm = {side:'left'|'right';palm:number[];shoulder:number[]};
test('a wave and a touch recorded on one hand are drawn on that arm; with no hand named, as before',async t=>{
  setHumanGround(()=>0);
  try {
    for(const name of Object.keys(CHARACTER_WIRE)){
      const {template:source,waveClip}=await template(name);
      // A handshake and a high-five stay on the right arm whatever hand is named (activity-poses.ts ONE_HAND_GESTURES).
      for(const activity of ['handshake','high-five'])await t.test(`${name} ${activity} on any hand: as before`,()=>{
        const views=new HumanViews();views.setTemplates([source]);
        const draw=(extra:Partial<SampledHuman>)=>{
          for(let step=0;step<=10;step++){views.setFrame([{id:'x',p:[1,0,-1],yaw:.4,walk:0,walkDist:0,activity,baseActivity:'idle',activityAge:step*.05,...extra}],40+step*.05);views.render(1);}
          return (views.bones().x.arms as Arm[]).map(a=>[...a.palm]);
        };
        try {assert.deepEqual(draw({gestureHand:'left'}),draw({}));assert.deepEqual(draw({gestureHand:'right'}),draw({}));} finally {views.clear();}
      });
      for(const activity of ['wave','touch'])for(const seated of [false,true])await t.test(`${name} ${activity}${seated?' seated':''}`,()=>{
        const views=new HumanViews();views.setTemplates([source]);
        const id=`hand-${name}-${activity}-${seated}`;
        // The palm's height above its shoulder, each arm: a wave at full weight (it eases in over 2 s), a touch at its reach.
        const draw=(extra:Partial<SampledHuman>)=>{
          for(let step=0;step<=(activity==='wave'?60:10);step++){
            views.setFrame([{id,p:[1,0,-1],yaw:.4,walk:0,walkDist:0,activity,baseActivity:seated?'sit':'idle',activityAge:step*.05,
              ...(seated?{seatHeight:.45}:{}),...extra}],40+step*.05);views.render(1);
          }
          const arms=views.bones()[id].arms as Arm[];
          return Object.fromEntries(arms.map(a=>[a.side,{lift:a.palm[1]-a.shoulder[1],palm:[...a.palm]}])) as Record<'left'|'right',{lift:number;palm:number[]}>;
        };
        try {
          const drawn={left:draw({gestureHand:'left'}),right:draw({gestureHand:'right'}),none:draw({})};
          t.diagnostic(JSON.stringify(Object.fromEntries(Object.entries(drawn).map(([k,v])=>[k,[v.left.lift.toFixed(3),v.right.lift.toFixed(3)]]))));
          for(const hand of ['left','right'] as const){
            const other=hand==='left'?'right':'left';
            assert(drawn[hand][hand].lift>drawn[hand][other].lift+.08,`${hand}: the ${hand} arm is the one raised (${drawn[hand][hand].lift} vs ${drawn[hand][other].lift})`);
          }
          // The same gesture either side: the raised palm about as high on the left as on the right (a standing left wave
          // is the rig's own Wave clip, a little lower than the pose).
          assert(Math.abs(drawn.left.left.lift-drawn.right.right.lift)<.12,'one gesture on either arm');
          // No hand named: the rig's Wave clip where it plays (standing), else the right-handed pose, as before.
          const before=activity==='wave'&&waveClip&&!seated?WAVE_CLIP_HAND:'right';
          for(const side of ['left','right'] as const)
            assert.deepEqual(drawn.none[side].palm,drawn[before][side].palm,`no hand named draws as the ${before} hand (${side} palm)`);
        } finally {views.clear();}
      });
    }
  } finally {setHumanGround(null);}
});
