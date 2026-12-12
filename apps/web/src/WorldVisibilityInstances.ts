import * as THREE from 'three';
const instanceRaycast=THREE.InstancedMesh.prototype.raycast,meshRaycast=THREE.Mesh.prototype.raycast,matrixAt=THREE.InstancedMesh.prototype.getMatrixAt,vertexAt=THREE.Mesh.prototype.getVertexPosition;
// Instances are visited through spatially grouped chunks. Each chunk sphere
// encloses its members' spheres, so rejecting a chunk never rejects a member
// the per-instance test would have kept.
type Chunk={sphere:THREE.Sphere;members:number[]};
// Rays visit instances through a sphere tree: each node sphere encloses its
// members' spheres (outward pad), so rejecting a node never rejects a member
// the per-instance test would have kept. Leaves list instance indices.
type Tree={nodes:Float64Array;left:Int32Array;right:Int32Array;start:Int32Array;count:Int32Array;order:Int32Array};
type Cache={geometry:THREE.BufferGeometry;array:Float32Array;count:number;world:number[];local:Float32Array;localBits:Uint32Array;sphere:number[];matrices:THREE.Matrix4[];spheres:THREE.Sphere[];chunks:Chunk[];tree:Tree};
const CHUNK=16,CELL=6,LEAF=4,MESH_CAP=65536,TOTAL_CAP=262144,CELL_MIN_TRIANGLES=256,CELL_TRIANGLES=48;
// Large static single-material meshes are split into local-space cells. Each
// cell is a subset index over the SAME attributes and is raycast by stock
// Mesh.raycast, so per-triangle results (side, distance, point, uv) match.
type Cell={box:THREE.Box3;geometry:THREE.BufferGeometry};
type Cells={geometry:THREE.BufferGeometry;index:THREE.BufferAttribute|null;indexVersion:number;position:THREE.BufferAttribute|THREE.InterleavedBufferAttribute;positionVersion:number;start:number;count:number;cells:Cell[];plan?:CellPlan};
// #7948: a mesh's cells by their boxes' local XZ squares, so a finite segment tests only the cells under its own box.
type CellPlan={x0:number;z0:number;sx:number;sz:number;nx:number;nz:number;start:Int32Array;items:Int32Array;mark:Uint32Array;gen:number;picked:number[]};
const PLAN_MIN=32;
function planOf(cells:readonly Cell[]):CellPlan{
 let x0=Infinity,z0=Infinity,x1=-Infinity,z1=-Infinity;for(const c of cells){x0=Math.min(x0,c.box.min.x);z0=Math.min(z0,c.box.min.z);x1=Math.max(x1,c.box.max.x);z1=Math.max(z1,c.box.max.z);}
 const side=Math.min(64,Math.ceil(Math.sqrt(cells.length))),nx=side,nz=side,sx=Math.max((x1-x0)/nx,1e-9),sz=Math.max((z1-z0)/nz,1e-9);
 const at=(v:number,o:number,s:number,n:number)=>Math.min(n-1,Math.max(0,Math.floor((v-o)/s)));
 const count=new Int32Array(nx*nz+1),each=(f:(slot:number,k:number)=>void)=>{for(let k=0;k<cells.length;k++){const b=cells[k].box;for(let z=at(b.min.z,z0,sz,nz),z2=at(b.max.z,z0,sz,nz);z<=z2;z++)for(let x=at(b.min.x,x0,sx,nx),x2=at(b.max.x,x0,sx,nx);x<=x2;x++)f(z*nx+x,k);}};
 each(slot=>count[slot+1]++);for(let c=0;c<nx*nz;c++)count[c+1]+=count[c];
 const start=count.slice(),fill=count.slice(0,nx*nz),items=new Int32Array(start[nx*nz]);each((slot,k)=>{items[fill[slot]++]=k;});
 return {x0,z0,sx,sz,nx,nz,start,items,mark:new Uint32Array(cells.length),gen:0,picked:[]};
}
/** Indices (ascending) of the cells whose plan squares meet [minx,maxx]x[minz,maxz]: every cell whose box can meet that
 *  local box, in the order a loop over every cell visits them. */
