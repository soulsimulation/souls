// Looks T7: two-tone hair. `hair2` follows hair1 unless set (stored and keyed only when apart, like the beard colour);
// `hairTone` places it (solid, tips, roots, streaks, top). Geometry: humanoid-hair-tone.cpu.mjs.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';
import * as LS from '../src/humanoid/look-seeded.ts';

test('hair2 follows hair1 unless set; solid keeps every old key', () => {
  const look = L.resolveLook({hair1: '#7c2a14'});
  assert.equal(look.hair2, '#7c2a14', 'filled from hair1'); assert.equal(look.hairTone, 'solid');
  assert.equal(L.resolveLook({preset: 'punk'}).hair2, '#7c0f1f', 'a preset follows its own hair');
  for (const old of [{}, {preset: 'casual'}, {hair1: '#7c2a14', hat: 'cap'}, LS.appearanceFromSeed(42)])
    assert.equal(L.lookKey({...old, hairTone: 'solid', hair2: L.resolveLook(old).hair1}), L.lookKey(old), 'defaults are dropped from the key');
  assert.equal(L.lookKey({preset: 'casual'}), 'humanoid2-7c80d101236c2406');
  assert.deepEqual(L.compactLook(L.resolveLook({hair1: '#7c2a14', hair2: '#7c2a14'})), {hair1: '#7c2a14'});
  const tips = L.resolveLook({hair: 'long-straight', hairTone: 'tips', hair2: '#ddc28e'});
  assert.deepEqual(L.compactLook(tips), {hair: 'long-straight', hairTone: 'tips', hair2: '#ddc28e'});
  assert.deepEqual(L.resolveLook(L.compactLook(tips)), tips, 'stored and resolved again');
  assert.notEqual(L.lookKey(tips), L.lookKey({hair: 'long-straight', hairTone: 'tips'}), 'the colour is in the key once apart');
  // set apart, hair2 stays through a hair1 edit; following, it follows
  assert.equal(L.editLook(tips, {hair1: '#1d1714'}).hair2, '#ddc28e');
  assert.equal(L.editLook({hairTone: 'roots'}, {hair1: '#1d1714'}).hair2, '#1d1714');
  assert.equal(L.editLook({preset: 'woman'}, {hairTone: 'streaks', hair2: '#b04a8a'}).preset, 'woman', 'tone and colour keep a preset');
  for (const bad of [{hairTone: 'ombre'}, {hair2: 'not-a-colour'}]) assert.throws(() => L.checkLook(bad), L.LookError);
  assert.ok(L.colorNamesOf('hair2') === L.colorNamesOf('hair1'), 'hair2 takes hair colour names');
  assert.match(L.describeLook(tips), /hair tips in #ddc28e/);
});
test('hair2 has palette slot 17; the kit slots and the beard keep theirs', () => {
  assert.equal(L.SLOTS.indexOf('hair2'), 17); assert.equal(L.SLOTS.indexOf('beard'), 16); assert.deepEqual(L.SLOTS.slice(0, 16), [...L.KIT_SLOTS]);
  const at = (p: Float32Array, s: L.Slot) => [...p.slice(L.SLOTS.indexOf(s) * 3, L.SLOTS.indexOf(s) * 3 + 3)];
  const p = L.paletteOf(L.resolveLook({hair1: '#000000', hair2: '#ffffff'})).palette;
  assert.deepEqual(at(p, 'hair2'), [1, 1, 1]); assert.deepEqual(at(p, 'hair'), [0, 0, 0]);
  const legacy = {hair: [0.1, 0.2, 0.3]}, q = L.paletteOf(L.resolveLook({preset: 'casual'}), legacy).palette;
  assert.deepEqual(at(q, 'hair2'), at(q, 'hair'), 'a preset\'s hair2 follows its exact kit hair colour');
});
