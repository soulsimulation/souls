import test from 'node:test';
import assert from 'node:assert/strict';
import { seatIdentity, insidePolygon, validateJourney } from '../journey-oracles.mjs';

// #7806: the journey scorer read the old evidence packs and is gone; the shape check and geometry helpers stay.
test('native entity#slot seat identity binds the entity and keeps any slot; malformed ids are refused', () => {
  assert.deepEqual(seatIdentity('podium#seat-2'), { entity: 'podium', slot: 'seat-2' });
  assert.deepEqual(seatIdentity({ entity: 'podium', slot: 'seat-2' }), { entity: 'podium', slot: 'seat-2' });
  assert.deepEqual(seatIdentity('podium'), { entity: 'podium', slot: undefined });
  for (const bad of ['podium#', 'podium#seat-2#extra', '', null]) assert.equal(seatIdentity(bad), null, String(bad));
});

test('a polygon holds a point inside or on its edge, not outside', () => {
  const square = [[0, 0], [10, 0], [10, 10], [0, 10]];
  assert.equal(insidePolygon([5, 5], square), true);
  assert.equal(insidePolygon([10, 5], square), true);
  assert.equal(insidePolygon([11, 5], square), false);
  assert.equal(insidePolygon([5, 5], [[0, 0], [1, 1]]), false);
});

test('a journey needs a source, phases and a frozen region per phase', () => {
  assert.deepEqual(validateJourney({ fixtureId: 'seat', source: 'frozen', phases: [{ region: { pos: [0, 0], radiusM: 3 } }] }), []);
  const errs = validateJourney({ phases: [{ region: { pos: [0], radiusM: 3 } }] });
  assert.ok(errs.some((e) => /fixtureId/.test(e)) && errs.some((e) => /frozen region/.test(e)), errs.join('; '));
});