function cellsUnder(p:CellPlan,minx:number,minz:number,maxx:number,maxz:number):number[]{
 const out=p.picked;out.length=0;if(!(maxx>=p.x0-p.sx&&maxz>=p.z0-p.sz&&minx<=p.x0+p.sx*(p.nx+1)&&minz<=p.z0+p.sz*(p.nz+1)))return out;
 if(++p.gen>=0xffffffff){p.mark.fill(0);p.gen=1;}const gen=p.gen;
 const at=(v:number,o:number,s:number,n:number)=>Math.min(n-1,Math.max(0,Math.floor((v-o)/s)));
 for(let z=at(minz,p.z0,p.sz,p.nz),z2=at(maxz,p.z0,p.sz,p.nz);z<=z2;z++)for(let x=at(minx,p.x0,p.sx,p.nx),x2=at(maxx,p.x0,p.sx,p.nx);x<=x2;x++){const slot=z*p.nx+x;for(let k=p.start[slot],e=p.start[slot+1];k<e;k++){const c=p.items[k];if(p.mark[c]!==gen){p.mark[c]=gen;out.push(c);}}}
 return out.sort((a,b)=>a-b);
}
const sameArray=(a:ArrayLike<number>,b:ArrayLike<number>,n:number)=>{for(let i=0;i<n;i++)if(!Object.is(a[i],b[i]))return false;return true;};
// Same answer as sameArray for a finite cached copy (no NaN can be cached;
// +0/-0 differ in both), compared as 32-bit words: several times faster.
const sameBits=(a:Uint32Array,b:Float32Array,n:number)=>{const w=new Uint32Array(b.buffer,b.byteOffset,n);for(let i=0;i<n;i++)if(a[i]!==w[i])return false;return true;};
/** CPU-only read accelerator for stock instanced raycasts. No scene/resource ownership. */
export class WorldVisibilityInstances {
 private generation=0;
 private cache=new Map<THREE.InstancedMesh,Cache>();
 private proxy?:THREE.Mesh;
 private query?:Map<THREE.InstancedMesh,Cache|undefined>;
 private members?:Set<THREE.InstancedMesh>;
 /** The current query's validated cache for an instanced member (validated on first use); undefined for a non-member. */
 private queried(mesh:THREE.InstancedMesh){const q=this.query;if(!q)return undefined;if(q.has(mesh))return q.get(mesh);if(!this.members?.has(mesh))return undefined;const c=this.prepare(mesh);q.set(mesh,c);return c;}
 private queryObjects?:readonly THREE.Object3D[];
 private queryDepth=0;
 /** Bounds passes taken (one per outermost withQuery; tests and frame-cost readouts). */
 readonly stats={boundsPasses:0};
 // World bounding spheres per query object (x,y,z,r; NaN = never pre-rejected): the current query's kept bounds.
 private bounds?:Float64Array;
 private boundsObjects?:readonly THREE.Object3D[];
 // #7948: each query list's bounds and grid, kept from one query to the next (see Kept).
 private kept=new WeakMap<readonly THREE.Object3D[],Kept>();
 private keptNow?:Kept;
 private seen=new Uint32Array(0);private seenGen=0;
 private sphere=new THREE.Sphere();
 private local=new THREE.Matrix4();
 private ray=new THREE.Ray();
 private point=new THREE.Vector3();
 private hits:THREE.Intersection[]=[];
 private meshCells=new Map<THREE.Mesh,Cells|null>();
 private cellProxy?:THREE.Mesh;
 private inverse=new THREE.Matrix4();
 private localRay=new THREE.Ray();
 private entry=new THREE.Vector3();
 private segment=new THREE.Box3();
 private stack=new Int32Array(256);
 reset(){this.generation++;this.bounds=undefined;this.boundsObjects=undefined;this.kept=new WeakMap();this.keptNow=undefined;this.cache.clear();this.meshCells.clear();this.cellProxy=undefined;this.proxy=undefined;this.query=undefined;this.members=undefined;this.queryObjects=undefined;this.hits.length=0;}
 /** Keep validated caches for meshes still collected; every use still revalidates them. */
 retain(objects:readonly THREE.Object3D[]){const keep=new Set(objects);for(const mesh of [...this.cache.keys()])if(!keep.has(mesh))this.cache.delete(mesh);for(const mesh of [...this.meshCells.keys()])if(!keep.has(mesh))this.meshCells.delete(mesh);}
 private cellsOf(mesh:THREE.Mesh):Cells|null{
  const geometry=mesh.geometry,position=geometry.attributes.position,index=geometry.index;
  if(mesh.constructor!==THREE.Mesh||mesh.raycast!==meshRaycast||THREE.Mesh.prototype.raycast!==meshRaycast||THREE.Mesh.prototype.getVertexPosition!==vertexAt||Array.isArray(mesh.material)||!position||
   mesh.morphTargetInfluences?.length||Object.keys(geometry.morphAttributes).length||!geometry.boundingSphere)return null;
  const vertices=index?index.count:position.count,start=Math.max(0,geometry.drawRange.start),end=Math.min(vertices,geometry.drawRange.start+geometry.drawRange.count),count=Math.max(0,end-start);
  const old=this.meshCells.get(mesh),version=(a:unknown)=>{const x=a as {version?:number;data?:{version?:number}}|null;return x?.data?.version??x?.version??-1;};
  if(old&&old.geometry===geometry&&old.index===index&&old.indexVersion===version(index)&&old.position===position&&old.positionVersion===version(position)&&old.start===start&&old.count===count)return old;
  if(count/3<CELL_MIN_TRIANGLES){this.meshCells.set(mesh,null);return null;}
  const v=(i:number)=>index?index.getX(i):i,a=new THREE.Vector3(),b=new THREE.Vector3(),c=new THREE.Vector3(),centre=new THREE.Vector3(),box=new THREE.Box3().setFromBufferAttribute(position as THREE.BufferAttribute),size=box.getSize(new THREE.Vector3());
  const per=Math.max(1,Math.cbrt(count/3/CELL_TRIANGLES)),n=[0,1,2].map(k=>Math.max(1,Math.min(32,Math.round(per*size.getComponent(k)/Math.max(size.x,size.y,size.z,1e-9)*3))));
  const buckets=new Map<number,number[]>();
  // Phone arrival (lane L3): plain float positions read straight from the array (the same numbers fromBufferAttribute
  // returns, the same arithmetic order), no per-triangle arrays; ~0.15 s of a 4x-throttled phone's first tour shot.
  const plain=position instanceof THREE.BufferAttribute&&!(position as THREE.BufferAttribute).normalized&&position.itemSize===3&&(!index||index instanceof THREE.BufferAttribute)?(position as THREE.BufferAttribute).array as ArrayLike<number>:null;
  if(plain){
   const ix=index?index.array as ArrayLike<number>:null,mx=box.min.x,my=box.min.y,mz=box.min.z,dx=Math.max(size.x,1e-9),dy=Math.max(size.y,1e-9),dz=Math.max(size.z,1e-9),[n0,n1,n2]=n,third=1/3;
   for(let t=start;t+2<end;t+=3){
    const i0=ix?ix[t]:t,i1=ix?ix[t+1]:t+1,i2=ix?ix[t+2]:t+2,p0=i0*3,p1=i1*3,p2=i2*3;
    const cx=(plain[p0]+plain[p1]+plain[p2])*third,cy=(plain[p0+1]+plain[p1+1]+plain[p2+1])*third,cz=(plain[p0+2]+plain[p1+2]+plain[p2+2])*third;
    const k0=Math.min(n0-1,Math.max(0,Math.floor((cx-mx)/dx*n0))),k1=Math.min(n1-1,Math.max(0,Math.floor((cy-my)/dy*n1))),k2=Math.min(n2-1,Math.max(0,Math.floor((cz-mz)/dz*n2))),key=(k0*n1+k1)*n2+k2;
    let list=buckets.get(key);if(!list)buckets.set(key,list=[]);list.push(i0,i1,i2);}
  }else for(let t=start;t+2<end;t+=3){a.fromBufferAttribute(position,v(t));b.fromBufferAttribute(position,v(t+1));c.fromBufferAttribute(position,v(t+2));centre.copy(a).add(b).add(c).multiplyScalar(1/3);
   const k=[0,1,2].map(d=>Math.min(n[d]-1,Math.max(0,Math.floor((centre.getComponent(d)-box.min.getComponent(d))/Math.max(size.getComponent(d),1e-9)*n[d])))),key=(k[0]*n[1]+k[1])*n[2]+k[2];
   let list=buckets.get(key);if(!list)buckets.set(key,list=[]);list.push(v(t),v(t+1),v(t+2));}
  const cells:Cell[]=[];
  for(const list of buckets.values()){
   const cellBox=new THREE.Box3();
   if(plain){let x0=Infinity,y0=Infinity,z0=Infinity,x1=-Infinity,y1=-Infinity,z1=-Infinity;for(const i of list){const q=i*3,x=plain[q],y=plain[q+1],z=plain[q+2];x0=Math.min(x0,x);y0=Math.min(y0,y);z0=Math.min(z0,z);x1=Math.max(x1,x);y1=Math.max(y1,y);z1=Math.max(z1,z);}cellBox.min.set(x0,y0,z0);cellBox.max.set(x1,y1,z1);}
   else for(const i of list)cellBox.expandByPoint(a.fromBufferAttribute(position,i));
   cellBox.expandByScalar(1e-6);
   const g=new THREE.BufferGeometry();for(const [name,attr] of Object.entries(geometry.attributes))g.setAttribute(name,attr);
   g.setIndex(new THREE.BufferAttribute(position.count>65535?new Uint32Array(list):new Uint16Array(list),1));g.boundingSphere=geometry.boundingSphere;g.boundingBox=geometry.boundingBox;// shared bounds: stock tests stay whole-mesh
   cells.push({box:cellBox,geometry:g});
  }
  const result={geometry,index,indexVersion:version(index),position,positionVersion:version(position),start,count,cells};this.meshCells.set(mesh,result);return result;
 }
 private intersectCells(mesh:THREE.Mesh,cells:Cells,raycaster:THREE.Raycaster,target:THREE.Intersection[]){
  // Stock whole-mesh sphere rejection first (Mesh.raycast does the same).
  this.sphere.copy(mesh.geometry.boundingSphere!).applyMatrix4(mesh.matrixWorld);this.ray.copy(raycaster.ray).recast(raycaster.near);if(this.misses(this.sphere,raycaster))return;
  this.inverse.copy(mesh.matrixWorld).invert();this.localRay.copy(raycaster.ray).applyMatrix4(this.inverse);
  const proxy=this.cellProxy??(this.cellProxy=new THREE.Mesh());proxy.material=mesh.material;proxy.matrixWorld=mesh.matrixWorld;proxy.layers=mesh.layers;
  // Local AABB of the [near,far] segment (exact endpoints, so scale-safe):
  // cells outside it cannot hold a hit. Cheap first test for short probes.
  const far=Number.isFinite(raycaster.far)?raycaster.far:Infinity,segment=this.segment;
  if(far<Infinity){segment.makeEmpty();segment.expandByPoint(this.entry.copy(raycaster.ray.direction).multiplyScalar(raycaster.near).add(raycaster.ray.origin).applyMatrix4(this.inverse));segment.expandByPoint(this.entry.copy(raycaster.ray.direction).multiplyScalar(far).add(raycaster.ray.origin).applyMatrix4(this.inverse));segment.expandByScalar(1e-6);}
  // #7948: a finite segment tests only the cells its local box can meet (the rest fail intersectsBox below anyway).
  const plan=far<Infinity&&cells.cells.length>=PLAN_MIN?cells.plan??=planOf(cells.cells):undefined,list=plan?cellsUnder(plan,segment.min.x,segment.min.z,segment.max.x,segment.max.z):undefined;
  for(let k=0,n=list?list.length:cells.cells.length;k<n;k++){const cell=cells.cells[list?list[k]:k];
   if(far<Infinity&&!cell.box.intersectsBox(segment))continue;
   // Conservative: a cell is skipped only if the ray misses its box or enters it beyond far.
   if(!cell.box.containsPoint(this.localRay.origin)){if(!this.localRay.intersectBox(cell.box,this.entry))continue;if(this.entry.applyMatrix4(mesh.matrixWorld).distanceTo(raycaster.ray.origin)>raycaster.far)continue;}
   // Bounds can be replaced without changing vertex/index versions. Stock
   // raycast uses the mesh's current bounds, even when its triangle cells reuse.
   proxy.geometry=cell.geometry;proxy.geometry.boundingSphere=mesh.geometry.boundingSphere;proxy.geometry.boundingBox=mesh.geometry.boundingBox;
   this.hits.length=0;proxy.raycast(raycaster,this.hits);
   for(const hit of this.hits){hit.object=mesh;target.push(hit);}this.hits.length=0;
  }
 }
 private prepare(mesh:THREE.InstancedMesh):Cache|undefined {
  const geometry=mesh.geometry,attribute=mesh.instanceMatrix,array=attribute.array,s=geometry.boundingSphere;
  // Unknown/custom/morph paths retain the original implementation. Missing
  // bounds are initialized by that original path, not by this accelerator.
  if(mesh.constructor!==THREE.InstancedMesh||mesh.raycast!==instanceRaycast||mesh.getMatrixAt!==matrixAt||THREE.Mesh.prototype.raycast!==meshRaycast||THREE.Mesh.prototype.getVertexPosition!==vertexAt||
   attribute.constructor!==THREE.InstancedBufferAttribute||array.constructor!==Float32Array||attribute.itemSize!==16||!Number.isSafeInteger(mesh.count)||mesh.count<0||mesh.count>MESH_CAP||array.length<mesh.count*16||
   mesh.morphTexture||Object.keys(geometry.morphAttributes).length||!s||!mesh.boundingSphere||!Number.isFinite(s.radius)||s.radius<0||!s.center.toArray().every(Number.isFinite)||!mesh.matrixWorld.elements.every(Number.isFinite))return;
  const count=mesh.count,world=mesh.matrixWorld.elements,sphere=[s.center.x,s.center.y,s.center.z,s.radius];let c=this.cache.get(mesh);
  const same=c&&c.geometry===geometry&&c.array===array&&c.count===count&&sameArray(world,c.world,16)&&sameArray(sphere,c.sphere,4)&&sameBits(c.localBits,array as Float32Array,count*16);
  if(same)return c;
  let total=count;for(const [other,old] of this.cache)if(other!==mesh)total+=old.count;if(total>TOTAL_CAP)return;
  const local=new Float32Array(array.subarray(0,count*16));if(!local.every(Number.isFinite))return;
  const matrices:THREE.Matrix4[]=[],spheres:THREE.Sphere[]=[];
  for(let i=0;i<count;i++){this.local.fromArray(local,i*16);const matrix=new THREE.Matrix4().multiplyMatrices(mesh.matrixWorld,this.local);matrices.push(matrix);spheres.push(s.clone().applyMatrix4(matrix));}
  const chunks=chunksOf(spheres);
  c={geometry,array:array as Float32Array,count,world:[...world],local,localBits:new Uint32Array(local.buffer,local.byteOffset,count*16),sphere,matrices,spheres,chunks,tree:treeOf(spheres)};this.cache.set(mesh,c);return c;
 }
 /** Refresh once for a synchronous read-only score, not once per subject ray.
  * Custom raycasts stay on the fully revalidated fallback path. */
 withQuery<T>(objects:readonly THREE.Object3D[],run:()=>T):T {
  // PERF-PASSES: a query nested in another over the same objects (every score() inside evaluate()) reuses its bounds
  // pass, whether or not the instance caches were taken (a custom raycast among the objects leaves `query` unset)
  if(this.queryDepth>0&&this.queryObjects===objects)return run();
  const previous=this.query,previousObjects=this.queryObjects,generation=this.generation;
  // #2617: each instanced member is validated when a ray first reaches it in this query (most never are), not up front;
  // nothing changes the scene inside a synchronous query, so the answer is the same. Objects with their own raycast
  // (the page's scenery has hundreds of no-op ones) are still called as they are, but no longer send every stock
  // instanced mesh back to revalidating its instances on each ray: a raycast is a read.
  // #7948: the bounds are kept from one query to the next with their grid, which is built again only when many moved;
  // the instanced members are listed again only when an object in the list changed.
  let kept=this.kept.get(objects);if(!kept)this.kept.set(objects,kept=newKept());refresh(objects,kept);
  const previousMembers=this.members;this.members=!previous?kept.members??=new Set(objects.filter((o):o is THREE.InstancedMesh=>o instanceof THREE.InstancedMesh)):undefined;
  this.query=this.members?new Map():undefined;
  // #7948: an instanced mesh the grid lists by its instances is validated now, not when a ray first reaches it:
  // changed instances (a new cache) make it moved, visited by its whole sphere until the grid is built again.
  if(kept.grid)for(const i of kept.chunked){const mesh=objects[i],c=mesh instanceof THREE.InstancedMesh?this.query?this.queried(mesh):this.prepare(mesh):undefined;
   if(c!==kept.chunkCaches[i]&&!kept.isMoved[i]){kept.isMoved[i]=1;kept.moved.push(i);}}
  this.queryObjects=objects;const previousBounds=this.bounds,previousBoundsObjects=this.boundsObjects,previousKept=this.keptNow;this.bounds=kept.bounds;this.boundsObjects=objects;this.keptNow=kept;this.stats.boundsPasses++;this.queryDepth++;
  try{return run();}finally{this.queryDepth--;if(this.generation===generation){this.query=previous;this.members=previousMembers;this.queryObjects=previousObjects;this.bounds=previousBounds;this.boundsObjects=previousBoundsObjects;this.keptNow=previousKept;}}
 }
 // Exact stock Mesh near/far sphere rejection.
 private misses(sphere:THREE.Sphere,raycaster:THREE.Raycaster){
  if(sphere.containsPoint(this.ray.origin))return false;const hit=this.ray.intersectSphere(sphere,this.point);return !hit||this.ray.origin.distanceToSquared(hit)>(raycaster.far-raycaster.near)**2;
 }
 /** Indices of current query objects whose hits could lie within r of p
  * (objects without a known bounding sphere are always kept). */
 near(p:THREE.Vector3,r:number,out:number[]){
  out.length=0;const objects=this.queryObjects,b=this.boundsObjects===objects?this.bounds:undefined;if(!objects)return out;
  for(let i=0;i<objects.length;i++){const R=b?b[i*4+3]:NaN;if(R>=0){const dx=b![i*4]-p.x,dy=b![i*4+1]-p.y,dz=b![i*4+2]-p.z;if(dx*dx+dy*dy+dz*dz>(R+r)*(R+r))continue;}
   // Validated instances: keep the mesh only if some chunk sphere reaches p.
   const c=objects[i] instanceof THREE.InstancedMesh?this.queried(objects[i] as THREE.InstancedMesh):undefined;
   if(c&&!c.chunks.some(k=>k.sphere.center.distanceToSquared(p)<=(k.sphere.radius+r)**2))continue;
   out.push(i);}
  return out;
 }
 /** #2617: indices (ascending) of the current query objects a ray's [near,far] segment can meet: those whose bounding
  * sphere's XZ square (padded) lies in a grid cell the segment's XZ path crosses, and every object without known bounds
  * or too large for the grid. A superset of the objects intersect() would not pre-reject, in the same order, so a loop
  * over it finds exactly the hits a loop over every object finds. All objects when there is no finite segment. */
 along(raycaster:THREE.Raycaster,out:number[]):number[]{
  out.length=0;const objects=this.queryObjects;if(!objects)return out;
  const far=raycaster.far,near=raycaster.near,o=raycaster.ray.origin,d=raycaster.ray.direction;
  const b=this.boundsObjects===objects?this.bounds:undefined,kept=this.keptNow;
  if(!b||!kept||kept.bounds!==b||!Number.isFinite(far)||!Number.isFinite(near)||!(o.x+o.z+d.x+d.z>-Infinity&&o.x+o.z+d.x+d.z<Infinity)){for(let i=0;i<objects.length;i++)out.push(i);return out;}
  // Built when first needed and kept while the scene stands still (#7948: across queries). An object whose bounds
  // changed since is `moved`: still listed where it was, and visited too wherever its new sphere meets the segment
  // (the same test intersect() pre-rejects by). Too many moved and the grid is built again.
  if(!kept.grid||kept.moved.length>Math.max(MOVED_MIN,objects.length>>MOVED_SHIFT)){for(const i of kept.chunked)kept.chunkCaches[i]=undefined;kept.chunked.length=0;
   kept.grid=gridOf(b,objects.length,kept.silent,(i)=>{const mesh=objects[i];if(!(mesh instanceof THREE.InstancedMesh))return undefined;const c=this.query?this.queried(mesh):this.prepare(mesh);if(!c)return undefined;kept.chunkCaches[i]=c;kept.chunked.push(i);return c.spheres;});
   for(const i of kept.moved)kept.isMoved[i]=0;kept.moved.length=0;}
  const g=kept.grid,moved=kept.moved;
  if(this.seen.length<objects.length)this.seen=new Uint32Array(objects.length);if(++this.seenGen>=0xffffffff){this.seen.fill(0);this.seenGen=1;}const gen=this.seenGen;
  const take=(cell:number)=>{for(let k=g.start[cell],e=g.start[cell+1];k<e;k++){const i=g.items[k];if(this.seen[i]!==gen){this.seen[i]=gen;out.push(i);}}};
  for(let k=0;k<g.always.length;k++){const i=g.always[k];this.seen[i]=gen;out.push(i);}
  for(let k=0;k<moved.length;k++){const i=moved[k];if(this.seen[i]!==gen&&!segmentMisses(b,i,raycaster)){this.seen[i]=gen;out.push(i);}}
  // The segment's XZ path, column by column along its longer axis; each column's span on the other axis (padded).
  const ax=o.x+d.x*near,az=o.z+d.z*near,bx=o.x+d.x*far,bz=o.z+d.z*far,xMajor=Math.abs(bx-ax)>=Math.abs(bz-az);
  const u0=xMajor?ax:az,u1=xMajor?bx:bz,v0=xMajor?az:ax,v1=xMajor?bz:bx,uOrg=xMajor?g.x0:g.z0,vOrg=xMajor?g.z0:g.x0,nu=xMajor?g.nx:g.nz,nv=xMajor?g.nz:g.nx;
  const lo=Math.min(u0,u1),hi=Math.max(u0,u1),c0=Math.max(0,Math.floor((lo-uOrg)/g.size)),c1=Math.min(nu-1,Math.floor((hi-uOrg)/g.size));
  const slope=hi>lo?(v1-v0)/(u1-u0):0;
  for(let c=c0;c<=c1;c++){
   const s0=Math.max(lo,uOrg+c*g.size),s1=Math.min(hi,uOrg+(c+1)*g.size),va=hi>lo?v0+(s0-u0)*slope:v0,vb=hi>lo?v0+(s1-u0)*slope:v1;
   const r0=Math.max(0,Math.floor((Math.min(va,vb)-GRID_PAD-vOrg)/g.size)),r1=Math.min(nv-1,Math.floor((Math.max(va,vb)+GRID_PAD-vOrg)/g.size));
   for(let r=r0;r<=r1;r++)take(xMajor?r*g.nx+c:c*g.nx+r);
  }
  // Ascending, as a loop over every object visits them: a short list is sorted, a long one read back from the marks.
  if(out.length*8<objects.length)return out.sort((x,y)=>x-y);
  out.length=0;for(let i=0;i<objects.length;i++)if(this.seen[i]===gen)out.push(i);return out;
 }
 /** index: position of object in the current query list, enabling the bounds pre-test. */
 intersect(object:THREE.Object3D,raycaster:THREE.Raycaster,target:THREE.Intersection[],index?:number){
  if(index!==undefined&&this.bounds&&this.boundsObjects===this.queryObjects&&this.queryObjects?.[index]===object&&segmentMisses(this.bounds,index,raycaster))return;
  if(!(object instanceof THREE.InstancedMesh)){if(!object.layers.test(raycaster.layers))return;const cells=(object as THREE.Mesh).isMesh?this.cellsOf(object as THREE.Mesh):null;if(cells&&(object as THREE.Mesh).material!==undefined)this.intersectCells(object as THREE.Mesh,cells,raycaster,target);else object.raycast(raycaster,target);return;}
  const c=this.query?this.queried(object):this.prepare(object);if(!c){if(object.layers.test(raycaster.layers))object.raycast(raycaster,target);return;}
  if(!object.layers.test(raycaster.layers)||object.material===undefined)return;
  // Match the stock InstancedMesh whole-object sphere before per-instance work.
  this.sphere.copy(object.boundingSphere!).applyMatrix4(object.matrixWorld);if(!raycaster.ray.intersectsSphere(this.sphere))return;
  const proxy=this.proxy??(this.proxy=new THREE.Mesh(object.geometry,object.material));proxy.geometry=object.geometry;proxy.material=object.material;
  this.ray.copy(raycaster.ray).recast(raycaster.near);
  const o=raycaster.ray.origin,d=raycaster.ray.direction,near=raycaster.near,far=raycaster.far;
  // Sound pre-test: a hit lies inside the sphere at a distance in [near,far].
  const off=(q:THREE.Sphere)=>{const cx=q.center.x-o.x,cy=q.center.y-o.y,cz=q.center.z-o.z,t=Math.min(far,Math.max(near,cx*d.x+cy*d.y+cz*d.z)),dx=cx-d.x*t,dy=cy-d.y*t,dz=cz-d.z*t;return dx*dx+dy*dy+dz*dz>q.radius*q.radius;};
  // Every caller's use of the hits is order-independent (any opaque / nearest).
  if(!c.count)return;const t=c.tree,n=t.nodes,stack=this.stack;let top=0;stack[top++]=0;
  while(top){const k=stack[--top],b=k*4,cx=n[b]-o.x,cy=n[b+1]-o.y,cz=n[b+2]-o.z,u=Math.min(far,Math.max(near,cx*d.x+cy*d.y+cz*d.z)),dx=cx-d.x*u,dy=cy-d.y*u,dz=cz-d.z*u;
   if(dx*dx+dy*dy+dz*dz>n[b+3]*n[b+3])continue;
   if(t.left[k]>=0){stack[top++]=t.right[k];stack[top++]=t.left[k];continue;}
   for(let j=t.start[k],e=j+t.count[k];j<e;j++){const i=t.order[j];
    // Remaining triangles still use stock Mesh.raycast, including
    // groups/material sides/draw range/UVs.
    if(off(c.spheres[i])||this.misses(c.spheres[i],raycaster))continue;
    proxy.matrixWorld=c.matrices[i];this.hits.length=0;proxy.raycast(raycaster,this.hits);
    for(const hit of this.hits){hit.object=object;hit.instanceId=i;target.push(hit);}this.hits.length=0;
   }
  }
 }
}
/** #7948: one query list's objects as last seen, its instanced members, its world bounds, which objects answer no ray
 *  (silent), its grid, the instanced meshes the grid lists by their instances (chunked, with the instance cache each was
 *  listed from) and the objects whose bounds changed since the grid was built. Up to a quarter of the list may move before the grid is built again: a moved
 *  object costs each ray one sphere test, a new grid a pass over every object. */
