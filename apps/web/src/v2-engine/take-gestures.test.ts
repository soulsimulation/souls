// #3756 on the old page: a v2 gesture move plays the old renderer's gesture pose as the take's activity.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { readFileSync } from 'node:fs';
import { ACTIVITY_OVERLAYS, CYCLES, FACE_DOWN, LYING } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';
import { cut, endGesture, endReading, gestureAt, gestureFrom, gestureOf, LOOP_HOLD, readingFrom, reachesCut } from './take-gestures.ts';
import { chunkOf, TICK_US, type Body } from './takes.ts';

const FROM = 2000, t0 = FROM * TICK_US, frame = { rulesVersion: 'test/1', datetime: null };

test('every move a body form runs plays a pose of its own, never another move\'s; object moves draw nothing', () => {
  // The moves the humanoid's forms run (content/kinds/body/humanoid.json), as a body offers them.
  const humanoid = JSON.parse(readFileSync(new URL('../../../../content/kinds/body/humanoid.json', import.meta.url), 'utf8'));
  const moves = [...new Set(Object.values(humanoid.forms as Record<string, { steps: { step: string; move?: string }[] }>)
    .flatMap((f) => f.steps.filter((s) => s.step === 'move').map((s) => s.move!)))];
  assert.ok(moves.length >= 24, `the humanoid runs ${moves.length} moves`);
  const known = new Set([...ACTIVITY_OVERLAYS, ...CYCLES, ...LYING, ...FACE_DOWN]);
  const poses = new Map<string, string>();
  for (const move of moves) {
    const pose = gestureOf(`eden:${move}`);
    assert.ok(pose && known.has(pose), `${move} plays an old pose (${pose})`);
    assert.ok(!poses.has(pose!), `${move} and ${poses.get(pose!)} would share ${pose}`);
    poses.set(pose!, move);
  }
  for (const [move, want] of [['souls:nod@1', 'nod'], ['shake_head', 'shake-head'], ['shrug', 'shrug'], ['look_around', 'look-around'], ['slump', 'slump']])
    assert.equal(gestureOf(move), want, move);
  for (const move of ['consume', 'souls:walk', 'hold_hand']) assert.equal(gestureOf(move), null, move);
  assert.equal(gestureOf('pour'), 'clip:pour', 'a move made at a point of a thing may be drawn by a clip (#8128)');
});

test('a standing body plays the gesture from the move start to its end, then stands idle; a cancel ends it early', () => {
  const g = gestureFrom({ name: 'eden:clap', start: t0 + 200_000, ends: [t0 + 400_000, t0 + 600_000] })!;
  const body: Body = { entity: 'v2_a_1', soul: 'soul-a-1', name: 'Ada', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [g] };
  const take = chunkOf([body], FROM, frame).take as unknown as Take, at = (s: number) => sampleTake(take, s).entities.v2_a_1.activity;
  assert.equal(at(0.1), 'idle');
  assert.equal(at(0.3), 'clap');
  assert.equal(at(0.55), 'clap');
  assert.equal(at(0.7), 'idle');
  cut(body.gestures!, t0 + 300_000);
  assert.equal(gestureAt(body.gestures, t0 + 350_000), null, 'the run ended at 0.3 s');
  assert.equal(gestureAt(body.gestures, t0 + 250_000), 'clap');
});

test('a seated overlay keeps its authoritative seat and heading', () => {
  const g = gestureFrom({ name: 'eden:nod', start: t0, ends: [t0 + 900_000] })!;
  const body: Body = { entity: 'v2_a_2', soul: 'soul-a-2', name: 'Bo', heading: 0, gestures: [g],
    samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: { height: 450, lie: false } }] };
  const take = chunkOf([body], FROM, frame).take as unknown as Take;
  const drawn = sampleTake(take, 0.5).entities.v2_a_2;
  assert.equal(drawn.activity, 'nod');
  assert.equal(drawn.state.baseActivity, 'sit');
  assert.equal(drawn.state.seatHeight, .45);
  assert.deepEqual(drawn.p, [0, 0, 0]);
  assert.equal(drawn.yaw, 0);
  body.gestures = [gestureFrom({ name: 'eden:push_ups', start: t0, ends: [t0 + 900_000] })!];
  const floor = chunkOf([body], FROM, frame).take as unknown as Take;
  assert.equal(sampleTake(floor, .5).entities.v2_a_2.activity, 'sit', 'a floor gesture cannot replace the seat');
});

