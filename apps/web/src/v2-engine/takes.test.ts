// #4153: the v2 bodies' samples become the take chunks the old page already draws (takes.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { recordedTakeChunkSchema } from '@souls/protocol';
import { V2Bridge } from './bridge.ts';
import { defaultLookOf, entityWithLook } from './take-bodies.ts';
import { TakePeople } from '../../../../mars/viewer/app/engine-view/take-replay.ts';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { cutSeatMoves, glideOf, type SeatMove } from './take-gestures.ts';
import { activityAt, chunkEnd, chunkOf, motionAt, positionAt, facingHandoffs, DT, TICKS, TICK_US, TURN_RATE, type Body } from './takes.ts';

const FROM = 1000; // a chunk's first tick (aligned to TICKS)
const t0 = FROM * TICK_US;
/** Walks +x at 1 m/s for 2 s from (10 m, 0, 5 m), sampled every 0.2 s as v2's parts carry them; then stands. */
const walker: Body = { entity: 'v2_a_1', soul: 'soul-a-1', name: 'Ada', heading: 1, samples: Array.from({ length: 11 }, (_, i) => ({ at: t0 + i * 200_000, p: [10_000 + i * 200, 0, 5_000] as [number, number, number] })) };
const stander: Body = { entity: 'v2_a_2', soul: 'soul-a-2', name: 'Bo', heading: 0.5, samples: [{ at: t0 - 5_000_000, p: [0, 0, 0] }] };
const frame = { rulesVersion: 'test/1', datetime: '2026-06-01T12:00:00.000Z' };

test('a chunk is a recorded take chunk the page accepts', () => {
  const c = chunkOf([walker, stander], FROM, frame);
  assert.equal(c.toTick - c.fromTick, TICKS);
  assert.ok(recordedTakeChunkSchema.safeParse(c).success);
});

test('the replay draws each body where its samples have it, facing the way it walks, walking', () => {
  const take = chunkOf([walker, stander], FROM, frame).take as unknown as Take;
  for (const k of [0, 5, 13, 20]) {
    const at = sampleTake(take, k * take.dt).entities.v2_a_1, want = positionAt(walker.samples, (FROM + k) * TICK_US)!;
    assert.ok(Math.abs(at.p[0] - want[0] / 1000) < 0.002 && Math.abs(at.p[2] - want[2] / 1000) < 0.002, `tick ${k}: ${at.p} vs ${want}`);
    assert.ok(Math.abs(at.yaw-(k===0?1:0))<.002, 'the first step turns from placed facing into +x without changing its path');
    assert.equal(at.activity, 'walk');
    assert.ok(Math.abs((at.speed ?? 0) - 1) < 0.03, `speed ${at.speed}`);
  }
  const bo = sampleTake(take, 0.5).entities.v2_a_2;
  assert.deepEqual(bo.p, [0, 0, 0]);
  assert.equal(bo.activity, 'idle');
  assert.ok(Math.abs(bo.yaw - 0.5) < 0.002, 'a body that has not moved keeps its placed heading');
  assert.equal((take.tracks.v2_a_2 as unknown[]).length, 2, 'a still body is two samples');
});

test('never past the newest sample: a body stops where its samples stop, and stands', () => {
  const take = chunkOf([walker], FROM + TICKS * 2, frame).take as unknown as Take; // 2 s on: after the last sample
  const at = sampleTake(take, 0.5).entities.v2_a_1;
  assert.ok(Math.abs(at.p[0] - 12) < 0.001);
  assert.equal(at.activity, 'idle');
  assert.ok(Math.abs(at.yaw) < 0.002, 'it keeps facing the way it last walked');
});

test('a body with no sample by the chunk end is not in it; chunks end on whole chunks', () => {
  const late: Body = { ...walker, entity: 'v2_late', samples: [{ at: (FROM + TICKS + 1) * TICK_US, p: [0, 0, 0] }] };
  assert.equal(Object.keys((chunkOf([late], FROM, frame).take as { tracks: object }).tracks).length, 0);
  assert.equal(chunkEnd((FROM + TICKS + 7) * TICK_US), FROM + TICKS);
});


