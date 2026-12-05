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
test('a turn with missing or non-finite time cannot prove zero idle turns', () => {
  const interval = { from: 0, to: 3600 };
  for (const at of [undefined, null, NaN, Infinity, -1, '100']) {
    const out = zeroIdle({ turns: [{ at, tokensIn: 10, tokensOut: 5 }], idle: [interval], coverage: [{ source: 'dispatcher', ...interval }] });
    assert.equal(out.status, 'UNKNOWN', `turn time ${String(at)}`);
    assert.equal(out.value, null);
  }
});
test('invalid idle intervals and dispatcher coverage remain unknown', () => {
  const valid = { from: 0, to: 3600 };
  const invalid = [{ from: 0, to: Infinity }, { from: NaN, to: 3600 }, { from: -1, to: 3600 }, { from: 3600, to: 0 }, { from: 0, to: 0 }, { to: 3600 }];
  for (const interval of invalid) {
    assert.equal(zeroIdle({ turns: [], idle: [interval], coverage: [{ source: 'dispatcher', ...valid }] }).status, 'UNKNOWN');
    assert.equal(zeroIdle({ turns: [], idle: [valid], coverage: [{ source: 'dispatcher', ...interval }] }).status, 'UNKNOWN');
    assert.equal(zeroIdle({ turns: [], idle: [valid], coverage: [{ source: 'dispatcher', ...valid }, { source: 'dispatcher', ...interval }] }).status, 'UNKNOWN');
  }
});
test('full-away cost and hourly rates require coverage of the entire away span', () => {
  const scene = { id: 'cost' }, evidence = { awaySeconds: 3600, turns: [{ at: 5, tokensIn: 10, tokensOut: 5 }], idle: [{ from: 6, to: 10 }] };
  for (const coverage of [[{ source: 'dispatcher', from: 0, to: 10 }], [{ source: 'dispatcher', from: 0, to: 10 }, { source: 'dispatcher', from: 11, to: 3600 }]]) {
    const cost = score(scene, { ...evidence, coverage }).cost;
    assert.equal(cost.status, 'UNKNOWN');
    assert.equal(cost.turnsPerHour, null);
    assert.equal(cost.tokensPerHour, null);
  }
  const cost = score(scene, { ...evidence, coverage: [{ source: 'dispatcher', from: 0, to: 10 }, { source: 'dispatcher', from: 10, to: 3600 }] }).cost;
  assert.equal(cost.status, 'PASS');
  assert.equal(cost.turnsPerHour, 1);
  assert.equal(cost.tokensPerHour, 15);
});
test('hourly rates stay unknown for invalid turn times or away durations', () => {
  const scene = { id: 'cost' }, evidence = { awaySeconds: 3600, idle: [{ from: 6, to: 10 }], coverage: [{ source: 'dispatcher', from: 0, to: 3600 }] };
  const turns = [{ tokensIn: 10, tokensOut: 5 }];
  const incomplete = [evidence, ...[undefined, null, NaN, Infinity, -1, 0].map(awaySeconds => ({ ...evidence, awaySeconds, turns: [{ at: 5, tokensIn: 10, tokensOut: 5 }] }))];
  for (const data of incomplete) {
    const cost = score(scene, { turns, ...data }).cost;
    assert.equal(cost.status, 'UNKNOWN');
    assert.equal(cost.turnsPerHour, null);
    assert.equal(cost.tokensPerHour, null);
  }
});
test('explicit evidence must establish every score dimension', () => {
  const out = score({ id: 'dinner-talk', appointments: [{ soul: 'a', place: 'hall', due: 300, tolerance: 30 }] }, {});
  for (const key of ['kept', 'right', 'answered', 'cost', 'setup', 'recovered', 'told']) assert.equal(out[key].status, 'UNKNOWN', key);
});
test('comparison keeps baseline and candidate columns with missing runs UNKNOWN', () => {
  const out = comparison([{ id: 'one' }], [], []);
  assert.match(out, /Baseline/); assert.match(out, /Integrated/); assert.match(out, /UNKNOWN/);
});
