import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inView, Sequences as Programme, SEQUENCES as PROGRAMME, type Beat, type ProgrammeChoice, type ProgrammeGroup, type ProgrammeTalk } from './broadcast-sequences.ts';

const choice = (key: string, focus: string, members: string[] = [focus]): ProgrammeChoice => ({ key, focus, members });
const group = (id: string, age: number, members: string[], cast = members): ProgrammeGroup => ({ id, age, members, cast });
const isBeat = (b: ReturnType<Programme['next']>): b is Beat => 'kind' in b;
/** A beat as the cut log tells it apart (#6509: a change of scale on one Soul is a beat too). */
const same = (a: Beat, b: Beat) => a.lead === b.lead && a.kind === b.kind && a.wide === b.wide && a.scale === b.scale && a.why === b.why;

/** Run a programme on one choice and group for `seconds` at 4 frames a second; the planner cuts at every new beat. It
 *  stops when the choice is spent (#6883: nothing new is left in it). `talk(t)`: what the stage knows at `t` (#6509);
 *  `drawn(id, t)`: whether a Soul or group is there. */
function film(p: Programme, c: ProgrammeChoice, g: ProgrammeGroup | null, from: number, seconds: number, lastCut = -Infinity,
  talk: (t: number) => ProgrammeTalk = () => ({}), drawn: (id: string, t: number) => boolean = () => true) {
  const beats: (Beat & { t: number })[] & { spent?: number } = [];
  let cutAt = lastCut;
  for (let t = from; t < from + seconds; t += 0.25) {
    const b = p.next(t, c, g ? { ...g, age: g.age + (t - from) } : null, cutAt, 0, (id) => drawn(id, t), [], talk(t));
    if (!isBeat(b)) { assert.equal(b.why, 'spent'); beats.spent = t; break; }
    const last = beats.at(-1);
    if (!last || !same(last, b)) { beats.push({ ...b, t }); if (!last || last.lead !== b.lead || last.kind !== b.kind) cutAt = t; }
  }
  return beats;
}
/** #6509: a talk in which `who` speaks over [from, to) (the line began at `from`). */
const lines = (...spoken: [string, number, number][]) => (t: number): ProgrammeTalk =>
  ({ speaking: new Map(spoken.filter(([, a, b]) => a <= t && t < b).map(([id, a]) => [id, a])) });
const story = (members: string[]) => ({ ...choice('conversation:a', members[0], members), tier: 1 });

test('#6509 A1: a conversation of three is covered by the scene sequence, in order', () => {
  // (on main the cycle was the scene, a member closer, the scene again)
  const g = group('group:1', 5, ['a', 'b', 'c'], ['b', 'a', 'c']);
  const beats = film(new Programme(1), story(['a', 'b', 'c']), g, 0, 60, -Infinity, lines(['b', 12, 30]));
  const asked = beats.slice(0, 5).map((b) => `${b.why}:${b.scale}:${b.move}:${b.kind}`);
  // (#6577: a story of three opens on a move round it)
  assert.deepEqual(asked, ['establish:W:round:scene', 'medium:M:pan:scene', 'close:C:push-in:member', 'cutaway:C:still:member', 'angle:M:still:member'], asked.join(' | '));
  const [establish, medium, close, cutaway, angle] = beats;
  assert.ok(establish.wide && establish.lead === 'group:1', 'a first visit opens on the scene\'s high wide');
  const len = (i: number) => beats[i + 1].t - beats[i].t, within = (x: number, [lo, hi]: readonly [number, number]) => x >= lo && x <= hi + 0.25;
  assert.ok(within(len(0), PROGRAMME.sequence[0].len), `establish ${len(0)} s`);
  assert.ok(within(len(1), PROGRAMME.sequence[1].len), `medium ${len(1)} s`);
  assert.equal(close.lead, 'b', 'the close is on the Soul speaking');
  assert.ok(close.t >= 12 && cutaway.t >= 30 - 0.25 && cutaway.t <= 30.25, `the close is held to the end of the line: ${close.t} to ${cutaway.t}`);
  assert.ok(cutaway.lead !== 'b' && ['a', 'c'].includes(cutaway.lead), 'the cutaway is a listener');
  assert.equal(angle.lead, cutaway.lead, 'then that Soul from another angle'); assert.ok(angle.fresh);
  assert.ok(within(len(3), PROGRAMME.sequence[3].len), `cutaway ${len(3)} s`);
  // a sequence always moves between scales: no two beats in a row at one scale and on one lead
  for (let i = 1; i < beats.length; i++) assert.ok(beats[i].scale !== beats[i - 1].scale || beats[i].lead !== beats[i - 1].lead, `${i}`);
  assert.equal(medium.lead, 'group:1');
});

