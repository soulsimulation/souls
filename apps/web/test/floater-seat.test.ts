// #5979: a floater sits. A Little Martian in a seat rests with its lowest point 80 mm over the seat point, and gets there
// eased on the take's record and the clock (floaters.ts settled), never by a switch. The frames below are the world's
// as the take gives them: the floater glides to the seat at its hover, the world moves it to the seat point in one tick
// at contact (recorded-body.ts: from then on the pose carries the seat, the take's `inSeat`), and back on the rise.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import {groundPoses} from '../../../mars/viewer/app/engine-view/recorded-body.ts';
import {FloaterView,settled} from '../../../mars/viewer/app/engine-view/floaters.ts';
import {floaterPose} from '../../../mars/viewer/engine/bodies/pose.ts';
import {sampleTake} from '../../../mars/viewer/engine/take/replay.ts';
import type {Take} from '../../../mars/viewer/engine/take/types.ts';
import {chunkOf,TICKS,type Body} from '../src/v2-engine/takes.ts';

const DT=0.05,B=100,FLOOR=0.2,SEAT=0.465,LIFT=1.234;
/** A Little Martian's record (v2/tools/import-body/presets.ts): radius 0.35, hover 1.45, the world's hover 1.234 m. */
const MARTIAN={family:'floater',type:'ceramic',model:'kalama',radius:.35,hoverHeight:1.45,poseLift:LIFT};
const tickOf=(s:number)=>(B+s)/DT,us=(s:number)=>Math.round((B+s)*1e6);
const SIT={kind:'sit',start:us(2),contact:us(2.6),land:us(3)},RISE={kind:'rise',start:us(6),contact:us(6.5),land:us(7.1)};
type E={p:number[];yaw:number;pitch:number;roll:number;activity:string;speed:number;state:Record<string,unknown>};

/** The world's frame at second s: walk to the stand point, a sit (glide over [2, 2.6], in the seat from 2.6), a rise
 *  (still seated to 6.5, glide off over [6.5, 7.1]). `seatFrom`: when the seat's height reached the page (late). */
function frame(s:number,seatFrom=2):E{
 const inSeat=s>=2.6&&s<6.5,sitting=s>=2&&s<6;
 const x=s<2?1+(2-Math.min(Math.max(s,1),2)):s<2.6?1-(s-2)/0.6*0.55:s<6.5?0.45:s<7.1?0.45+(s-6.5)/0.6*0.55:1;
 const state:Record<string,unknown>={inSeat,...(s>=2?{seatMove:s<6?SIT:RISE}:{}),...(sitting&&s>=seatFrom?{seatHeight:SEAT}:{})};
 return {p:[x,inSeat?FLOOR:FLOOR+LIFT,-3],yaw:0,pitch:0,roll:0,activity:sitting?'sit':'idle',speed:0,state};
}
function view(){
 const v=new FloaterView(new THREE.Group(),{baseUrl:'/world-assets/littlemartians/characters',loader:{loadAsync:()=>new Promise(()=>{})} as never});
 v.add('m',MARTIAN as never);
 return v;
}
/** Draws the floater at second s as the page does (LiveWorld: groundPoses, then the floater view); its holder's place. */
function draw(v:FloaterView,s:number,seatFrom=2){
 const e=groundPoses({m:frame(s,seatFrom)},{m:{body:MARTIAN}}).m!;
 v.setPose('m',e,tickOf(s),DT);
 return v.object('m')!.position.clone();
}
/** The bob at second s (pose.ts): what the drawn centre carries over its hover. */
const bob=(s:number)=>floaterPose('m',{p:[0,0,0],yaw:0},{family:'floater',radius:.35,hoverHeight:0},tickOf(s),DT).p[1];
const frames=(from:number,to:number)=>Array.from({length:Math.round((to-from)*60)+1},(_,i)=>from+i/60);

test('A1: a seated floater is drawn with its centre 0.43 m over the seat point',()=>{
 const v=view();
 for(const s of [3,4.5,5.9]){
  const over=draw(v,s).y-bob(s)-(FLOOR+SEAT);
  assert.ok(Math.abs(over-0.43)<0.01,`at ${s} s its centre is ${over.toFixed(3)} m over the seat point`);
 }
 // a body drawn sitting with no record of its sit (it sat before the window began, or an old engine's take)
 const e={...frame(4),state:{seatHeight:SEAT}};
 assert.ok(Math.abs(settled({family:'floater',radius:.35,hoverHeight:1.45},e).hoverHeight-(SEAT+0.43))<1e-9);
 v.dispose();
});

test('A2: through a sit and a rise no drawn frame moves the body more than 60 mm in a sixtieth of a second',()=>{
 for(const seatFrom of [2,2.3]){   // 2.3: the seat's height reached the page late; it eases over the time left to contact
  const v=view();let last:THREE.Vector3|null=null,worst=0,at=0;
  for(const s of frames(1.5,7.6)){
   const p=draw(v,s,seatFrom);
   if(last&&p.distanceTo(last)>worst){worst=p.distanceTo(last);at=s;}
   last=p;
  }
  assert.ok(worst<=0.06,`seat known from ${seatFrom} s: a ${(worst*1000).toFixed(0)} mm step at ${at.toFixed(3)} s`);
  v.dispose();
 }
});

test('A3: a seek into the sit draws what playing through to it draws',()=>{
 const played=view(),pose=new Map<number,THREE.Vector3>();
 for(const s of frames(1.5,3.5))pose.set(Math.round(s*60),draw(played,s));
 for(const s of [2.3,2.6,3.5]){
  const seek=view(),got=draw(seek,s),want=pose.get(Math.round(s*60))!;
  assert.ok(got.distanceTo(want)<1e-9,`at ${s} s the seek draws ${got.toArray()} against ${want.toArray()}`);
  seek.dispose();
 }
 played.dispose();
});

