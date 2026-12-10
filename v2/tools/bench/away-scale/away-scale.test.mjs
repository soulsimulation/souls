// #5888: the away bench's parts that need no world: the owner-message schedules (even and uneven, seeded), the arm
// order, the stub's reading of the real turn prompt, and the table.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { pinnedClient } from '../../../client/test/compat/pinned/source.mjs';
import { EXPECTED, arms, ownerSchedule, table } from './away-scale.mjs';
import { claimedOf } from './stub-harness.mjs';

// the real turn prompt, from the client people are served (#7364)
const { turnPrompt } = await (await pinnedClient()).module('away/runner.mjs');

test('even load gives every Soul about one message per --wake-sec; uneven load is skewed; both are seeded', () => {
  const even = ownerSchedule('uniform', 20, 300, 60, 's');
  assert.ok(Math.abs(even.messages.length - 100) <= 20, `${even.messages.length} messages`);
  assert.equal(new Set(even.messages.map((m) => m.soul)).size, 20);
  const uneven = ownerSchedule('event', 20, 300, 60, 's');
  assert.ok(uneven.summary.topTenthShare > even.summary.topTenthShare, `${uneven.summary.topTenthShare} vs ${even.summary.topTenthShare}`);
  assert.deepEqual(ownerSchedule('event', 20, 300, 60, 's').messages, uneven.messages);
  assert.notDeepEqual(ownerSchedule('event', 20, 300, 60, 't').messages, uneven.messages);
  for (const m of [...even.messages, ...uneven.messages]) assert.ok(m.at >= 0 && m.at < 300 && m.soul >= 0 && m.soul < 20);
});

test('arms run each repeat in turn over every size and shape', () => {
  assert.deepEqual(arms({ souls: [5, 20], shapes: ['uniform', 'event'], repeats: 2 }).map((a) => `${a.n}${a.shape[0]}${a.repeat}`),
    ['5u1', '5e1', '20u1', '20e1', '5u2', '5e2', '20u2', '20e2']);
});

test('the stub reads the client path and the claimed wakes from the real turn prompt', () => {
  const script = '/some where/src/cli/souls.mjs';
  const souls = [{ soul: 's_as0', pending: [{ wakeId: 'm-1' }, { wakeId: 'm-2' }] }, { soul: 's_as1', pending: [{ wakeId: 'm-3' }] }];
  const prompt = turnPrompt({ souls }, script);
  assert.deepEqual(claimedOf(prompt), { script, souls: [{ soul: 's_as0', wakeIds: ['m-1', 'm-2'] }, { soul: 's_as1', wakeIds: ['m-3'] }] });
  assert.throws(() => claimedOf('hello'), /not an away turn prompt/);
  // the expected prompt size holds a real prompt with uuid-length ids within a tenth
  const ids = (n, k) => Array.from({ length: n }, (_, i) => ({ soul: `s_as${i}`, pending: Array.from({ length: k }, () => ({ wakeId: '0'.repeat(36) })) }));
  for (const [n, k] of [[1, 1], [20, 2], [50, 3]]) {
    const bytes = Buffer.byteLength(turnPrompt({ souls: ids(n, k) }, `/${'x'.repeat(61)}/src/cli/souls.mjs`)), exp = EXPECTED.promptBytes(n, n * k);
    assert.ok(Math.abs(bytes - exp) / bytes < 0.1, `${n} Souls, ${k} wakes each: ${bytes} bytes against ${exp}`);
  }
});

test('the table puts each measure beside what was expected, and names a failed arm', () => {
  const ok = { n: 5, shape: 'event', repeat: 1, daemons: { rssMbMean: 70, rssMbSum: 350, cpuPctSum: 1.2 }, dispatcher: { rssMbMax: 60, spawnMsP50: 300, spawnMsMax: 400 },
    world: { worldd: 30, gatewayd: 20, directoryd: 15 }, messages: { toTurnSP50: 31, toTurnSP95: 58, served: 24, sent: 25 },
    turns: { n: 5, promptBytesMax: 2000, soulsMax: 5, wakesMax: 7, briefBytesMax: 9000, refusals: 0 } };
  const md = table([ok, { n: 50, shape: 'uniform', repeat: 2, error: 'worldd ended' }]);
  assert.match(md, /\| 5 \| uneven \(event\) \| 1 \| 70 \(60\) \| -\/- \| 350 \(300\) \| - \| 1\.2 \(2\.5\) \|/);  // #5969: PSS/private only where /proc has them
  assert.match(md, /300\/400 \(300\)/);
  assert.match(md, /\| 50 \| uniform \| 2 \| failed: worldd ended/);
});