test('#6509 A3: the close goes to the member speaking, not the next in order', () => {
  const g = group('group:1', 5, ['a', 'b', 'c'], ['a', 'b', 'c']);
  const closeOf = (talk?: (t: number) => ProgrammeTalk) => film(new Programme(4), story(['a', 'b', 'c']), g, 0, 40, -Infinity, talk).find((b) => b.why === 'close')!.lead;
  const inTurn = closeOf();
  for (const who of ['a', 'b', 'c'].filter((x) => x !== inTurn)) assert.equal(closeOf(lines([who, 1, 60])), who, `${who} speaks; in turn it was ${inTurn}`);
  // the newest line wins when two speak
  assert.equal(closeOf(lines(['a', 1, 60], ['c', 5, 60])), 'c');
  // #6508: with none speaking, the first close is on the viewer's own Soul; another speaking still wins
  const mine = (t: number): ProgrammeTalk => ({ mine: new Set(['c']), ...lines(['b', 30, 60])(t) });
  assert.equal(closeOf(() => ({ mine: new Set([inTurn === 'c' ? 'a' : 'c']) })), inTurn === 'c' ? 'a' : 'c');
  assert.equal(closeOf((t) => ({ ...mine(t), ...lines(['b', 1, 60])(t) })), 'b');
});

test('#6509 A2: a close is not cut during a spoken line unless its Soul leaves or 30 s pass', () => {
  const g = group('group:1', 5, ['a', 'b', 'c']), c = story(['a', 'b', 'c']);
  // b speaks on and on: the close on b holds `line` seconds from its start, then the cutaway
  const long = film(new Programme(2), c, g, 0, 90, -Infinity, lines(['b', 5, 200]));
  const close = long.find((b) => b.why === 'close')!, next = long[long.indexOf(close) + 1];
  assert.equal(close.lead, 'b');
  assert.ok(Math.abs(next.t - close.t - PROGRAMME.line) <= 0.25, `held ${next.t - close.t} s`);
  // nothing else takes it while the line runs: not the director's next choice, not the whole rule
  const p = new Programme(2), talk = lines(['b', 5, 200]);
  const beats = film(p, c, g, 0, 25, -Infinity, talk), at = beats.find((b) => b.why === 'close')!;
  let b = p.next(at.t + 8, choice('soul:z', 'z'), null, at.t, 0, () => true, [group('group:9', 9, ['p', 'q', 'r'])], talk(at.t + 8));
  assert.ok(isBeat(b) && b.lead === 'b' && b.why === 'close', 'a new choice waits for the line');
  // the Soul leaves: at once
  b = p.next(at.t + 9, choice('soul:z', 'z'), null, at.t, 0, (id) => id !== 'b', [], talk(at.t + 9));
  assert.ok(isBeat(b) && b.lead === 'z');
});

