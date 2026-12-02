import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inView, Programme, PROGRAMME, type Beat, type ProgrammeChoice, type ProgrammeGroup } from './broadcast-programme.ts';

const choice = (key: string, focus: string, members: string[] = [focus]): ProgrammeChoice => ({ key, focus, members });
const group = (id: string, age: number, members: string[], cast = members): ProgrammeGroup => ({ id, age, members, cast });
const isBeat = (b: ReturnType<Programme['next']>): b is Beat => 'kind' in b;

/** Run a programme on one choice and group for `seconds` at 4 frames a second; the planner cuts at every new beat. */
function film(p: Programme, c: ProgrammeChoice, g: ProgrammeGroup | null, from: number, seconds: number, lastCut = -Infinity) {
  const beats: (Beat & { t: number })[] = [];
  let cutAt = lastCut;
  for (let t = from; t < from + seconds; t += 0.25) {
    const b = p.next(t, c, g ? { ...g, age: g.age + (t - from) } : null, cutAt, 0);
    assert.ok(isBeat(b));
    const last = beats.at(-1);
    if (!last || last.lead !== b.lead || last.kind !== b.kind || last.wide !== b.wide) { beats.push({ ...b, t }); cutAt = t; }
  }
  return beats;
}

test('a scene is covered in beats: the wide, a member closer, the scene again', () => {
  const p = new Programme(1), c = choice('group:a', 'a', ['a', 'b', 'c']), g = group('group:1', 5, ['a', 'b', 'c'], ['b', 'a', 'c']);
  const beats = film(p, c, g, 0, 40);
  assert.deepEqual(beats.slice(0, 3).map((b) => [b.kind, b.wide]), [['scene', true], ['member', false], ['scene', false]]);
  assert.equal(beats[0].lead, 'group:1');
  assert.equal(beats[1].lead, 'a', 'the choice\'s focus, being in the group, is the first member');
  assert.equal(beats[1].scene, 'group:1', 'the member keeps its scene');
  const [lo, hi] = PROGRAMME.scene, [mlo, mhi] = PROGRAMME.member;
  assert.ok(beats[1].t >= lo && beats[1].t <= hi + 0.25, `scene beat ${beats[1].t}`);
  assert.ok(beats[2].t - beats[1].t >= mlo && beats[2].t - beats[1].t <= mhi + 0.25, `member beat ${beats[2].t - beats[1].t}`);
  // further member beats go through the cast
  const members = beats.filter((b) => b.kind === 'member').map((b) => b.lead);
  assert.ok(members.length >= 2 && new Set(members).size >= 2, members.join());
  // a hug (a pair) gets the scene beat only
  const hug = film(new Programme(1), choice('pair:hug:a:b', 'a', ['a', 'b']), group('group:2', 5, ['a', 'b']), 0, 30);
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
  // its member gone: the scene again at once
  const member = b.lead;
  b = q.next(23, c, g, 22, 0, (id) => id !== member);
  assert.ok(isBeat(b) && b.kind === 'scene');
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

test('stuck for 5 s rejects the choice', () => {
  const p = new Programme(6);
  assert.ok(isBeat(p.next(0, choice('soul:a', 'a'), null, 0, 4.9)));
  assert.deepEqual(p.next(1, choice('soul:a', 'a'), null, 0, 5), { why: 'stuck' });
});
