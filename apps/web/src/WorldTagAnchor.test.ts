// #7054: a Soul's name plate and speech bubble hang on its drawn body (its Head bone, a floater's drawn top), never on a
// second reading of the world's positions. Real production rig and clips, drawn by the page's own HumanViews.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import * as THREE from 'three';
import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {HumanViews,setHumanGround,type SampledHuman} from '../../../mars/viewer/app/engine-view/humans.ts';
import {templateFromGltf} from '../../../mars/viewer/app/engine-view/people.ts';
import {floaterPose} from '../../../mars/viewer/engine/bodies/pose.ts';
import {DrawnHeads,FLOATER_GAP,tagPlace} from './WorldTagAnchor.ts';
import {plateAnchor,seatedPlate} from './WorldLabels.ts';
import {bubbleLift} from './dialogue-speaking.ts';

async function template(){
  const loader=new GLTFLoader();
  loader.register(()=>({name:'tag-anchor-test-material',loadMaterial:async()=>new THREE.MeshStandardMaterial()}));
  const root=fileURLToPath(new URL('../../../mars/viewer/public/modular/environment/',import.meta.url));
  const read=async(name:string)=>{const b=await readFile(root+name);return loader.parseAsync(b.buffer.slice(b.byteOffset,b.byteOffset+b.byteLength),'');};
  const mesh=await read('animated-casual.mesh.glb'),clips=await read('clips-ual.glb');mesh.animations=clips.animations;
  return templateFromGltf('casual',mesh);
}
const flat=(a:readonly number[],b:readonly number[])=>Math.hypot(a[0]-b[0],a[2]-b[2]);
/** What LiveWorld does with a TagPlace: the plate's anchor (C2: under the body at the ring's near edge; over the head seated). */
function plateOf(place:ReturnType<typeof tagPlace>,eye:{x:number;z:number}){
  if(place.over!==null)return [place.plateGround[0],place.over,place.plateGround[2]];
  const p=plateAnchor(place.plateGround,eye,{x:0,z:1},.45);
  return [p[0],place.under===null?p[1]:Math.max(p[1],place.under-FLOATER_GAP),p[2]];
}

test('a walking, seated and waving Soul: its plate and bubble hang on its drawn head at every frame',async()=>{
  setHumanGround(()=>0);
  const views=new HumanViews();views.setTemplates([await template()]);
  // the page draws this body in a frame of its own (a boat's bob and roll, a ride's car: v2-engine/drawn-frame.ts):
  // 3 m from the world's point, as the takes for #7010 showed tags and bodies apart
  const frame=new THREE.Group();frame.position.set(3,0,-1);frame.add(views.group);frame.updateMatrixWorld(true);
  const heads=new DrawnHeads(),id='tag-anchor-walker',eye={x:0,z:-12};
  try{
    let worst=0;
    for(let i=0;i<=60;i++){
      const t=i*.05,seated=i>=40,activity=seated?'sit':i>=30?'wave':'walk';
      const p:[number,number,number]=seated?[2.4,0,0]:[i*.08,0,0];  // walking 1.6 m/s along x, then waving, then on a seat
      const s:SampledHuman={id,p,yaw:0,walk:activity==='walk'?1:0,walkDist:p[0],activity,activityAge:t-(seated?2:i>=30?1.5:0),...(seated?{baseActivity:'sit',seatHeight:.465}:{})};
      views.setFrame([s],t);views.render(1);
      const head=views.bodyObject(id)!.getObjectByName('Head')!.getWorldPosition(new THREE.Vector3());
      const sat=seatedPlate(activity,seated?.465:undefined);
      const place=tagPlace(heads.place(views.bodyObject(id),null,t*1000),p,{bubble:bubbleLift(activity),seated:sat},false);
      const plate=plateOf(place,eye);
      // the plate's ground point and the bubble are under and over the drawn head, not the world's point 3 m away
      worst=Math.max(worst,flat(place.plateGround,head.toArray()),flat(place.bubble,head.toArray()));
      assert.ok(flat(p,head.toArray())>2.5,`the body is drawn away from its world point (${flat(p,head.toArray()).toFixed(2)} m)`);
      assert.ok(place.bubble[1]>head.y+.2&&place.bubble[1]<head.y+.6,`${activity} at ${t.toFixed(2)} s: the bubble ${(place.bubble[1]-head.y).toFixed(2)} m over the head bone`);
      if(seated){
        // the seated plate's bottom just over the drawn head (24 Nov), within the old seat + 1.1 m by 0.25 m
        assert.ok(plate[1]>head.y+.3&&plate[1]<head.y+.6,`seated plate ${(plate[1]-head.y).toFixed(2)} m over the head bone`);
        assert.ok(Math.abs(plate[1]-(.465+1.1))<.25,`seated plate at ${plate[1].toFixed(2)} m`);
      }else{
        // under the body (C2): at the ring's near edge from the ground under the drawn head
        assert.ok(Math.abs(flat(plate,head.toArray())-.45)<1e-6&&plate[1]===0,`plate ${plate.map(v=>v.toFixed(2))} for a head at ${head.toArray().map(v=>v.toFixed(2))}`);
        if(activity!=='sit')assert.ok(head.y>1.3&&head.y<1.8,`standing head bone at ${head.y.toFixed(2)} m`);
      }
    }
    assert.ok(worst<1e-6,`the tag left the drawn head by ${worst} m`);
  }finally{setHumanGround(null);}
});

test('a moving floater: its plate hangs under its drawn body and its bubble over it, not on the ground it hovers over',()=>{
  const heads=new DrawnHeads(),holder=new THREE.Group(),body={family:'floater' as const,radius:.35,hoverHeight:1.4},eye={x:0,z:-12};
  new THREE.Scene().add(holder);
  for(let i=0;i<=40;i++){
    const tick=i*3,ground:[number,number,number]=[i*.1,.2,0];
    const q=floaterPose('tag-floater',{p:ground,yaw:0},body,tick,.05,2);  // as floaters.ts poses its holder
    holder.position.set(q.p[0],q.p[1],q.p[2]);
    const place=tagPlace(heads.place(holder,body.radius,tick*50),ground,{bubble:body.hoverHeight+body.radius+.15,seated:null},true);
    const plate=plateOf(place,eye);
    assert.ok(flat(place.plateGround,q.p)<1e-9&&flat(place.bubble,q.p)<1e-9);
    assert.ok(Math.abs(place.bubble[1]-(q.p[1]+body.radius+FLOATER_GAP))<1e-9,'the bubble over the drawn top');
    assert.ok(Math.abs(plate[1]-(q.p[1]-body.radius-FLOATER_GAP))<1e-9&&plate[1]>ground[1]+.5,`the plate under the drawn body at ${plate[1].toFixed(2)} m, not on the ground (${ground[1]} m)`);
  }
});

test('no body drawn (none yet, or hidden): the world point and the old heights stand in',()=>{
  const heads=new DrawnHeads(),hidden=new THREE.Group(),p:[number,number,number]=[1,.5,2];hidden.visible=false;
  for(const root of [null,undefined,hidden,new THREE.Group()/* a model still loading: no Head bone */]){
    const d=heads.place(root,null,0);assert.equal(d,null);
    assert.deepEqual(tagPlace(d,p,{bubble:1.9,seated:null},false),{plateGround:p,under:null,over:null,bubble:[1,2.4,2]});
    assert.deepEqual(tagPlace(d,p,{bubble:1.35,seated:1.5},false),{plateGround:p,under:null,over:2,bubble:[1,2,2]});
  }
});
