#!/usr/bin/env node
// A model's walkable tops (#5906), for any GLB: its upward-facing horizontal faces with enough area and headroom
// (`extractFloorPatches`, the rule the shipped mesh floors use), fitted as the viewer fits the model (base-centred,
// uniform scale on its largest axis to the def's box), written as an entry's `geometry.floors` rows
// (`{top_mm, size_mm: [x, z], at_mm: [x, z]}`, whole mm in the model's frame; docs/soul-actions/entry-format.md
// section 7). A top within two steps of the model's base (`STEP_UP_MM`, the engine's `sim::ground::scene` entrance
// rule) is stepped onto from the ground; a higher one is listed apart: it is floor only with a declared stair, ramp
// or ladder. Offline and read-only: it reads one GLB and prints JSON.
//
//   node tools/mesh-floors/tops.mjs <model.glb> [--box <w>,<h>,<d>]   (metres; without it the model's own size)
import {createRequire} from 'node:module';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {readdirSync} from 'node:fs';
import {extractFloorPatches} from './geometry.mjs';
import {isMain} from '../lib/is-main.mjs';

/** Two steps of 220 mm (sim::ground::STEP): the highest top a body steps onto from the ground. */
export const STEP_UP_MM = 440;

const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
let io=null;
async function reader(){
 if(io)return io;
 const req=createRequire(resolve(root,'apps/server/package.json'));
 const {NodeIO}=req('@gltf-transform/core');
 const {ALL_EXTENSIONS}=createRequire(req.resolve('@gltf-transform/functions'))('@gltf-transform/extensions');
 const pnpm=resolve(root,'node_modules/.pnpm'),meshopt=readdirSync(pnpm).filter(x=>x.startsWith('meshoptimizer@1.3.')).sort().pop();
 if(!meshopt)throw Error('pnpm store lacks meshoptimizer@1.3; install workspace dependencies first');
 const {MeshoptDecoder}=await import(resolve(pnpm,meshopt,'node_modules/meshoptimizer/index.js'));await MeshoptDecoder.ready;
 io=new NodeIO().registerExtensions(ALL_EXTENSIONS).registerDependencies({'meshopt.decoder':MeshoptDecoder});
 return io;
}
const mul=(m,v)=>[m[0]*v[0]+m[4]*v[1]+m[8]*v[2]+m[12],m[1]*v[0]+m[5]*v[1]+m[9]*v[2]+m[13],m[2]*v[0]+m[6]*v[1]+m[10]*v[2]+m[14]];

/** The model's triangles in metres, fitted as the viewer fits it: base-centred, scaled uniformly on its largest axis
 *  to `box[axis]` (its own size when no box is given). */
export async function modelTriangles(path,box=null){
 const doc=await (await reader()).read(path),triangles=[];let min=[Infinity,Infinity,Infinity],max=[-Infinity,-Infinity,-Infinity];
 for(const node of doc.getRoot().listNodes())for(const primitive of node.getMesh()?.listPrimitives()??[]){
  if(primitive.getMode()!==4)continue;const pos=primitive.getAttribute('POSITION'),idx=primitive.getIndices();if(!pos)continue;const matrix=node.getWorldMatrix(),n=idx?idx.getCount():pos.getCount();
  for(let k=0;k+2<n;k+=3){const points=[0,1,2].map(j=>mul(matrix,pos.getElement(idx?idx.getScalar(k+j):k+j,[])));for(const p of points)for(let j=0;j<3;j++){min[j]=Math.min(min[j],p[j]);max[j]=Math.max(max[j],p[j]);}triangles.push({node:node.getName(),points});}
 }
 const ext=min.map((v,i)=>max[i]-v),axis=ext.indexOf(Math.max(...ext));
 const scale=box?box[axis]/ext[axis]:1,origin=[(min[0]+max[0])/2,min[1],(min[2]+max[2])/2];
 for(const t of triangles)t.points=t.points.map(p=>p.map((v,i)=>(v-origin[i])*scale));
 return triangles;
}

const mm=v=>Math.round(v*1000);
/** One rectangle (metres, `[[x0,z0],[x1,z0],[x1,z1],[x0,z1]]`) at height `y` as a `geometry.floors` row. */
function row(y,rect){
 const xs=rect.map(p=>mm(p[0])),zs=rect.map(p=>mm(p[1]));
 const [x0,x1,z0,z1]=[Math.min(...xs),Math.max(...xs),Math.min(...zs),Math.max(...zs)];
 return {top_mm:mm(y),size_mm:[x1-x0,z1-z0],at_mm:[(x0+x1)/2,(z0+z1)/2]};
}

/** The walkable tops of `triangles` (metres, model frame): `floors`, the rows a body steps onto from the ground (top
 *  above the base by no more than `STEP_UP_MM`, and not below it by more than 50 mm), and `higher`, the rows that need
 *  a declared stair, ramp or ladder. */
export function walkableTops(triangles,opts={}){
 const {patches}=extractFloorPatches(triangles,opts),floors=[],higher=[];
 for(const p of patches){
  const rows=p.polygons.map(rect=>row(p.y,rect)).filter(r=>r.size_mm[0]>0&&r.size_mm[1]>0);
  if(mm(p.y)>=-50&&mm(p.y)<=STEP_UP_MM)floors.push(...rows);else if(mm(p.y)>STEP_UP_MM)higher.push(...rows);
 }
 const order=(a,b)=>a.top_mm-b.top_mm||a.at_mm[0]-b.at_mm[0]||a.at_mm[1]-b.at_mm[1];
 return {floors:floors.sort(order),higher:higher.sort(order)};
}

if(isMain(import.meta.url)){
 const args=process.argv.slice(2),path=args.find(a=>!a.startsWith('--')),b=args.indexOf('--box');
 if(!path){console.error('usage: node tools/mesh-floors/tops.mjs <model.glb> [--box <w>,<h>,<d>]');process.exit(2);}
 const box=b>=0?args[b+1].split(',').map(Number):null;
 console.log(JSON.stringify(walkableTops(await modelTriangles(resolve(path),box))));
}