test('0.134 B4: a handshake aimed at another body faces it and names it the partner; a held hand is a hand hold', () => {
  const a = (target: string, name: string, end: number) => gestureFrom({ name, start: t0, ends: [t0 + 600_000, end], target })!;
  // A stands at (0, 0) facing +x (heading 0); B stands 0.6 m away along +z.
  const A: Body = { entity: 'v2_a', node: 'n-a', soul: 's-a', name: 'Ada', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [a('n-b', 'eden:handshake', t0 + 800_000)] };
  const B: Body = { entity: 'v2_b', node: 'n-b', soul: 's-b', name: 'Bo', heading: Math.PI, samples: [{ at: t0 - 1_000_000, p: [0, 0, 600] }],
    gestures: [a('n-a', 'eden:hold_hand', Number.MAX_SAFE_INTEGER)] };
  const take = chunkOf([A, B], FROM, frame).take as unknown as Take;
  const at = (s: number) => sampleTake(take, s).entities;
  assert.equal(at(0.5).v2_a.activity, 'handshake');
  assert.ok(Math.abs(at(0.5).v2_a.yaw - Math.PI / 2) < 0.01, `A faces B: ${at(0.5).v2_a.yaw}`);
  assert.equal(at(0.5).v2_a.state.partner, 'v2_b', 'B is the partner the paired pose meets');
  assert.equal(at(0.95).v2_a.state.partner, null, 'no partner once the handshake ends');
  assert.equal(at(0.5).v2_b.activity, 'idle', 'a hold is not a pose');
  // B faces -x and A is on its right: B holds with its right hand, joined from the hold's start.
  assert.deepEqual(at(0.5).v2_b.state.handHold, { with: 'v2_a', hand: 'right', since: FROM }, 'B holds A\'s hand');
  assert.ok(Math.abs(Math.abs(at(0.5).v2_b.yaw) - Math.PI) < 0.01, 'holding hands, B keeps facing its way');
});

test('0.134 B4: a gesture at the body itself (a wave where it stands) names no partner', () => {
  const g = gestureFrom({ name: 'eden:wave', start: t0, ends: [t0 + 800_000], target: 'n-c' })!;
  const C: Body = { entity: 'v2_c', node: 'n-c', soul: 's-c', name: 'Cy', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [g] };
  const e = sampleTake(chunkOf([C], FROM, frame).take as unknown as Take, 0.5).entities.v2_c;
  assert.equal(e.activity, 'wave');
  assert.equal(e.state.partner ?? null, null, 'not its own partner');
  assert.ok(Math.abs(e.yaw) < 0.01, 'it does not turn');
});

test('an aimed gesture (0.134 B1) turns the standing body toward its target while it plays, then back', () => {
  // a lamp 6 m off along +z; the body last walked along +x, so it faces +x (yaw 0)
  const g = gestureFrom({ name: 'eden:point', start: t0 + 200_000, ends: [t0 + 700_000] }, [0, 6000])!;
  const body: Body = { entity: 'v2_a_3', soul: 'soul-a-3', name: 'Cy', heading: 0, gestures: [g],
    samples: [{ at: t0 - 2_000_000, p: [-1000, 0, 0] }, { at: t0 - 1_000_000, p: [0, 0, 0] }] };
  const take = chunkOf([body], FROM, frame).take as unknown as Take, at = (s: number) => sampleTake(take, s).entities.v2_a_3;
  assert.ok(Math.abs(at(0.1).yaw) < 0.01, 'before: as it walked');
  assert.equal(at(0.4).activity, 'point');
  assert.ok(Math.abs(at(0.4).yaw - Math.PI / 2) < 0.01, `pointing, it faces the lamp: ${at(0.4).yaw}`);
  assert.ok(Math.abs(at(0.9).yaw) < 0.01, 'after: back as it stood');
  const seated: Body = { ...body, entity: 'v2_a_4', samples: [{ at: t0 - 1_000_000, p: [0, 0, 0], seat: { height: 450, lie: false } }] };
  assert.ok(Math.abs(sampleTake(chunkOf([seated], FROM, frame).take as unknown as Take, 0.4).entities.v2_a_4.yaw) < 0.01, 'seated, it keeps its seat\'s way');
  assert.equal(gestureFrom({ name: 'eden:clap', start: t0, ends: [t0 + 1] })!.toward, undefined, 'no target: unaimed');
});