test('#6509 A2: each sequence breaks off when its facts stop holding', () => {
  const g = group('group:1', 5, ['a', 'b', 'c']), c = story(['a', 'b', 'c']);
  // the speaker leaves during its close (no line held): the next step at once
  const gone = film(new Programme(3), c, g, 0, 60, -Infinity, () => ({}), (id, t) => !(id === 'b' && t >= 20));
  const close = gone.find((b) => b.why === 'close')!;
  if (close.lead === 'b') assert.ok(gone[gone.indexOf(close) + 1].t <= 20.25, 'left at once');
  assert.ok(!gone.some((b) => b.lead === 'b' && b.t >= 20), 'never filmed once gone');
  // the group breaks up: the choice's Soul on its own
  const p = new Programme(3);
  film(p, c, g, 0, 12);
  let b = p.next(30, c, null, 12, 0);
  assert.ok(isBeat(b) && b.kind === 'soul' && b.lead === 'a' && b.scale === 'M');
  // the story ends while it is filmed: a pull-out wide, then the choice is spent
  const end = film(new Programme(5), c, g, 0, 90, -Infinity, (t) => ({ ended: t >= 12 }));
  const closing = end.find((x) => x.why === 'closing')!;
  assert.ok(closing && closing.t <= 12.25 && closing.scale === 'W' && closing.move === 'pull-out' && closing.kind === 'scene', end.map((x) => x.why).join());
  const [lo, hi] = PROGRAMME.closing.len;
  assert.ok(end.spent !== undefined && end.spent - closing.t >= lo && end.spent - closing.t <= hi + 0.25, `spent at ${end.spent}`);
  // and when the group was just left (a close on screen), it is not brought back: spent at once
  const late = film(new Programme(5), c, g, 0, 90, -Infinity, (t) => ({ ended: t >= 40 }));
  assert.ok(late.spent !== undefined && late.spent <= 40.25 && !late.some((x) => x.why === 'closing'), late.map((x) => `${x.why}@${x.t}`).join());
});

test('#6509: the event sequence: a medium on the Soul, a close when it acts, then the Soul with its thing', () => {
  const p = new Programme(6), c = choice('soul:a', 'a');
  const acting = (t: number): ProgrammeTalk => (t >= 12 ? { acting: new Map([['a', 12]]) } : {});
  const beats = film(p, c, null, 0, 40, -Infinity, acting);
  assert.deepEqual(beats.map((b) => `${b.why}:${b.scale}:${b.move}`), ['soul:M:still', 'act:C:push-in', 'thing:W:pull-out']); // (#6977: the thing wide)
  assert.ok(beats[1].t >= 12 && beats[1].t <= 12.25, `the close at the act: ${beats[1].t}`);
  assert.ok(beats.every((b) => b.lead === 'a' && b.kind === 'soul'));
  const [lo, hi] = PROGRAMME.event[1].len, held = beats[2].t - beats[1].t;
  assert.ok(held >= lo && held <= hi + 0.25, `${held}`);
  // #6507 bound 3: two closes before it, the close at the act is not made
  const q = new Programme(6), two = (t: number): ProgrammeTalk => ({ ...acting(t), prior: [{ scale: 'C' }, { scale: 'C' }] });
  assert.ok(film(q, c, null, 0, 40, -Infinity, two).every((b) => b.scale === 'M'));
});

test('a scene shown again within two minutes does not open wide; another scene does', () => {
  const p = new Programme(2), g = group('group:1', 5, ['a', 'b']);
  assert.equal(film(p, choice('group:a', 'a', ['a', 'b']), g, 0, 20)[0].wide, true);
  film(p, choice('soul:x', 'x'), null, 20, 10);
  const back = film(p, choice('group:a', 'a', ['a', 'b']), g, 60, 5)[0];
  assert.equal(back.wide, false, 'back within 2 minutes');
  // #6977: and it is not established again (its wide and medium would be the ones shown): it goes on with its close
  assert.ok(back.kind === 'member' && back.scale === 'C' && back.why === 'close', `${back.kind} ${back.scale} ${back.why}`);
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
  // a step of a scene's sequence with another lead waits too (#6509: the medium, on the same group, does not)
  const q = new Programme(4), c = story(['a', 'b']), g = group('group:1', 5, ['a', 'b']);
  q.next(0, c, g, 0, 0);
  b = q.next(PROGRAMME.sequence[0].len[1] + 0.25, c, g, 0, 0);
  assert.ok(isBeat(b) && b.why === 'medium' && b.lead === 'group:1', 'the medium at once: the same lead, another scale');
  b = q.next(30, c, g, 27, 0);
  assert.ok(isBeat(b) && b.why === 'medium', 'the close waits 6 s after the cut at 27 s');
  b = q.next(33, c, g, 27, 0);
  assert.ok(isBeat(b) && b.why === 'close');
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
    // (#6509: the pair is a scene sequence: a scale and a lead change at every step)
    if (g) assert.deepEqual(beats.slice(0, 4).map((b) => b.why), ['establish', 'medium', 'close', 'cutaway'], 'the pair: its sequence');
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
  // #7010: wide the first time; once the group has had its wide, the medium across it
  const scales = beats.filter((b) => b.kind === 'scene' && b.lead === 'group:9').map((b) => `${b.scale}:${b.move}`);
  assert.deepEqual(scales.slice(0, 2), ['W:pull-out', 'M:pan'], scales.join());
  // a group of three that is the choice's own scene is shown whole by its own beats: nothing extra
  const own = hold(new Programme(8), choice('group:p', 'p', ['p', 'q', 'r']), crowd, 120, [crowd]);
  assert.ok(!own.beats.some((b) => b.why === 'whole'), own.beats.map((b) => b.why).join());
});