type Kept={n:number;objects:(THREE.Object3D|undefined)[];members?:Set<THREE.InstancedMesh>;bounds:Float64Array;silent:Uint8Array;grid?:Grid;moved:number[];isMoved:Uint8Array;chunked:number[];chunkCaches:(Cache|undefined)[]};
const MOVED_MIN=64,MOVED_SHIFT=2;
const newKept=():Kept=>({n:-1,objects:[],bounds:new Float64Array(0),silent:new Uint8Array(0),moved:[],isMoved:new Uint8Array(0),chunked:[],chunkCaches:[]});
/** #7948: a raycast that takes nothing and does nothing (`raycast(){}`, `()=>{}`, `function(){}`; the page's shadow
 *  proxies and derived drawings) can add no hit, so a ray need not visit it. Read from its source once per function. */
const silentRaycasts=new WeakMap<Function,boolean>(),SILENT=/^(?!async\b)(?:function\b\s*[\w$]*\s*|[\w$]+\s*)?\(\s*\)\s*(?:=>\s*)?\{\s*\}$/;
export function answersNothing(f:unknown):boolean{
 if(typeof f!=='function')return false;let v=silentRaycasts.get(f);
 if(v===undefined){try{v=SILENT.test(Function.prototype.toString.call(f));}catch{v=false;}silentRaycasts.set(f,v);}
 return v;
}
/** Bring k's bounds up to objects' matrices; an object whose sphere changed is marked moved for the grid, and a new
 *  length starts again. Every sphere is worked out again: measured on Eden 2026, comparing a mesh's matrix with a kept
 *  copy costs more than the few products that turn it into a sphere (the pass is the loads of every object's matrix).
 *  Every Mesh/InstancedMesh hit is a point inside its (stock-used) world bounding sphere at a distance in [near,far];
 *  other object kinds are never pre-rejected. */
