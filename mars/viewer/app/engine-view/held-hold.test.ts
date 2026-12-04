import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {templateFromGltf} from './people.ts';
import {HumanViews, setHumanGround} from './humans.ts';
import {CHARACTER_WIRE} from './character-wire.ts';
import {curlHand, palm, type Arm} from './rig.ts';
import {applyOpenHand, handFrame, headAxesOf, mouthOf, openHandOf, restOnPalm, restsOnPalm, sipWeight, solidOf} from './held-hold.ts';

/** The soup bowl's drawn shell (content/kinds/food/soup_bowl.json's lathe), in metres. */
const bowl = () => new THREE.Mesh(new THREE.LatheGeometry([[0,0],[65,0],[120,100],[107,100],[57,14],[0,14]].map(([r,y]) => new THREE.Vector2(r/1000,y/1000)),10),new THREE.MeshBasicMaterial());

test('a kind rests on the palm only when its grip is on its underside',()=>{
  assert.equal(restsOnPalm([0,0,0],0),true);
  assert.equal(restsOnPalm([0,.0009,0],0),true);
  assert.equal(restsOnPalm([.12,.06,0],0),false,'the bowl\'s old side grip');
  assert.equal(restsOnPalm([0,.05,0],-.01),false);
});

test('the sip weight follows the recorded consume phases and lowers from a cut',()=>{
  const move={start:1_000_000,ends:[1_800_000,3_000_000,3_600_000]};
  assert.equal(sipWeight(move,900_000),0);assert.equal(sipWeight(move,1_400_000),.5);assert.equal(sipWeight(move,1_800_000),1);
  assert.equal(sipWeight(move,2_900_000),1);assert.equal(sipWeight(move,3_300_000),.5);assert.equal(sipWeight(move,3_600_000),0);
  const cut={...move,ended:{at:1_400_000}};
  assert.equal(sipWeight(cut,1_400_000),.5);assert.equal(sipWeight(cut,1_550_000),.25);assert.equal(sipWeight(cut,1_700_000),0);
  assert.ok(Math.abs(sipWeight(cut,1_400_000-.05)-sipWeight(cut,1_400_000+.05))<1e-6);
});

test('hand frame, open hand, rest on the palm and the mouth on both production rigs',async()=>{
  const loader=new GLTFLoader();loader.register(()=>({name:'held-hold-test-material',loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const root=process.env.HUMAN_RIG_DIR??new URL('../../public/modular/environment/',import.meta.url).pathname;
  const read=async(name:string)=>{const b=await readFile(root+'/'+name);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  setHumanGround(()=>0);
  try {
    for (const model of ['woman','casual'] as const) {
      const mesh=await read(CHARACTER_WIRE[model].mesh);mesh.animations=(await read(CHARACTER_WIRE[model].clips)).animations;
      const views=new HumanViews();views.setTemplates([templateFromGltf(model,mesh)]);
      views.setFrame([{id:'rig',p:[1,0,2],yaw:.7,walk:0,walkDist:0,activity:'idle'}],10);views.render(1);
      const holder=views.bodyObject('rig')!,v=(views as unknown as {views:Map<string,{arms:Arm[];spine?:{head?:THREE.Object3D}}>}).views.get('rig')!;
      for (const arm of v.arms) {
        const label=model+' '+(arm.side>0?'left':'right'),bones=[...arm.fingers,...arm.thumb],q0=bones.map(b=>b.quaternion.clone());
        const restore=()=>{bones.forEach((b,i)=>b.quaternion.copy(q0[i]));holder.updateMatrixWorld(true);};
        // A2: the open hand is the same from any pose, and leaves the bones as they were
        const open=openHandOf(arm,holder)!;assert.ok(open);
        bones.forEach((b,i)=>assert.deepEqual(b.quaternion.toArray(),q0[i].toArray(),label+' bones restored'));
        curlHand(arm,.8);holder.updateMatrixWorld(true);
        assert.deepEqual(openHandOf(arm,holder)!.map(q=>q.toArray()),open.map(q=>q.toArray()),label+' open hand independent of the current fingers');
        applyOpenHand(arm,open);holder.updateMatrixWorld(true);
        const {N}=handFrame(arm),p=palm(arm,new THREE.Vector3());
        const tips=[3,7,11,15].map(i=>arm.fingers[i].getWorldPosition(new THREE.Vector3()).sub(p).dot(N)*1000);
        assert.ok(tips.every(t=>Math.abs(t)<15),label+' open fingers lie near the palm plane '+tips.map(t=>t.toFixed(1)));
        // A1: from the open hand, curling closes Middle4 toward +N (the clip's relaxed hand is already curled past
        // its palm, where more curl moves the tip back toward the wrist)
        const tip=arm.fingers[7].getWorldPosition(new THREE.Vector3());
        curlHand(arm,.3);holder.updateMatrixWorld(true);
        const moved=arm.fingers[7].getWorldPosition(new THREE.Vector3()).sub(tip).dot(N);
        assert.ok(moved>.005,label+' curl moves Middle4 toward +N '+moved);
        applyOpenHand(arm,open);holder.updateMatrixWorld(true);
        // A3: the bowl rests 29 to 31 mm above the palm point along the palm side, its up the palm side
        const solid=solidOf(bowl()),rest=restOnPalm(arm,holder,[0,0,0],solid),world=arm.hand.matrixWorld.clone().multiply(rest);
        const height=new THREE.Vector3().setFromMatrixPosition(world).sub(p).dot(N)*1000;
        assert.ok(height>=29&&height<=31,label+' seat height '+height.toFixed(2)+' mm');
        const up=new THREE.Vector3(0,1,0).applyQuaternion(new THREE.Quaternion().setFromRotationMatrix(world));
        assert.ok(up.dot(N)>Math.cos(.5*Math.PI/180),label+' the bowl\'s up is the palm side '+up.dot(N));
        console.log('rest on palm',label,'height mm',height.toFixed(2),'open fingertips mm',tips.map(t=>t.toFixed(1)).join(' '));
        restore();
      }
      // A5: the mouth is the face's skin in front of the head bone
      const head=v.spine!.head!,mouth=mouthOf(holder,head)!,axes=headAxesOf(holder,head)!;assert.ok(mouth&&axes);
      const front=mouth.clone().multiply(new THREE.Vector3().setFromMatrixScale(head.matrixWorld)).dot(axes.forward);
      assert.ok(front>=.100&&front<=.115,model+' mouth '+(front*1000).toFixed(1)+' mm in front of the head bone');
      console.log('mouth',model,(front*1000).toFixed(1),'mm');
      views.clear();
    }
  } finally { setHumanGround(null); }
});
