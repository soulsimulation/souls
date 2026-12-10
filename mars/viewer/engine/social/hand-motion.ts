// The hand actuator's timeline and contact points: pure functions of a recorded motion, shared by the action
// (hand-actuator.ts) and the page that draws it. Imports no action, runtime or spatial service (#6852), so the page's
// first phase takes these without the walking code.
import {dsin,dcos,hypot,type Vec3} from '../core/math.ts';
import type {HandActuatorMotion,HandActuatorParams} from './hand-actuator.ts';
export type {HandActuatorMotion} from './hand-actuator.ts';
export const HAND_REACH_SECONDS=.65,HAND_SWING_SECONDS=2.2,HAND_RELEASE_SECONDS=.7;
export const HAND_IDLE_HANDOFF_SECONDS=1.2;
export const smooth=(v:number)=>{const k=Math.max(0,Math.min(1,v));return k*k*(3-2*k);};
export const handReachSeconds=(m:Pick<HandActuatorMotion,'reach'>)=>m.reach??HAND_REACH_SECONDS;
/** Entry 32: a key / thumb-turn turn, and three raps (the first starts KNOCK_LEAD after the reach, one every KNOCK_PERIOD). */
export const LOCK_TURN_SECONDS=.9,UNLOCK_SLIDE_SECONDS=.4,KNOCK_RAPS=3,KNOCK_PERIOD=.3,KNOCK_LEAD=.1,KNOCK_IN=.35,KNOCK_SECONDS=KNOCK_LEAD+KNOCK_RAPS*KNOCK_PERIOD+.1;
/** Depicted contact times of the raps (seconds from the motion's start). */
export const knockContacts=()=>Array.from({length:KNOCK_RAPS},(_,i)=>HAND_REACH_SECONDS+KNOCK_LEAD+(i+KNOCK_IN)*KNOCK_PERIOD);
/** `release`: the arm's way back down (s; default HAND_RELEASE_SECONDS). Entry 42's storage drawer, carrying in the other hand,
 *  lowered its arm at 0.082 m per 50 ms in 0.7 s (take 5); it takes 1 s. */