// PERF-PASSES: ~6,800 objects per pass on Eden 2026, once per query: no closures or arrays per object. A non-finite
// matrix element gives a non-finite centre or radius here (NaN/Infinity propagate through the products), so the
// finiteness test is on the result; a sphere that stays finite under such a matrix would bound the same points.
function refresh(objects:readonly THREE.Object3D[],k:Kept){
 const n=objects.length;
 if(k.n!==n){k.n=n;k.bounds=new Float64Array(n*4).fill(NaN);k.grid=undefined;k.moved=[];k.isMoved=new Uint8Array(n);k.objects=new Array(n);k.silent=new Uint8Array(n);k.chunked=[];k.chunkCaches=new Array(n);}
 const out=k.bounds,isMoved=k.isMoved,moved=k.moved,gridded=!!k.grid,seen=k.objects,silent=k.silent;
 for(let i=0;i<n;i++){
  const o=objects[i];let s:THREE.Sphere|null=null;const kind:unknown=o.constructor;
  if(seen[i]!==o){seen[i]=o;k.members=undefined;}
  if(kind===THREE.InstancedMesh&&o.raycast===instanceRaycast)s=(o as THREE.InstancedMesh).boundingSphere;
  else if(kind===THREE.Mesh&&o.raycast===meshRaycast)s=(o as THREE.Mesh).geometry.boundingSphere;
  // A silent object is left out of the grid; one that answers again is visited as moved until the grid is built again.
  const quiet=!s&&answersNothing(o.raycast)?1:0;
  if(quiet!==silent[i]){silent[i]=quiet;if(!quiet&&gridded&&!isMoved[i]){isMoved[i]=1;moved.push(i);}}
  const q=i*4;let cx=NaN,cy=NaN,cz=NaN,r=NaN;
  if(s&&Number.isFinite(s.radius)){
   const e=o.matrixWorld.elements,c=s.center,x=c.x,y=c.y,z=c.z;
   const w=1/(e[3]*x+e[7]*y+e[11]*z+e[15]),px=(e[0]*x+e[4]*y+e[8]*z+e[12])*w,py=(e[1]*x+e[5]*y+e[9]*z+e[13])*w,pz=(e[2]*x+e[6]*y+e[10]*z+e[14])*w;
   // Sphere.applyMatrix4: the radius scales by the matrix's largest axis scale
   const sx=e[0]*e[0]+e[1]*e[1]+e[2]*e[2],sy=e[4]*e[4]+e[5]*e[5]+e[6]*e[6],sz=e[8]*e[8]+e[9]*e[9]+e[10]*e[10],pr=s.radius*Math.sqrt(Math.max(sx,sy,sz));
   if(Number.isFinite(px+py+pz+pr)){cx=px;cy=py;cz=pz;r=pr*(1+1e-6)+1e-6;}
  }
  if(r!==r){if(out[q+3]!==out[q+3])continue;}// no sphere before or now
  else if(out[q]===cx&&out[q+1]===cy&&out[q+2]===cz&&out[q+3]===r)continue;
  out[q]=cx;out[q+1]=cy;out[q+2]=cz;out[q+3]=r;
  if(gridded&&!isMoved[i]){isMoved[i]=1;moved.push(i);}
 }
}
/** #2617: query objects by XZ cell (counting sort). An object whose sphere spans more than GRID_SPAN cells a side, or
 *  has no known bounds, is in `always`; a silent one (answersNothing, #7948) is in neither. Cells are GRID_SIZE m, or
 *  larger when the scene would need too many. */
