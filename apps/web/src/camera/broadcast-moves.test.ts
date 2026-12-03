import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Moves, MOVES, onScreen, soulInView, type MoveIn, type MoveOut } from './broadcast-moves.ts';
import type { Vec3 } from './planner/subject.ts';

// The planner's camera in these cases: 10 m from the Souls, at eye height, looking at them; a 45° lens at 16:9.
const EYE: Vec3 = [0, 1.6, 10], LOOK: Vec3 = [0, 1, 0], FOV = 45, ASPECT = 16 / 9, STEP = 1 / 30;
const pose = (cut: boolean, look: Vec3 = LOOK) => ({ eye: [...EYE] as Vec3, look, fov: FOV, cut });
const deg = (eye: Vec3, look: Vec3) => (Math.atan2(look[2] - eye[2], look[0] - eye[0]) * 180) / Math.PI;

/** Film `seconds` of one beat at 30 frames a second, the planner cutting on the first frame only (or at `cutAt`). */
function film(moves: Moves, base: Omit<MoveIn, 't' | 'pose' | 'cue'>, seconds: number, opts: { from?: number; cue?: number; cutAt?: number[]; souls?: (t: number) => MoveIn['souls'] } = {}) {
  const out: (MoveOut & { t: number })[] = [];
  const from = opts.from ?? 0, cuts = opts.cutAt ?? [from];
  for (let i = 0; i * STEP < seconds; i++) {
    const t = from + i * STEP;
    const cut = cuts.some((c) => Math.abs(c - t) < STEP / 2);
    const cue = opts.cue !== undefined && Math.abs(opts.cue - t) < STEP / 2;
    out.push({ t, ...moves.apply({ ...base, souls: opts.souls ? opts.souls(t) : base.souls, t, pose: pose(cut), cue }) });
  }
  return out;
}

/** Every frame keeps the planner's eye, and no frame after the first turns or zooms more than a gentle step. */
function gentle(frames: readonly MoveOut[]) {
  for (let i = 0; i < frames.length; i++) {
    assert.deepEqual(frames[i].eye, EYE, 'the eye is always where the planner put it');
    if (!i) continue;
    const turn = Math.abs(deg(EYE, frames[i].look) - deg(EYE, frames[i - 1].look));
    assert.ok(turn <= (MOVES.panSpeed * 2) * STEP + 1e-9, `a turn of ${turn.toFixed(3)}° in one frame is a cut`);
    // (at most a fifth of the lens a second: a push-in giving way to a Soul that walks out of it, the fastest)
    assert.ok(Math.abs(frames[i].fov - frames[i - 1].fov) <= FOV * 0.2 * STEP + 1e-9, 'the lens changes by a small step');
  }
}

test('a pan: on the cut that opens a scene, the camera starts on the member farthest to one side and turns slowly to the whole scene', () => {
  const souls = [[-3, 0, 0], [3.4, 0, 0], [0.5, 0, 0.5]];
  const moves = new Moves(), beat = {};
  const frames = film(moves, { aspect: ASPECT, beat, kind: 'scene', wide: false, souls }, 12);
  assert.equal(frames[0].move, 'pan');
  // starts aimed at the member at x 3.4 (the farthest out), not at the planner's look
  const start = deg(EYE, frames[0].look), far = deg(EYE, [3.4, 1, 0]);
  assert.ok(Math.abs(start - far) < 0.5, `the pan starts on the far member (${start.toFixed(1)}° against ${far.toFixed(1)}°)`);
  assert.ok(soulInView(EYE, frames[0].look, FOV, ASPECT, [3.4, 0, 0]));
  // it is slow: still moving at 5 s, done by the end, back on the planner's own framing
  assert.equal(frames.find((f) => f.t >= 5)!.move, 'pan');
  const end = frames[frames.length - 1];
  assert.equal(end.move, null);
  assert.deepEqual(end.look, LOOK);
  gentle(frames);
  // the scene is never out of the picture: a member is in it on every frame
  for (const f of frames) assert.ok(souls.some((p) => soulInView(EYE, f.look, f.fov, ASPECT, p)), `no member in the picture at ${f.t.toFixed(2)} s`);
});

test('no pan on the scene\'s high wide, on a Soul\'s shot, or after the cut that opened the beat', () => {
  const souls = [[-3, 0, 0], [3.4, 0, 0]];
  const wide = film(new Moves(), { aspect: ASPECT, beat: {}, kind: 'scene', wide: true, souls }, 8);
  assert.ok(wide.every((f) => f.move === null && f.fov === FOV && f.look.every((v, i) => v === LOOK[i])));
  const soul = film(new Moves(), { aspect: ASPECT, beat: {}, kind: 'soul', wide: false, souls: [souls[0]] }, 8);
  assert.ok(soul.every((f) => f.move === null));
  // the beat began at 0, the planner's first cut comes at 3 s: too late to open on a pan (the eye has settled)
  const late = film(new Moves(), { aspect: ASPECT, beat: {}, kind: 'scene', wide: false, souls }, 8, { cutAt: [3] });
  assert.ok(late.every((f) => f.move === null));
});

