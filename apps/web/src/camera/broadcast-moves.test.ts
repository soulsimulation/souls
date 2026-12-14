import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Moves, MOVES, onScreen, soulInView, type MoveIn, type MoveOut } from './broadcast-moves.ts';
import { Lens, SCALES } from './broadcast-sequences.ts';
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

test('#6509: a beat\'s asked scale sets the lens: M and C fill their share of the frame, W opens wider, with the move asked', () => {
  const share = (fov: number, z: number) => SCALES.body / (2 * z * Math.tan((fov * Math.PI) / 360));
  const soul = [[0, 0, 0]] as const, pose = (cut: boolean) => ({ eye: [0, 0.875, 6] as [number, number, number], look: [0, 0.875, 0] as [number, number, number], fov: 45, cut });
  const run = (scale: 'W' | 'M' | 'C', move: 'still' | 'pan' | 'push-in' | 'pull-out', souls: readonly (readonly number[])[] = soul, kind: 'soul' | 'scene' = 'soul') => {
    const m = new Lens(), beat = {}, out = [];
    for (let t = 0; t <= 8; t += 0.5) out.push(m.apply({ t, pose: pose(t === 0), aspect: 16 / 9, beat, kind, wide: false, souls, cue: false, ask: { scale, move } }));
    return out;
  };
  const M = run('M', 'still');
  assert.ok(M.every((o) => o.move === null) && Math.abs(share(M[0].fov, 6) - SCALES.M) < 0.01, `M ${share(M[0].fov, 6)}`);
  const C = run('C', 'push-in');
  assert.equal(C[0].move, 'push-in');
  // (#6939: 6 m off, the close's narrowest lens, `SCALES.close`, stops it short of `SCALES.C`, still over 60%)
  const closest = Math.min(SCALES.C, share(45 * SCALES.close, 6));
  assert.ok(Math.abs(share(C[0].fov, 6) - SCALES.Cfrom) < 0.02 && Math.abs(share(C.at(-1)!.fov, 6) - closest) < 0.01 && C.every((o) => o.fov >= 45 * SCALES.close - 1e-9), `C ${share(C[0].fov, 6)} to ${share(C.at(-1)!.fov, 6)}`);
  assert.ok(share(C[4].fov, 6) > 0.6, 'a close two seconds in measures C');
  // (#7010: and from 7 m, where the planner holds when it has no near shot, the narrowest lens is clear of the line
  // between M and C: at half the lens it filled 61%)
  assert.ok(share(45 * SCALES.close, 7) >= 0.65, `7 m off: ${share(45 * SCALES.close, 7)}`);
  const W = run('W', 'pull-out', [[-2, 0, 0], [2, 0, 0]], 'scene');
  assert.equal(W[0].move, 'pull-out'); assert.equal(W[0].fov, 45);
  assert.ok(W.at(-1)!.fov >= 45 * SCALES.wide - 1e-9 && W.at(-1)!.fov <= 45 * SCALES.widest + 1e-9 && W.at(-1)!.move === null);
  assert.ok(share(W.at(-1)!.fov, 6) < 0.25 || W.at(-1)!.fov >= 45 * SCALES.widest - 1e-9, `W ${share(W.at(-1)!.fov, 6)}`);
  // a Soul off centre: the camera turns to it as the lens closes, so the close keeps it
  const off = new Lens(), offPose = { eye: [0, 0.875, 6] as [number, number, number], look: [1.2, 0.875, 0] as [number, number, number], fov: 45, cut: true };
  const o2 = off.apply({ t: 0, pose: offPose, aspect: 16 / 9, beat: {}, kind: 'soul', wide: false, souls: soul, cue: false, ask: { scale: 'C', move: 'still' } });
  assert.ok(Math.abs(o2.look[0]) < 1e-9 && Math.abs(share(o2.fov, 6) - closest) < 0.02, `look ${o2.look}, share ${share(o2.fov, 6)}`);
  // a beat that opens with no cut (another scale of the same framing) zooms there from the lens on screen
  const m = new Lens(), a = {}, b = {};
  let o = m.apply({ t: 0, pose: pose(true), aspect: 16 / 9, beat: a, kind: 'soul', wide: false, souls: soul, cue: false, ask: { scale: 'M', move: 'still' } });
  const before = o.fov;
  o = m.apply({ t: 1, pose: pose(false), aspect: 16 / 9, beat: b, kind: 'soul', wide: false, souls: soul, cue: false, ask: { scale: 'C', move: 'still' } });
  assert.ok(o.move === 'push-in' && Math.abs(o.fov - before) < 0.01, 'starts where it was');
  o = m.apply({ t: 1 + SCALES.reframe, pose: pose(false), aspect: 16 / 9, beat: b, kind: 'soul', wide: false, souls: soul, cue: false, ask: { scale: 'C', move: 'still' } });
  assert.ok(Math.abs(share(o.fov, 6) - closest) < 0.01 && o.move === null);
});