type Grid={size:number;x0:number;z0:number;nx:number;nz:number;start:Int32Array;items:Int32Array;always:Int32Array};
const GRID_SIZE=8,GRID_SPAN=4,GRID_CELLS=1<<16,GRID_PAD=.01;
function gridOf(b:Float64Array,n:number,silent?:Uint8Array,parts?:(i:number)=>readonly THREE.Sphere[]|undefined):Grid{
 // Entries: an object's own sphere, or (#7948) for an instanced mesh too large for the grid, its instances' spheres:
 // every hit on it lies in one of them (the spheres its per-instance raycast tests first). The grid covers every
 // entry's padded square, so no clamping at its edge can drop one.
 const owner:number[]=[],ex:number[]=[],ez:number[]=[],er:number[]=[],unbounded:number[]=[];
 for(let i=0;i<n;i++){
  if(silent?.[i])continue;const r=b[i*4+3];if(!(r>=0)){unbounded.push(i);continue;}
  const spheres=2*r>GRID_SPAN*GRID_SIZE?parts?.(i):undefined;
  if(spheres&&spheres.length)for(const k of spheres){owner.push(i);ex.push(k.center.x);ez.push(k.center.z);er.push(k.radius);}
  else{owner.push(i);ex.push(b[i*4]);ez.push(b[i*4+2]);er.push(r);}
 }
 const m=owner.length;let size=GRID_SIZE,x0=0,z0=0,x1=0,z1=0;
 // An object any of whose entries spans more than GRID_SPAN cells is visited by every ray.
 const wide=new Uint8Array(n);const widen=()=>{wide.fill(0);for(let k=0;k<m;k++)if(!(er[k]>=0&&Number.isFinite(ex[k]+ez[k]))||2*er[k]>GRID_SPAN*size)wide[owner[k]]=1;};
 for(;;size*=2){
  widen();x0=Infinity;z0=Infinity;x1=-Infinity;z1=-Infinity;
  for(let k=0;k<m;k++){if(wide[owner[k]])continue;const r=er[k]+2*GRID_PAD;x0=Math.min(x0,ex[k]-r);x1=Math.max(x1,ex[k]+r);z0=Math.min(z0,ez[k]-r);z1=Math.max(z1,ez[k]+r);}
  if(!(x1>=x0&&z1>=z0)||Math.ceil((x1-x0)/size)*Math.ceil((z1-z0)/size)<=GRID_CELLS)break;
 }
 const always:number[]=[...unbounded];for(let i=0;i<n;i++)if(wide[i])always.push(i);always.sort((p,q)=>p-q);
 if(!(x1>=x0&&z1>=z0))return {size,x0:0,z0:0,nx:1,nz:1,start:new Int32Array(2),items:new Int32Array(0),always:Int32Array.from(always)};
 const nx=Math.max(1,Math.ceil((x1-x0)/size)),nz=Math.max(1,Math.ceil((z1-z0)/size)),count=new Int32Array(nx*nz+1);
 const span=(c:number,r:number,org:number,cells:number):[number,number]=>[Math.max(0,Math.floor((c-r-GRID_PAD-org)/size)),Math.min(cells-1,Math.floor((c+r+GRID_PAD-org)/size))];
 for(let k=0;k<m;k++){if(wide[owner[k]])continue;const [a0,a1]=span(ex[k],er[k],x0,nx),[c0,c1]=span(ez[k],er[k],z0,nz);for(let z=c0;z<=c1;z++)for(let x=a0;x<=a1;x++)count[z*nx+x+1]++;}
 for(let c=0;c<nx*nz;c++)count[c+1]+=count[c];
 const start=count.slice(),fill=count.slice(0,nx*nz),items=new Int32Array(start[nx*nz]);
 for(let k=0;k<m;k++){if(wide[owner[k]])continue;const [a0,a1]=span(ex[k],er[k],x0,nx),[c0,c1]=span(ez[k],er[k],z0,nz);for(let z=c0;z<=c1;z++)for(let x=a0;x<=a1;x++)items[fill[z*nx+x]++]=owner[k];}
 return {size,x0,z0,nx,nz,start,items,always:Int32Array.from(always)};
}
/** Group nearby instances (XZ grid order) and enclose each group's spheres. */
function chunksOf(spheres:readonly THREE.Sphere[]):Chunk[]{
 const order=spheres.map((s,i)=>({i,x:Math.floor(s.center.x/CELL),z:Math.floor(s.center.z/CELL)})).sort((a,b)=>a.x-b.x||a.z-b.z||a.i-b.i),chunks:Chunk[]=[];
 for(let k=0;k<order.length;k+=CHUNK){
  const members=order.slice(k,k+CHUNK).map(o=>o.i),centre=new THREE.Vector3();for(const i of members)centre.add(spheres[i].center);centre.multiplyScalar(1/members.length);
  let radius=0;for(const i of members)radius=Math.max(radius,centre.distanceTo(spheres[i].center)+spheres[i].radius);
  // Small outward pad so floating-point rounding can only keep, never drop, a member.
  chunks.push({sphere:new THREE.Sphere(centre,radius*(1+1e-6)+1e-6),members});
 }
 return chunks;
}
/** Median-split sphere tree over instance spheres (longest centre axis). */
function treeOf(spheres:readonly THREE.Sphere[]):Tree{
 const n=spheres.length,max=2*n+1,nodes=new Float64Array(max*4),left=new Int32Array(max).fill(-1),right=new Int32Array(max).fill(-1),start=new Int32Array(max),count=new Int32Array(max),order=Int32Array.from({length:n},(_,i)=>i);
 let used=0;const centre=new THREE.Vector3();
 const build=(lo:number,hi:number):number=>{
  const k=used++;centre.set(0,0,0);for(let j=lo;j<hi;j++)centre.add(spheres[order[j]].center);if(hi>lo)centre.multiplyScalar(1/(hi-lo));
  let r=0;for(let j=lo;j<hi;j++){const q=spheres[order[j]];r=Math.max(r,centre.distanceTo(q.center)+q.radius);}
  nodes.set([centre.x,centre.y,centre.z,hi>lo?r*(1+1e-6)+1e-6:-1],k*4);start[k]=lo;count[k]=hi-lo;
  if(hi-lo>LEAF){
   let axis=0,best=-1;for(const a of [0,1,2]){let mn=Infinity,mx=-Infinity;for(let j=lo;j<hi;j++){const v=spheres[order[j]].center.getComponent(a);mn=Math.min(mn,v);mx=Math.max(mx,v);}if(mx-mn>best){best=mx-mn;axis=a;}}
   const part=Array.from(order.subarray(lo,hi)).sort((p,q)=>spheres[p].center.getComponent(axis)-spheres[q].center.getComponent(axis)||p-q);order.set(part,lo);
   const mid=(lo+hi)>>1;left[k]=build(lo,mid);right[k]=build(mid,hi);
  }
  return k;
 };
 build(0,n);return {nodes,left,right,start,count,order};
}
function segmentMisses(b:Float64Array,i:number,raycaster:THREE.Raycaster){
 const r=b[i*4+3];if(!(r>=0))return false;const o=raycaster.ray.origin,d=raycaster.ray.direction,cx=b[i*4]-o.x,cy=b[i*4+1]-o.y,cz=b[i*4+2]-o.z;
 const t=Math.min(raycaster.far,Math.max(raycaster.near,cx*d.x+cy*d.y+cz*d.z)),dx=cx-d.x*t,dy=cy-d.y*t,dz=cz-d.z*t;
 return dx*dx+dy*dy+dz*dz>r*r;
}
