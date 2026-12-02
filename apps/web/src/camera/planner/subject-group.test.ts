import { test } from 'node:test';
import assert from 'node:assert/strict';
import { GroupFinder, type Group, type GroupActivity } from './subject-group.ts';
import type { MemberIn, Vec3 } from './subject.ts';

const HZ = 30, DT = 1 / HZ;
/** A Soul: where it is at time t, and the way it faces then (null: unknown). */
type Body = { id: string; at: (t: number) => Vec3; facing?: (t: number) => number | null };
/** What the page gives each frame: positions, facings and a second of future in tenths. */
const bodiesAt = (cast: readonly Body[], t: number): MemberIn[] => cast.map((b) => {
  const future: number[] = [];
  for (let i = 1; i <= 10; i++) future.push(i / 10, ...b.at(t + i / 10));
  return { id: b.id, p: b.at(t), future, facing: b.facing?.(t) ?? null };
});
/** Runs the finder from t0 to t1 at 30 Hz; `each` sees every frame's groups. */
function run(f: GroupFinder, cast: readonly Body[], t0: number, t1: number, each: (t: number, g: Group[]) => void, acts: (t: number) => GroupActivity[] = () => []) {
  for (let t = t0; t <= t1 + 1e-9; t += DT) each(t, f.update(t, DT, { bodies: bodiesAt(cast, t), activities: acts(t) }));
}
const angle = (a: number, b: number) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)));
/** A small steady wobble, the same every run. */
const jitter = (t: number, k: number) => 0.03 * Math.sin(t * 7.3 + k * 2.1);

/** Six in single file walking east at 1.2 m/s, 1.2 m apart, stopping at `stop`; the k-th may stop early. */
function line(stop = Infinity, early: Record<number, number> = {}): Body[] {
  return Array.from({ length: 6 }, (_, k) => {
    const end = early[k] ?? stop;
    return { id: 'w' + k, at: (t: number): Vec3 => [1.2 * Math.min(t, end) - 1.2 * k, 0, 0], facing: (t: number) => (t < end ? 0 : t < end + 0.5 ? 0 : -Math.PI / 2) };
  });
}

test('a line of six walking is one group: stable name, centre without lag, front the way it walks, then its shared facing', () => {
  const f = new GroupFinder(), six = line(8);
  const passer: Body = { id: 'p', at: (t) => [12 - 1.2 * t, 0, 0.8], facing: () => Math.PI };
  let id: string | null = null;
  run(f, [...six, passer], 0, 11, (t, groups) => {
    if (t < 2) return;
    assert.equal(groups.length, 1, `t=${t.toFixed(2)}: one group`);
    const g = groups[0];
    id ??= g.id;
    assert.equal(g.id, id, 'the name holds');
    assert.equal(g.source, 'near');
    assert.deepEqual(g.members.map((m) => m.id), ['w0', 'w1', 'w2', 'w3', 'w4', 'w5'], 'the passer walking the other way is not in it');
    if (t > 3 && t < 7) {
      const truth = 1.2 * t - 3; // mean of the six now
      assert.ok(Math.abs(g.subject.centre[0] - truth) < 0.05, `no lag: ${g.subject.centre[0].toFixed(3)} vs ${truth.toFixed(3)}`);
      assert.ok(g.subject.moving && angle(g.subject.front, 0) < 0.05, 'front: the direction of travel');
      assert.ok(g.subject.radius > 3, 'size holds the whole line');
    }
    if (t > 10) assert.ok(!g.subject.moving && angle(g.subject.front, -Math.PI / 2) < 0.05, 'standing, all facing north: front north');
  });
});

test('a carry crew: one group walking, and the same group once the carry is published, with its roles', () => {
  const f = new GroupFinder();
  const crew: Body[] = [
    { id: 'front', at: (t) => [t + 0.75, 0, 3], facing: () => 0 },
    { id: 'back', at: (t) => [t - 0.75, 0, 3], facing: () => 0 },
  ];
  const carry: GroupActivity = { id: 'act:carry1', name: 'carry', started: true, members: [{ body: 'front', role: 'front' }, { body: 'back', role: 'back' }] };
  let id: string | null = null;
  run(f, crew, 0, 6, (t, groups) => {
    if (t < 2) return;
    assert.equal(groups.length, 1);
    const g = groups[0];
    id ??= g.id;
    assert.equal(g.id, id, 'the name survives the carry being published');
    assert.ok(g.subject.moving && angle(g.subject.front, 0) < 0.05);
    if (t >= 3) {
      assert.equal(g.source, 'activity');
      assert.equal(g.name, 'carry');
      assert.deepEqual(g.activities, ['act:carry1']);
      assert.deepEqual(g.members, [{ id: 'back', role: 'back' }, { id: 'front', role: 'front' }]);
    } else assert.equal(g.source, 'near');
  }, (t) => (t >= 3 ? [carry] : []));
});