test('posture base changes preserve one-shot age and seated wave release in actual take history',()=>{
  const take=chunkOf([stander],FROM,frame).take as unknown as Take,id=stander.entity;
  const history=(changes:Take['changes'],tick:number,activity:string)=>{const people=new TakePeople({...take,changes});return (people as unknown as {activityHistory(id:string,tick:number,act:string,walk:number):{activityAge?:number;postureChange?:unknown;waveSamples?:unknown[]}}).activityHistory(id,tick,activity,0);};
  const base:Take['changes']=[[0,id,'activity','idle'],[2,id,'activity','nod'],[2,id,'baseActivity','sit'],[8,id,'baseActivity',null]];
  const nod=history(base,10,'nod');assert.equal(nod.activityAge,.4);assert.ok(nod.postureChange,'base-only seat exit is retained without restarting nod');
  assert.ok(history([[0,id,'activity','nod'],[0,id,'baseActivity','sit'],[8,id,'baseActivity',null]],10,'nod').postureChange,'first retained activity still carries a base-only posture change');
  const wave=history([[0,id,'activity','sit'],[0,id,'baseActivity','sit'],[2,id,'activity','wave'],[8,id,'activity','sit']],9,'sit');
  assert.equal(wave.waveSamples?.length,1,'seated return keeps the original wave release sample');
});


test('standing retargets begin at the previous drawn heading, including immediate turns and fresh seeks', () => {
  const samples = [{ at: t0, p: [0, 0, 0] as [number, number, number] }];
  const turns = [{ at: t0 + 1e6, from: 0, to: Math.PI / 2 }, { at: t0 + 1.1e6, from: Math.PI / 2, to: -Math.PI / 2 },
    { at: t0 + 1.1e6, from: -Math.PI / 2, to: Math.PI }];
  const at = (t: number) => motionAt(samples, t0 + t * 1e6, 0, turns).heading;
  assert.ok(Math.abs(at(1.1) - at(1.1 - .00001)) < .001, 'unfinished and same-time targets cannot replace the drawn origin');
  assert.ok(at(1.1) > .4 && at(1.1) < .42, 'the first quarter turn was only partly drawn');
  assert.ok(Math.abs(at(2) - Math.PI) < 1e-9, 'the final target is reached');
  const chronological = [1, 1.1, 1.2, 1.4, 2].map(at);
  for (const i of [4, 1, 3, 0, 2]) assert.equal(at([1, 1.1, 1.2, 1.4, 2][i]), chronological[i], 'seeks do not depend on previous draws');
  assert.equal(motionAt([{ at: t0, p: [0, 0, 0] }, { at: t0 + 3e6, p: [3000, 0, 0] }], t0 + 2e6, 0, turns).heading, 0, 'ordinary walking owns its heading');
  assert.equal(motionAt([{ at: t0, p: [0, 0, 0], seat: { height: 1, lie: false, heading: .7 } }], t0 + 2e6, 0, turns).heading, .7, 'a seat owns its heading');
});


test('an unfinished turn keeps its origin through movement, retargets at the stop and samples without mutable history', () => {
  const samples = [{ at: t0, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 950_000, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 1_450_000, p: [70, 0, 0] as [number, number, number] }];
  const turns = [{ at: t0 + 950_000, from: Math.PI, to: 0 }, { at: t0 + 1_450_000, from: 0, to: Math.PI / 2 }];
  const at = facingHandoffs(samples, Math.PI, turns);
  const angle = (a: number, b: number) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
  assert.equal(at(t0 + 950_000), Math.PI, 'the new segment starts from the prior drawn facing');
  assert(angle(at(t0 + 1_450_000 - 1)!, at(t0 + 1_450_000 + 1)!) < .001, 'the final native turn starts at the attained moving heading');
  assert(angle(at(t0 + 2_000_000)!, Math.PI / 2) < .001, 'the final native facing is not hidden by the earlier handoff');
  const expected = [900_000, 950_000, 1_000_000, 1_450_000, 2_000_000].map(t => at(t0 + t));
  const cold = facingHandoffs(structuredClone(samples), Math.PI, structuredClone(turns));
  for (const i of [4, 1, 3, 0, 2]) assert.equal(cold(t0 + [900_000, 950_000, 1_000_000, 1_450_000, 2_000_000][i]), expected[i]);
});


test('walking starts from the actual slot owner even when an older completed turn has the same travel target', () => {
  const samples = [{ at: t0, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 1_000_000, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 1_500_000, p: [70, 0, 0] as [number, number, number] }];
  const at = facingHandoffs(samples, 0, [{ at: t0, from: 0, to: 0 }], [{ at: t0 + 500_000, heading: Math.PI / 2, from: Math.PI / 2 }]);
  assert.equal(at(t0 + 1_000_000), Math.PI / 2);
  assert.ok(at(t0 + 1_000_001)! > Math.PI / 2 - .001);
  assert.ok(Math.abs(at(t0 + 1_500_000)!) < .001);
});