test('0.134 T3: dancers on one beat dance on between cycles, in step, and stop after the last; #6491: no partner from ids', () => {
  // Each cycle 0.8 s, the next on the next whole beat 0.3 s after it ends; aimed at the dancer's own body.
  const cycle = (node: string, start: number) => gestureFrom({ name: 'eden:dance', start, ends: [start + 400_000, start + 800_000], target: node, run: 'act-1' })!;
  const cycles = (node: string) => [cycle(node, t0), cycle(node, t0 + 1_100_000)];
  const A: Body = { entity: 'v2_a', node: 'n-a', soul: 's-a', name: 'Ada', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: cycles('n-a') };
  const B: Body = { entity: 'v2_b', node: 'n-b', soul: 's-b', name: 'Bo', heading: 0, samples: [{ at: t0 - 1_000_000, p: [1500, 0, 0] }], gestures: cycles('n-b') };
  const C: Body = { entity: 'v2_c', node: 'n-c', soul: 's-c', name: 'Cy', heading: 0, samples: [{ at: t0 - 1_000_000, p: [3000, 0, 0] }],
    gestures: [{ ...cycle('n-c', t0), run: 'act-2' }] };
  const take = chunkOf([A, B, C], FROM, frame, 60).take as unknown as Take, at = (s: number) => sampleTake(take, s).entities;
  for (const s of [0.4, 0.95, 1.5]) {
    assert.equal(at(s).v2_a.activity, 'dance', `A dances at ${s} s`);
    assert.equal(at(s).v2_b.activity, 'dance', `B dances at ${s} s`);
    assert.equal(at(s).v2_b.state.partner ?? null, null, 'a dance at oneself names no partner (no id rule)');
    assert.equal(at(s).v2_a.state.partner ?? null, null, 'nor does A');
    assert.ok(Math.abs(at(s).v2_a.yaw) < 0.01, 'a dance at oneself turns nothing');
  }
  assert.equal(at(0.4).v2_c.state.partner ?? null, null, 'another dance is not in step with this one');
  assert.equal(at((1_100_000 + 800_000 + LOOP_HOLD + 100_000) / 1e6).v2_a.activity, 'idle', 'stopped after the last cycle');
});

test('#6491: dancers in pairs each name the partner the world aims their move at, and only that one', () => {
  // A and B a pair, C and D a pair, one activity on one beat: each move is aimed at the node's partner.
  const cycle = (target: string) => gestureFrom({ name: 'eden:dance', start: t0, ends: [t0 + 400_000, t0 + 800_000], target, run: 'act-1' })!;
  const body = (id: string, x: number, partner: string): Body =>
    ({ entity: `v2_${id}`, node: `n-${id}`, soul: `s-${id}`, name: id, heading: 0, samples: [{ at: t0 - 1_000_000, p: [x, 0, 0] }], gestures: [cycle(`n-${partner}`)] });
  const take = chunkOf([body('a', 0, 'b'), body('b', 600, 'a'), body('c', 2000, 'd'), body('d', 2600, 'c')], FROM, frame, 60).take as unknown as Take;
  const e = sampleTake(take, 0.4).entities;
  assert.deepEqual(['a', 'b', 'c', 'd'].map((id) => e[`v2_${id}`].state.partner), ['v2_b', 'v2_a', 'v2_d', 'v2_c'], 'each its own partner');
});

