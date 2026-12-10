import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inView, Programme, PROGRAMME, type Beat, type ProgrammeChoice, type ProgrammeGroup } from './broadcast-programme.ts';

const choice = (key: string, focus: string, members: string[] = [focus]): ProgrammeChoice => ({ key, focus, members });
const group = (id: string, age: number, members: string[], cast = members): ProgrammeGroup => ({ id, age, members, cast });
const isBeat = (b: ReturnType<Programme['next']>): b is Beat => 'kind' in b;

/** Run a programme on one choice and group for `seconds` at 4 frames a second; the planner cuts at every new beat. It
 *  stops when the choice is spent (#6883: nothing new is left in it). */
function film(p: Programme, c: ProgrammeChoice, g: ProgrammeGroup | null, from: number, seconds: number, lastCut = -Infinity) {
  const beats: (Beat & { t: number })[] & { spent?: number } = [];
  let cutAt = lastCut;
  for (let t = from; t < from + seconds; t += 0.25) {
    const b = p.next(t, c, g ? { ...g, age: g.age + (t - from) } : null, cutAt, 0);
    if (!isBeat(b)) { assert.equal(b.why, 'spent'); beats.spent = t; break; }
    const last = beats.at(-1);
    if (!last || last.lead !== b.lead || last.kind !== b.kind || last.wide !== b.wide) { beats.push({ ...b, t }); cutAt = t; }
  }
  return beats;
}

test('a scene is covered in beats: the wide, then each member closer in turn, then the choice is spent (#6883)', () => {
  const p = new Programme(1), c = choice('group:a', 'a', ['a', 'b', 'c']), g = group('group:1', 5, ['a', 'b', 'c'], ['b', 'a', 'c']);
  const beats = film(p, c, g, 0, 80);
  assert.deepEqual(beats.map((b) => [b.kind, b.wide]), [['scene', true], ['member', false], ['member', false], ['member', false]]);
  assert.ok(beats.spent !== undefined && beats.spent < 80, 'the scene again would be a return of Souls just left: spent');
  assert.equal(beats[0].lead, 'group:1');
  assert.equal(beats[1].lead, 'a', 'the choice\'s focus, being in the group, is the first member');
  assert.equal(beats[1].scene, 'group:1', 'the member keeps its scene');
  const [lo, hi] = PROGRAMME.scene, [mlo, mhi] = PROGRAMME.member;
  assert.equal(new Set(beats.slice(1).map((b) => b.lead)).size, 3, 'every member once');
  assert.ok(beats[1].t >= lo && beats[1].t <= hi + 0.25, `scene beat ${beats[1].t}`);
  assert.ok(beats[2].t - beats[1].t >= mlo && beats[2].t - beats[1].t <= mhi + 0.25, `member beat ${beats[2].t - beats[1].t}`);
  // further member beats go through the cast
  const members = beats.filter((b) => b.kind === 'member').map((b) => b.lead);
  assert.ok(members.length >= 2 && new Set(members).size >= 2, members.join());
  // a hug (a pair) gets the scene beat only (#5708: within PROGRAMME.hold; a pair held longer is the next test's)
  const hug = film(new Programme(1), choice('pair:hug:a:b', 'a', ['a', 'b']), group('group:2', 5, ['a', 'b']), 0, 20);
  assert.deepEqual(hug.map((b) => b.kind), ['scene']);
});

test('a scene shown again within two minutes does not open wide; another scene does', () => {
  const p = new Programme(2), g = group('group:1', 5, ['a', 'b']);
  assert.equal(film(p, choice('group:a', 'a', ['a', 'b']), g, 0, 20)[0].wide, true);
  film(p, choice('soul:x', 'x'), null, 20, 10);
  assert.equal(film(p, choice('group:a', 'a', ['a', 'b']), g, 60, 5)[0].wide, false, 'back within 2 minutes');
  assert.equal(film(p, choice('group:c', 'c', ['c', 'd']), group('group:2', 5, ['c', 'd']), 70, 5)[0].wide, true, 'another scene');
  film(p, choice('soul:x', 'x'), null, 75, 10);
  assert.equal(film(p, choice('group:a', 'a', ['a', 'b']), g, 200, 5)[0].wide, true, 'after two minutes it opens wide again');
});

