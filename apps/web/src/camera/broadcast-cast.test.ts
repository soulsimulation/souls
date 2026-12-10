// C21: Broadcast's cast turns (WorldDirector's `cast` option): with nothing happening, town views and walking Souls
// take turns. Beside the director's other tests (apps/web/test/world-director.test.ts), which run unchanged.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WorldDirector, CAST_HOLD, HOLD_LIMIT, MIN_CUT, RETURN, RIDE_SHARE, type DirectorInput, type Landmark } from '../WorldDirector.ts';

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

test('no choice stays on screen 30 s without a cut: another subject or a town view (#5708)', () => {
  // two Souls talking the whole time and nothing else happening: before, the talk was held for as long as it lasted
  const talk = (t: number): DirectorInput => ({ bodies: [body('a', 0, 0, 'idle'), body('b', 1, 0, 'idle'), body('w', 40, 0.9 * t, 'walk')],
    speaking: new Map([['a', { thread: 't', at: t - 1 }], ['b', { thread: 't', at: t - 2 }]]), now: t, landmarks: L });
  const keys = run(new WorldDirector(2, { cast: true }), talk, 0, 200);
  for (let i = 0; i + 1 < keys.length; i++) assert.ok(keys[i + 1].t - keys[i].t <= HOLD_LIMIT + 0.25, `${keys[i].key} held ${keys[i + 1].t - keys[i].t} s`);
  assert.ok(keys.filter((k) => k.key.startsWith('conversation:')).length >= 2, 'the talk is come back to: ' + keys.map((k) => k.key).join());
  // a cut on another path (the planner's fresh angle) restarts the count: the talk is kept
  const d = new WorldDirector(2, { cast: true }), kept: string[] = [];
  for (let t = 0; t < 120; t += 0.25) { if (t % 20 === 0) d.noteCut(t); kept.push(d.choose(talk(t))?.key ?? 'none'); }
  assert.ok(kept.slice(80).every((k) => k.startsWith('conversation:')), [...new Set(kept)].join());
  // without the option, as before: the talk held throughout
  const plain = run(new WorldDirector(2), talk, 0, 200);
  assert.ok(plain.some((k, i) => (plain[i + 1]?.t ?? 200) - k.t > 60), plain.map((k) => `${k.key}@${k.t}`).join());
});

test('a ride gets at most a quarter of any minute of air time, so of any 10 minutes (#5708)', () => {
  // busy Eden: the balloon is the best thing on most of the time; two Souls busy are the rest
  const ride = (t: number): DirectorInput => ({ bodies: [{ ...body('r', 10 * Math.cos(t / 30), 10 * Math.sin(t / 30), 'ride'), riding: true }, body('p', 40, 0, 'read'), body('q', -40, 0, 'paint')],
    speaking: new Map(), now: t, landmarks: L });
  const d = new WorldDirector(4, { cast: true }), on: boolean[] = [];
  for (let t = 0; t < 600; t += 0.25) on.push(d.choose(ride(t))?.key === 'ride:r');
  const sum = (a: number, b: number) => on.slice(a * 4, b * 4).filter(Boolean).length / 4;
  for (let s = 0; s + 60 <= 600; s += 5) assert.ok(sum(s, s + 60) <= RIDE_SHARE * 60 + 0.5, `${sum(s, s + 60)} s of ${s}..${s + 60}`);
  assert.ok(sum(0, 180) <= RIDE_SHARE * 180 + 0.5 && sum(0, 600) <= RIDE_SHARE * 600, `${sum(0, 180)} s of 3 minutes, ${sum(0, 600)} of 10`);
  assert.ok(sum(0, 600) >= 0.15 * 600, `the ride is still shown: ${sum(0, 600)} s`);
  // without the option, as before: the ride most of the time
  const plain = new WorldDirector(4), was: boolean[] = [];
  for (let t = 0; t < 600; t += 0.25) was.push(plain.choose(ride(t))?.key === 'ride:r');
  assert.ok(was.filter(Boolean).length / 4 > 0.25 * 600, `${was.filter(Boolean).length / 4} s`);
});

test('a ride back in the draw after its cap is the ride already shown, not a fresh event: no return within RETURN of leaving it (#7007)', () => {
  // the ride is on from the start and two Souls talk throughout; the page tells the director each shot and each cut
  const scene = (t: number): DirectorInput => ({ bodies: [{ ...body('r', 10 * Math.cos(t / 30), 10 * Math.sin(t / 30), 'ride'), riding: true }, body('p', 40, 0), body('q', 41, 0)],
    speaking: new Map([['p', { thread: 't', at: t - 1 }], ['q', { thread: 't', at: t - 3 }]]), now: t, landmarks: [] });
  for (const seed of [1, 4, 9]) {
    const d = new WorldDirector(seed, { cast: true }), shots: { key: string; t0: number; t1: number }[] = [];
    for (let t = 0; t < 300; t += 0.25) {
      if (t > 0 && t % 20 === 0) d.noteCut(t);
      const key = d.choose(scene(t))?.key ?? 'none', last = shots.at(-1);
      if (last?.key === key) { last.t1 = t; continue; }
      if (last) d.remember({ key: last.key, souls: last.key === 'ride:r' ? ['r'] : ['p', 'q'], t0: last.t0, t1: t, scale: 'M', move: 'still', view: null, place: null, tier: null });
      shots.push({ key, t0: t, t1: t });
    }
    const rides = shots.filter((x) => x.key === 'ride:r'), told = shots.map((x) => `${x.key}@${x.t0}`).join();
    assert.ok(rides.length >= 2, `seed ${seed}: the ride is still shown: ${told}`);
    // (before: back every minute, as a fresh event that took the camera 6 s into the talk)
    for (let i = 1; i < rides.length; i++) assert.ok(rides[i].t0 - rides[i - 1].t1 >= RETURN - 1, `seed ${seed}: back after ${rides[i].t0 - rides[i - 1].t1} s: ${told}`);
  }
});

test('a fresh framing of the Souls on screen restarts the hold count, as a cut does (#6883)', () => {
  // the programme's fresh beat within a scene is a glide (#5771), not a cut: before, the talk was cut away from at
  // HOLD_LIMIT and, Souls together, came straight back
  const talk = (t: number): DirectorInput => ({ bodies: [body('a', 0, 0, 'idle'), body('b', 1, 0, 'idle'), body('w', 40, 0.9 * t, 'walk')],
    speaking: new Map([['a', { thread: 't', at: t - 1 }], ['b', { thread: 't', at: t - 2 }]]), now: t, landmarks: L });
  const d = new WorldDirector(2, { cast: true }), kept: string[] = [];
  for (let t = 0; t < 120; t += 0.25) { if (t % 20 === 0) d.noteFresh(t); kept.push(d.choose(talk(t))?.key ?? 'none'); }
  assert.ok(kept.slice(80).every((k) => k.startsWith('conversation:')), [...new Set(kept)].join());
});
