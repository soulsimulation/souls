// #5628: a pitch fence's gate (make.args.gate; core/tennis-court@2). With none, the fence is as it was.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { GENERATORS, fenceRuns } from './index.ts';

// Eden 2026's sports-tennis-1: 12 m across x, 18 m along z (its long axis).
const court: [number, number][] = [[93.5, 94.5], [105.5, 94.5], [105.5, 112.5], [93.5, 112.5]];
const fences = (args: Record<string, unknown>) =>
  GENERATORS['pitch/1'].physics({ params: { sport: 'tennis', fence: true }, args, seed: 0, shape: { area: court } }).colliders.filter((c) => c.tag === 'fence');

test('no gate: one fence run per side, in the order the sides were always fenced', () => {
  assert.equal(fences({}).length, 4);
  assert.deepEqual(fenceRuns(court), court.map((_, i) => [court[(i + court.length - 1) % court.length], court[i]]));
  assert.deepEqual(fenceRuns(court, 0), fenceRuns(court));
});

test('a 1.2 m gate opens the middle of each short end, and only there', () => {
  const runs = fenceRuns(court, 1.2);
  assert.equal(runs.length, 6);
  assert.equal(fences({ gate: 1.2 }).length, 6);
  for (const z of [94.5, 112.5]) {
    const end = runs.filter(([a, b]) => a[1] === z && b[1] === z);
    assert.equal(end.length, 2, `the end at z ${z} is two runs`);
    const xs = end.flatMap(([a, b]) => [a[0], b[0]]).sort((p, q) => p - q);
    assert.ok(Math.abs(xs[2] - xs[1] - 1.2) < 1e-9, `a 1.2 m opening at z ${z}: ${xs}`);
    assert.ok(Math.abs((xs[1] + xs[2]) / 2 - 99.5) < 1e-9, `in the middle of the end: ${xs}`);
  }
  for (const x of [93.5, 105.5]) assert.equal(runs.filter(([a, b]) => a[0] === x && b[0] === x).length, 1, `the side at x ${x} stays whole`);
});