test('the same Souls standing together again under a new group id are the scene already shown', () => {
  // the reel (busy Eden): the dancers' group broke up and formed again a few seconds later under a new id, and
  // Broadcast opened on the high wide of the same Souls again
  const p = new Programme(3), c = choice('group:a', 'a', ['a', 'b', 'c']);
  assert.equal(film(p, c, group('group:1', 5, ['a', 'b', 'c']), 0, 20)[0].wide, true);
  film(p, c, null, 20, 4);
  assert.equal(film(p, c, group('group:7', 3, ['a', 'b', 'e']), 24, 5)[0].wide, false, 'two of the same Souls');
  assert.equal(film(p, choice('group:d', 'd', ['d', 'a']), group('group:8', 3, ['d', 'a', 'f']), 40, 5)[0].wide, true, 'one shared Soul is another scene');
});

test('one Soul, or a group under 3 s old, is a plain Soul beat', () => {
  const one = new Programme(3).next(0, choice('soul:a', 'a'), group('group:1', 10, ['a', 'b']), -Infinity, 0);
  assert.ok(isBeat(one) && one.kind === 'soul' && one.lead === 'a' && !one.wide);
  const young = new Programme(3).next(0, choice('group:a', 'a', ['a', 'b']), group('group:1', 2.5, ['a', 'b']), -Infinity, 0);
  assert.ok(isBeat(young) && young.kind === 'soul' && young.lead === 'a');
  const old = new Programme(3).next(0, choice('group:a', 'a', ['a', 'b']), group('group:1', 3, ['a', 'b']), -Infinity, 0);
  assert.ok(isBeat(old) && old.kind === 'scene');
  // a group holding only one of the choice's members is not its scene
  const apart = new Programme(3).next(0, choice('group:a', 'a', ['a', 'b']), group('group:1', 9, ['a', 'z']), -Infinity, 0);
  assert.ok(isBeat(apart) && apart.kind === 'soul');
});

test('a change waits until 6 s after the planner\'s last cut, and is made at once when the lead is gone', () => {
  const p = new Programme(4);
  p.next(0, choice('soul:a', 'a'), null, 0, 0);
  // the planner cut at 2 s (a cut of its own): the new choice waits until 8 s
  let b = p.next(5, choice('soul:b', 'b'), null, 2, 0);
  assert.ok(isBeat(b) && b.lead === 'a', 'the old beat goes on');
  b = p.next(7.9, choice('soul:b', 'b'), null, 2, 0);
  assert.ok(isBeat(b) && b.lead === 'a');
  b = p.next(8, choice('soul:b', 'b'), null, 2, 0);
  assert.ok(isBeat(b) && b.lead === 'b');
  // gone: at once
  b = p.next(9, choice('soul:c', 'c'), null, 8, 0, (id) => id !== 'b');
  assert.ok(isBeat(b) && b.lead === 'c');
  // a beat inside a scene waits too
  const q = new Programme(4), c = choice('group:a', 'a', ['a', 'b']), g = group('group:1', 5, ['a', 'b']);
  q.next(0, c, g, 0, 0);
  b = q.next(15, c, g, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'scene', 'the member beat waits for 6 s after the cut at 12 s');
  // (fix round: a beat of the programme's own waits for PROGRAMME.shot, 10 s, after the cut; the next test)
  b = q.next(12 + PROGRAMME.shot, c, g, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'member');
});

test('a beat of the programme\'s own waits until the shot on screen has run 10 s; a new choice waits only the cut rule', () => {
  // the MVP's reel: the median shot on busy Eden was 8.2 s and 6.4 s, against the 10 to 30 s wanted
  const q = new Programme(4), c = choice('group:a', 'a', ['a', 'b']), g = group('group:1', 5, ['a', 'b']);
  q.next(0, c, g, 0, 0);
  // the planner cut at 12 s (a cut of its own, inside the scene beat): the member beat waits until 22 s
  let b = q.next(18, c, g, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'scene', 'not at 6 s after the cut');
  b = q.next(21.9, c, g, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'scene');
  b = q.next(22, c, g, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'member', 'at 10 s after the cut');
  // its member gone: the other member at once (#6883: not the scene, just left)
  const member = b.lead;
  b = q.next(23, c, g, 22, 0, (id) => id !== member);
  assert.ok(isBeat(b) && b.kind === 'member' && b.lead !== member);
  // a new choice (the director's) is still made 6 s after a cut
  b = q.next(29, choice('soul:z', 'z'), null, 23, 0);
  assert.ok(isBeat(b) && b.lead === 'z');
});

