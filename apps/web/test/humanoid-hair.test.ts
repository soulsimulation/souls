// Looks T3: recipe hairstyles and hair texture in the look (def, keys, seeding). Geometry and budget: humanoid-hair.cpu.mjs.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as L from '../src/humanoid/look.ts';
import * as LS from '../src/humanoid/look-seeded.ts';

test('hair texture validates, defaults to straight and stays out of old keys', () => {
  assert.equal(L.resolveLook({}).hairTexture, 'straight');
  assert.equal(L.lookKey({preset: 'casual', hairTexture: 'straight'}), L.lookKey({preset: 'casual'}));
  assert.notEqual(L.lookKey({hair: 'crop', hairTexture: 'curly'}), L.lookKey({hair: 'crop'}));
  assert.throws(() => L.checkLook({hairTexture: 'frizzy'}), L.LookError);
  assert.equal(L.editLook({preset: 'punk'}, {hairTexture: 'wavy'}).preset, 'punk', 'texture keeps a classic preset');
  assert.match(L.describeLook(L.resolveLook({hair: 'afro', hairTexture: 'coily'})), /afro hair, .*coily hair/);
});
test('seeded looks: recipe styles in both frames, most of the hair (#7546)', () => {
  const looks = Array.from({length: 600}, (_, i) => LS.appearanceFromSeed(i)), recipe = (h: string) => !L.KIT_HAIR.includes(h);
  for (const frame of ['masc', 'fem'] as const) {
    const of = looks.filter(l => l.frame === frame), share = of.filter(l => recipe(l.hair)).length / of.length;
    assert.ok(share > 0.65 && share < 0.9, `${frame}: ${share}`); // #7546: three in four seeded looks take a recipe style (was 40 %)
  }
  assert.ok(looks.some(l => l.hairTexture !== 'straight') && looks.every(l => l.hairTexture === 'straight' || recipe(l.hair)), 'texture is seeded with recipe styles only');
});