test('a seat takes ownership at its recorded arrival without cancelling the preceding turn early', () => {
  const samples = [{ at: t0, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 950_000, p: [0, 0, 0] as [number, number, number] },
    { at: t0 + 1_450_000, p: [70, 0, 0] as [number, number, number], seat: { height: 450, lie: false, heading: .7 } }];
  const at = facingHandoffs(samples, Math.PI, [{ at: t0 + 950_000, from: Math.PI, to: 0 }]);
  assert.ok(at(t0 + 1_000_000)! > 3 && at(t0 + 1_000_000)! < Math.PI, 'the preceding free turn remains in flight');
  // P5d D2 (no sit record): the seat's facing is eased in from its recorded instant, from the heading attained then
  const attained = at(t0 + 1_449_999)!;
  assert.ok(Math.abs(at(t0 + 1_450_000)! - attained) < .002, 'the seat starts its turn at its recorded instant, from the attained heading');
  assert.ok(Math.abs(at(t0 + 1_450_000 + 1_000_000)! - .7) < 1e-9, 'and ends facing out of the seat');
  assert.equal(motionAt(samples, t0 + 1_450_000, Math.PI).heading, .7);
});

// P5d: a sit and a rise as P4d's world records them, on Eden's bench (stand point S0, seat point Q on the floor).
const B = 100_000_000, S0: [number, number, number] = [-400, 0, 574], Q: [number, number, number] = [-400, 0, 20];
const ease = (u: number) => u * u * (3 - 2 * u), us = (s: number) => B + Math.round(s * 1e6);
const lerp = (a: readonly number[], b: readonly number[], u: number) => a.map((x, i) => x + (b[i] - x) * u) as [number, number, number];
function seatBody({ turn = true, records = true } = {}): Body {
  const seat = { height: 465, lie: false, heading: Math.PI / 2 };
  const samples: Body['samples'] = [{ at: us(0), p: [1100, 0, 574] }, { at: us(0.5), p: [1100, 0, 574] }];
  for (let k = 1; k <= 15; k++) samples.push({ at: us(0.5 + k * 0.1), p: lerp([1100, 0, 574], S0, k / 15) });
  for (let k = 1; k <= 11; k++) samples.push({ at: us(2 + k * 0.05), p: lerp(S0, Q, ease(k / 12)) });
  samples.push({ at: us(2.6), p: Q, seat }, { at: us(4), p: Q, seat }, { at: us(6.45), p: Q, seat }, { at: us(6.5), p: Q });
  for (let k = 1; k <= 12; k++) samples.push({ at: us(6.5 + k * 0.05), p: lerp(Q, S0, ease(k / 12)) });
  samples.push({ at: us(7.2), p: S0 });
  for (let k = 1; k <= 13; k++) samples.push({ at: us(7.2 + k * 0.1), p: lerp(S0, [-1700, 0, 574], k / 13) });
  return { entity: 'v2_s_1', soul: 'soul-s-1', name: 'Sol', heading: Math.PI, samples,
    ...(turn ? { turns: [{ at: us(2), from: Math.PI, to: Math.PI / 2 }] } : {}),
    ...(records ? { seatMoves: [{ kind: 'sit' as const, start: us(2), contact: us(2.6), end: us(3) }, { kind: 'rise' as const, start: us(6), contact: us(6.5), end: us(6.8) }] } : {}) };
}
function seatTake(b: Body) {
  const chunks = Array.from({ length: 10 }, (_, i) => chunkOf([b], B / TICK_US + i * TICKS, frame).take as unknown as Take);
  return (s: number) => { const i = Math.min(9, Math.floor(s + 1e-9)); return sampleTake(chunks[i], s - i).entities[b.entity]; };
}
const turnBy = (a: number, b: number) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
const ticksIn = (from: number, to: number) => Array.from({ length: Math.round((to - from) / 0.05) + 1 }, (_, i) => +(from + i * 0.05).toFixed(2));

test('P5d D1a: the world gliding a body onto and off its seat is never drawn as a walk', () => {
  const b = seatBody(), at = seatTake(b);
  for (const s of [...ticksIn(2, 3), ...ticksIn(6, 7.15)]) {
    assert.notEqual(at(s).activity, 'walk', `take activity at ${s}`);
    assert.notEqual(activityAt(b, us(s)), 'walk', `activityAt at ${s}`);
  }
  assert.equal(at(1.5).activity, 'walk'); assert.equal(at(7.6).activity, 'walk');
});

