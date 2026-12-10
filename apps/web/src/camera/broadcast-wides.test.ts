import test from 'node:test';
import assert from 'node:assert/strict';
import { overWide, WIDE_CAP, WIDE_LEAST } from './broadcast-wides.ts';

const of = (s: string) => [...s].map((scale) => ({ scale: scale === '-' ? null : scale }));

test('#6513: wides and aerials at most WIDE_CAP of the scaled shots; no share before WIDE_LEAST of them', () => {
  assert.equal(WIDE_CAP, .35);
  assert.equal(overWide(of('')), false, 'an empty rundown');
  assert.equal(overWide(of('WWA'.slice(0, WIDE_LEAST - 1))), false, 'too few shots for a share');
  assert.equal(overWide(of('MCMCW')), false, 'one more makes 2 of 6');
  assert.equal(overWide(of('MCWCA')), true, 'one more makes 3 of 6');
  assert.equal(overWide(of('MC-C-M-W-A')), true, 'unscaled records are not shots');
});
