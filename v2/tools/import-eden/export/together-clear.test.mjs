// Eden 2026 keeps the ground of every thing used together clear (#8374, together-clear.mjs): Eden exported from its
// template with Eden's map, as the showcase exports it, or EDEN_FACTS naming such an export. The export imports the
// workspace's packages (`pnpm install`, or v2/tools/ci.sh's showcase-plans step). Offline: no world, no network.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { crowded, entriesIn, placesForBodies } from './together-clear.mjs';

const root = resolve(import.meta.dirname, '../../../..');
const entries = entriesIn(join(root, 'content/kinds'));
const map = JSON.parse(readFileSync(join(root, 'content/worlds/eden/map.json'), 'utf8'));
const entryByRef = new Map(map.rows.filter((r) => r.entry).map((r) => [r.def.replace('/', '-'), entries.get(r.entry)]));
const entryOf = (t) => entryByRef.get(t.ref) ?? null;

const two = { geometry: { bounds_mm: [500, 900, 3560] }, slots: { a: { admits: 'body' }, b: { admits: 'body' } },
  roles: { rider: { places: { slots: ['a', 'b'] } } }, points: { by_a: { role: 'stand', at_mm: [0, 0, -1900] } } };
const one = { geometry: { bounds_mm: [1600, 870, 550] }, slots: { a: { admits: 'body', most: 1 } }, roles: {} };
const facts = (benchAt, yaw = 0) => ({
  kinds: [{ ref: 'k-two', form: 'point', layer: 'solid' }, { ref: 'k-one', form: 'point', layer: 'solid' }, { ref: 'k-lawn', form: 'area', layer: 'solid' }],
  things: [{ name: 'two', ref: 'k-two', parent: null, world: [15000, 0, 106000, 0] },
    { name: 'one', ref: 'k-one', parent: null, world: [...benchAt, yaw] },
    { name: 'lawn', ref: 'k-lawn', parent: null, world: [15000, 0, 106000, 0] }],
});
const of = (t) => ({ 'k-two': two, 'k-one': one, 'k-lawn': { geometry: { bounds_mm: [50000, 0, 50000] } } })[t.ref];

test('a thing on the footprint, or on a stand point, of a thing used together is found; an area is not a thing', () => {
  assert.equal(placesForBodies(two), 2);
  assert.equal(placesForBodies(one), 0);
  assert.deepEqual(crowded(facts([15000, 0, 105000]), of), [{ thing: 'two', by: 'one', on: 'footprint' }], "Eden's bench before #8374");
  assert.deepEqual(crowded(facts([15000, 0, 103900]), of), [{ thing: 'two', by: 'one', on: 'by_a' }], 'on the stand point only');
  assert.deepEqual(crowded(facts([15400, 0, 106000], 90000), of), [{ thing: 'two', by: 'one', on: 'footprint' }], 'turned, along the plank and over its edge');
  assert.deepEqual(crowded(facts([21000, 0, 106000]), of), [], 'clear');
});

test("Eden 2026: nothing stands on the ground of a thing used together, nor where its members stand", () => {
  const dir = process.env.EDEN_FACTS ? null : mkdtempSync(join(tmpdir(), 'together-clear-'));
  try {
    const file = process.env.EDEN_FACTS ?? join(dir, 'eden-2026.facts.json');
    if (dir) execFileSync(process.execPath, ['v2/tools/import-eden/export/export.ts', '--map', 'content/worlds/eden/map.json', '--out', file], { cwd: root, stdio: ['ignore', 'ignore', 'inherit'] });
    const eden = JSON.parse(readFileSync(file, 'utf8'));
    const together = eden.things.filter((t) => t.parent == null && placesForBodies(entryOf(t)) >= 2).map((t) => t.name);
    assert.ok(together.includes('park-see-saw'), `the see-saw is one of them (${together.join(', ')})`);
    assert.deepEqual(crowded(eden, entryOf), []);
  } finally { if (dir) rmSync(dir, { recursive: true, force: true }); }
});