test('within a choice no Souls come back within `again` seconds of leaving the screen (#6883)', () => {
  for (const seed of [1, 2, 3]) {
    const p = new Programme(seed), c = choice('group:a', 'a', ['a', 'b', 'c', 'd']), g = group('group:1', 5, ['a', 'b', 'c', 'd']);
    const shown = hold(p, c, g, 200).beats.map((b) => [b.kind === 'scene' ? 'scene' : b.lead, b.t] as const).filter((x, i, all) => i === 0 || all[i - 1][0] !== x[0]);
    shown.forEach(([set, t], i) => {
      let j = -1;
      for (let k = 0; k < i - 1; k++) if (shown[k][0] === set) j = k;
      assert.ok(j < 0 || t - shown[j + 1][1] >= PROGRAMME.again, `seed ${seed}: ${set} back at ${t}: ${shown.map(([s, x]) => `${s}@${x}`).join()}`);
    });
  }
});

test('Souls together (tier 1) are never spent: the Soul on screen goes on, closer or from a fresh angle (#6883, #6509)', () => {
  const c = { ...choice('conversation:a', 'a', ['a', 'b', 'c']), tier: 1 }, g = group('group:1', 5, ['a', 'b', 'c']);
  const { beats } = hold(new Programme(1), c, g, 160);
  assert.ok(beats.at(-1)!.t > 120, `still filmed at ${beats.at(-1)!.t} s`);
  // (#6509: once each member is shown, the sequence goes on with the Soul on screen: closer, then from another angle)
  for (let i = 1; i < beats.length; i++) {
    const b = beats[i], prev = beats[i - 1];
    assert.ok(b.lead !== prev.lead || b.scale !== prev.scale, `${i}: ${b.why}:${b.lead}`);
  }
  assert.ok(beats.some((b, i) => i > 4 && b.lead === beats[i - 1].lead && b.scale === 'C' && beats[i - 1].scale === 'M'), 'closer on the Soul on screen');
});

test('stuck for 5 s rejects the choice', () => {
  const p = new Programme(6);
  assert.ok(isBeat(p.next(0, choice('soul:a', 'a'), null, 0, 4.9)));
  assert.deepEqual(p.next(1, choice('soul:a', 'a'), null, 0, 5), { why: 'stuck' });
});

test('#6577 A1: Souls together of four open on a move round the story, once a visit; a pair standing close does not', () => {
  const four = { ...choice('activity:x', 'a', ['a', 'b', 'c', 'd']), tier: 1 }, g = group('group:4', 5, ['a', 'b', 'c', 'd']);
  const p = new Programme(3), beats = film(p, four, g, 0, 90);
  assert.deepEqual(beats.filter((b) => b.move === 'round').map((b) => [b.t, b.why, b.scale, b.kind]), [[0, 'establish', 'W', 'scene']], 'one, the visit\'s first beat');
  // the same Souls as a new group within the visit (establish again): no second move round them
  const again = film(p, four, group('group:5', 5, ['a', 'b', 'c', 'd']), 90, 20);
  assert.ok(again.length && again.every((b) => b.move !== 'round'));
  // another story between, then this one again: a new visit
  film(p, { ...choice('activity:y', 'e', ['e', 'f', 'g']), tier: 1 }, group('group:6', 5, ['e', 'f', 'g']), 110, 20);
  assert.equal(film(p, four, group('group:7', 5, ['a', 'b', 'c', 'd']), 130, 10)[0].move, 'round');
  // a pair standing close: the planner's wide; a pair 4 m apart: a move round them
  const pair = { ...choice('conversation:p', 'a', ['a', 'b']), tier: 1 }, two = group('group:2', 5, ['a', 'b']);
  assert.equal(film(new Programme(3), pair, two, 0, 10, -Infinity, () => ({ width: 1.2 }))[0].move, 'pull-out');
  assert.equal(film(new Programme(3), pair, two, 0, 10, -Infinity, () => ({ width: 4 }))[0].move, 'round');
  // not right after a shot that was one (#6507 bound 3), and never for a story that is not of Souls together
  assert.equal(film(new Programme(3), four, g, 0, 10, -Infinity, () => ({ prior: [{ scale: 'W', move: 'orbit' }] }))[0].move, 'pull-out');
  assert.equal(film(new Programme(3), { ...four, tier: null }, g, 0, 10)[0].move, 'pull-out');
});