test('#7010: a push-in into a close keeps its Soul over 60% of the frame when the planner draws back during it', () => {
  // (on main the push-in began from a lens fixed at the cut: the camera 3.2 m off drew back to 5.2 m within a second,
  // and two seconds in the Soul filled under half the frame)
  const share = (fov: number, z: number) => SCALES.body / (2 * z * Math.tan((fov * Math.PI) / 360));
  const m = new Lens(), beat = {}, at = (t: number) => 3.2 + 2 * Math.min(1, Math.max(0, (t - 0.4) / 1.2));
  for (let t = 0; t <= 6; t += 0.1) {
    const z = at(t), o = m.apply({ t, pose: { eye: [0, 0.875, z], look: [0, 0.875, 0], fov: 48, cut: t === 0 }, aspect: 16 / 9, beat, kind: 'soul', wide: false, souls: [[0, 0, 0]], cue: false, ask: { scale: 'C', move: 'push-in' } });
    assert.ok(share(o.fov, z) > 0.6, `${t.toFixed(1)} s: ${share(o.fov, z).toFixed(2)} of the frame from ${z.toFixed(1)} m`);
  }
});

test('#6939: a close comes from a nearer camera: a C beat on a Soul framed from 15 m fills over 60% of the frame at a lens of `SCALES.close` or more', async () => {
  const { FollowPlanner } = await import('./planner/planner.ts');
  const { SpaceMap } = await import('./space-map/space-map.ts');
  const share = (eye: readonly number[], fov: number) => SCALES.body / (2 * Math.hypot(eye[0], eye[2]) * Math.tan((fov * Math.PI) / 360));
  /** The stage's part (broadcast-page.ts): the planner asked for its close on the C beat (`close`, `fresh` on the
   *  beat's first frame), then the asked lens; `cAt`: when the C beat opens; before it, a medium of what is shown. */
  const film = (cAt: number, seconds: number, backAt = Infinity) => {
    const planner = new FollowPlanner(new SpaceMap()), lens = new Lens(), medium = {}, close = {}, dt = 1 / 60, out = [];
    let view = { eye: [0, 3, 15] as Vec3, look: [0, 1, 0] as Vec3, fov: FOV, aspect: ASPECT };
    for (let i = 0; i * dt < seconds; i++) {
      const t = i * dt, back = t >= backAt - dt / 2, c = t >= cAt - dt / 2 && !back, first = (c && t - cAt < dt / 2) || (back && t - backAt < dt / 2);
      const pose = planner.update(t, dt, { kind: 'soul', members: [{ id: 'a', p: [0, 0, 0], future: [], facing: 0 }], direct: true, ...(c ? { close: true as const } : {}), ...(first ? { fresh: true as const } : {}) }, view);
      const o = lens.apply({ t, pose, aspect: ASPECT, beat: c ? close : medium, kind: 'soul', wide: false, souls: [[0, 0, 0]], cue: false, ask: c ? { scale: 'C', move: 'push-in' } : { scale: 'M', move: 'still' } });
      out.push({ t, c, ...o, d: Math.hypot(o.eye[0], o.eye[2]), share: share(o.eye, o.fov), at: Math.atan2(pose.eye[2], pose.eye[0]), cut: pose.cut });
      view = { ...view, eye: pose.eye, look: pose.look };
    }
    return out;
  };
  // the C beat opens on the first frame, the camera standing 15 m off (a cut to it); and after the planner's own medium
  for (const cAt of [0, 6]) {
    const frames = film(cAt, cAt + 8), end = frames.at(-1)!;
    assert.ok(frames.filter((f) => f.c).every((f) => f.fov >= FOV * SCALES.close - 1e-9), 'the lens is never under `SCALES.close` of the planner\'s');
    assert.ok(end.share > 0.6 && end.fov <= FOV + 1e-9, `the close measures C: ${end.share.toFixed(2)} at ${(end.fov / FOV).toFixed(2)} of the lens, ${end.d.toFixed(1)} m`);
    assert.ok(end.d < 4.5, `from near: ${end.d.toFixed(1)} m`);
  }
  // #6977: the close itself is from another side than the medium before it (the shot after it opens where it ends)
  const near = film(6, 14), k = near.findIndex((f) => f.c) - 1, closeEnd = near.at(-1)!;
  const round = Math.abs(Math.atan2(Math.sin(closeEnd.at - near[k].at), Math.cos(closeEnd.at - near[k].at)));
  assert.ok(round >= Math.PI / 4 - 1e-6, `the close from another side: ${((round * 180) / Math.PI).toFixed(0)}°`);
  // back from the close, a fresh medium is from another side than the medium the close replaced (45° or more round)
  const back = film(6, 24, 14), medium = back.find((f) => f.c)!, after = back.at(-1)!, i = back.indexOf(medium) - 1;
  const turn = Math.abs(Math.atan2(Math.sin(after.at - back[i].at), Math.cos(after.at - back[i].at)));
  assert.ok(turn >= Math.PI / 4 - 1e-6, `another side: ${((turn * 180) / Math.PI).toFixed(0)}°`);
  // #6977: by a cut (a move would open where the close stood)
  assert.ok(back.some((f) => f.t >= 14 - 1e-9 && f.t < 14.1 && f.cut), 'the shot back from the close opens with a cut');
  // with the lens alone (no nearer camera), 15 m off, a lens of 0.5 holds the Soul near 30%: it would measure M
  assert.ok(share([0, 0, 15], FOV * 0.5) < 0.35);
});