test('a circle with one place empty: front is the open side, and holds', () => {
  const f = new GroupFinder();
  const ring: Body[] = [0, 1, 2, 3, 4].map((k) => {
    const b = (k * Math.PI) / 3;
    return { id: 'c' + k, at: (t: number): Vec3 => [10 + 1.5 * Math.cos(b) + jitter(t, k), 0, 5 + 1.5 * Math.sin(b) + jitter(t, k + 9)], facing: (t: number) => b + Math.PI + jitter(t, k) };
  });
  const open = -Math.PI / 3; // the sixth place, at 300 degrees
  run(f, ring, 0, 6, (t, groups) => {
    if (t < 2) return;
    assert.equal(groups.length, 1);
    const s = groups[0].subject;
    assert.equal(groups[0].members.length, 5);
    assert.ok(!s.moving);
    assert.ok(Math.hypot(s.centre[0] - 10, s.centre[2] - 5) < 0.45, 'centre in the ring');
    assert.ok(angle(s.front, open) < 0.15, `front ${s.front.toFixed(2)} toward the open place`);
  });
});

test('a game of chess: the published activity is the group, front square to the players, never flipping; the onlooker is not in it', () => {
  const f = new GroupFinder();
  const cast: Body[] = [
    { id: 'white', at: (t) => [jitter(t, 1), 0, jitter(t, 2)], facing: (t) => jitter(t, 3) },
    { id: 'black', at: (t) => [1 + jitter(t, 4), 0, jitter(t, 5)], facing: (t) => Math.PI + jitter(t, 6) },
    { id: 'onlooker', at: () => [0.5, 0, 1.6], facing: () => -Math.PI / 2 },
  ];
  const chess: GroupActivity = { id: 'act:chess', name: 'chess', started: true, members: [{ body: 'white', role: 'white' }, { body: 'black', role: 'black' }] };
  let front: number | null = null;
  run(f, cast, 0, 8, (t, groups) => {
    if (t < 0.5) return;
    assert.equal(groups.length, 1, 'only the game');
    const g = groups[0];
    assert.equal(g.source, 'activity');
    assert.deepEqual(g.members.map((m) => m.id), ['black', 'white']);
    assert.ok(Math.abs(Math.cos(g.subject.front)) < 0.15, 'front square to the line between them');
    front ??= g.subject.front;
    assert.ok(angle(g.subject.front, front) < 0.3, 'the side is kept');
    assert.equal(f.of('onlooker'), null);
    assert.equal(f.of('white')?.id, g.id);
  }, () => [chess]);
  // a proposed game is not a group yet
  const g2 = new GroupFinder().update(0, DT, { bodies: bodiesAt(cast.slice(0, 2), 0), activities: [{ ...chess, started: false }] });
  assert.equal(g2.length, 0);
});

test('a member stepping away and another joining: the name holds and the centre does not step', () => {
  const f = new GroupFinder(), six = line(Infinity, { 5: 4 });
  const joiner: Body = { id: 'j', at: (t) => [9 + 1.2 * Math.max(0, t - 9), 0, 1], facing: () => 0 };
  let id: string | null = null, last: Vec3 | null = null, worst = 0;
  run(f, [...six, joiner], 0, 13, (t, groups) => {
    if (t < 2) return;
    const g = groups.find((x) => x.members.some((m) => m.id === 'w0'))!;
    assert.ok(g, 'the walkers are a group');
    id ??= g.id;
    assert.equal(g.id, id, `t=${t.toFixed(2)}: the name holds`);
    const ids = g.members.map((m) => m.id);
    if (t > 6 && t < 9) assert.deepEqual(ids, ['w0', 'w1', 'w2', 'w3', 'w4'], 'the one who stopped has left');
    if (t > 12) assert.deepEqual(ids, ['j', 'w0', 'w1', 'w2', 'w3', 'w4'], 'the one walking alongside has joined');
    if (last) worst = Math.max(worst, Math.hypot(g.subject.centre[0] - last[0], g.subject.centre[2] - last[2]));
    last = g.subject.centre;
  });
  assert.equal(f.of('w5'), null);
  assert.ok(worst < 0.1, `largest centre move in a frame ${worst.toFixed(3)} m (walking alone is 0.04)`);
});

