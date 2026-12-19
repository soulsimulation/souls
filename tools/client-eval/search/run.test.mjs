// The search runner's scoring (K06, #6056), as the README here defines it. The runner itself needs a built engine
// and a served world; this checks only what it counts.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { failure, judge, measures, mismatched, reboundByName, report, scaleOf, SET, waits } from './run.mjs';

const world = { regions: ['w-9'] };
const one = { id: 'x1', world: 'eden', q: 'the bench', class: 'exact', scale: 'thing', expect: 'one', accept: [{ id: 'w-1', name: 'bench' }, { id: 'w-2', name: 'bench 2' }], set: 'tune' };
const several = { ...one, id: 'x2', expect: 'several', want: 2 };
const none = { ...one, id: 'x3', expect: 'none', accept: [] };
const rows = new Map([['w-3', { id: 'w-3', kind: 'eden:hall' }], ['w-4', { id: 'w-4', kind: 'eden:bench' }], ['w-9', { id: 'w-9', kind: 'eden:zone' }], ['w-0', { id: 'w-0', kind: 'souls:world', root: true }]]);
const rowOf = (id) => rows.get(id);

test('a row\'s scale: its own field, then region (listed or root), then its kind without the namespace, then thing', () => {
  assert.equal(scaleOf({ id: 'w-3', kind: 'eden:hall', scale: 'place' }, world), 'place');
  assert.equal(scaleOf(rows.get('w-9'), world), 'region');
  assert.equal(scaleOf(rows.get('w-0'), world), 'region');
  assert.equal(scaleOf(rows.get('w-3'), world), 'building');
  assert.equal(scaleOf({ id: 'w-5', kind: 'eden:door@2' }, world), 'part');
  assert.equal(scaleOf(rows.get('w-4'), world), 'thing');
});

test('one: right at 1, in 3, a wrong scale only when the first answer is wrong and of another scale, false none', () => {
  assert.deepEqual(judge(one, ['w-1', 'w-3'], world, rowOf), { top1: true, top3: true, wrongScale: false, falseNone: false });
  assert.deepEqual(judge(one, ['w-3', 'w-4', 'w-2'], world, rowOf), { top1: false, top3: true, wrongScale: true, falseNone: false });
  assert.deepEqual(judge(one, ['w-4', 'w-3', 'w-0', 'w-1'], world, rowOf), { top1: false, top3: false, wrongScale: false, falseNone: false });
  assert.deepEqual(judge(one, [], world, rowOf), { top1: false, top3: false, wrongScale: false, falseNone: true });
});

test('several: the first answer accepted at 1; `want` different accepted answers in the first three', () => {
  assert.equal(judge(several, ['w-1', 'w-3', 'w-1'], world, rowOf).top3, false);
  assert.deepEqual(judge(several, ['w-3', 'w-1', 'w-2'], world, rowOf), { top1: false, top3: true, wrongScale: true, falseNone: false });
});

test('none: right when nothing comes back, a false hit otherwise; labels that do not exist yet match nothing', () => {
  assert.deepEqual(judge(none, [], world, rowOf), { top1: true, top3: true, falseHit: false });
  assert.deepEqual(judge(none, ['w-4'], world, rowOf), { top1: false, top3: false, falseHit: true });
  assert.equal(judge({ ...one, accept: [{ label: { type: 'place', name: 'cinema' } }] }, ['w-1'], world, rowOf).top1, false);
});

test('measures: shares over their own denominators, with counts; times by median and 95th percentile', () => {
  const r = (q, outcome, ms) => ({ q, outcome, ms });
  const m = measures([
    r(one, judge(one, ['w-1'], world, rowOf), 1), r(one, judge(one, ['w-3'], world, rowOf), 2),
    r(one, judge(one, [], world, rowOf), 3), r(none, judge(none, ['w-4'], world, rowOf), 10),
  ]);
  assert.deepEqual([m.top1, m.top3, m.wrongScale, m.falseNone, m.falseHit], [
    { n: 1, of: 4, share: 25 }, { n: 1, of: 4, share: 25 }, { n: 1, of: 3, share: 33.3 }, { n: 1, of: 3, share: 33.3 }, { n: 1, of: 1, share: 100 }]);
  assert.deepEqual(m.ms, { median: 2.5, p95: 10 });
});