test('a pull-out: a scene with no sweep to pan opens a little closer and the lens opens gently to reveal the place', () => {
  const souls = [[-0.5, 0, 0], [0.6, 0, 0.3]];
  const frames = film(new Moves(), { aspect: ASPECT, beat: {}, kind: 'scene', wide: false, souls }, 8);
  assert.equal(frames[0].move, 'pull-out');
  assert.ok(Math.abs(frames[0].fov - FOV * MOVES.zoom) < 1e-9, `starts at ${frames[0].fov}`);
  assert.equal(frames.find((f) => f.t >= 3)!.move, 'pull-out');
  const end = frames[frames.length - 1];
  assert.equal(end.move, null); assert.equal(end.fov, FOV);
  gentle(frames);
  for (const f of frames) for (const p of souls) assert.ok(soulInView(EYE, f.look, f.fov, ASPECT, p), 'every member in the picture');
});

test('a push-in: a Soul who starts acting is pushed in on gently, once, and only after the shot has settled', () => {
  const p = [0.3, 0, 0];
  const moves = new Moves(), base = { aspect: ASPECT, beat: {}, kind: 'soul' as const, wide: false, souls: [p] };
  // the cue comes 0.5 s after the cut: the push-in waits for `settle`
  const frames = film(moves, base, 12, { cue: 0.5 });
  assert.ok(frames.filter((f) => f.t < MOVES.settle - STEP).every((f) => f.move === null && f.fov === FOV));
  const first = frames.find((f) => f.move === 'push-in')!;
  assert.ok(first.t >= MOVES.settle - 1e-9 && first.t < MOVES.settle + 0.1, `starts at ${first.t}`);
  const end = frames[frames.length - 1];
  assert.equal(end.move, 'push-in');
  assert.ok(Math.abs(end.fov - FOV * MOVES.zoom) < 1e-6, `closes to ${end.fov}`);
  // it takes its time: at least `push` seconds from the full lens to the closest
  const done = frames.find((f) => Math.abs(f.fov - FOV * MOVES.zoom) < 1e-6)!;
  assert.ok(done.t - first.t >= MOVES.push - 0.1);
  gentle(frames);
  for (const f of frames) assert.ok(soulInView(EYE, f.look, f.fov, ASPECT, p));
  // no cue, no push-in; a cue older than `cue` seconds by the time the shot settles is let go
  assert.ok(film(new Moves(), base, 8).every((f) => f.move === null));
  assert.ok(film(new Moves(), { ...base, beat: {} }, 8, { cue: 0, cutAt: [-4] }).some((f) => f.move === 'push-in'));
  assert.ok(film(new Moves(), { ...base, beat: {} }, 8, { from: 0, cue: 0, cutAt: [0] }).some((f) => f.move === 'push-in'));
  const stale = new Moves();
  film(stale, base, 0.2, { cue: 0 });
  assert.ok(film(stale, base, 6, { from: 4, cutAt: [4] }).every((f) => f.move === null), 'an old cue does not start a push-in on the next shot');
});

test('a push-in never crops its Soul for long: it stops short, and opens again when the Soul walks out of the closer lens', () => {
  // a Soul walking sideways out of the closer lens (still inside the planner's own)
  const walk = (t: number) => [[Math.min(6.2, 3 + Math.max(0, t - 3) * 1.2), 0, 0]];
  const frames = film(new Moves(), { aspect: ASPECT, beat: {}, kind: 'soul', wide: false, souls: walk(0) }, 12, { cue: 2.5, souls: walk });
  assert.ok(frames.some((f) => f.move === 'push-in' && f.fov < FOV - 1));
  let out = 0, longest = 0;
  for (const f of frames) {
    out = soulInView(EYE, f.look, f.fov, ASPECT, walk(f.t)[0]) ? 0 : out + STEP;
    longest = Math.max(longest, out);
    assert.ok(onScreen(EYE, f.look, FOV, ASPECT, [walk(f.t)[0][0], 1, 0]), 'the planner\'s own lens holds the Soul (the case is fair)');
  }
  assert.ok(longest < 1, `out of the picture ${longest.toFixed(2)} s at most`);
  gentle(frames);
});

test('a cut of the planner ends a move at once: the next shot starts on the planner\'s own pose', () => {
  const souls = [[-3, 0, 0], [3.4, 0, 0]];
  const moves = new Moves(), beat = {};
  const frames = film(moves, { aspect: ASPECT, beat, kind: 'scene', wide: false, souls }, 6, { cutAt: [0, 3] });
  const after = frames.find((f) => f.t >= 3 - 1e-9)!;
  assert.equal(after.move, null);
  assert.deepEqual(after.look, LOOK); assert.equal(after.fov, FOV);
  // and a reset (Broadcast leaves the planner) forgets the running move
  const m = new Moves();
  film(m, { aspect: ASPECT, beat: {}, kind: 'scene', wide: false, souls }, 1);
  assert.equal(m.move, 'pan');
  m.reset();
  assert.equal(m.move, null);
});
