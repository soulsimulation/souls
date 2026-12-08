// Actual shipped GLB frame evidence; no renderer/browser/network/native world. The region half needed proof inputs that
// were never in the repository (public-scene-650.json, regions-boundaries.json): removed (#6363).
import assert from 'node:assert/strict';import {readFileSync} from 'node:fs';import {createHash} from 'node:crypto';import * as THREE from 'three';import {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {animalFacingYaw,agentAt} from '../../../mars/viewer/app/engine-view/content/assets/eden-imports/animals.ts';
import {HERDS} from '../../../mars/viewer/app/engine-view/content/assets/eden-imports/animal-plan.ts';
const bytes=readFileSync(new URL('../../../mars/viewer/public/modular/environment/eden-animals.glb',import.meta.url));
const gltf=await new Promise((ok,no)=>new GLTFLoader().parse(bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.byteLength),'',ok,no));gltf.scene.updateMatrixWorld(true);
const animalReport=[];
for(const [model,suffix] of [['dog',''],['cat','_1']]){const src=gltf.scene.getObjectByName(model),front=src.getObjectByName('IKFrontRight'+suffix).getWorldPosition(new THREE.Vector3()).add(src.getObjectByName('IKFrontLeft'+suffix).getWorldPosition(new THREE.Vector3())).multiplyScalar(.5),back=src.getObjectByName('IKBackRight'+suffix).getWorldPosition(new THREE.Vector3()).add(src.getObjectByName('IKBackLeft'+suffix).getWorldPosition(new THREE.Vector3())).multiplyScalar(.5),original=front.sub(back).setY(0).normalize();assert.ok(original.x>.99&&Math.abs(original.z)<.06,'actual original source model faces +X');
 const h=HERDS.find(h=>h.model===model);let count=0;
 for(let t=1000;t<3000;t+=.4){const [x,z,yaw,moving]=agentAt(h,h.id+'-0',t),next=agentAt(h,h.id+'-0',t+.001);if(!moving||!next[3])continue;const travel=new THREE.Vector3(next[0]-x,0,next[1]-z).normalize(),facing=original.clone().applyAxisAngle(new THREE.Vector3(0,1,0),animalFacingYaw(model,yaw));assert.ok(facing.dot(travel)>.99,'actual front faces displacement, never sideways');count++;}
 assert.ok(count>200);animalReport.push({model,actualForward:original.toArray(),movingSamples:count});
}
assert.equal(animalFacingYaw('pug',.4),.4,'unrelated +Z pack model unchanged');
console.log(JSON.stringify({animalGlbSha256:createHash('sha256').update(bytes).digest('hex'),animalReport}));