test('A4: a standing, walking, riding or sleeping floater keeps its hover',()=>{
 const body={family:'floater' as const,radius:.35,hoverHeight:1.45};
 for(const e of [{activity:'idle',state:{}},{activity:'walk',state:{}},{activity:'ride',state:{inSeat:false}},{activity:'walk',state:{seatMove:SIT}}])
  assert.equal(settled(body,e,us(9)).hoverHeight,1.45,e.activity);
 for(const standingFraction of [0,0.5,1])
  assert.equal(settled(body,{activity:'sleep',state:{sleepPose:{standingFraction}}}).hoverHeight,0.35+0.15+(1.45-0.35-0.15)*standingFraction);   // as before #5979
});

test('a take without inSeat (an older take) is drawn seated while its activity sits, with no easing',()=>{
 const body={family:'floater' as const,radius:.35,hoverHeight:1.45},{inSeat:_,...old}=frame(2.3).state;
 assert.ok(Math.abs(settled(body,{activity:'sit',state:old},us(2.3)).hoverHeight-(SEAT+0.43))<1e-9);
 assert.equal(settled(body,{activity:'idle',state:{seatMove:RISE}},us(6.7)).hoverHeight,1.45);
});

// The same sit and rise as the page gets it: the world's samples (the floater glides to the seat at its hover, the
// world puts it on the seat point in one tick, and lifts it back to its hover in one tick at the rise's contact),
// through the v2 page's takes (takes.ts chunkOf) and their replay between ticks (replay.ts sampleTake), as LiveWorld
// draws them. The take blends the track over that one tick, so its `inSeat` is blended the same way.
const MM=1000,S0:[number,number,number]=[1000,FLOOR*MM+LIFT*MM,-3000],Q:[number,number,number]=[450,FLOOR*MM,-3000];
const hover=(p:readonly number[]):[number,number,number]=>[p[0],FLOOR*MM+LIFT*MM,p[2]];
const mix=(a:readonly number[],b:readonly number[],u:number)=>a.map((x,i)=>x+(b[i]-x)*u) as [number,number,number];
function floaterBody():Body{
 const seat={height:SEAT*MM,lie:false,heading:Math.PI/2},samples:Body['samples']=[];
 for(let k=0;k<=10;k++)samples.push({at:us(1+k*0.1),p:mix([2000,S0[1],-3000],S0,k/10)});
 for(let k=1;k<=11;k++)samples.push({at:us(2+k*0.05),p:hover(mix(S0,Q,k/12))});
 samples.push({at:us(2.6),p:Q,seat},{at:us(4),p:Q,seat},{at:us(6.45),p:Q,seat},{at:us(6.5),p:hover(Q)});
 for(let k=1;k<=12;k++)samples.push({at:us(6.5+k*0.05),p:hover(mix(Q,S0,k/12))});
 samples.push({at:us(7.2),p:S0});
 return {entity:'m',soul:'soul-m',name:'Kala',heading:Math.PI,samples,turns:[{at:us(2),from:Math.PI,to:Math.PI/2}],
  seatMoves:[{kind:'sit',start:us(2),contact:us(2.6),end:us(3)},{kind:'rise',start:us(6),contact:us(6.5),end:us(6.8)}]};
}
function taken(b:Body){
 const from=B/DT,chunks=Array.from({length:10},(_,i)=>chunkOf([b],from+i*TICKS,{rulesVersion:'test/1',datetime:null}).take as unknown as Take);
 return (s:number)=>{const i=Math.min(9,Math.floor(s+1e-9));return sampleTake(chunks[i],s-i).entities[b.entity]!;};
}
function drawTaken(v:FloaterView,at:(s:number)=>ReturnType<ReturnType<typeof taken>>,s:number){
 const e=groundPoses({m:at(s)},{m:{body:MARTIAN}}).m!;
 v.setPose('m',e as never,tickOf(s),DT);
 return v.object('m')!.position.clone();
}

test('A2 through the take: a floater\'s sit and rise drawn at 60 fps from the take never step more than 60 mm',()=>{
 const at=taken(floaterBody()),v=view();
 let last:THREE.Vector3|null=null,worst=0,when=0;
 for(const s of frames(1.5,7.6)){
  const p=drawTaken(v,at,s);
  if(last&&p.distanceTo(last)>worst){worst=p.distanceTo(last);when=s;}
  last=p;
 }
 assert.ok(worst<=0.06,`a ${(worst*1000).toFixed(0)} mm step at ${when.toFixed(3)} s`);
 // and it rests on the seat: centre 0.43 m over the seat point once seated
 const over=drawTaken(v,at,4.5).y-bob(4.5)-(FLOOR+SEAT);
 assert.ok(Math.abs(over-0.43)<0.01,`seated, its centre is ${over.toFixed(3)} m over the seat point`);
 v.dispose();
});

test('the take\'s inSeat is 0 or 1 at its ticks and blends only over the tick the world moves the body',()=>{
 const at=taken(floaterBody()),inSeat=(s:number)=>at(s).state.inSeat;
 for(const s of [1.5,2.5,6.5,7])assert.equal(inSeat(s),0,`${s}`);
 for(const s of [2.6,4,6.45])assert.equal(inSeat(s),1,`${s}`);
 assert.ok(Math.abs((inSeat(2.575) as number)-0.5)<1e-9);
 assert.ok(Math.abs((inSeat(6.475) as number)-0.5)<1e-9);
});