test('#6577: a move round the story runs its length from its first frame; refused, it is the planner\'s wide', () => {
  const four = { ...choice('activity:x', 'a', ['a', 'b', 'c', 'd']), tier: 1 }, g = group('group:4', 5, ['a', 'b', 'c', 'd']);
  const p = new Programme(4), first = p.next(0, four, g, -Infinity, 0);
  assert.ok(isBeat(first) && first.move === 'round');
  p.begun(0.75); // the tracker planned its first move over three frames
  let ended = NaN;
  for (let t = 0.25; t < 20 && Number.isNaN(ended); t += 0.25) { const b = p.next(t, four, g, 0.75, 0); if (isBeat(b) && b.move !== 'round') ended = t; }
  const [lo, hi] = PROGRAMME.round.len;
  assert.ok(ended - 0.75 >= lo && ended - 0.75 <= hi + 0.25, `the move ran ${ended - 0.75} s from its first frame`);
  const q = new Programme(4);
  q.next(0, four, g, -Infinity, 0);
  q.refuse();
  const wide = q.next(0.25, four, g, -Infinity, 0);
  assert.ok(isBeat(wide) && wide.move === 'pull-out' && wide.scale === 'W' && wide.why === 'establish');
  const later = film(q, four, g, 0.5, 30);
  assert.ok(later.every((b) => b.move !== 'round'), 'the visit has had its chance');
});

test('#7069: a move round the story is left for the planner (the closing wide) no sooner than 6 s after the last cut', () => {
  // (the reel: a move round a crowd cut into, its story over 0.2 s later, and the closing wide cut in at once)
  const four = { ...choice('crowd:x', 'a', ['a', 'b', 'c', 'd']), tier: 1 }, g = group('group:4', 5, ['a', 'b', 'c', 'd']);
  const p = new Programme(4), first = p.next(0, four, g, 0, 0);
  assert.ok(isBeat(first) && first.move === 'round');
  p.begun(0);
  let b = p.next(0.25, four, g, 0, 0, () => true, [], { ended: true });
  assert.ok(isBeat(b) && b.move === 'round', 'the move goes on: leaving it now would be a second cut');
  b = p.next(5.75, four, g, 0, 0, () => true, [], { ended: true });
  assert.ok(isBeat(b) && b.move === 'round');
  b = p.next(6, four, g, 0, 0, () => true, [], { ended: true });
  assert.ok(isBeat(b) && b.why === 'closing' && b.move === 'pull-out', 'then the closing wide');
});

test('#6510: a Soul and a thing: the Soul, the thing (act or not), then the place the change lit or opened, once', () => {
  const p = new Programme(6), c: ProgrammeChoice = { ...choice('change:lamp', 'a'), tier: 2, story: { things: ['lamp'] } };
  const beats = film(p, c, null, 0, 60);
  assert.deepEqual(beats.map((b) => `${b.why}:${b.scale}:${b.move}`), ['soul:M:still', 'thing:W:pull-out', 'place:W:still'] /* (#6977: the thing wide) */);
  assert.ok(beats.every((b) => b.lead === 'a' && b.kind === 'soul'));
  // with an act: the close first, then the thing and the place
  const acting = (t: number): ProgrammeTalk => (t >= 4 ? { acting: new Map([['a', 4]]) } : {});
  assert.deepEqual(film(new Programme(6), c, null, 0, 60, -Infinity, acting).map((b) => b.why), ['soul', 'act', 'thing', 'place']);
  // a Soul alone (no thing) never gets the place beat
  assert.ok(!film(new Programme(6), choice('soul:a', 'a'), null, 0, 60).some((b) => b.why === 'place'));
});

