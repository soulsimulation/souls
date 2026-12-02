import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { arrival, tokenCost, zeroIdle, score, comparison } from './judge.mjs';

test('missing observations are UNKNOWN even when an act receipt says done', () => {
  assert.equal(arrival({ soul: 'a', place: 'hall', due: 300, tolerance: 30 }, { receipts: [{ soul: 'a', phase: 'done' }] }).status, 'UNKNOWN');
});
test('arrival requires the right Soul, public source, place and on-time observation', () => {
  const goal = { soul: 'a', place: 'hall', due: 300, tolerance: 30 };
  assert.equal(arrival(goal, { observations: [{ source: 'client', soul: 'a', place: 'hall', at: 300 }] }).status, 'UNKNOWN');
  assert.equal(arrival(goal, { observations: [{ source: 'public-stream', soul: 'b', place: 'hall', at: 300 }], coverage: [{ source: 'public-stream', from: 0, to: 400 }] }).status, 'FAIL');
  assert.equal(arrival(goal, { observations: [{ source: 'public-stream', soul: 'a', place: 'hall', at: 300 }] }).status, 'PASS');
  assert.equal(arrival(goal, { observations: [{ source: 'public-stream', soul: 'a', place: 'hall', at: 331 }], coverage: [{ source: 'public-stream', from: 0, to: 400 }] }).status, 'FAIL');
});
test('observation gaps and missing tokens never become zero or a pass', () => {
  assert.equal(tokenCost([]).status, 'UNKNOWN');
  assert.equal(tokenCost([{ tokensIn: null, tokensOut: 2 }]).status, 'UNKNOWN');
  assert.equal(tokenCost([{ tokensIn: 0, tokensOut: 0 }]).value, 0);
  assert.equal(zeroIdle({ idle: [{ from: 0, to: 3600 }], turns: [] }).status, 'UNKNOWN');
  assert.equal(zeroIdle({ idle: [{ from: 0, to: 3600 }], turns: [], coverage: [{ source: 'dispatcher', from: 0, to: 3600 }] }).status, 'PASS');
});
test('one known bad observation fails even without full coverage', () => {
  assert.equal(zeroIdle({ idle: [{ from: 0, to: 3600 }], turns: [{ at: 100 }] }).status, 'FAIL');
});
test('explicit evidence must establish every score dimension', () => {
  const out = score({ id: 'dinner-talk', appointments: [{ soul: 'a', place: 'hall', due: 300, tolerance: 30 }] }, {});
  for (const key of ['kept', 'right', 'answered', 'cost', 'setup', 'recovered', 'told']) assert.equal(out[key].status, 'UNKNOWN', key);
});
test('comparison keeps baseline and candidate columns with missing runs UNKNOWN', () => {
  const out = comparison([{ id: 'one' }], [], []);
  assert.match(out, /Baseline/); assert.match(out, /Integrated/); assert.match(out, /UNKNOWN/);
});