test('Souls in view: a head inside the frame and within 20 m', () => {
  const eye: [number, number, number] = [0, 2, 10], look: [number, number, number] = [0, 1, 0];
  assert.ok(inView(eye, look, 45, 16 / 9, [0, 0, 0]));
  assert.ok(inView(eye, look, 45, 16 / 9, [4, 0, 0]), 'off centre, still in frame');
  assert.ok(!inView(eye, look, 45, 16 / 9, [12, 0, 0]), 'beside the frame');
  assert.ok(!inView(eye, look, 45, 16 / 9, [0, 0, 20]), 'behind the camera');
  assert.ok(!inView(eye, look, 45, 16 / 9, [0, 0, -15]), 'more than 20 m off');
});

test('beat lengths and member order differ by seed and repeat for one seed', () => {
  const c = choice('group:a', 'a', ['a', 'b', 'c', 'd']), g = group('group:1', 5, ['a', 'b', 'c', 'd']);
  const sig = (seed: number) => film(new Programme(seed), c, g, 0, 120).map((b) => `${b.kind}:${b.lead}@${b.t}`).join();
  assert.equal(sig(5), sig(5));
  const all = new Set([1, 2, 3, 4, 5, 6, 7, 8].map(sig));
  assert.ok(all.size >= 4, `${all.size} different programmes of 8 seeds`);
  const orders = new Set([1, 2, 3, 4, 5, 6, 7, 8].map((s) => film(new Programme(s), c, g, 0, 120).filter((b) => b.kind === 'member').map((b) => b.lead).slice(0, 3).join()));
  assert.ok(orders.size >= 2, [...orders].join(' | '));
});

/** #5708: film with a planner that cuts only when asked for a fresh shot (the worst case: every other change of beat is
 *  eased); the cuts' times and the beats. */
function hold(p: Programme, c: ProgrammeChoice, g: ProgrammeGroup | null, seconds: number, big: ProgrammeGroup[] = []) {
  const cuts = [0], beats: (Beat & { t: number; b: Beat })[] = [];
  for (let t = 0; t < seconds; t += 0.25) {
    const b = p.next(t, c, g ? { ...g, age: g.age + t } : null, cuts.at(-1)!, 0, () => true, big.map((x) => ({ ...x, age: x.age + t })));
    if (!isBeat(b)) { assert.equal(b.why, 'spent'); break; }
    if (b !== beats.at(-1)?.b) { beats.push({ ...b, t, b }); if (b.fresh || b.why === 'whole') cuts.push(t); }
  }
  return { cuts, beats };
}

test('no framing is held past 30 s: a pair gets a fresh member beat, a lone Soul a fresh angle (#5708)', () => {
  // busy Eden (#5690): the dancers held 62.8 s on nearly one framing (a pair is the scene beat only, and the planner
  // eased between near-identical framings)
  for (const [c, g] of [[choice('pair:dance:e:f', 'e', ['e', 'f']), group('group:1', 5, ['e', 'f'])], [choice('soul:j', 'j'), null]] as const) {
    const { cuts, beats } = hold(new Programme(7), c, g, 150);
    const gaps = cuts.slice(1).map((t, i) => t - cuts[i]);
    assert.ok(gaps.length >= 1 && gaps.every((x) => x <= 30), `${c.key}: gaps ${gaps.join()}`);
    const fresh = beats.filter((b) => b.fresh);
    // (#6883: the pair, one dancer closer, then the other; then it is spent, as the scene again is a return)
    if (g) assert.deepEqual(beats.map((b) => b.kind), ['scene', 'member', 'member'], 'the pair: each dancer closer in turn');
    else assert.ok(gaps.length >= 4 && fresh.length >= 4 && fresh.every((b) => b.kind === 'soul' && b.lead === 'j'), 'the lone Soul: the same Soul, another angle');
  }
  // a shot cut away from in time is never made fresh
  const { beats } = hold(new Programme(7), choice('group:a', 'a', ['a', 'b', 'c']), group('group:2', 5, ['a', 'b', 'c']), 20);
  assert.ok(beats.every((b) => !b.fresh));
});