test('P5d D2/D3: the drawn heading eases into the seat from the sit\'s start, holds through the rise, and turns into the walk', () => {
  for (const turn of [true, false]) {
    const at = seatTake(seatBody({ turn }));
    for (const s of ticksIn(1.9, 7.65))
      assert.ok(turnBy(at(s + 0.05).yaw, at(s).yaw) <= 1.5 * TURN_RATE * DT + 0.002, `turn ${turn}: ${s} -> ${s + 0.05}: ${at(s).yaw} -> ${at(s + 0.05).yaw}`);
    for (const s of ticksIn(2.6, 7.15)) assert.ok(turnBy(at(s).yaw, Math.PI / 2) < 0.002, `turn ${turn}: facing out of the seat at ${s}: ${at(s).yaw}`);
    assert.ok(turnBy(at(7.6).yaw, Math.PI) < 0.002, `turn ${turn}: walking -x by 7.6 s: ${at(7.6).yaw}`);
    assert.ok(turnBy(at(2).yaw, Math.PI) < 0.002, `turn ${turn}: still facing its walk at the sit's start`);
    assert.ok(turnBy(at(2.05).yaw, Math.PI) > 0.01 && turnBy(at(2.05).yaw, Math.PI / 2) > 0.5, `turn ${turn}: turning from the sit's start: ${at(2.05).yaw}`);
  }
});

test('P5d: the glides move no position; every track position is the samples\'', () => {
  const b = seatBody(), at = seatTake(b);
  for (const s of ticksIn(0, 9.5)) {
    const p = at(s).p, want = positionAt(b.samples, us(s))!;
    assert.ok(Math.hypot(p[0] * 1000 - want[0], p[1] * 1000 - want[1], p[2] * 1000 - want[2]) <= 1, `${s}: ${p} vs ${want}`);
  }
});

test('P5d review: a run\'s end cuts only its own seat moves', () => {
  const moves: SeatMove[] = [{ kind: 'sit', start: us(2), contact: us(2.6), end: us(3), run: 'mine' }];
  cutSeatMoves(moves, us(2.2), 'another'); assert.equal(moves[0].cut, undefined, 'another run ending leaves the sit whole');
  cutSeatMoves(moves, us(2.2), 'mine'); assert.equal(moves[0].cut, us(2.2), 'its own run ending cuts it');
});

test('P5d review: a sit cut before its contact glides back for as long as it had run, and is not drawn as a walk', () => {
  const m: SeatMove = { kind: 'sit', start: us(2), contact: us(2.6), end: us(3), cut: us(2.3) };
  assert.deepEqual(glideOf(m), [us(2), us(2.6)]);
  const samples: Body['samples'] = [{ at: us(0), p: [1100, 0, 574] }, { at: us(0.5), p: [1100, 0, 574] }];
  for (let k = 1; k <= 15; k++) samples.push({ at: us(0.5 + k * 0.1), p: lerp([1100, 0, 574], S0, k / 15) });
  const mid = lerp(S0, Q, ease(.5));
  for (let k = 1; k <= 6; k++) samples.push({ at: us(2 + k * 0.05), p: lerp(S0, mid, k / 6) });
  for (let k = 1; k <= 6; k++) samples.push({ at: us(2.3 + k * 0.05), p: lerp(mid, S0, k / 6) });
  samples.push({ at: us(4), p: S0 });
  const b: Body = { entity: 'v2_s_1', soul: 'soul-s-1', name: 'Sol', heading: Math.PI, samples, seatMoves: [m] };
  for (const s of ticksIn(2, 2.55)) assert.notEqual(activityAt(b, us(s)), 'walk', `activityAt at ${s}`);
});

