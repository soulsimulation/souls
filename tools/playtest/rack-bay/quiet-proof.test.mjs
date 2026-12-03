import test from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { parseProcesses, readProcessSnapshot, reclaimableMemory, sampleQuietMachine, assessQuietTake, monitorQuietTake } from './quiet-proof.mjs';

const childId = 11;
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
  const child = new EventEmitter(); child.pid = childId;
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
    const child = new EventEmitter(); child.pid = childId;
    let at = 90, tick, calls = 0;
    const killed = [];
    const result = monitorQuietTake({ command: 'unused', deadlineMs: 200, intervalMs: 100, maxGapMs: 110,
      ownerPid: 10, now: () => at, capture: () => { calls++; if (failed && calls === 3) throw Error('failed'); return sample(at); },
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

test('partial macOS memory output is unknown even when remaining rows exceed the gate', () => {
  const raw = 'Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free: 1000000.\n';
  assert.equal(reclaimableMemory({ platform: 'darwin', vmStat: () => raw }), null);
  assert.equal(reclaimableMemory({ platform: 'darwin', vmStat: () => raw +
    'Pages inactive: 1.\nPages purgeable: 1.\nPages speculative: 1.\n' }), 15.3);
});
test('interpreter and wrapper activity remains unattributed, never detected as a build', () => {
  for (const name of ['node', 'python3', 'pnpm', 'npm', 'yarn', 'vite', 'bash']) {
    const samples = [90, 200, 310].map(at => sample(at, `20 1 1.0 Thu Dec 3 09:00:00 2026 ${name}`));
    assert.equal(samples[0].processes.at(-1).compiler, false);
    assert.equal(samples[0].processes.at(-1).purposeUnknown, true);
    assert.equal(assess(samples).state, 'needs-review');
    assert.ok(assess(samples).review.includes('wrapper-activity-unattributed'));
  }
});
test('comm paths are discarded while executable names with spaces remain intact', () => {
  const row = parseProcesses('20 1 0.0 Thu Dec 3 09:00:00 2026 /opt/synthetic/Display App')[0];
  assert.equal(row.name, 'Display App');
  assert.equal(JSON.stringify(row).includes('/opt/'), false);
});
test('cleanup does not signal a reused child process identity', async () => {
  const child = new EventEmitter(); child.pid = childId;
  let at = 90, tick;
  const killed = [];
  const result = monitorQuietTake({ command: 'unused', deadlineMs: 500, intervalMs: 100, maxGapMs: 110,
    ownerPid: 10, now: () => at, capture: () => sample(at, '', { readProcesses: () => at < 200 ? ps() :
      '10 1 0.0 Thu Dec 3 10:00:00 2026 node\n11 1 0.0 Thu Dec 3 10:02:00 2026 node' }),
    launch: () => child, setTimer: fn => { tick = fn; return 1; }, clearTimer: () => {},
    signalProcess: pid => killed.push(pid),
  });
  at = 190; tick(); at = 210; child.emit('exit', 0, null);
  await result;
  assert.deepEqual(killed, []);
});

test('preflight refuses failed metrics or a compiler before launching a take', async () => {
  for (const capture of [() => sample(90, '30 1 0.0 Thu Dec 3 09:00:00 2026 cargo'),
    () => sample(90, '', { readLoad: () => null })]) {
    const report = await monitorQuietTake({ command: 'unused', deadlineMs: 500, now: () => 90,
      capture, launch: () => assert.fail('must not launch') });
    assert.equal(report.stopped, 'preflight');
    assert.notEqual(report.state, 'needs-review');
  }
});
test('sampling timer shortens to the remaining reservation and cancellation records a final sample', async () => {
  const child = new EventEmitter(); child.pid = childId;
  const controller = new AbortController();
  const delays = [], killed = [];
  let at = 90;
  const result = monitorQuietTake({ command: 'unused', deadlineMs: 150, intervalMs: 100, maxGapMs: 110,
    ownerPid: 10, now: () => at, capture: () => sample(at), signal: controller.signal,
    launch: () => child, setTimer: (fn, delay) => { delays.push(delay); return 1; }, clearTimer: () => {},
    signalProcess: pid => killed.push(pid),
  });
  assert.deepEqual(delays, [60]);
  at = 100; controller.abort();
  const report = await result;
  assert.equal(report.stopped, 'cancelled');
  assert.equal(report.samples.at(-1).atMs, 100);
  assert.deepEqual(killed, [11]);
});

test('process probe requests comm and never process arguments', () => {
  let invoked = false;
  const raw = readProcessSnapshot((command, args) => {
    invoked = true;
    assert.equal(command, 'ps');
    assert.deepEqual(args, ['-axo', 'pid=,ppid=,%cpu=,lstart=,comm=']);
    return ps();
  });
  assert.equal(invoked, true);
  assert.equal(parseProcesses(raw).length, 2);
});
