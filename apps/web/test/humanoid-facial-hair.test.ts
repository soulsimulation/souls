// Looks T2: the facial hair's own colour, its styles and length, and the wider hats and glasses (#7424).
import test from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';
import {HAT_HIDES} from '../src/humanoid/props.ts';

const values = (k: string) => (L.HUMANOID_PARAMS[k] as {values: string[]}).values;
test('the beard colour follows hair1 unless set, and then old looks keep their keys and params', () => {
  const look = L.resolveLook({hair1: '#7c2a14', facialHair: 'beard'});
  assert.equal(look.beard, '#7c2a14', 'filled from hair1'); assert.equal(look.beardLength, 0.35);
  assert.equal(L.resolveLook({preset: 'punk', facialHair: 'goatee'}).beard, '#7c0f1f', 'a preset beard follows the preset hair');
  assert.equal(L.lookKey({hair1: '#7c2a14', facialHair: 'beard', beard: '#7c2a14', beardLength: 0.35}), L.lookKey({hair1: '#7c2a14', facialHair: 'beard'}));
  assert.deepEqual(L.compactLook(L.resolveLook({hair1: '#7c2a14', facialHair: 'beard', beard: '#7c2a14'})), {hair1: '#7c2a14', facialHair: 'beard'});
  const grey = L.resolveLook({facialHair: 'beard', beard: '#cfccc6'});
  assert.deepEqual(L.compactLook(grey), {facialHair: 'beard', beard: '#cfccc6'}); assert.notEqual(L.lookKey(grey), L.lookKey({facialHair: 'beard'}));
  assert.equal(L.resolveLook(L.compactLook(grey)).beard, '#cfccc6', 'stored and resolved again');
  // a beard set apart stays apart through an edit of the hair; one that follows keeps following
  assert.equal(L.editLook(grey, {hair1: '#1d1714'}).beard, '#cfccc6');
  assert.equal(L.editLook({facialHair: 'beard'}, {hair1: '#1d1714'}).beard, '#1d1714');
  const punk = L.editLook({preset: 'punk'}, {beard: '#8e8a85', facialHair: 'beard', beardLength: 1});
  assert.equal(punk.preset, 'punk'); assert.deepEqual(L.compactLook(punk), {preset: 'punk', facialHair: 'beard', beardLength: 1, beard: '#8e8a85'});
  assert.equal(L.resolveLook({beardLength: 0.333}).beardLength, 0.33);
  for (const bad of [{beardLength: 1.5}, {beard: 'chartreuse'}, {hat: 'tophat'}, {glasses: 'monocle'}]) assert.throws(() => L.checkLook(bad), L.LookError);
});
test('the beard has its own palette slot; stubble is the skin 30 % of the way to the beard colour (a light shadow)', () => {
  const at = (p: Float32Array, s: L.Slot) => [...p.slice(L.SLOTS.indexOf(s) * 3, L.SLOTS.indexOf(s) * 3 + 3)];
  assert.equal(L.SLOTS.indexOf('beard'), 16); assert.deepEqual(L.SLOTS.slice(0, 16), [...L.KIT_SLOTS]);
  const p = L.paletteOf(L.resolveLook({facialHair: 'beard', hair1: '#000000', beard: '#ffffff', accessory: '#000000'})).palette;
  assert.deepEqual(at(p, 'beard'), [1, 1, 1]); assert.deepEqual(at(p, 'hair'), [0, 0, 0]); assert.deepEqual(at(p, 'spare'), [0, 0, 0], 'the accessory keeps its slot');
  const s = L.paletteOf(L.resolveLook({facialHair: 'stubble', skin: '#000000', beard: '#ffffff'})).palette;
  assert.deepEqual(at(s, 'beard'), [0.3, 0.3, 0.3].map(v => Math.fround(v)));
  // a classic preset's beard that follows the hair takes the kit's exact hair colour
  const legacy = L.paletteOf(L.resolveLook({preset: 'casual', facialHair: 'beard'}), {hair: [0.1, 0.2, 0.3]}).palette;
  assert.deepEqual(at(legacy, 'beard').map(v => +v.toFixed(5)), [0.1, 0.2, 0.3]);
});
test('every hat says what hair it hides', () => {
  assert.deepEqual(Object.keys(HAT_HIDES).sort(), [...values('hat')].sort());
  assert.equal(HAT_HIDES.none, 'none'); assert.equal(HAT_HIDES.headband, 'none');
  for (const h of ['bandana', 'brim']) assert.equal(HAT_HIDES[h], 'top', h);
  for (const h of ['beanie', 'cap', 'helmet', 'headwrap']) assert.equal(HAT_HIDES[h], 'top-sides', h);
});
test('seeded looks: earlier draws unchanged, masc facial hair in the reference proportions, new hats and glasses drawn', () => {
  const s = L.appearanceFromSeed(42);
  const v1 = {frame: 'fem', face: 'woman-formal', top: 'woman-suit', bottom: 'woman-punk', shoes: 'adventurer', bag: 'backpack', headSize: 0.99, build: 0.99, skin: '#a8683f', hair1: '#c49a5f', top1: '#4b6b8a'};
  for (const [k, v] of Object.entries(v1)) assert.equal((s as Record<string, unknown>)[k], v, k);
  const all = Array.from({length: 2000}, (_, i) => L.appearanceFromSeed(i)), masc = all.filter(l => l.frame === 'masc'), share = (f: (l: L.Look) => boolean) => masc.filter(f).length / masc.length;
  assert.ok(all.filter(l => l.frame === 'fem').every(l => l.facialHair === 'none'));
  assert.ok(Math.abs(share(l => l.facialHair === 'none') - 0.45) < 0.05); assert.ok(Math.abs(share(l => l.facialHair === 'stubble') - 0.2) < 0.05);
  assert.ok(Math.abs(share(l => l.facialHair === 'beard') - 0.25) < 0.05);
  const beards = masc.filter(l => l.facialHair === 'beard'); assert.ok(beards.some(l => l.beardLength < 0.2) && beards.some(l => l.beardLength > 0.6), 'beards of varied length');
  const apart = share(l => l.facialHair !== 'none' && l.beard !== l.hair1) / share(l => l.facialHair !== 'none'); assert.ok(apart > 0.1 && apart < 0.2, `beard apart from hair ${apart}`);
  for (const h of ['bucket', 'bandana', 'headband', 'helmet', 'brim', 'headwrap']) assert.ok(all.some(l => l.hat === h), h);
  for (const g of ['aviator', 'bold']) assert.ok(all.some(l => l.glasses === g), g);
  assert.ok(all.every(l => l.beard === l.hair1 || l.facialHair !== 'none'), 'a beard colour is only set apart on a face with facial hair');
});