test('0.134 T2: holding hands side by side, the left one holds with its right hand; let go, the arms come down', () => {
  // Both face +x, C at z 0 and D at z 500 (D on C's right): C's right hand, D's left.
  const hold = (target: string) => gestureFrom({ name: 'eden:hold_hand', start: t0, ends: [t0 + 500_000, Number.MAX_SAFE_INTEGER], target })!;
  const C: Body = { entity: 'v2_c', node: 'n-c', soul: 's-c', name: 'Cy', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures: [hold('n-d')] };
  const D: Body = { entity: 'v2_d', node: 'n-d', soul: 's-d', name: 'Di', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 500] }], gestures: [hold('n-c')] };
  for (const b of [C, D]) endGesture(b.gestures!, t0, t0 + 1_000_000);
  const take = chunkOf([C, D], FROM, frame, 100).take as unknown as Take, at = (s: number) => sampleTake(take, s).entities;
  assert.deepEqual(at(0.5).v2_c.state.handHold, { with: 'v2_d', hand: 'right', since: FROM });
  assert.deepEqual(at(0.5).v2_d.state.handHold, { with: 'v2_c', hand: 'left', since: FROM });
  assert.deepEqual(at(1.5).v2_c.state.handHold, { with: 'v2_d', hand: 'right', since: FROM, release: FROM + 20 }, 'let go at 1 s');
  assert.equal(at(4).v2_c.state.handHold ?? null, null, 'gone once the arms are down');
});

test('0.134 T2: a held hand let go (its record again, ended) ends that hold then', () => {
  const g = gestureFrom({ name: 'eden:hold_hand', start: t0, ends: [t0 + 500_000, Number.MAX_SAFE_INTEGER], target: 'n-b' })!;
  const other = gestureFrom({ name: 'eden:wave', start: t0 + 100_000, ends: [t0 + 900_000] })!;
  const gestures = [g, other];
  endGesture(gestures, t0, t0 + 2_000_000);
  assert.equal(g.end, t0 + 2_000_000);
  assert.equal(other.end, t0 + 900_000, 'another move is left as it was');
});

test('0.135: a dance for a while is one record planned to its latest end; it dances throughout and stops where its run ended', () => {
  // `act dance for=60`: one record, its contact 0.4 s in, planned to 60 s and one more move; the run ends at 60.8 s.
  const g = [gestureFrom({ name: 'eden:dance', start: 0, ends: [400_000, 61_600_000], target: 'v2_a', run: 'run-1' })!];
  for (let t = 0; t < 60_800_000; t += 100_000) assert.equal(gestureAt(g, t), 'dance', `dancing at ${t / 1e6} s`);
  cut(g, 60_800_000);
  assert.equal(gestureAt(g, 60_800_000), null, 'standing once its run ended');
  // A stop 20.1 s into an hour's dance ends its run at the next phase, 20.4 s: the dance stops there.
  const h = [gestureFrom({ name: 'eden:dance', start: 0, ends: [400_000, 3_600_800_000], run: 'run-2' })!];
  assert.equal(gestureAt(h, 20_300_000), 'dance');
  cut(h, 20_400_000);
  assert.equal(gestureAt(h, 20_400_000), null);
});