test('gathered and still: four seated 4.6 m apart are one group after 4 s; two who pause near each other are not', () => {
  // four benches round a fire, the Souls on them 4.6 m from their neighbours, facing the fire
  const benches: Body[] = [[2.3, 2.3], [-2.3, 2.3], [-2.3, -2.3], [2.3, -2.3]].map(([x, z], k) => ({ id: 's' + k, at: (t: number): Vec3 => [x + jitter(t, k), 0, z + jitter(t, k + 4)], facing: () => Math.atan2(-z, -x) }));
  const f = new GroupFinder();
  run(f, benches, 0, 8, (t, groups) => {
    if (t < 3.8) assert.equal(groups.length, 0, `t=${t.toFixed(2)}: not yet`);
    if (t > 4.2) { assert.equal(groups.length, 1, `t=${t.toFixed(2)}: one group`); assert.equal(groups[0].members.length, 4); assert.equal(groups[0].source, 'near'); }
  });
  // two walkers who stop 4 m apart for two seconds, then walk on
  const pause = (z: number, k: number): Body => ({ id: 'p' + k, at: (t) => [1.2 * (t < 3 ? t : t < 5 ? 3 : t - 2), 0, z], facing: () => 0 });
  const g = new GroupFinder();
  run(g, [pause(0, 0), pause(4, 1)], 0, 9, (t, groups) => assert.equal(groups.length, 0, `t=${t.toFixed(2)}`));
});

test('a group\'s line: the long axis of four on a court, none for a circle, steady while the players move', () => {
  // four players, two at each end of a court along x, each moving 2 m to and fro
  const court: Body[] = [[-10, -2], [-10, 2], [10, -2], [10, 2]].map(([x, z], k) => ({ id: 'q' + k, at: (t: number): Vec3 => [x + Math.sin(t * 1.3 + k), 0, z + Math.sin(t * 0.9 + 2 * k)], facing: () => (x < 0 ? 0 : Math.PI) }));
  const game: GroupActivity = { id: 'act:game', name: null, started: true, members: court.map((b) => ({ body: b.id })) };
  // (the court is wider than ACT_REACH from its median: within it here)
  const f = new GroupFinder();
  run(f, court.map((b) => ({ ...b, at: (t: number): Vec3 => { const p = b.at(t); return [p[0] * 0.45, 0, p[2]]; } })), 0, 20, (t, groups) => {
    if (t < 0.5) return;
    assert.equal(groups.length, 1);
    const g = groups[0];
    assert.ok(g.line !== null, `t=${t.toFixed(2)}: a line`);
    assert.ok(Math.abs(Math.sin(g.line!)) < 0.2, `t=${t.toFixed(2)}: along x, ${g.line}`);
    assert.equal(g.scene.line, g.line); assert.equal(g.scene.id, g.id);
    assert.deepEqual(g.input.things?.map((th) => th.id), [g.id + ':ring']);
    assert.ok(g.subject.shell > 4, 'the shell reaches the players');
  }, () => [game]);
  // a circle of five: none
  const ring: Body[] = [0, 1, 2, 3, 4].map((k) => { const b = (k * 2 * Math.PI) / 5; return { id: 'c' + k, at: (t: number): Vec3 => [1.5 * Math.cos(b) + jitter(t, k), 0, 1.5 * Math.sin(b) + jitter(t, k + 9)], facing: () => b + Math.PI }; });
  run(new GroupFinder(), ring, 0, 6, (t, groups) => { if (t > 2) assert.equal(groups[0].line, null); });
  // two people always have one
  const two: Body[] = [{ id: 'a', at: () => [0, 0, 0], facing: () => 0 }, { id: 'b', at: () => [0, 0, 1.4], facing: () => Math.PI }];
  run(new GroupFinder(), two, 0, 3, (t, groups) => { if (t > 2) assert.ok(groups[0].line !== null && Math.abs(Math.cos(groups[0].line!)) < 1e-6); });
});
