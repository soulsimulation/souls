// The walkable-tops step (#5906) measured on the shipped Mars deck models reproduces the floors their worlds already
// carry: every stepped-onto surface of the mesh-floor overlays (west racks, Freeside, Tool camp, Chiba and their
// revisions), and only those. Needs the GLBs (`pnpm assets:pull`).
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {resolve,dirname} from 'node:path';
import {fileURLToPath} from 'node:url';
import {modelTriangles,walkableTops,STEP_UP_MM} from './tops.mjs';

const root=resolve(dirname(fileURLToPath(import.meta.url)),'../..');
const overlays=JSON.parse(readFileSync(resolve(root,'packages/world-compiler/src/mesh-floor-overlays.json'),'utf8'));
const mm=v=>Math.round(v*1000);
const key=r=>`${r.top_mm}:${r.size_mm}:${r.at_mm}`;

for(const [hash,a] of Object.entries(overlays.assets)){
 test(`${a.name} (${a.source}): its stepped-onto tops are the floors its worlds carry`,async()=>{
  const {floors,higher}=walkableTops(await modelTriangles(resolve(root,a.source),a.box));
  const want=a.surfaces.filter(s=>mm(s.y)<=STEP_UP_MM).map(s=>{
   const xs=s.polygon.map(p=>mm(p[0])),zs=s.polygon.map(p=>mm(p[1]));
   const [x0,x1,z0,z1]=[Math.min(...xs),Math.max(...xs),Math.min(...zs),Math.max(...zs)];
   return {top_mm:mm(s.y),size_mm:[x1-x0,z1-z0],at_mm:[(x0+x1)/2,(z0+z1)/2]};
  });
  assert.ok(want.length>0,`${hash.slice(0,12)} has stepped-onto floors`);
  assert.deepEqual(floors.map(key).sort(),want.map(key).sort());
  for(const r of higher)assert.ok(r.top_mm>STEP_UP_MM,'a higher top is above two steps');
 });
}