test('a group of three or more is filmed whole, whatever the choice, and never again within `again` of leaving it (#5708, #6883)', () => {
  // busy Eden and the hamlet never showed more than two Souls in one shot
  const crowd = group('group:9', 3, ['p', 'q', 'r']), pair = group('group:8', 5, ['x', 'y']);
  const p = new Programme(8), at = (x: ProgrammeGroup, t: number) => ({ ...x, age: x.age + t });
  const beats: (Beat & { t: number })[] = [];
  let c = choice('soul:z', 'z'), cutAt = 0, spentAt = -1;
  for (let t = 0; t < 300; t += 0.25) {
    const b = p.next(t, c, null, cutAt, 0, () => true, [at(crowd, t), at(pair, t)]);
    if (!isBeat(b)) { assert.equal(b.why, 'spent'); if (spentAt < 0) spentAt = t; c = choice('soul:w', 'w'); continue; }
    if (b.lead !== beats.at(-1)?.lead) { beats.push({ ...b, t }); cutAt = t; }
  }
  const whole = beats.flatMap((b, i) => (b.kind === 'scene' && b.lead === 'group:9' ? [[b.t, beats[i + 1]?.t ?? 300]] : []));
  assert.ok(whole[0][0] >= PROGRAMME.shot, `the first waits for the shot on screen to have ${PROGRAMME.shot} s: ${whole[0][0]}`);
  // it runs its scene beat's length; the choice it cut into would bring z back: it is spent, the director's next is filmed
  const [lo, hi] = PROGRAMME.scene;
  assert.ok(whole[0][1] - whole[0][0] >= lo && whole[0][1] - whole[0][0] <= hi + 0.25, `${whole[0][1] - whole[0][0]} s`);
  assert.ok(spentAt >= 0 && whole[0][1] - spentAt <= 0.25, 'z is not filmed again straight after the group');
  assert.equal(beats.find((b) => b.t === whole[0][1])?.lead, 'w');
  assert.ok(whole.length >= 2, whole.join());
  for (let i = 1; i < whole.length; i++) assert.ok(whole[i][0] - whole[i - 1][1] >= PROGRAMME.again - 0.5, `back after ${whole[i][0] - whole[i - 1][1]} s`);
  assert.ok(!beats.some((b) => b.lead === 'group:8'), 'a pair is not pulled in');
  // a group of three that is the choice's own scene is shown whole by its own beats: nothing extra
  const own = hold(new Programme(8), choice('group:p', 'p', ['p', 'q', 'r']), crowd, 120, [crowd]);
  assert.ok(!own.beats.some((b) => b.why === 'whole'), own.beats.map((b) => b.why).join());
});

test('within a choice no Souls come back within `again` seconds of leaving the screen (#6883)', () => {
  for (const seed of [1, 2, 3]) {
    const p = new Programme(seed), c = choice('group:a', 'a', ['a', 'b', 'c', 'd']), g = group('group:1', 5, ['a', 'b', 'c', 'd']);
    const shown = hold(p, c, g, 200).beats.map((b) => [b.kind === 'scene' ? 'scene' : b.lead, b.t] as const);
    shown.forEach(([set, t], i) => {
      let j = -1;
      for (let k = 0; k < i - 1; k++) if (shown[k][0] === set) j = k;
      assert.ok(j < 0 || t - shown[j + 1][1] >= PROGRAMME.again, `seed ${seed}: ${set} back at ${t}: ${shown.map(([s, x]) => `${s}@${x}`).join()}`);
    });
  }
});

