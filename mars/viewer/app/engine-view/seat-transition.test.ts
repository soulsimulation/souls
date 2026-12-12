import {test} from 'node:test';
import assert from 'node:assert/strict';
import {seatTransition} from './seat-transition.ts';
import {SIT_DOWN, STAND_UP, postureKind, type PostureChange} from './posture-transition.ts';

test('seat phase retargeting starts at the attained entry/exit fraction',()=>{
  const start={from:'idle',to:'sit',age:.3};
  const exit={from:'sit',to:'idle',age:0,before:start};
  assert(Math.abs(seatTransition(exit,'idle')!.fraction-1/3)<1e-10);
  assert(Math.abs(seatTransition(exit,'idle')!.end-.8/3)<1e-10);
  const reenter={from:'idle',to:'sit',age:0,before:{...exit,age:.15,before:{...start,age:.45}}};
  const plan=seatTransition(reenter,'sit')!;
  assert(Math.abs(plan.fraction-(1/3-.15/.8))<1e-10);
  assert.equal(seatTransition({from:'sit',to:'nod',fromBase:'sit',age:1},'nod','sit'),null);
});

test('deep immutable interruptions retain their chronological attained fraction', () => {
  const events = Array.from({length: 48}, (_, i) => ({at: Math.floor(i / 2) * .09 + (i % 2) * .05, entering: i % 2 === 0}));
  const now = events.at(-1)!.at + .03;
  let history: PostureChange | undefined, expected = 0;
  for (let i = 0; i < events.length; i++) {
    const event = events[i], end = events[i + 1]?.at ?? now;
    expected = Math.max(0, Math.min(1, expected + (end - event.at) * (event.entering ? 1 / SIT_DOWN : -1 / STAND_UP)));
    history = Object.freeze({from: event.entering ? 'idle' : 'sit', to: event.entering ? 'sit' : 'idle', age: now - event.at, before: history});
  }
  const snapshot = JSON.stringify(history);
  for (let i = 0; i < 3; i++) {
    const plan = seatTransition(history, history!.to)!;
    assert(Math.abs(plan.fraction - expected) < 1e-10, 'retargeting agrees with chronological motion through every interruption');
  }
  assert.equal(JSON.stringify(history), snapshot, 'evaluating an origin never changes recorded ages or links');
});

test('P5d D1b: with the world\'s record, the seat clips play over its start, contact and landing', () => {
  const sit = (age: number) => seatTransition({from: 'idle', to: 'sit', age, timing: {start: 0, contact: .6, land: 1}}, 'sit')!;
  const rise = (age: number) => seatTransition({from: 'sit', to: 'idle', age, timing: {start: 0, contact: .5, land: 1.1}}, 'idle')!;
  const near = (a: number, b: number) => Math.abs(a - b) < 1e-9;
  // the four corners of each mapping: S, either side of C, and E (L for a rise)
  assert(near(sit(0).fraction, 0) && near(sit(.6 - 1e-12).fraction, .8) && near(sit(.6).fraction, .8) && near(sit(1).fraction, 1));
  assert(near(rise(0).fraction, 1) && near(rise(.5 - 1e-12).fraction, .8) && near(rise(.5).fraction, .8) && near(rise(1.1).fraction, 0));
  assert(near(sit(.3).fraction, .4) && near(sit(.8).fraction, .9) && near(rise(.25).fraction, .9) && near(rise(.8).fraction, .4));
  assert.equal(sit(.3).activity, 'sit-down'); assert.equal(rise(.3).activity, 'stand-up');
  assert(near(sit(.3).since, .4 * SIT_DOWN) && near(rise(.8).since, .6 * STAND_UP), 'since is the clip time of q');
  assert.equal(sit(0).end, 1); assert.equal(rise(0).end, 1.1);
  for (let i = 0; i < 120; i++) {
    const a = i / 100, b = (i + 1) / 100;
    assert(sit(b).fraction >= sit(a).fraction - 1e-12, `sit monotone at ${a}`);
    assert(rise(b).fraction <= rise(a).fraction + 1e-12, `rise monotone at ${a}`);
    assert(Math.abs(sit(b).fraction - sit(a).fraction) < .02 && Math.abs(rise(b).fraction - rise(a).fraction) < .02, `continuous at ${a}`);
  }
  // a sit cut before its contact glides back from the q it reached, for as long as it had run
  const cut = (age: number) => seatTransition({from: 'sit', to: 'idle', age, timing: {start: 0, contact: 0, land: .3}, before: {from: 'idle', to: 'sit', age: age + .3, timing: {start: 0, contact: .6, land: 1}}}, 'idle')!;
  assert(near(cut(0).fraction, .4) && near(cut(.15).fraction, .2) && near(cut(.3).fraction, 0) && cut(0).activity === 'stand-up');
});

