// Soul Actions #441 (W107): juggling three balls with real custody. The held set stays one item, in one hand, for the
// whole action; `juggle_v1` drives both hand points on the world tick. Every hand point and ball position is a pure
// function of the recorded `JuggleV1` and the tick, so live play, replay and every viewer agree. No ball physics: a
// 3-ball cascade (each throw lands in the other hand one dwell before that hand's next throw), no drops, no bounce.
// Stopping ends the throws, not the catches: what is in the air lands, the hands gather and come down, then it ends.
import {z} from 'zod';
import type {ActionDef,Diagnostic,StepResult} from '../actions/types.ts';
import type {Runtime} from '../runtime/runtime.ts';
import type {Entity} from '../world/types.ts';
import type {Vec3} from '../core/math.ts';
import {otherHand,type Hand} from './body.ts';
import {followHand,heldBy,isItem} from './model.ts';
import {JUGGLE,juggleHand,juggleThrowAt as throwAt,juggleThrows,juggleTimes} from './juggle-pattern.ts';
export * from './juggle-pattern.ts';

type Params={actor:string;item:string;seconds:number;colors?:[string,string,string]};
type Plan={hand:Hand};
type Exec={id:string;p:Params;hand:Hand;at:Vec3;level:number;base:string;stopping:boolean};
/** 'juggle': a new act planned during a run replaces it; the reservations make the new act wait for the landing. */
const still=new Set(['idle','gather','converse','listen','watch','juggle']);
const issue=(code:string,message:string,subjects:string[]):Diagnostic=>({code:'juggle.'+code,message,subjects});
function admission(rt:Runtime,p:Params,running=false):{actor:Entity;item:Entity;hand:Hand}|Diagnostic{
 const actor=rt.world.entities[p.actor],item=rt.world.entities[p.item],h=actor?.human;
 if(!h||actor.kind!=='human'||actor.body&&actor.body.family!=='humanoid')return issue('body-family','Juggling needs humanoid hands.',[p.actor]);
 if(h.grip||h.riding||h.on||h.shore||h.boatPassenger||h.boatTransit||h.sleepPose)return issue('occupied','Let go of what is supporting you before juggling.',[p.actor]);
 if(!running&&rt.holder('actor:'+p.actor).some(id=>rt.records.get(id)?.verb==='walk_to'))return issue('not-still','Stop walking before juggling.',[p.actor]);
 if(!still.has(h.activity))return issue('not-still','Stand still and clear before juggling.',[p.actor]);
 if(!item||!isItem(item)||item.support?.kind!=='in-hand'||item.support.by!==p.actor)return issue('not-held','Hold the balls before juggling.',[p.actor,p.item]);
 if(heldBy(rt.world,p.actor).length!==1)return issue('hand-full','Juggling needs the other hand free.',[p.actor]);
 return {actor,item,hand:item.support.hand};
}
function finish(rt:Runtime,ex:Exec){
 const h=rt.world.entities[ex.p.actor]?.human;if(!h)return;
 if(h.activity==='juggle')h.activity=ex.base;
 if(h.juggleV1&&h.juggleV1.endTick===undefined)h.juggleV1={...h.juggleV1,endTick:rt.tick};
 if(h.hands)delete h.hands[otherHand(ex.hand)];
}
export const juggle:ActionDef<Params,Plan,Exec>={
 verb:'juggle_v1',
 description:'Juggle a held set of three balls in a cascade, standing still with the other hand free. Recorded on the world tick; a cancel stops the throws, lets what is in the air land and lowers the hands, with the set still in hand.',
 schema:z.object({actor:z.string().min(1).max(80),item:z.string().min(1).max(80),seconds:z.number().min(JUGGLE.MIN_SECONDS).max(JUGGLE.MAX_SECONDS),colors:z.tuple([z.string().max(16),z.string().max(16),z.string().max(16)]).optional()}).strict(),
 // actor: the body holds its place while the balls are up (nobody's make-way moves it) and a new act waits for the landing
 reservations:(_w,p)=>[{resource:'actor:'+p.actor,mode:'exclusive'},{resource:'hand:'+p.actor+':left',mode:'exclusive'},{resource:'hand:'+p.actor+':right',mode:'exclusive'},{resource:'entity:'+p.item,mode:'exclusive'}],
 plan(rt,p){const a=admission(rt,p);return 'code' in a?{ok:false,diagnostic:a}:{ok:true,program:{hand:a.hand}};},
 start(rt,p,plan,id){
  const actor=rt.world.entities[p.actor],h=actor.human!;
  h.juggleV1={item:p.item,hand:plan.hand,startTick:rt.tick,throws:juggleThrows(p.seconds),...(p.colors?{colors:p.colors}:{})};
  return {id,p:structuredClone(p),hand:plan.hand,at:[...actor.pose.p],level:h.level,base:h.activity,stopping:false};
 },
 step(rt,ex):StepResult{
  const a=admission(rt,ex.p,true);if('code' in a){finish(rt,ex);return {status:'failed',diagnostic:a};}
  const h=a.actor.human!,s=h.juggleV1;
  if(!s||s.item!==ex.p.item||h.level!==ex.level||a.actor.pose.p.some((n,i)=>Math.abs(n-ex.at[i])>1e-6)){finish(rt,ex);return {status:'failed',diagnostic:issue('moved','The body stopped being still; the juggling ended with the balls in hand.',[ex.p.actor])};}
  h.activity='juggle';
  const hands=h.hands??={};
  for(const hand of [s.hand,otherHand(s.hand)] as Hand[])hands[hand]=juggleHand(s,hand,rt.tick,a.actor.pose.p,a.actor.pose.yaw);
  followHand(a.item,hands[a.hand]!,a.actor.pose.yaw);
  if(rt.tick-s.startTick>=juggleTimes(s).end){const throws=s.throws;finish(rt,ex);return {status:'completed',outputs:{throws}};}
  return {status:'running',phase:ex.stopping?'stopping':'juggling'};
 },
 cancel(rt,ex){
  if(ex.stopping)return {ok:true,deferred:true};
  const h=rt.world.entities[ex.p.actor]?.human,s=h?.juggleV1;if(!h||!s){finish(rt,ex);return {ok:true};}
  ex.stopping=true;
  // the next throw still goes if its hand is already scooping into it (a hand never jumps back out mid-scoop)
  const t=rt.tick-s.startTick,next=Math.max(0,Math.ceil((t-JUGGLE.RAISE)/JUGGLE.BEAT)),keep=throwAt(next)-t<=4?next+1:next;
  const throws=Math.min(s.throws,keep);
  h.juggleV1={...s,throws,...(throws<=0?{stopTick:rt.tick}:{})};
  return {ok:true,deferred:true};
 },
 resumable:true,
};
