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
