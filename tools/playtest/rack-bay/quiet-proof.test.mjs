import test from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { parseProcesses, sampleQuietMachine, assessQuietTake, monitorQuietTake } from './quiet-proof.mjs';

const ps = (extra = '') => `10 1 0.0 Thu Dec 3 10:00:00 2026 node\n11 10 2.0 Thu Dec 3 10:01:00 2026 node\n${extra}`;
const sample = (at, extra = '', overrides = {}) => sampleQuietMachine({ now: () => at, ownerPid: 10,
  readLoad: () => [1, 1, 1], readMemory: () => 8, readProcesses: () => ps(extra), ...overrides });
const assess = (samples, extra = {}) => assessQuietTake({ samples, startMs: 100, endMs: 300, maxGapMs: 110, ...extra });

test('idle foreign world is evidence, not an invalid take or automatic quiet claim', () => {
  const samples = [90, 200, 310].map(at => sample(at, '20 1 0.0 Thu Dec 3 09:00:00 2026 worldd'));
  const result = assess(samples);
  assert.equal(result.state, 'needs-review');
  assert.deepEqual(result.invalid, []);
  assert.equal(samples[0].foreignWorlds[0].cpu, 0);
  assert.equal(samples[0].otherCpu, 0);
});
test('all positive competing CPU remains reviewable, including below the hot flag', () => {
  const samples = [90, 200, 310].map(at => sample(at, '20 1 0.1 Thu Dec 3 09:00:00 2026 worldd'));
  assert.ok(assess(samples).review.includes('competing-activity'));
  assert.equal(samples[0].otherHotCount, 0);
  assert.equal(samples[0].foreignWorlds[0].cpu, 0.1);
});
test('known heavy contamination is retained and cannot pass via load alone', () => {
  const samples = [90, 200, 310].map(at => sample(at, '20 1 364.0 Thu Dec 3 09:00:00 2026 worldd'));
  assert.equal(assess(samples).state, 'needs-review');
  assert.ok(assess(samples).review.includes('competing-activity'));
  assert.equal(samples[0].otherCpu, 364);
  assert.equal(samples[0].otherHotCount, 1);
});
test('compiler presence invalidates even at zero CPU and in own descendants', () => {
  for (const parent of [1, 11]) {
    const samples = [90, 200, 310].map(at => sample(at, `30 ${parent} 0.0 Thu Dec 3 09:00:00 2026 rustc`));
    assert.equal(assess(samples).state, 'observed-invalid');
    assert.ok(assess(samples).invalid.includes('compiler-present'));
  }
});
test('failed, empty or malformed process capture never produces zero activity evidence', () => {
  for (const readProcesses of [() => { throw Error('failed'); }, () => '', () => `${ps()}broken row`]) {
    const samples = [90, 200, 310].map(at => sample(at, '', { readProcesses }));
    assert.equal(assess(samples).state, 'unknown-unproved');
    assert.equal(samples[0].otherCpu, null);
  }
  assert.throws(() => parseProcesses('10 1 NaN Thu Dec 3 10:00:00 2026 node'));
});
test('missing, nonfinite and failed metrics are unproved', () => {
  for (const overrides of [{ readLoad: () => null }, { readLoad: () => [NaN] },
    { readMemory: () => null }, { readMemory: () => Infinity }, { readMemory: () => { throw Error('failed'); } }]) {
    assert.equal(assess([90, 200, 310].map(at => sample(at, '', overrides))).state, 'unknown-unproved');
  }
});
test('existing load and reclaimable memory boundary failures invalidate', () => {
  for (const overrides of [{ readLoad: () => [10] }, { readMemory: () => 5.9 }]) {
    assert.equal(assess([90, 200, 310].map(at => sample(at, '', overrides))).state, 'observed-invalid');
  }
});
test('coverage requires before, through and after observations without hidden gaps', () => {
  for (const times of [[], [110, 200, 310], [90, 200, 290], [90, 310], [90, 200, 190, 310]]) {
    assert.equal(assess(times.map(at => sample(at))).state, 'unknown-unproved');
  }
  assert.equal(assess([90, 200, 310].map(at => sample(at)), { maxGapMs: null }).state, 'unknown-unproved');
});
test('process ancestry has no arbitrary depth limit and does not match name substrings', () => {
  const chain = Array.from({ length: 20 }, (_, i) => `${30 + i} ${i ? 29 + i : 11} 1.0 Thu Dec 3 09:00:00 2026 worldd`).join('\n');
  const s = sample(90, `${chain}\n80 1 1.0 Thu Dec 3 09:00:00 2026 node`);
  assert.equal(s.owned.length, 22);
  assert.deepEqual(s.competing.map(row => row.pid), [80]);
});
test('monitor samples before launch and after exit; cleanup only exact owned child identities', async () => {
  const child = new EventEmitter(); child.pid = 11;
  let at = 90, tick, launched = false;
  const killed = [], samples = [];
  const result = monitorQuietTake({ command: 'unused', deadlineMs: 500, intervalMs: 100, maxGapMs: 110,
    ownerPid: 10, now: () => at, capture: () => { const s = sample(at, '20 1 0.0 Thu Dec 3 09:00:00 2026 worldd'); samples.push(s); return s; },
    launch: () => { assert.equal(samples.length, 1); launched = true; return child; },
    setTimer: fn => { tick = fn; return 1; }, clearTimer: () => {},
    signalProcess: (pid, signal) => killed.push([pid, signal]),
  });
  assert.equal(launched, true);
  at = 190; tick(); at = 290; child.emit('exit', 0, null);
  const report = await result;
  assert.equal(report.samples.at(-1).atMs, 290);
  assert.equal(report.state, 'needs-review');
  assert.deepEqual(killed, [[11, 'SIGTERM']]);
});
test('deadline and failed sampling stop only own tree and retain final sample', async () => {
  for (const failed of [false, true]) {
    const child = new EventEmitter(); child.pid = 11;
    let at = 90, tick, calls = 0;
    const killed = [];
    const result = monitorQuietTake({ command: 'unused', deadlineMs: 200, intervalMs: 100, maxGapMs: 110,
      ownerPid: 10, now: () => at, capture: () => { calls++; if (failed && calls === 2) throw Error('failed'); return sample(at); },
      launch: () => child, setTimer: fn => { tick = fn; return 1; }, clearTimer: () => {},
      signalProcess: (pid, signal) => killed.push([pid, signal]),
    });
    at = 200; tick();
    const report = await result;
    assert.notEqual(report.state, 'needs-review');
    assert.ok(report.samples.length >= 3);
    assert.deepEqual(killed, [[11, 'SIGTERM']]);
  }
});
