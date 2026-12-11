// #7821: a floater is drawn at the hover the world publishes (its record's `poseLift`, the kind's `hover`), in every slot:
// standing free, at a standing place, seated and in a ride's place (a balloon's basket). The page's own record number
// (`hoverHeight`, 1.45 m for a Little Martian) is never the one drawn on the new engine.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import {groundPoses,recordedBody} from '../../../mars/viewer/app/engine-view/recorded-body.ts';
import {FloaterView} from '../../../mars/viewer/app/engine-view/floaters.ts';
import {sampleTake} from '../../../mars/viewer/engine/take/replay.ts';
import type {Take} from '../../../mars/viewer/engine/take/types.ts';
import {chunkOf,TICKS,type Body,type WorldSample} from '../src/v2-engine/takes.ts';

const DT=0.05,B=100,HOVER=1.2,MM=1000;
/** A Little Martian's record (v2/tools/import-body/presets.ts): the page's own 1.45 m beside the world's hover. */
const MARTIAN={family:'floater',type:'ceramic',model:'kalama',radius:.35,hoverHeight:1.45,poseLift:HOVER};
const us=(s:number)=>Math.round((B+s)*1e6);
/** The world's samples for a body held still for 3 s: at `p` (m), in `seat` when given, at a slot's point when `atSlot`. */
const still=(p:[number,number,number],extra:Partial<WorldSample>={}):Body=>({entity:'m',soul:'soul-m',name:'Kala',heading:0,
 samples:[0,1,2,3].map(k=>({at:us(k),p:p.map(v=>v*MM) as [number,number,number],...extra}))});
/** What the page draws at second 1.5: the take's entity, put on its ground point, then the floater view's centre. */
function drawn(b:Body){
 const take=chunkOf([b],B/DT,{rulesVersion:'test/1',datetime:null}).take as unknown as Take,e=sampleTake(take,1.5).entities.m!;
 const record={body:recordedBody(MARTIAN,{})},g=groundPoses({m:e},{m:record}).m!;
 const v=new FloaterView(new THREE.Group(),{baseUrl:'/',loader:{loadAsync:()=>new Promise(()=>{})} as never});
 v.add('m',record.body as never);v.setPose('m',g as never,(B+1.5)/DT,DT);
 const centre=v.object('m')!.position.y;v.dispose();
 return {ground:g.p[1],centre,inSlot:e.state?.inSlot};
}
const near=(a:number,b:number,tol:number,what:string)=>assert.ok(Math.abs(a-b)<=tol,`${what}: ${a.toFixed(3)} vs ${b.toFixed(3)}`);
// the bob (mars/viewer/engine/bodies/pose.ts BOB.amp) moves the centre at most 45 mm either way
const BOB=.046;

test('the record\'s hover for the page is the world\'s: no second number', ()=>{
 assert.equal(recordedBody(MARTIAN,{})!.hoverHeight,HOVER);
 const old={family:'floater',radius:.35,hoverHeight:1.45};
 assert.equal(recordedBody(old,{})!.hoverHeight,1.45,'a record without the world\'s hover (the old engine\'s) keeps its own');
});

test('a floater standing free is drawn at the world\'s hover over its ground point', ()=>{
 // free, the world's pose carries the hover: 0.2 m ground, so the pose is 1.4 m up
 const d=drawn(still([2,.2+HOVER,-3]));
 near(d.ground,.2,1e-6,'ground point');near(d.centre,.2+HOVER,BOB,'drawn centre');
});

test('a floater at a standing place is drawn at the world\'s hover over the place\'s point', ()=>{
 const d=drawn(still([2,.1,-3],{atSlot:true}));
 assert.equal(d.inSlot,1);near(d.ground,.1,1e-6,'ground point');near(d.centre,.1+HOVER,BOB,'drawn centre');
});

test('a floater in a ride\'s place (a balloon\'s basket) is drawn at the world\'s hover over the place, not sunk', ()=>{
 // the world holds a rider at its place's point on the basket's floor, 0.9 m up, with no hover (as every slot holds it)
 const d=drawn(still([2,.9,-3],{atSlot:true,seat:{height:0,lie:false,ride:true}}));
 assert.equal(d.inSlot,1,'a ride\'s place is a slot');near(d.ground,.9,1e-6,'ground point');near(d.centre,.9+HOVER,BOB,'drawn centre');
 // an older sample with the ride's seat alone (no atSlot) is read the same way
 const o=drawn(still([2,.9,-3],{seat:{height:0,lie:false,ride:true}}));
 assert.equal(o.inSlot,1);near(o.centre,.9+HOVER,BOB,'drawn centre, ride seat only');
});

test('a seated floater is drawn from the world\'s seat point, never its hover taken off it', ()=>{
 // a seat: the bridge gives the floor under the seat (0.2 m) and the seat's height (0.465 m); the world holds no hover there
 // (sat down before the window: the sit's contact at 0.5 s), so the page rests it on the seat (floaters.ts settled)
 const b={...still([2,.2,-3],{atSlot:true,seat:{height:.465*MM,lie:false,heading:0}}),seatMoves:[{kind:'sit' as const,start:us(0),contact:us(.5),end:us(.8)}]};
 const d=drawn(b);
 assert.equal(d.inSlot,1);near(d.ground,.2,1e-6,'ground point');
 near(d.centre,.2+.465+.35+.08,BOB,'drawn centre, resting on the seat');
});