test('P5d D1b: with no record the seat clips are exactly today\'s', () => {
  // today's seatPlan, copied from before P5d as the reference
  const today = (c: PostureChange | undefined, activity: string, offset = 0): ReturnType<typeof seatTransition> => {
    if (!c || c.age - offset < 0) return null;
    const age = c.age - offset, from = postureKind(c.from, c.fromBase), to = postureKind(activity);
    if (from === to || !['stand', 'seat'].includes(from) || !['stand', 'seat'].includes(to)) return null;
    let start = from === 'seat' ? 1 : 0;
    if (c.before) { const origin = today(c.before, c.before.to, c.age); if (origin) start = origin.fraction; }
    const entering = to === 'seat', duration = entering ? SIT_DOWN : STAND_UP, since = (entering ? start : 1 - start) * duration + age;
    return { activity: entering ? 'sit-down' : 'stand-up', since, end: (entering ? 1 - start : start) * duration, fraction: Math.max(0, Math.min(1, entering ? since / duration : 1 - since / duration)) };
  };
  const cases: PostureChange[] = [{from: 'idle', to: 'sit', age: 0}, {from: 'sit', to: 'idle', age: 0}, {from: 'sit', to: 'idle', age: 0, before: {from: 'idle', to: 'sit', age: .4}},
    {from: 'idle', to: 'sit', age: 0, before: {from: 'sit', to: 'idle', age: .15, before: {from: 'idle', to: 'sit', age: .45}}}, {from: 'walk', to: 'sit', age: 0}, {from: 'sit', to: 'nod', fromBase: 'sit', age: 0}];
  const shift = (c: PostureChange, by: number): PostureChange => ({...c, age: c.age + by, ...(c.before ? {before: shift(c.before, by)} : {})});
  for (const c of cases) for (const age of [0, .2, .45, .79, .9, 1.5]) assert.deepEqual(seatTransition(shift(c, age), c.to), today(shift(c, age), c.to), JSON.stringify(shift(c, age)));
});

test('#7742: a rise leans out of its seat at the clip\'s own pace, however long the world\'s step off', () => {
  // a 3 s step off (a boat's, at walking pace): the travel 0.8 .. 0 ends 0.8 x STAND_UP after contact, then stands
  const rise = (age: number) => seatTransition({from: 'sit', to: 'idle', age, timing: {start: 0, contact: .5, land: 3.5}}, 'idle')!;
  const done = .5 + .8 * STAND_UP;
  assert(Math.abs(rise(.5).fraction - .8) < 1e-9 && Math.abs(rise(.5 + .4 * STAND_UP).fraction - .4) < 1e-9);
  for (const age of [done, 1.5, 3, 3.5]) assert.equal(rise(age).fraction, 0, `stood at ${age} s`);
  assert(Math.abs(rise(.5).end - done) < 1e-9, 'the clip ends when the travel does');
  // the world's shortest step off (0.6 s, under the clip's own 0.64 s) is still played over the world's record
  assert(Math.abs(seatTransition({from: 'sit', to: 'idle', age: .8, timing: {start: 0, contact: .5, land: 1.1}}, 'idle')!.fraction - .4) < 1e-9);
});