test('a move at a book the body holds is reading it: the old read pose with the book, to the run\'s end or the let-go', () => {
  assert.equal(readingFrom({ start: t0 }, 'cup'), null, 'a look at a cup in the hand is a look');
  assert.equal(readingFrom({ start: t0 }, null), null, 'a look at a book on a shelf is a look');
  const g = readingFrom({ start: t0, run: 'r1' }, 'book')!;
  assert.equal(g.activity, 'read');
  const body: Body = { entity: 'v2_r', soul: 's-r', name: 'Ri', heading: 0, gestures: [g], held: [{ at: t0 - 500_000, prop: 'book' }],
    samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }] };
  cut(body.gestures!, t0 + 2_000_000); // the read form ended at 2 s
  const take = chunkOf([body], FROM, frame, 60).take as unknown as Take, at = (s: number) => sampleTake(take, s).entities.v2_r;
  assert.equal(at(1).activity, 'read', 'reading while the run lasts (past the look move\'s own end)');
  assert.equal(at(1).state.prop, 'book', 'the book is the prop the read pose holds open');
  assert.equal(at(2.5).activity, 'idle', 'standing again once the run ended, the book still held');
  assert.equal(at(2.5).state.prop, 'book');
  const put = [readingFrom({ start: t0 }, 'book')!];
  endReading(put, t0 + 700_000);
  assert.equal(gestureAt(put, t0 + 800_000), null, 'the book put down ends the reading');
});


test('run-owned ends preserve a different run at the same tick, but cut their own same-tick start', () => {
  const gestures = [gestureFrom({ name: 'eden:stargaze', start: 0, ends: [2_000_000], run: 'old' })!, gestureFrom({ name: 'eden:sit_ups', start: 1_000_000, ends: [2_000_000], run: 'new' })!];
  cut(gestures, 1_000_000, 'old');
  assert.equal(gestures[0].end, 1_000_000);
  assert.equal(gestures[1].end, 2_000_000);
  cut(gestures, 1_000_000, 'new');
  assert.equal(gestures[1].end, 1_000_000);
  const legacy = [gestureFrom({ name: 'eden:wave', start: 0, ends: [2_000_000] })!];
  cut(legacy, 500_000);
  assert.equal(legacy[0].end, 500_000, 'an old stream without run identity retains its body-wide behavior');
});

test('#8129: a contact move with a phase between contact and recovery presses to a second point at that phase\'s end', () => {
  for (const name of ['slide', 'turn', 'tug', 'swing', 'stroke']) {
    const g = gestureFrom({ name: `souls:${name}@1`, start: t0, ends: [t0 + 250_000, t0 + 650_000, t0 + 950_000], limbs: ['souls:hand-right'] })!;
    assert.deepEqual(g.press, { hand: 'right', start: t0, contact: t0 + 250_000, second: t0 + 650_000, end: t0 + 950_000 }, name);
  }
  for (const name of ['knock', 'lock', 'press']) assert.equal(gestureFrom({ name, start: t0, ends: [t0 + 300_000, t0 + 750_000], limbs: ['souls:hand-left'] })!.press!.second, undefined, `${name} has one point`);
});

test('press keeps the actual hand and phase times, including cosmetic cancellation recovery across chunks',async()=>{
  const {pressAt}=await import('./take-gestures.ts');
  const move={name:'souls:press',start:t0+100_000,ends:[t0+350_000,t0+650_000],limbs:['souls:hand-left'],run:'press-1'};
  const g=gestureFrom(move)!;
  assert.deepEqual(g.press,{hand:'left',start:move.start,contact:move.ends[0],end:move.ends[1]});
  assert.equal(gestureFrom({...move,limbs:['some-other-resource']})!.press,undefined,'unknown resources never become guessed hands');
  assert.equal(gestureFrom({...move,limbs:[]})!.press,undefined);
  assert.equal(gestureFrom({...move,limbs:['souls:hand-right']})!.press!.hand,'right');
  cut([g],t0+250_000,'press-1');
  assert.equal(gestureAt([g],t0+300_000),null,'cosmetic recovery does not extend the native activity');
  assert.equal(pressAt([g],t0+300_000)![0].cut,t0+250_000);
  assert.equal(pressAt([g],t0+550_000),null);
  const fallback=gestureFrom({...move,start:t0+300_000,limbs:[]})!;
  assert.equal(pressAt([g,fallback],t0+350_000)![0].current,false,'old recovery cannot own the newer generic operate');
  const b:Body={entity:'press-body',node:'press-node',soul:'press-soul',name:'Press test',heading:0,samples:[{at:t0-1_000_000,p:[0,0,0]}],gestures:[g]};
  const take=chunkOf([b],FROM,frame).take as unknown as Take;
  const at=(s:number)=>sampleTake(take,s).entities[b.entity];
  assert.equal(at(.2).activity,'operate');assert.equal(at(.3).activity,'idle');
  assert.deepEqual(at(.3).state.formPress,pressAt([g],t0+300_000));
  assert.equal(at(.6).state.formPress,null);
});

