// #5628: core-tennis-court@2 has a gate in the middle of each end of its fence; @1 keeps its bytes and its fence.
import test from 'node:test';
import assert from 'node:assert/strict';
import terrain from './terrain.json' with { type: 'json' };
import { COURT_GATE_W, TENNIS_COURT_2 } from './families/tennis-court-gate.family.ts';
import { coreLibrary } from '../library.ts';
import { WorldModel } from '../model.ts';

// Eden 2026's sports-tennis-1: 12 m across x, 18 m along z.
const area: [number, number][] = [[93.5, 94.5], [105.5, 94.5], [105.5, 112.5], [93.5, 112.5]];

test('tennis-court@2 is @1 with a gate; @1 keeps its bytes and its closed fence', () => {
  const library = coreLibrary(), old = library.get('core/tennis-court@1')!, next = library.get('core/tennis-court@2')!;
  const v1 = terrain.find((d) => d.name === 'core-tennis-court')!;
  assert.deepEqual(old.make, v1.make, '@1 unchanged');
  assert.deepEqual(next.make, { ...v1.make, args: { gate: COURT_GATE_W } });
  assert.deepEqual(next.params, old.params);
  const m = new WorldModel({ constants: { ground: 'land' }, seed: 'court' }); m.library = library;
  assert.equal(next.hash, m.defineDef(TENNIS_COURT_2, 'core', 0).hash);
  const fence = (d: typeof old) => m.bake(d, { sport: 'tennis', fence: true }, 1, { area }).colliders.filter((c) => c.tag === 'fence');
  const [closed, gated] = [fence(old), fence(next)];
  assert.equal(closed.length, 4, '@1: one run per side');
  assert.equal(gated.length, 6, '@2: each end is two runs');
  const length = (cs: typeof closed) => cs.reduce((s, c) => s + 2 * c.half[0], 0);
  assert.ok(Math.abs(length(closed) - length(gated) - 2 * COURT_GATE_W) < 1e-9, 'two gates, each 1.2 m');
});