test('#6510: a close held through a spoken line gives way to a Soul and a thing the director chose (tier 2)', () => {
  const p = new Programme(3), talk = story(['a', 'b']), g = group('g1', 10, ['a', 'b']);
  const speaking = (): ProgrammeTalk => ({ speaking: new Map([['a', 0]]) });
  // run the talk into its close on the speaker
  let b: ReturnType<Programme['next']> | null = null;
  for (let t = 0; t < 40; t += 0.25) { b = p.next(t, talk, { ...g, age: 10 + t }, -Infinity, 0, () => true, [], speaking()); if (isBeat(b) && b.why === 'close') break; }
  assert.ok(b && isBeat(b) && b.why === 'close' && b.lead === 'a', JSON.stringify(b));
  // a Soul and a thing, the director's next choice: filmed at once (any other choice waits for the line, #6509)
  const next = p.next(41, { ...choice('made:shrub', 'x'), tier: 2, story: { things: ['shrub'] } }, null, -Infinity, 0, () => true, [], speaking());
  assert.ok(isBeat(next) && next.lead === 'x', JSON.stringify(next));
});

test('#7010: the scene on screen chosen under another key goes on with its sequence, and its close is not begun anew', () => {
  // the director draws the same three Souls as a conversation, then as their activity, and back, every 6 s
  const g = group('group:1', 5, ['a', 'b', 'c']), keys = ['conversation:a', 'activity:x'];
  const run = (flap: boolean) => {
    const p = new Programme(3), beats: (Beat & { t: number })[] = [];
    let cutAt = -Infinity;
    for (let t = 0; t < 90; t += 0.25) {
      const key = flap ? keys[Math.floor(t / 6) % 2] : keys[0];
      const b = p.next(t, { key, focus: 'a', members: ['a', 'b', 'c'], tier: 1 }, { ...g, age: g.age + t }, cutAt, 0, () => true, [], {});
      assert.ok(isBeat(b));
      const last = beats.at(-1);
      if (!last || !same(last, b)) { beats.push({ ...b, t }); if (!last || last.lead !== b.lead || last.kind !== b.kind) cutAt = t; }
    }
    return beats;
  };
  const one = run(false), two = run(true);
  assert.deepEqual(two.map((b) => `${b.why}:${b.lead}@${b.t}`), one.map((b) => `${b.why}:${b.lead}@${b.t}`), 'the same beats at the same times, whatever key the Souls are chosen under');
  assert.equal(two.filter((b) => b.why.startsWith('establish')).length, 1, 'established once');
});

test('#7010: Souls together that stay on screen stay for a beat\'s length, not from close to angle and back each frame', () => {
  // three talk and each is filmed; they then stand as a new group (a new id) and one of them, just on screen, begins
  // a gesture: the close would bring that Soul back, so the programme stays on the Soul it films
  const p = new Programme(5), c = story(['a', 'b', 'c']);
  let g = group('group:1', 5, ['a', 'b', 'c']), cutAt = -Infinity;
  const beats: (Beat & { t: number })[] = [];
  for (let t = 0; t < 110; t += 0.25) {
    if (t === 60) g = group('group:2', 3, ['a', 'b', 'c']);
    const lead = beats.at(-1)?.lead, other = ['a', 'b', 'c'].find((id) => id !== lead)!;
    const b = p.next(t, c, { ...g, age: g.age + t }, cutAt, 0, () => true, [], t >= 60 ? { acting: new Map([[other, t]]) } : {});
    assert.ok(isBeat(b));
    const last = beats.at(-1);
    if (!last || !same(last, b)) { beats.push({ ...b, t }); if (!last || last.lead !== b.lead || last.kind !== b.kind) cutAt = t; }
  }
  const told = beats.map((b) => `${b.why}:${b.lead}:${b.scale}@${b.t}`).join();
  assert.ok(beats.some((b) => b.why === 'stay'), told);
  for (let i = 1; i < beats.length; i++) if (beats[i - 1].why === 'stay') assert.ok(beats[i].t - beats[i - 1].t >= 4, `a stay of ${beats[i].t - beats[i - 1].t} s: ${told}`);
});

