// Named colours for looks (#7428): every name resolves, unknown names are refused with the list, hex is unchanged.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';

const colorKeys = Object.entries(L.HUMANOID_PARAMS).filter(([, f]) => f.type === 'color').map(([k]) => k);

test('every colour name of every colour setting resolves to its fixed hex, the same way every time', () => {
  assert.ok(colorKeys.length >= 12);
  for (const k of colorKeys) {
    const names = L.colorNamesOf(k);
    for (const [name, hex] of Object.entries(names)) {
      assert.match(hex, /^#[0-9a-f]{6}$/, `${k}=${name}`);
      assert.equal(L.checkLook({[k]: name})[k as keyof L.Look], hex, `${k}=${name}`);
      assert.equal(L.resolveLook({[k]: name})[k as keyof L.Look], hex);
    }
  }
  assert.equal(Object.keys(L.COLOR_NAMES.skin).length, 13, 'ten steps and three undertones');
  assert.equal(L.colorNamesOf('hair1'), L.COLOR_NAMES.hair); assert.equal(L.colorNamesOf('brows'), L.COLOR_NAMES.hair); assert.equal(L.colorNamesOf('beard'), L.COLOR_NAMES.hair);
  assert.equal(L.colorNamesOf('eyes'), L.COLOR_NAMES.eyes); assert.equal(L.colorNamesOf('top1'), L.COLOR_NAMES.cloth); assert.equal(L.colorNamesOf('accessory'), L.COLOR_NAMES.cloth);
});

test('a look by names keys and stores as the same look by hex; spelling is forgiven, case and spaces', () => {
  const named = {skin: 'olive', hair1: 'salt-pepper', eyes: 'hazel', top1: 'navy', bottom1: 'denim'};
  const hex = {skin: '#c4a274', hair1: '#5c5853', eyes: '#5e4a2a', top1: '#2d3a52', bottom1: '#333f47'};
  assert.equal(L.lookKey(named), L.lookKey(hex));
  assert.deepEqual(L.lookBody(named), L.lookBody(hex));
  assert.equal(L.checkLook({hair1: 'Strawberry Blond'}).hair1, '#c9875a');
  assert.equal(L.editLook({preset: 'casual'}, {top1: 'mustard'}).top1, '#c58a2e');
  assert.equal(L.editLook({}, {outfit: 'suit', top1: 'plum'}).top1, '#784f75', 'an outfit edit takes names too');
});

test('unknown names are refused with the names that setting takes; hex and other keys are unchanged', () => {
  assert.throws(() => L.checkLook({hair1: 'chartreuse'}), (e: Error) => e instanceof L.LookError && e.message === `hair1 must be #rrggbb or one of: ${Object.keys(L.COLOR_NAMES.hair).join(', ')}`);
  assert.throws(() => L.checkLook({skin: 'navy'}), /skin must be #rrggbb or one of: porcelain, fair/);
  assert.throws(() => L.checkLook({eyes: 'blond'}), /eyes must be #rrggbb or one of: dark-brown/);
  assert.throws(() => L.checkLook({top1: '#zzzzzz'}), /top1 must be #rrggbb/, 'a bad hex is still the def\'s refusal');
  const params = {skin: '#123456', hair: 'bob', top1: '#abcdef'};
  assert.equal(L.resolveColorNames(params), params, 'no name: the same object back');
  assert.deepEqual(L.checkLook(params), params);
  assert.throws(() => L.checkLook({hair: 'brown'}), L.LookError, 'names are for colour settings only');
});