export const handReleaseSeconds=(m:Pick<HandActuatorMotion,'release'>)=>m.release??HAND_RELEASE_SECONDS;
export function handSwingSeconds(m:Pick<HandActuatorMotion,'opening'|'stroke'|'slide'|'op'|'hold'|'tug'>){
 if(m.op)return m.op==='knock'?KNOCK_SECONDS:LOCK_TURN_SECONDS;
 if(m.slide)return Math.max(1,Math.abs(m.slide.to-m.slide.from)*3.2);   // a drawer: about a second, an ordinary pull
 const o=m.opening;if(!o)return m.stroke?.seconds??m.tug?.seconds??m.hold??0;
 if(o.bodyPolicy==='door-natural-v2')return Math.max(HAND_SWING_SECONDS,(Math.abs(o.to-o.from)*(o.radius+.42)+.35)*1.5/1.2);
 // Slow a larger opted-in leaf rather than exceeding ordinary walking speed.
 return Math.max(HAND_SWING_SECONDS,Math.abs(o.to-o.from)*hypot(o.radius+(o.side<0?-.5:0),.42)*1.5/1.2);
}
export function handActuatorFrame(m:HandActuatorMotion,seconds:number){
 const R=handReachSeconds(m),swing=handSwingSeconds(m),releaseAt=R+swing;
 // a turned lock changes at the end of the turn; a knock is heard at its first rap
 const commitAt=m.op==='knock'?knockContacts()[0]:m.opening?.to===0||m.stroke||m.tug||m.slide?.to===0?releaseAt:R;
 const k=smooth(((m.abortedAt??seconds)-R)/(swing||1));
 const angle=m.opening?m.opening.from+(m.opening.to-m.opening.from)*k:0,pos=m.slide?m.slide.from+(m.slide.to-m.slide.from)*k:0;
 // Entry 38: a stroke may lower the arm more slowly (a hand coming down from above the shoulder; default 0.7 s)
 // Entry 42: or the motion's own `release` (a storage drawer, carrying in the other hand)
 const rel=m.stroke?.release??handReleaseSeconds(m);
 const weight=m.abortedAt!==undefined?(m.abortWeight??0)*(1-smooth((seconds-m.abortedAt)/rel))
   :smooth(seconds/R)*(1-smooth((seconds-releaseAt)/rel));
 // entry 32: a walk's thumb-turn / key keeps the hand up and slides it to the handle (`slide`), then hands over to the opening
 if(m.passage?.mode==='unlock'&&m.abortedAt===undefined){
  const turn=k,slide=smooth((seconds-releaseAt)/UNLOCK_SLIDE_SECONDS);
  return {angle,pos,weight:smooth(seconds/R),idleBlend:0,idleWeight:1-smooth(seconds/R),armDown:false,commitAt,done:seconds>=releaseAt+UNLOCK_SLIDE_SECONDS,contact:seconds>=commitAt,turn,rap:0,slide,tug:0};
 }
 // Entry 38: a stroke followed by a step back hands the body over soon after the arm is down (`handoff`), before an idle
 // gesture can rise in the 1.2 s idle handoff (take 4: a hand went up to the hair at 0.1 m per 50 ms, then the step back)
 const armDownAt=(m.abortedAt??releaseAt)+rel,idleBlend=smooth((seconds-armDownAt)/HAND_IDLE_HANDOFF_SECONDS),handoff=m.stroke?.handoff??HAND_IDLE_HANDOFF_SECONDS;
 const idleWeight=m.abortedAt!==undefined||seconds<R?1-weight:idleBlend;
 // entry 32: how far the key / thumb-turn has turned (0..1), and how far the knuckles are from the leaf (0 = touching)
 const turn=m.op==='lock'||m.op==='unlock'?k:0;
 let rap=0;if(m.op==='knock'){const f=(seconds-HAND_REACH_SECONDS-KNOCK_LEAD)/KNOCK_PERIOD;if(f<0)rap=1;else if(f>=KNOCK_RAPS)rap=1;else{const x=f%1;rap=x<KNOCK_IN?1-smooth(x/KNOCK_IN):smooth((x-KNOCK_IN)/(1-KNOCK_IN));}}
 // entry 10: how far a bell rope is pulled down (0..1): down over the swing, back up as the arm lowers
 const tug=m.tug?k*(1-smooth((seconds-(m.abortedAt??releaseAt))/rel)):0;
 return {angle,pos,weight,idleBlend,idleWeight,armDown:seconds>=armDownAt,commitAt,done:seconds>=armDownAt+handoff,contact:m.abortedAt===undefined&&seconds>=commitAt,turn,rap,slide:0,tug};
}
/** Entry 32: where the hand is on a lockable door: the key / thumb-turn (0.9 m on a standard door, under the knob), or the
 *  knuckles on the leaf (about 1.38 m, a little towards the hinge). `rap` lifts the knuckles off the leaf between raps. */
export const KNOCK_LIFT=.07;
export function opPoint(o:NonNullable<HandActuatorParams['opening']>,op:'lock'|'unlock'|'knock',rap=0):Vec3{
 const along=op==='knock'?o.radius*.62:o.radius-(o.side<0?.03:0),y=o.hinge[1]+(op==='knock'?o.handleY*1.33:o.handleY*.865),c=dcos(o.yaw),s=dsin(o.yaw);
 // the palm point is a few centimetres off the face it touches (knuckles on the leaf at 0.03 m, fingers round the key bow)
 const off=op==='knock'?.075+KNOCK_LIFT*rap:.085;
 return [o.hinge[0]+c*along+s*off*o.side,y,o.hinge[2]-s*along+c*off*o.side];
}