test('report: sets apart, waiting queries out of the measures and counted beside them', () => {
  const waiting = { ...one, id: 'x4', set: 'held', needs: { tasks: ['K19'], labels: [] } };
  const rep = report([{ q: one, outcome: { top1: true, top3: true }, ms: 1 }, { q: { ...one, set: 'held' }, outcome: { top1: false, top3: false }, ms: 1 }, { q: waiting, outcome: { top1: true }, ms: 1 }]);
  assert.equal(rep.tune.queries, 1); assert.equal(rep.held.queries, 1);
  assert.deepEqual(rep.held.waiting, { queries: 1, passing: 1 });
  assert.deepEqual(rep.tune.world.eden.top1, { n: 1, of: 1, share: 100 });
  // A query waits only for tasks its world's labels script does not give (K19): the Mars labels give K14 to K19 but K17.
  const mars = SET.worlds.mars;
  assert.equal(waits({ needs: { tasks: ['K14', 'K19'] } }, mars), false);
  assert.equal(waits({ needs: { tasks: ['K14', 'K17', 'K19'] } }, mars), true);
  assert.equal(waits({ needs: { tasks: ['K19'] } }, SET.worlds.eden), true);
  assert.equal(waits(one, mars), false);
  const counted = report([{ q: waiting, waiting: false, outcome: { top1: true, top3: true }, ms: 1 }]);
  assert.equal(counted.held.queries, 1); assert.equal(counted.held.waiting.queries, 0);
});

test('a failure says what was asked, what came back and what was expected', () => {
  const text = failure({ q: one, found: [{ name: 'great hall', kind: 'eden:hall', scale: 'building' }] });
  assert.match(text, /asked "the bench"/); assert.match(text, /got +great hall \[eden:hall, building\]/); assert.match(text, /expected bench \| bench 2/);
  assert.match(failure({ q: none, found: [] }), /expected nothing/);
});

test('the set as committed: every query scorable, and a renamed row refuses the world', () => {
  for (const q of SET.queries) {
    assert.ok(SET.worlds[q.world] && ['tune', 'held'].includes(q.set) && ['one', 'several', 'none'].includes(q.expect), q.id);
    assert.ok(q.expect === 'none' ? q.accept.length === 0 : q.accept.length > 0, q.id);
  }
  assert.deepEqual(mismatched([one], new Map([['w-1', { name: 'bench' }], ['w-2', { name: 'sofa' }]])), ['x1: w-2 is sofa, the set says bench 2']);
});

test('reboundByName: the same things under new ids; a name gone, or on more rows than the set accepts, leaves its query out', () => {
  const q = (id, ...names) => ({ id, accept: names.map((name, i) => ({ id: `old-${i}`, name })) });
  const rows = new Map([['n-1', { name: 'bench' }], ['n-2', { name: 'bed' }], ['n-3', { name: 'bed' }]]);
  const r = reboundByName([q('a', 'bench'), q('b', 'bed', 'bed'), q('c', 'bed'), q('d', 'sofa'), { id: 'e', accept: [] }], rows);
  assert.deepEqual(r.queries.map((x) => [x.id, x.accept.map((a) => a.id)]), [['a', ['n-1']], ['b', ['n-2', 'n-3']], ['e', []]]);
  assert.deepEqual(r.left, ['c: 2 rows are named bed, the set accepts 1', 'd: 0 rows are named sofa, the set accepts 1']);
  assert.deepEqual(mismatched(r.queries, rows), []);
});
