// Looks T2: the facial hair's own colour, its styles and length, and the wider hats and glasses (#7424).
import test from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';
import * as LS from '../src/humanoid/look-seeded.ts';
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
test('the beard has its own palette slot; stubble is a shadow on the skin, as dark as the beard is against it', () => {
  const at = (p: Float32Array, s: L.Slot) => [...p.slice(L.SLOTS.indexOf(s) * 3, L.SLOTS.indexOf(s) * 3 + 3)];
  assert.equal(L.SLOTS.indexOf('beard'), 16); assert.deepEqual(L.SLOTS.slice(0, 16), [...L.KIT_SLOTS]);
  const p = L.paletteOf(L.resolveLook({facialHair: 'beard', hair1: '#000000', beard: '#ffffff', accessory: '#000000'})).palette;
  assert.deepEqual(at(p, 'beard'), [1, 1, 1]); assert.deepEqual(at(p, 'hair'), [0, 0, 0]); assert.deepEqual(at(p, 'spare'), [0, 0, 0], 'the accessory keeps its slot');
  // a black beard on white skin: about half the skin's light; a beard as light as the skin: no shadow at all
  const s = L.paletteOf(L.resolveLook({facialHair: 'stubble', skin: '#ffffff', beard: '#000000'})).palette;
  assert.deepEqual(at(s, 'beard').map(v => +v.toFixed(4)), [0.4224, 0.4224, 0.4224]);
  const same = L.paletteOf(L.resolveLook({facialHair: 'stubble', skin: '#ffffff', beard: '#ffffff'})).palette;
  assert.deepEqual(at(same, 'beard').map(v => +v.toFixed(4)), [1, 1, 1]);
  // a ginger beard on mid skin keeps the skin's hue: never a tinted mask
  const g = L.paletteOf(L.resolveLook({facialHair: 'stubble', skin: '#c99a6e', beard: '#a0522d'})).palette, sk = at(g, 'skin'), bd = at(g, 'beard');
  for (let i = 0; i < 3; i++) assert.ok(Math.abs(bd[i] / bd[1] - sk[i] / sk[1]) < 0.25, `channel ${i}`);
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
test('seeded looks: masc facial hair in the reference proportions, new hats and glasses drawn', () => {
  const all = Array.from({length: 2000}, (_, i) => LS.appearanceFromSeed(i)), masc = all.filter(l => l.frame === 'masc'), share = (f: (l: L.Look) => boolean) => masc.filter(f).length / masc.length;
  assert.ok(all.filter(l => l.frame === 'fem').every(l => l.facialHair === 'none'));
  assert.ok(Math.abs(share(l => l.facialHair === 'none') - 0.45) < 0.05); assert.ok(Math.abs(share(l => l.facialHair === 'stubble') - 0.2) < 0.05);
  assert.ok(Math.abs(share(l => l.facialHair === 'beard') - 0.25) < 0.05);
  const beards = masc.filter(l => l.facialHair === 'beard'); assert.ok(beards.some(l => l.beardLength < 0.2) && beards.some(l => l.beardLength > 0.6), 'beards of varied length');
  const apart = share(l => l.facialHair !== 'none' && l.beard !== l.hair1) / share(l => l.facialHair !== 'none'); assert.ok(apart > 0.15 && apart < 0.3, `beard apart from hair ${apart}`); // #7546: older looks grey their beard half the time, so above T2's 15 %
  for (const h of ['bucket', 'bandana', 'headband', 'helmet', 'brim', 'headwrap']) assert.ok(all.some(l => l.hat === h), h);
  for (const g of ['aviator', 'bold']) assert.ok(all.some(l => l.glasses === g), g);
  assert.ok(all.every(l => l.beard === l.hair1 || l.facialHair !== 'none'), 'a beard colour is only set apart on a face with facial hair');
});