test('Souls together (tier 1) are never spent: once each is shown, the shot on screen goes on from a fresh angle (#6883)', () => {
  const c = { ...choice('conversation:a', 'a', ['a', 'b', 'c']), tier: 1 }, g = group('group:1', 5, ['a', 'b', 'c']);
  const { beats } = hold(new Programme(1), c, g, 120);
  assert.ok(beats.at(-1)!.t > 80, `still filmed at ${beats.at(-1)!.t} s`);
  const after = beats.slice(4);
  assert.ok(after.length >= 1 && after.every((b) => b.fresh && b.lead === beats[3].lead), after.map((b) => `${b.kind}:${b.lead}`).join());
});

test('stuck for 5 s rejects the choice', () => {
  const p = new Programme(6);
  assert.ok(isBeat(p.next(0, choice('soul:a', 'a'), null, 0, 4.9)));
  assert.deepEqual(p.next(1, choice('soul:a', 'a'), null, 0, 5), { why: 'stuck' });
});

test('the same Souls chosen under another name while their scene is on screen: its timetable goes on, the scene is not opened again (#6883)', () => {
  // a conversation of three becomes their dance: before, the dance opened on the scene the member beat had just left
  const p = new Programme(1), g = group('group:1', 5, ['a', 'b', 'c'], ['b', 'a', 'c']);
  const talk = film(p, choice('conversation:t', 'a', ['a', 'b', 'c']), g, 0, 20);
  assert.deepEqual(talk.map((b) => b.kind), ['scene', 'member']);
  const on = talk.at(-1)!, dance = choice('pair:dance:a:b', 'a', ['a', 'b', 'c']);
  const b = p.next(20, dance, { ...g, age: 25 }, on.t, 0);
  assert.ok(isBeat(b) && b.kind === 'member' && b.lead === on.lead, `${isBeat(b) ? `${b.kind} ${b.lead}` : b.why}: the member beat goes on`);
  // under a new group id too (a group that formed again), and its next beat is the next member, not the scene
  const later = film(p, dance, group('group:2', 5, ['a', 'b', 'c'], ['b', 'a', 'c']), 20.25, 15, on.t);
  assert.ok(later.every((x) => x.kind === 'member'), later.map((x) => `${x.kind}:${x.lead}`).join());
  // other Souls are another scene, opened as before
  const other = p.next(40, choice('conversation:u', 'd', ['d', 'e']), group('group:3', 5, ['d', 'e']), 0, 0);
  assert.ok(isBeat(other) && other.kind === 'scene' && other.lead === 'group:3');
});

test('a scene just shown does not open on all its Souls again: from the member on screen, else a member not just shown (#6883)', () => {
  const g = group('group:1', 5, ['a', 'b', 'c'], ['b', 'a', 'c']), scene = choice('conversation:t', 'a', ['a', 'b', 'c']);
  // the scene, then the director's choice of one of its Souls alone (a plain Soul beat), then the scene's choice again
  const p = new Programme(1);
  assert.deepEqual(film(p, scene, g, 0, 5).map((b) => b.kind), ['scene']);
  assert.equal(film(p, choice('soul:b', 'b'), null, 5, 10, 0).map((b) => `${b.kind}:${b.lead}`).at(-1), 'soul:b', 'once the cut rule allows');
  const back = p.next(15, scene, { ...g, age: 20 }, 5, 0);
  assert.ok(isBeat(back) && back.kind === 'member' && back.lead === 'b' && back.scene === 'group:1', `${isBeat(back) ? `${back.kind}:${back.lead}` : back.why}: b's beat goes on as the scene's`);
  // after a cutaway to another Soul: a member of the scene not just shown, never the whole scene
  const q = new Programme(1);
  film(q, scene, g, 0, 5); film(q, choice('soul:x', 'x'), null, 5, 10, 0);
  const open = q.next(15, scene, { ...g, age: 20 }, 5, 0);
  assert.ok(isBeat(open) && open.kind === 'member' && ['a', 'b', 'c'].includes(open.lead), `${isBeat(open) ? `${open.kind}:${open.lead}` : open.why}`);
  // two minutes later the scene opens as before
  const r = new Programme(1);
  film(r, scene, g, 0, 5); film(r, choice('soul:x', 'x'), null, 5, 10, 0);
  const later = r.next(15 + PROGRAMME.again, scene, { ...g, age: 200 }, 5, 0);
  assert.ok(isBeat(later) && later.kind === 'scene', `${isBeat(later) ? later.kind : later.why}`);
});
