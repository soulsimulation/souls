// #7034: the old town is built a part per task. The sliced build hands the main thread back between parts, ends with the
// same town as the one-task build, and a build abandoned between parts resolves null and disposes what it had built.
// Bundles the actual modules like the regional test. Offline: node apps/web/test/eden-expansion-slices.cpu.mjs
import {createRequire} from 'node:module';import {mkdtemp,writeFile,rm} from 'node:fs/promises';import {tmpdir} from 'node:os';import {join,dirname} from 'node:path';import {fileURLToPath,pathToFileURL} from 'node:url';
const here=dirname(fileURLToPath(import.meta.url)),require=createRequire(new URL('../../../mars/viewer/package.json',import.meta.url)),{build}=require('esbuild'),temp=await mkdtemp(join(tmpdir(),'eden-expansion-slices-'));
try{
 const result=await build({stdin:{contents:`import assert from 'node:assert/strict';import * as THREE from 'three';import {createWorldEdenExpansion,createWorldEdenExpansionInSlices} from '../src/WorldEdenExpansion.ts';import {createEdenRegions,buildEdenRegions} from '../../../mars/viewer/app/engine-view/content/assets/eden-regions/index.ts';
// the expansion's packs fetch site-relative assets, which node cannot; their "unavailable" notes are not this test's
const quiet={warn:console.warn,error:console.error};console.warn=console.error=()=>{};
const meshes=g=>{let n=0;g.traverse(o=>{if(o.isMesh)n++;});return n;};
const shape=g=>{const out=[];g.traverse(o=>{if(o.isMesh)out.push(o.name+':'+(o.geometry.attributes.position?.count??0));});return out;};
// the regions (about half the town's build) are themselves several steps, with the same meshes as at once
{const ground=()=>0,once=createEdenRegions(ground),onceShape=shape(once.group);once.dispose();
 const steps=buildEdenRegions(ground);let n=0,step;while(!(step=steps.next()).done)n++;
 assert.ok(n>=8,'regions in '+(n+1)+' steps');assert.deepEqual(shape(step.value.group),onceShape);step.value.dispose();
 // abandoned mid-way: disposed
 let disposed=0;const dispose=THREE.BufferGeometry.prototype.dispose;THREE.BufferGeometry.prototype.dispose=function(){disposed++;return dispose.call(this);};
 try{const part=buildEdenRegions(ground);for(let i=0;i<n-1;i++)part.next();part.return(null);assert.ok(disposed>0,'regions abandoned mid-way are disposed');}finally{THREE.BufferGeometry.prototype.dispose=dispose;}}
let whole,sliced;
try{
 whole=createWorldEdenExpansion();const wholeMeshes=meshes(whole.group),wholeShape=shape(whole.group),wholeChildren=whole.group.children.length;whole.dispose();
 // other work runs between parts: a timer queued behind the build runs many times before it ends
 let turns=0;const tick=setInterval(()=>turns++,0);
 sliced=await createWorldEdenExpansionInSlices([],undefined,()=>false);clearInterval(tick);
 assert.ok(sliced,'a build nobody abandons resolves the town');
 assert.equal(sliced.group.children.length,wholeChildren);assert.equal(meshes(sliced.group),wholeMeshes);assert.deepEqual(shape(sliced.group),wholeShape);
 assert.ok(turns>=10,'the page ran between parts ('+turns+' timer turns)');assert.ok(wholeMeshes>100,'a whole town ('+wholeMeshes+' meshes)');
 sliced.dispose();sliced=null;
 // abandoned after a few parts: null, and the parts built so far are disposed
 let asked=0,disposed=0;const dispose=THREE.BufferGeometry.prototype.dispose;
 THREE.BufferGeometry.prototype.dispose=function(){disposed++;return dispose.call(this);};
 try{const none=await createWorldEdenExpansionInSlices([],undefined,()=>++asked>4);assert.equal(none,null);assert.equal(asked,5);assert.ok(disposed>0,'the parts built before the stop are disposed');}
 finally{THREE.BufferGeometry.prototype.dispose=dispose;}
}finally{sliced?.dispose();await new Promise(resolve=>setTimeout(resolve,0));Object.assign(console,quiet);}
console.log('old town built in slices PASS');`,resolveDir:here,sourcefile:'eden-expansion-slices.mjs',loader:'js'},bundle:true,platform:'node',format:'esm',write:false,logLevel:'silent',banner:{js:"globalThis.location=new URL('http://127.0.0.1/w/eden');"}});
 const file=join(temp,'eden-expansion-slices.mjs');await writeFile(file,result.outputFiles[0].contents);await import(pathToFileURL(file).href);
}finally{await rm(temp,{recursive:true,force:true});}