test('#8653: a reach is drawn to its end though a looped move begins in it; any other move still cuts it, and the loop\'s own point is kept apart', async () => {
  const { reachAt, gestureNow, touchAt, otherTouchAt, pressAt, REACH } = await import('./take-gestures.ts');
  const reach = { ...reachAt(t0, [1000, 2000, 800], 1), hand: 'left' as const }, after = t0 + 600_000;
  const loop = { start: t0 + 150_000, end: t0 + 9_000_000, activity: 'eat', touch: [5000, 6000, 900] as [number, number, number] };
  assert.equal(gestureNow([reach, loop], after)!.activity, REACH);
  assert.deepEqual(touchAt([reach, loop], after), [1, .8, 2], 'the hand stays at the thing');
  assert.deepEqual(otherTouchAt([reach, loop], after), [5, .9, 6], 'the other hand\'s place is the loop\'s');
  assert.equal(gestureNow([reach, loop], reach.end)!.activity, 'eat', 'then the loop');
  assert.deepEqual(touchAt([reach, loop], reach.end), [5, .9, 6]); assert.equal(otherTouchAt([reach, loop], reach.end), null);
  const other = { start: t0 + 150_000, end: t0 + 900_000, activity: 'nod' };
  assert.equal(gestureNow([reach, other], after)!.activity, 'nod');
  // a press's own end is kept past the latest the take can record that it ended (the next window's start, half a second) and the renderer's fade
  const g = gestureFrom({ name: 'souls:press', start: t0, ends: [t0 + 250_000, t0 + 550_000], limbs: ['souls:hand-left'] })!;
  assert.ok(pressAt([g], t0 + 550_000 + 499_999 + 300_000)); assert.equal(pressAt([g], t0 + 550_000 + 500_000 + 300_000), null);
});

test('#8653: a reach ends where the body starts to get up during it, and at no other seat move', () => {
  const reach = { activity: 'reach', start: 1_000_000, end: 2_200_000, hand: 'left' } as const, eat = { activity: 'eat', start: 0, end: 9_000_000 } as const, list = [eat, reach] as never;
  const rise = (start: number) => [{ kind: 'rise', start, contact: start + 500_000, end: start + 800_000 }] as never;
  assert.deepEqual(reachesCut(list, rise(1_500_000))!.map((g) => g.end), [9_000_000, 1_500_000]);
  for (const at of [500_000, 1_000_000, 2_200_000]) assert.equal(reachesCut(list, rise(at)), list, `a rise at ${at}`);
  assert.equal(reachesCut(list, undefined), list);
});

test('#8653: a member\'s move stays on the world\'s beat while a reach is drawn over it', async () => {
  const { onBeatAt } = await import('./takes.ts');
  const eat = { activity: 'eat', start: 0, end: 5_000_000, onBeat: true }, reach = { activity: 'reach', start: 4_600_000, end: 5_800_000, hand: 'left' }, list = [eat, reach] as never;
  for (const t of [4_500_000, 4_600_000, 5_000_000, 5_790_000]) assert.equal(onBeatAt(list, t), 'eat', `at ${t}`);
  assert.equal(onBeatAt([{ ...eat, onBeat: undefined }, reach] as never, 4_700_000), null, 'a move of its own is on no beat');
  assert.equal(onBeatAt([eat, { activity: 'nod', start: 4_600_000, end: 5_000_000 }] as never, 4_700_000), null, 'any other move takes over');
});
