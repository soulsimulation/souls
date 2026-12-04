import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync, rmSync, existsSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {v1BuildPlan, seedV1BuildPlan} from './v1-build-plan.mjs';
import {setupParts} from './build-setup.mjs';

for (const [name, count] of [['single_bay', 13], ['two_bays', 25], ['corridor', 31], ['partial_deck', 23]]) {
  test(`V1 ${name} selects its exact entry without historical preset fallback`, () => {
    const selected = v1BuildPlan(name);
    assert.equal(selected.pin.count, count);
    assert.equal(Object.keys(selected.plan.slots).length, count);
    assert.ok(Object.values(selected.plan.slots).every(s => !s.kinds.includes('mars:stair_flight')));
  });
}
test('unknown V1 case cannot select a default plan', () => {
  for (const name of ['toString', 'two_bay', '', 'stack']) assert.throws(() => v1BuildPlan(name), /unknown V1/);
});

// Obtained from unchanged #5870 setupParts at 102127b9dc, filtered only by
// each selected entry's places. Pins prove fixture preservation, not geometry safety.
const original = {
  single_bay: '34031ee49d3a02a52ebd27010ecfdd0354be9893bea42e7d663f53f4a67d6993',
  two_bays: '2cf5d04613f9afc81474bad8d19f21e2f12dadcbfe0e41030d4e2cfd13ad730b',
  partial_deck: '7361fdebcc65368e22db39d391dcb8541045eb84e6eb27501fc5c134147ccc75',
};
for (const [name, hash] of Object.entries(original)) test(`V1 ${name} preserves retained creator staging operations`, () => {
  assert.equal(createHash('sha256').update(JSON.stringify(setupParts(name, 'fixture-ground'))).digest('hex'), hash);
});
test('corridor refuses staging until actual posed geometry and approaches are checked', () => {
  assert.throws(() => setupParts('corridor', 'fixture-ground'), /corridor staging unproved/);
});

test('seeding retains exact selected bytes and rejects a different launcher checkout revision', () => {
  const local = fileURLToPath(new URL('../../../.local/', import.meta.url));
  mkdirSync(local, {recursive: true});
  const root = mkdtempSync(join(local, 'v1-plan-fixture-'));
  try {
    const dir = join(root, '.local/run'), checkout = join(root, 'checkout');
    mkdirSync(dir, {recursive: true}); mkdirSync(checkout);
    const selection = v1BuildPlan('two_bays');
    seedV1BuildPlan({root, dir, checkout, selection});
    const seeded = join(dir, 'world/world/seed/entries/construction/deck_row_2_no_stair.json');
    assert.deepEqual(readFileSync(seeded), selection.bytes);
    assert.deepEqual(JSON.parse(readFileSync(join(dir, 'plan-pin.json'))), selection.pin);
    const source = join(checkout, selection.file);
    mkdirSync(join(checkout, 'content/kinds/construction'), {recursive: true});
    writeFileSync(source, selection.bytes);
    seedV1BuildPlan({root, dir, checkout, selection});
    writeFileSync(source, Buffer.concat([selection.bytes, Buffer.from('\n')]));
    const refused = join(root, '.local/refused');
    assert.throws(() => seedV1BuildPlan({root, dir: refused, checkout, selection}), /different V1 plan revision/);
    assert.equal(existsSync(refused), false);
    assert.throws(() => v1BuildPlan('two_bays', {root: checkout}), /revision mismatch/);
  } finally { rmSync(root, {recursive: true, force: true}); }
});
