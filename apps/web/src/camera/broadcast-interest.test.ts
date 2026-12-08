import assert from 'node:assert/strict';
import { test } from 'node:test';
import { stories, freshness, live, ACT_REACH, CROWD_RISE, FRESH_DEVELOP, type Story, type StoriesIn } from './broadcast-interest.ts';
import { ACT_REACH as FINDER_REACH } from './planner/subject-group.ts';

const at = (id: string, x: number, z: number) => ({ id, p: [x, 0, z] });
const quiet = new Map<string, { at: number }>();
const run = (inputs: ((t: number) => Omit<StoriesIn, 'before' | 'now'>), from: number, to: number, step = .25) => {
  let before: Story[] | null = null; const out: { t: number; s: Story[] }[] = [];
  for (let t = from; t <= to + 1e-9; t += step) { before = stories({ ...inputs(t), now: t, before }); out.push({ t, s: before }); }
  return out;
};

test('#6506 a started activity with two or more members drawn is a tier-1 story worth 9 + 0.3 a member, at most 11', () => {
  const bodies = [at('a', 0, 0), at('b', 1, 0), at('c', 2, 0)];
  const [s] = stories({ activities: [{ id: 'n:1', started: true, members: [{ body: 'a' }, { body: 'b' }, { body: 'c' }, { body: 'gone' }] }], bodies, speaking: quiet, now: 5, before: null });
  assert.equal(s.key, 'activity:n:1'); assert.equal(s.tier, 1); assert.equal(s.kind, 'activity');
  assert.deepEqual(s.members, ['a', 'b', 'c'], 'a member with no body is not counted');
  assert.ok(Math.abs(s.base - 9.9) < 1e-9); assert.deepEqual(s.place, [1, 0]); assert.equal(s.born, 5);
  const many = Array.from({ length: 12 }, (_, i) => at('m' + i, i, 0));
  assert.equal(stories({ activities: [{ id: 'n:2', started: true, members: many.map(b => ({ body: b.id })) }], bodies: many, speaking: quiet, now: 0, before: null })[0].base, 11);
  assert.deepEqual(stories({ activities: [{ id: 'n:3', started: false, members: [{ body: 'a' }, { body: 'b' }] }], bodies, speaking: quiet, now: 0, before: null }), [], 'only proposed: no story');
  assert.deepEqual(stories({ activities: [{ id: 'n:4', started: true, members: [{ body: 'a' }] }], bodies, speaking: quiet, now: 0, before: null }), [], 'one member drawn: no story');
});

test('#6506 a member joining or leaving, or speech after 20 s of quiet, develops a story: fresh again for 6 s', () => {
  const members = (t: number) => t < 30 ? ['a', 'b'] : ['a', 'b', 'c'];
  const speaking = (t: number) => new Map(t >= 60 ? [['a', { at: 60 }]] : t >= 12 ? [['b', { at: 12 }]] : []);
  const takes = run(t => ({ activities: [{ id: 'g', started: true, members: members(t).map(body => ({ body })) }], bodies: [at('a', 0, 0), at('b', 1, 0), at('c', 2, 0)], speaking: speaking(t) }), 0, 80);
  const s = (t: number) => takes.find(x => Math.abs(x.t - t) < 1e-9)!.s[0];
  assert.equal(freshness(s(0), 0), 4, 'fresh at birth');
  assert.ok(Math.abs(freshness(s(5), 5) - 2) < 1e-9, 'falling in a line over 10 s');
  assert.equal(freshness(s(12), 12), 0);
  assert.equal(s(30).developed, 30, 'a member joined');
  assert.ok(freshness(s(30), 33) > 0 && freshness(s(30), 30 + FRESH_DEVELOP) === 0, 'fresh for 6 s');
  assert.equal(s(12).developed, -Infinity, 'speech 12 s after its birth is no development');
  assert.equal(s(40).developed, 30, 'once: it stays fresh from the join only');
  assert.equal(s(60).developed, 60, 'speech after 48 s of quiet is');
  assert.equal(s(70).developed, 60);
});

test('#6506 a crowd forming: three Souls in no activity within 6 m whose number rose; a story for 20 s after it last rose', () => {
  const bodies = (t: number) => [at('a', 0, 0), at('b', 3, 0), at('c', t >= 10 ? 2 : 40, 2), at('d', 1, t >= 50 ? 1 : 80), at('busy', 1, 1)];
  const takes = run(t => ({ activities: [{ id: 'x', started: true, members: [{ body: 'busy' }, { body: 'far' }] }], bodies: bodies(t), speaking: quiet }), 0, 90);
  const s = (t: number) => takes.find(x => Math.abs(x.t - t) < 1e-9)!.s.filter(x => x.kind === 'crowd');
  assert.deepEqual(s(5), [], 'two Souls are no crowd');
  const formed = s(10)[0];
  assert.equal(formed.key, 'crowd:a,b,c'); assert.equal(formed.base, 8); assert.equal(formed.rose, 10);
  assert.ok(!formed.members.includes('busy'), 'a Soul in a published activity is in no crowd');
  assert.ok(live(s(25)[0], 25)); assert.ok(!live(s(10 + CROWD_RISE)[0], 10 + CROWD_RISE), 'not forming any more');
  const grown = s(50)[0];
  assert.equal(grown.key, 'crowd:a,b,c', 'the crowd keeps its name as it grows');
  assert.deepEqual(grown.members, ['a', 'b', 'c', 'd']); assert.equal(grown.rose, 50); assert.equal(grown.developed, 50);
  assert.ok(live(grown, 60));
  const first = stories({ activities: [], bodies: [at('a', 0, 0), at('b', 1, 0), at('c', 2, 0)], speaking: quiet, now: 0, before: null });
  assert.equal(first.length, 1); assert.ok(!live(first[0], 0), 'a crowd already there at the first look is not forming');
});

test('#6506 an activity\'s story is its members within the group finder\'s reach of their median: one who walks off leaves it', () => {
  assert.equal(ACT_REACH, FINDER_REACH);
  const bodies = (x: number) => [at('a', 0, 0), at('b', 1, 0), at('c', x, 0)];
  const act = [{ id: 'talk', started: true, members: [{ body: 'a' }, { body: 'b' }, { body: 'c' }] }];
  const s0 = stories({ activities: act, bodies: bodies(2), speaking: quiet, now: 0, before: null });
  assert.deepEqual(s0[0].members, ['a', 'b', 'c']);
  const s1 = stories({ activities: act, bodies: bodies(40), speaking: quiet, now: 5, before: s0 });
  assert.deepEqual(s1[0].members, ['a', 'b'], 'the jogger is out of it'); assert.equal(s1[0].developed, 5, 'and that is a development');
  const apart = stories({ activities: [{ id: 'far', started: true, members: [{ body: 'a' }, { body: 'c' }] }], bodies: [at('a', 0, 0), at('c', 40, 0)], speaking: quiet, now: 0, before: null });
  assert.deepEqual(apart, [], 'two members 40 m apart are no story');
});

test('#6506 the Souls of an activity that has just ended are no crowd forming', () => {
  const bodies = [at('a', 0, 0), at('b', 1, 0), at('c', 2, 0)];
  const s0 = stories({ activities: [{ id: 'circle', started: true, members: bodies.map(b => ({ body: b.id })) }], bodies, speaking: quiet, now: 0, before: null });
  const s1 = stories({ activities: [], bodies, speaking: quiet, now: 1, before: s0 });
  assert.equal(s1.length, 1); assert.equal(s1[0].kind, 'crowd'); assert.ok(!live(s1[0], 1), 'they were together already');
});