test('P5d review: a seat sample a tick after the record\'s contact does not flicker to standing; a rise from a bed keeps its timing', () => {
  const late = seatBody(), seat = late.samples.find(x => x.seat)!;
  late.samples.splice(late.samples.indexOf(seat), 1, { ...seat, at: us(2.65) });
  for (const s of ticksIn(2.05, 2.8)) assert.equal(activityAt(late, us(s)), 'sit', `sit at ${s}`);
  // and a floor sample a tick after a rise's contact (as the world stamps it on the page, 29 Nov film) does not flicker to sitting
  const rise = seatBody(), floor = rise.samples.find(x => x.at === us(6.5))!;
  rise.samples.splice(rise.samples.indexOf(floor), 1, { ...floor, seat: rise.samples.find(x => x.seat)!.seat }, { at: us(6.55), p: lerp(Q, S0, ease(1 / 12)) });
  rise.samples.splice(rise.samples.findIndex(x => x.at === us(6.55)) + 1, 1);
  for (const s of ticksIn(6.0, 7.0)) assert.notEqual(activityAt(rise, us(s)), 'sit', `risen at ${s}`);
  const bed = { height: 400, lie: true }, lying: Body = { entity: 'v2_s_1', soul: 'soul-s-1', name: 'Sol', heading: 0,
    samples: [{ at: us(0), p: Q, seat: bed }, { at: us(2.45), p: Q, seat: bed }, { at: us(2.5), p: Q }, { at: us(3.1), p: S0 }],
    seatMoves: [{ kind: 'rise', start: us(2), contact: us(2.5), end: us(2.8) }] };
  for (const s of ticksIn(2, 2.45)) assert.equal(activityAt(lying, us(s)), 'lie', `lying until its contact at ${s}`);
});

test('a late first motion sample cannot replace the preceding chunk facing with a zero-speed travel heading',()=>{
 const start=1_000_000_000_000,first=start+1_050_000;
 const before:Body={entity:'late-motion',soul:'soul-late',name:'Late',heading:Math.PI,samples:[{at:0,p:[-41000,0,35000]}]};
 const after:Body={...before,heading:.64,samples:[...before.samples,{at:first,p:[-40930,0,35000]},{at:first+200000,p:[-40650,0,35000]},{at:first+400000,p:[-40370,0,35000]},{at:first+500000,p:[-40370,0,35000]}],turns:[{at:first+500000,from:-Math.PI,to:.64}]};
 const a=chunkOf([before],start/TICK_US,frame,10).take as unknown as Take,b=chunkOf([after],start/TICK_US+10,frame,10).take as unknown as Take;
 const left=sampleTake(a,.5-1e-6).entities[before.entity],right=sampleTake(b,0).entities[before.entity];
 assert(turnBy(left.yaw,right.yaw)<.002,`chunk handoff ${left.yaw} -> ${right.yaw}`);
 assert.deepEqual(right.p,positionAt(after.samples,start+500000)!.map(v=>Math.round(v)/1000),'positions still follow their recorded samples');
});

test('first motion and a sharp recorded corner turn the drawing without changing the recorded path',()=>{
 const samples=[{at:t0+100000,p:[0,0,0] as [number,number,number]},{at:t0+1100000,p:[1400,0,0] as [number,number,number]},{at:t0+2100000,p:[1400,0,-1400] as [number,number,number]}];
 const body:Body={entity:'first-corner',soul:'soul-corner',name:'Corner',heading:Math.PI,samples};
 const take=chunkOf([body],FROM,frame,50).take as unknown as Take;
 let prior=sampleTake(take,0).entities[body.entity];
 for(let i=1;i<150;i++){const t=i/60,next=sampleTake(take,t).entities[body.entity];assert(turnBy(prior.yaw,next.yaw)<=1.5*TURN_RATE/60+.003,`heading at ${t}: ${prior.yaw} -> ${next.yaw}`);for(let k=0;k<3;k++)assert(Math.abs(next.p[k]-positionAt(samples,t0+t*1e6)![k]/1000)<.0011);prior=next;}
});


test('retained short chunks preserve walk and rest clocks after the originating chunk', () => {
  const body: Body = {entity:'clock-body', soul:'clock-soul', name:'Clock', heading:0,
    samples:[{at:0,p:[0,0,0]},{at:500_000,p:[0,0,0]},{at:2_000_000,p:[1500,0,0]},{at:5_000_000,p:[1500,0,0]}]};
  const chunks=Array.from({length:10},(_,i)=>chunkOf([body],i*10,frame,10).take as unknown as Take);
  const whole=chunkOf([body],0,frame,100).take as unknown as Take;
  const reader=(take:Take, history:Take[])=>{
    const people=new TakePeople(take);people.setWaterHistory(history);
    let value: import('../../../../mars/viewer/app/engine-view/humans.ts').SampledHuman;
    (people as unknown as {humans:{setFrame:(frames:typeof value[])=>void}}).humans.setFrame=frames=>{value=frames[0];};
    return {at:(t:number)=>{people.show(t,t);return value!;},dispose:()=>people.dispose()};
  };
  const reference=reader(whole,[whole]);
  try {for(const at of [1.49,1.5,1.99,2,2.49,2.5,3,3.5,4]){
    const i=Math.floor(at/.5), sampled=reader(chunks[i],chunks);
    try {const got=sampled.at(at-i*.5),want=reference.at(at);
      for(const key of ['walkAge','restAge','restAgeAtWalk'] as const){
        if(want[key]===undefined) assert.equal(got[key],undefined,`${key} at ${at}`);
        else assert(Math.abs((got[key]??-100)-want[key]!)<1e-6,`${key} at ${at}: ${got[key]} vs ${want[key]}`);
      }
    }finally{sampled.dispose();}
  }}finally{reference.dispose();}
});