test('#7010: a cutaway goes to an onlooker only when a member can be filmed after it, and the angle is never of the onlooker', () => {
  // a pair talk with a Soul standing by: both were just on screen, so no member could follow the onlooker
  const talk = (): ProgrammeTalk => ({ onlookers: ['z'] });
  const pair = film(new Programme(2), story(['a', 'b']), group('group:1', 5, ['a', 'b']), 0, 100, -Infinity, talk);
  assert.ok(!pair.some((b) => b.lead === 'z'), pair.map((b) => `${b.why}:${b.lead}`).join());
  // (before: cutaway to z, then the angle, the next cutaway and the next angle on z)
  const lone = new Programme(2), c = story(['a', 'b', 'c']), g = group('group:2', 5, ['a', 'b', 'c']);
  // three talk, and only `a` is drawn at first: `b` and `c` have not been on screen, so the onlooker may be cut to
  const there = (id: string, t: number) => id === 'a' || id === 'z' || id === 'group:2' || t >= 20;
  const three = film(lone, c, g, 0, 100, -Infinity, talk, there);
  const i = three.findIndex((b) => b.lead === 'z');
  if (i >= 0) { assert.equal(three[i].why, 'cutaway'); assert.notEqual(three[i + 1]?.lead, 'z', three.map((b) => `${b.why}:${b.lead}`).join()); }
  assert.ok(!three.some((b) => b.why === 'angle' && b.lead === 'z'), three.map((b) => `${b.why}:${b.lead}`).join());
});

test('#7010: a scene returned to with every member just on screen opens on its medium, not on one more wide', () => {
  const p = new Programme(2), g = group('group:1', 5, ['a', 'b']), c = choice('group:a', 'a', ['a', 'b']);
  assert.equal(film(p, c, g, 0, 20)[0].scale, 'W');
  film(p, choice('soul:a', 'a'), null, 20, 6); film(p, choice('soul:b', 'b'), null, 26, 6); film(p, choice('soul:x', 'x'), null, 32, 6);
  const back = film(p, c, g, 38, 2)[0];
  assert.ok(back.kind === 'scene' && back.why === 'establish-again' && back.scale === 'M' && !back.wide, `${back.kind} ${back.why} ${back.scale}`);
});

test('#7010: a Soul already acting when it is chosen has its close after the medium has settled, once', () => {
  // (on main the close waited for a gesture begun during the beat: a Soul chosen while it danced was a medium throughout)
  const acting = (): ProgrammeTalk => ({ acting: new Map([['a', -30]]) });
  const beats = film(new Programme(6), choice('soul:a', 'a'), null, 0, 60, -Infinity, acting);
  assert.deepEqual(beats.map((b) => `${b.why}:${b.scale}`), ['soul:M', 'act:C', 'thing:W'], beats.map((b) => `${b.why}@${b.t}`).join());
  assert.ok(Math.abs(beats[1].t - PROGRAMME.settle) <= 0.25, `the close once the medium has settled: ${beats[1].t}`);
  // a Soul that does nothing has none
  assert.deepEqual(film(new Programme(6), choice('soul:a', 'a'), null, 0, 60).map((b) => b.why), ['soul']);
});

test('#7010: the whole rule does not cut into a beat just begun: it waits for the beat\'s end', () => {
  // (on main a close begun by a move, no cut, was left for the group a third of a second later)
  const p = new Programme(3), pair = group('group:1', 5, ['a', 'b']), crowd = group('group:9', 50, ['x', 'y', 'z']), c = story(['a', 'b']);
  const beats: (Beat & { t: number })[] = [];
  // the planner cuts once, at the start: every later beat begins by a move, so the shot on screen is old all along
  for (let t = 0; t < 60; t += 0.25) {
    const b = p.next(t, c, { ...pair, age: pair.age + t }, 0, 0, () => true, [{ ...crowd, age: crowd.age + t }], {});
    if (!isBeat(b)) break;
    const last = beats.at(-1);
    if (!last || !same(last, b)) beats.push({ ...b, t });
  }
  const i = beats.findIndex((b) => b.why === 'whole');
  assert.ok(i > 0, beats.map((b) => `${b.why}@${b.t}`).join());
  const before = beats[i - 1], ran = beats[i].t - before.t, step = PROGRAMME.sequence.find((s) => s.why === before.why)!;
  assert.ok(ran >= Math.min(step.len[0], PROGRAMME.shot) - 0.25, `the ${before.why} before it ran ${ran} s`);
  for (let k = 1; k < beats.length; k++) assert.ok(beats[k].t - beats[k - 1].t >= 3.75, `no beat under 4 s: ${beats[k - 1].why} ran ${beats[k].t - beats[k - 1].t}`);
});

