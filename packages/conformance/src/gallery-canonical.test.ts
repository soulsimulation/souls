import {test} from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {mkdtempSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import type {Finding} from './conformance.ts';
import {findingSignature,loadConformanceSupplements} from './supplements.ts';

test('EF4 measures canonical apartment geometry without counting its auxiliary shadow copies or waiving its documented overrun',{timeout:30_000},t=>{
 const dir=mkdtempSync(join(tmpdir(),'ef4-canonical-'));t.after(()=>rmSync(dir,{recursive:true,force:true}));const out=join(dir,'report.json');
 const result=spawnSync(process.execPath,[new URL('../bin/conformance.mjs',import.meta.url).pathname,'--filter','core-apartment-block@1','--k','2','--out',out,'--report-only'],{encoding:'utf8',timeout:25_000});assert.equal(result.status,0,result.stderr);
 const report=JSON.parse(readFileSync(out,'utf8')) as {rendered:number;findings:Finding[]};assert(report.rendered>0);
 const gallery=report.findings.filter(f=>f.stage==='gallery-budget'&&f.code==='triangles');
 assert.equal(gallery.find(f=>f.field==='defaults')?.detail,'6214 > 6000','The original measured budget failure remains visible');
 assert.equal(gallery.find(f=>f.field==='params.w.max')?.detail,'10598 > 6000','Endpoint source geometry remains counted');
 // Exact findings from the supplements: bsgen-20261021.json's, and an intended geometry change's own record (shed roofs, #5069).
 const {allowed}=loadConformanceSupplements();
 assert.deepEqual(gallery.filter(f=>!allowed.has(findingSignature(f))),[],'Canonical capture must preserve the exact documented apartment findings, not a new triangle allowance');
});

test('EF4 figure keeps its normal kit context and measures source geometry without auxiliary shadow copies',{timeout:30_000},t=>{
 const dir=mkdtempSync(join(tmpdir(),'ef4-figure-'));t.after(()=>rmSync(dir,{recursive:true,force:true}));const out=join(dir,'report.json');
 const result=spawnSync(process.execPath,[new URL('../bin/conformance.mjs',import.meta.url).pathname,'--filter','core-figure@1','--k','2','--out',out,'--report-only'],{encoding:'utf8',timeout:25_000});assert.equal(result.status,0,result.stderr);
 const report=JSON.parse(readFileSync(out,'utf8')) as {rendered:number;findings:Finding[];qualificationGaps:unknown[]};
 assert.equal(report.rendered,16,'Every pose, hat and seeded endpoint is still measured');
 assert.deepEqual(report.qualificationGaps,[]);
 assert.deepEqual(report.findings.filter(f=>f.stage==='gallery-budget'),[],'Source figure geometry remains within the unchanged 600-triangle budget');
});