test('#6977: a second close of a Soul within three minutes is from another side than the first', async () => {
  const { FollowPlanner } = await import('./planner/planner.ts');
  const { SpaceMap } = await import('./space-map/space-map.ts');
  const planner = new FollowPlanner(new SpaceMap()), dt = 1 / 60, at: number[] = [];
  let view = { eye: [0, 3, 15] as Vec3, look: [0, 1, 0] as Vec3, fov: FOV, aspect: ASPECT };
  // closes asked over [6, 14) and [30, 38), a fresh medium between
  const close = (t: number) => (t >= 6 && t < 14) || (t >= 30 && t < 38), starts = [6, 14, 30];
  for (let i = 0; i * dt < 38; i++) {
    const t = i * dt, first = starts.some((s) => Math.abs(t - s) < dt / 2);
    const pose = planner.update(t, dt, { kind: 'soul', members: [{ id: 'a', p: [0, 0, 0], future: [], facing: 0 }], direct: true, ...(close(t) ? { close: true as const } : {}), ...(first ? { fresh: true as const } : {}) }, view);
    if (Math.abs(t - 13.9) < dt / 2 || Math.abs(t - 37.9) < dt / 2) at.push(Math.atan2(pose.eye[2], pose.eye[0]));
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  const turn = Math.abs(Math.atan2(Math.sin(at[1] - at[0]), Math.cos(at[1] - at[0])));
  assert.ok(turn >= Math.PI / 4 - 1e-6, `the second close from another side: ${((turn * 180) / Math.PI).toFixed(0)}°`);
});

test('#7926: in an upright frame the lens never opens past the one at which the first Soul fills a fifth of the frame; a landscape frame is as before', () => {
  const share = (fov: number, z: number) => SCALES.body / (2 * z * Math.tan((fov * Math.PI) / 360));
  // (two Souls 8 m apart, 12 m off: fitting both into a phone's narrow frame opened the lens until each was a tenth of it)
  const pose = (cut: boolean) => ({ eye: [0, 0.875, 12] as [number, number, number], look: [0, 0.875, 0] as [number, number, number], fov: 45, cut });
  const run = (aspect: number, scale: 'W' | 'M') => {
    const m = new Lens(), beat = {}, out = [];
    for (let t = 0; t <= 10; t += 0.5) out.push(m.apply({ t, pose: pose(t === 0), aspect, beat, kind: 'scene', wide: false, souls: [[0, 0, 0], [8, 0, 0]], cue: false, ask: { scale, move: 'still' } }));
    return out;
  };
  for (const scale of ['W', 'M'] as const) {
    const up = run(390 / 844, scale), flat = run(16 / 9, scale);
    // (the lead's depth along the look the lens returns: a medium turns toward the group's middle)
    const depth = (o: MoveOut) => { const f = [o.look[0] - o.eye[0], o.look[1] - o.eye[1], o.look[2] - o.eye[2]], n = Math.hypot(...f); return ((0 - o.eye[0]) * f[0] + (0.875 - o.eye[1]) * f[1] + (0 - o.eye[2]) * f[2]) / n; };
    assert.ok(up.every((o) => share(o.fov, depth(o)) >= SCALES.upright - 1e-3), `${scale} upright: ${up.map((o) => share(o.fov, depth(o)).toFixed(3))}`);
    // the same Lens with the rule left out (a landscape frame never meets it): its answer is the landscape one
    const old = { ...SCALES }; (SCALES as { upright: number }).upright = 0;
    try { const ref = run(16 / 9, scale); assert.deepEqual(flat.map((o) => o.fov), ref.map((o) => o.fov), `${scale}: a landscape frame is unchanged`); }
    finally { Object.assign(SCALES, old); }
  }
});