// Synthetic public worker messages: this states a proposed producer endpoint, not a corrected world capture.
// The fixture deliberately supplies no velocity semantics; the page consumes timestamped positions.
function resumedPublicHistory(period: number, endpoint: boolean) {
  const origin = 1_000_000_000_000, id = 'b.7';
  const entity = entityWithLook('v2_b_7', defaultLookOf(id));
  const bridge = new V2Bridge({ rulesVersion: 'test/1' });
  const base = { slot: null, pos: [0, 0, 0] as [number, number, number], rot: [2 ** 30, 0, 0, 0] as [number, number, number, number], at: origin };
  bridge.receive({ t: 'snapshot', s: { nodes: [
    { ...base, id: 'w.0', kind: 'souls:place@1', parent: null },
    { ...base, id, kind: 'souls:body@1', parent: 'w.0', soul: 'soul-test', name: 'Test' },
  ], removed: [] } });
  const points = [[0, 0], [650_000, 0], ...(endpoint ? [[1_750_000, 0]] : []),
    [1_800_000, 20_000], [1_950_000, 80_000], [2_000_000, 80_000]];
  let frozen = '', frozenTick = 0;
  for (let from = origin, number = 0; from < origin + 4_000_000; from += period, number++) {
    const to = from + period;
    bridge.receive({ t: 'part', p: { number, from, to, nodes: [], removed: [],
      samples: points.filter(([at]) => origin + at >= from && origin + at < to)
        .map(([at, x]) => [id, 'w.0', null, origin + at, x, 0, 0] as [string, string, null, number, number, number, number]) } });
    if (!frozen) {
      const c = bridge.view.takes.chunks.find(c => c.fromTick === origin / TICK_US + 10);
      if (c) { frozen = JSON.stringify(c); frozenTick = c.fromTick; }
    }
  }
  assert(frozen, 'an earlier chunk was published before all history arrived');
  assert.equal(JSON.stringify(bridge.view.takes.chunks.find(c => c.fromTick === frozenTick)), frozen,
    'later motion cannot rewrite the published chunk');
  return (seconds: number) => {
    const tick = origin / TICK_US + seconds / DT;
    const c = bridge.view.takes.chunks.find(c => c.fromTick <= tick && tick < c.toTick);
    assert(c, `chunk at ${seconds}`);
    return sampleTake(c.take as unknown as Take, (tick - c.fromTick) * DT).entities[entity].p;
  };
}

test('an explicit pre-step endpoint preserves a long pause across public partitions and frozen chunks', () => {
  const half = resumedPublicHistory(500_000, true), quarter = resumedPublicHistory(250_000, true);
  for (let i = 0; i <= 250; i++) {
    const t = i / 100, want = t <= 1.75 ? 0 : t < 1.95 ? (t - 1.75) * .4 : .08;
    assert.deepEqual(quarter(t), half(t), `250/500 ms partition at ${t}`);
    assert(Math.abs(half(t)[0] - want) <= .001, `stated stationary/resumed position at ${t}`);
  }
  for (const t of [.5, 1, 1.5, 1.75, 2]) {
    assert(Math.abs(half(t - 1e-6)[0] - half(t + 1e-6)[0]) <= .001,
      `continuous at ${t}, including immutable chunk boundaries`);
  }
});

test('missing pre-step endpoint remains a negative control for the frozen root seam', () => {
  for (const period of [250_000, 500_000]) {
    const at = resumedPublicHistory(period, false);
    assert(Math.abs(at(1 - 1e-6)[0] - at(1 + 1e-6)[0]) > .001,
      'the missing producer fact must remain visible, not replaced by a page anchor');
  }
});