test('#7010: never a third medium in a row where the rule has another scale: a scene returned to, one that stays, a Soul acting', () => {
  const two: ProgrammeTalk = { prior: [{ scale: 'M' }, { scale: 'M' }] }, one: ProgrammeTalk = { prior: [{ scale: 'C' }, { scale: 'M' }] };
  // a scene returned to with every member just on screen: its medium (7012), but its wide after two mediums
  const back = (talk: ProgrammeTalk) => {
    const p = new Programme(2), g = group('group:1', 5, ['a', 'b']), c = { ...choice('group:a', 'a', ['a', 'b']), tier: 1 };
    const first = film(p, c, g, 0, 40);
    assert.ok(first.some((b) => b.lead === 'a') && first.some((b) => b.lead === 'b'), 'both members have been filmed');
    film(p, choice('soul:x', 'x'), null, 40, 10);
    return film(p, c, g, 50, 1, -Infinity, () => talk)[0];
  };
  assert.equal(`${back(one).why}:${back(one).scale}`, 'establish-again:M');
  assert.equal(`${back(two).why}:${back(two).scale}`, 'establish-again:W');
  // a Soul acting when it is chosen: its medium first, but its close at once after two mediums; one doing nothing, its medium
  const soul = (talk: ProgrammeTalk) => film(new Programme(6), choice('soul:a', 'a'), null, 0, 1, -Infinity, () => talk)[0];
  assert.equal(soul({ ...one, acting: new Map([['a', -30]]) }).scale, 'M');
  assert.equal(`${soul({ ...two, acting: new Map([['a', -30]]) }).why}:${soul({ ...two, acting: new Map([['a', -30]]) }).scale}`, 'act:C');
  assert.equal(soul(two).scale, 'M');
});

test('#7010: the closing wide runs its length when its Souls are chosen under another key for a moment', () => {
  // (on main the other key opened the scene anew for a frame, and the closing began again)
  const p = new Programme(4), g = group('group:1', 5, ['a', 'b']), c = story(['a', 'b']), other = { ...choice('pair:a', 'a', ['a', 'b']), tier: 1 };
  const seen: string[] = [];
  for (let t = 0; t < 9.5; t += 0.25) {
    const flick = t === 6;
    const b = p.next(t, flick ? other : c, { ...g, age: g.age + t }, 0, 0, () => true, [], flick ? {} : { ended: t >= 4 });
    if (!isBeat(b)) break;
    if (t >= 4 && seen.at(-1) !== b.why) seen.push(b.why);
  }
  assert.deepEqual(seen, ['closing'], seen.join());
});

test('#7739: a long conversation does not film the same Soul (or the scene) at the same scale twice within the repeat bound: the sequence varies or holds', () => {
  // two Souls talk for five minutes, a line each in turn
  const talk = (t: number): ProgrammeTalk => ({ speaking: new Map([[Math.floor(t / 7) % 2 ? 'b' : 'a', Math.floor(t / 7) * 7]]) });
  for (const seed of [1, 2, 3]) {
    const beats = film(new Programme(seed), story(['a', 'b']), group('group:1', 5, ['a', 'b']), 0, 300, -Infinity, talk);
    const told = beats.map((b) => `${b.why}:${b.lead}:${b.scale}@${b.t}`).join(' ');
    beats.forEach((b, i) => {
      const before = beats.slice(0, i).reverse().find((x) => x.lead === b.lead && x.scale === b.scale && x.lead !== beats[i - 1]?.lead);
      assert.ok(!before || b.t - before.t >= PROGRAMME.repeat, `seed ${seed}: ${b.why}:${b.lead}:${b.scale}@${b.t} again after ${before ? b.t - before.t : 0} s: ${told}`);
    });
    assert.ok(beats.length >= 6, `seed ${seed}: the conversation is still covered: ${told}`);
  }
});
