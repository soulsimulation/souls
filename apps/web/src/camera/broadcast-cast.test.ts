// C21: Broadcast's cast turns (WorldDirector's `cast` option): with nothing happening, town views and walking Souls
// take turns. Beside the director's other tests (apps/web/test/world-director.test.ts), which run unchanged.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WorldDirector, CAST_HOLD, MIN_CUT, type DirectorInput, type Landmark } from '../WorldDirector.ts';

const L: Landmark[] = [
  { id: 'commons', label: 'Commons', p: [35, 20, 35], target: [8, 1, 0] },
  { id: 'market', label: 'Market', p: [83, 12, 42], target: [70, 1, 29] },
  { id: 'farm', label: 'Farm', p: [-40, 15, 20], target: [-30, 1, 0] },
];
const body = (id: string, x: number, z: number, activity = 'idle') => ({ id, p: [x, 0, z], activity });
/** Keys in order, each with the time it began. */
function run(d: WorldDirector, input: (t: number) => DirectorInput, from: number, to: number) {
  const out: { key: string; t: number }[] = [];
  for (let t = from; t < to; t += 0.25) { const k = d.choose(input(t))?.key ?? 'none'; if (out.at(-1)?.key !== k) out.push({ key: k, t }); }
  return out;
}
/** Three walkers going round, one Soul standing: nothing happening. */
const quiet = (t: number): DirectorInput => ({
  bodies: [body('a', 10 + 20 * Math.cos(t / 15), 20 * Math.sin(t / 15), 'walk'), body('b', -30 + 1.2 * (t % 40), 40, 'walk'), body('c', 60, -20 + 1.1 * (t % 50), 'walk'), body('s', 5, 5, 'idle')],
  speaking: new Map(), now: t, landmarks: L,
});

test('with nothing happening, town views and walkers take turns, and no walker is shown twice while another is unseen', () => {
  const keys = run(new WorldDirector(3, { cast: true }), quiet, 0, 240).map((k) => k.key);
  const casts = keys.filter((k) => k.startsWith('cast:'));
  assert.ok(casts.length >= 4, keys.join());
  for (let i = 1; i < keys.length; i++) assert.ok(!(keys[i].startsWith('cast:') && keys[i - 1].startsWith('cast:')), 'a town view between walkers: ' + keys.join());
  assert.equal(new Set(casts.slice(0, 3)).size, 3, 'each walker once before any again: ' + casts.join());
  assert.ok(!casts.includes('cast:s'), 'the standing Soul gets no turn');
  assert.ok(keys.some((k) => k.startsWith('landmark:')));
});

test('a cast turn ends when its Soul stops or after 18 s; a still Soul never gets one', () => {
  // a walks without end: its turn ends at CAST_HOLD
  const long = run(new WorldDirector(1, { cast: true }), (t) => ({ bodies: [body('a', 1.4 * t, 0, 'walk'), body('s', 0, 30, 'walk')], speaking: new Map(), now: t, landmarks: L }), 0, 120);
  for (let i = 0; i + 1 < long.length; i++) if (long[i].key.startsWith('cast:')) assert.ok(long[i + 1].t - long[i].t <= CAST_HOLD + 0.25, `${long[i].key} held ${long[i + 1].t - long[i].t} s`);
  assert.ok(long.some((k) => k.key === 'cast:a'), long.map((k) => k.key).join());
  assert.ok(!long.some((k) => k.key === 'cast:s'), "s is labelled walking but never moves: it gets no turn");
  // a stops at 18 s: its turn ends then, or once the cut rule allows
  const stops = run(new WorldDirector(1, { cast: true }), (t) => ({ bodies: [body('a', 1.4 * Math.min(t, 18), 0, t < 18 ? 'walk' : 'idle')], speaking: new Map(), now: t, landmarks: L }), 0, 60);
  const turn = stops.findIndex((k) => k.key === 'cast:a');
  assert.ok(turn >= 0, stops.map((k) => k.key).join());
  assert.ok(stops[turn + 1].t <= Math.max(18, stops[turn].t + MIN_CUT) + 0.5, `ended at ${stops[turn + 1].t}`);
  assert.ok(stops.slice(turn + 1).every((k) => !k.key.startsWith('cast:')), 'never again once still');
});

test('without the cast option every choice is as before', () => {
  const busy = (t: number): DirectorInput => ({ ...quiet(t), bodies: [...quiet(t).bodies, ...(t > 60 && t < 120 ? [body('r', 70, -5, 'read')] : [])] });
  const plain = run(new WorldDirector(9), busy, 0, 200), off = run(new WorldDirector(9, { cast: false }), busy, 0, 200);
  assert.deepEqual(off, plain);
  assert.ok(!plain.some((k) => k.key.startsWith('cast:')));
});

test('one cut clock: a cut made on another path (the planner\'s, a ride\'s) holds the next change of choice for MIN_CUT', () => {
  // the MVP's reel (busy Eden): the director cut to the balloon 0.2 s after a cut of the planner's, which it never heard of
  const sp = (t: number) => new Map([['a', { thread: 't', at: t - 1 }], ['b', { thread: 't', at: t - 3 }]]);
  const g = (t: number) => (t >= 40 && t < 42.5 ? 'high-five' : 'idle');
  const scene = (t: number): DirectorInput => ({ bodies: [body('a', 0, 0, g(t)), body('b', 1, 0, g(t))], speaking: sp(t), now: t, landmarks: L });
  const first = (noted: number | null) => {
    const d = new WorldDirector(1, { cast: true });
    for (let t = 0; t < 60; t += 0.25) {
      if (noted !== null && t === noted) d.noteCut(t);
      if (t >= 40 && d.choose(scene(t))?.key === 'pair:high-five:a:b') return t;
      if (t < 40) d.choose(scene(t));
    }
    return Infinity;
  };
  assert.ok(first(null) <= 40.5, 'with no other cut, the gesture is framed at its start');
  const held = first(39.75);
  assert.ok(held >= 39.75 + MIN_CUT && held <= 39.75 + MIN_CUT + 0.5, `framed at ${held}, the other cut at 39.75`);
});
