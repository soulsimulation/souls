// day-soak.mjs's counts, from made-up events: stalls, losses, stream ends and the replay, restarts, growth, wakes.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DEFAULT_FAULTS, answerNotification, count, duration, faultCounts, faultTable, parseFaults, rng, routeStreamItem, table } from './day-soak.mjs';

test('a completed plan enters the response queue and ends its turn with one ordinary look', async () => {
  const line = { kind: 'plan', wakeId: 'wake-plan', plan: { status: 'done', what: 'finished' } };
  const queue = [], seen = [], commands = [];
  routeStreamItem(line, 1, (event) => seen.push(event), (item) => queue.push(item));
  assert.equal(queue.length, 1);
  assert.equal(queue[0], line);
  assert.deepEqual(seen, []);
  await answerNotification(queue.shift(), async (...args) => { commands.push(args); return { ok: true }; });
  assert.deepEqual(commands, [[['look'], { why: 'plan' }]]);

  // The stand-in must respond to, and never conceal, repeated completed-plan deliveries.
  const replay = { ...line, replay: true };
  routeStreamItem(line, 1, (event) => seen.push(event), (item) => queue.push(item));
  routeStreamItem(replay, 1, (event) => seen.push(event), (item) => queue.push(item));
  assert.deepEqual(queue, [line, replay]);
  assert.deepEqual(seen, []);
});

test('stream routing preserves mail accounting and existing notification kinds', () => {
  for (const [line, accepted] of [
    [{ kind: 'mail', id: 'message', replay: true }, true], [{ kind: 'mail' }, false],
    ...['wake', 'invite', 'called', 'act-end'].map((kind) => [{ kind }, true]),
    [{ kind: 'plan', plan: { status: 'paused' } }, true],
    [{ kind: 'status' }, false], [{ kind: 'news' }, false],
  ]) {
    const queue = [], seen = [];
    routeStreamItem(line, 2, (event) => seen.push(event), (item) => queue.push(item));
    assert.deepEqual(queue, accepted ? [line] : [], line.kind);
    assert.deepEqual(seen, line.kind === 'mail' && line.id
      ? [{ ev: 'seen', run: 2, id: 'message', replay: true }] : [], line.kind);
  }
});

test('ordinary reminders still close their message id after looking', async () => {
  const commands = [];
  await answerNotification({ kind: 'wake', id: 'reminder', wakeId: 'delivery' }, async (...args) => { commands.push(args); });
  assert.deepEqual(commands, [
    [['look'], { why: 'wake' }], [['ack', 'reminder', 'seen the reminder', '--close', 'done'], { why: 'wake' }],
  ]);
});

const M = 60_000;
const events = [
  { at: 0, ev: 'run' },
  { at: 0, ev: 'stream-start', run: 1 },
  { at: 0, ev: 'sample', daemon: { pid: 10, rssKb: 100 }, world: { worldd: 1000 }, disk: { homeKb: 5, worldKb: 50 } },
  // answered in 3 s
  { at: 1 * M, ev: 'owner', id: 'a', kind: 'look' }, { at: 1 * M + 500, ev: 'seen', run: 1, id: 'a' },
  { at: 1 * M + 3000, ev: 'answer', id: 'a', ok: true }, { at: 1 * M + 3100, ev: 'closed', id: 'a', state: 'done' },
  // a walk under way at 4 s, closed at its end after two minutes: answered, not a stall
  { at: 2 * M, ev: 'owner', id: 'b', kind: 'walk' }, { at: 2 * M + 400, ev: 'seen', run: 1, id: 'b' },
  { at: 2 * M + 4000, ev: 'answer', id: 'b', act: true, ok: true, phase: 'running' }, { at: 4 * M, ev: 'closed', id: 'b', state: 'done' },
  // the stream ends; a message sent while none runs is printed by the next one's replay, late: a stall
  { at: 5 * M, ev: 'stream-end', run: 1, code: 1, why: 'exit 1' },
  { at: 5 * M + 1000, ev: 'owner', id: 'c', kind: 'wave' },
  { at: 7 * M, ev: 'stream-start', run: 2 },
  { at: 7 * M + 100, ev: 'seen', run: 2, id: 'c' }, { at: 7 * M + 100, ev: 'seen', run: 2, id: 'c' },
  { at: 7 * M + 2000, ev: 'answer', id: 'c', act: true, ok: false, code: 'refused', cmd: 'wave' }, { at: 7 * M + 2100, ev: 'closed', id: 'c', state: 'failed' },
  // never printed
  { at: 8 * M, ev: 'owner', id: 'd', kind: 'find' },
  { at: 9 * M, ev: 'cmd', words: ['look'], ms: 120_000, code: null, hung: true },
  { at: 60 * M, ev: 'sample', daemon: { pid: 11, rssKb: 300 }, world: { worldd: 1600 }, disk: { homeKb: 15, worldKb: 80 } },
  ...[1, 2, 3, 4].map((k) => ({ at: (10 + k) * M, ev: 'line', kind: 'wake' })),
  { at: 15 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan","wakeId":"wake-3"}' }, { at: 16 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan"}' },
  { at: 17 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan","wakeId":"wake-3","replay":true}' },
  // sent just before the end: not judged
  { at: 60 * M + 10_000, ev: 'owner', id: 'e', kind: 'look' },
];

test('the counts: stalls, losses, the replay, restarts, growth and wakes', () => {
  const c = count(events, 60 * M + 30_000);
  assert.equal(c.messages, 5);
  assert.equal(c.seen, 3);
  assert.equal(c.stalls, 2); // c (2 min late) and d (never)
  assert.deepEqual(c.stalled.map((s) => s.id), ['c', 'd']);
  assert.equal(c.lost, 1);
  assert.equal(c.seenTwiceInOneStream, 1);
  assert.deepEqual(c.replay, { sentWhileDown: 1, seenAfter: 1, lost: 0 });
  assert.deepEqual(c.streams, { started: 2, ended: 1, why: { 'exit 1': 1 } });
  assert.equal(c.hangs, 1);
  assert.equal(c.daemon.restarts, 1);
  assert.deepEqual(c.memory.daemonKb, { first: 100, last: 300, max: 300, perHour: 200 });
  assert.equal(c.memory.worlddKb.perHour, 600);
  assert.deepEqual(c.acts, { asked: 2, accepted: 1, refused: ['wave: refused'] });
  assert.equal(c.wakes.n, 5);
  assert.equal(c.wakes.overHour, 1);
  assert.equal(c.wakes.printedAgain, 1);
  assert.match(table(c), /\| stalls \(no answer in 60 s\) \| 2: /);
});

test('durations and the seeded owner', () => {
  assert.equal(duration('90s'), 90_000);
  assert.equal(duration('5m'), 300_000);
  assert.equal(duration('1.5h'), 5_400_000);
  assert.throws(() => duration('5 minutes'));
  const a = rng(7), b = rng(7);
  assert.deepEqual([a(), a(), a()], [b(), b(), b()]);
});

test('#7217: the fault schedule, listener ends kept clear of the other faults', () => {
  const H = 3_600_000;
  const fs = parseFaults(DEFAULT_FAULTS, 24 * H);
  assert.deepEqual(fs.filter((f) => f.kind !== 'listener').map((f) => [f.id, f.at / H, f.len / 60_000]),
    [['sleep-1', 2, 10], ['drop-1', 4, 0.5], ['drop-2', 6, 5], ['sleep-2', 8, 120], ['restart-1', 12, 0]]);
  const listener = fs.filter((f) => f.kind === 'listener');
  assert.ok(listener.length > 35 && listener.length < 47);
  assert.ok(!listener.some((f) => f.at >= 8 * H - 60_000 && f.at <= 10 * H + 120_000), 'none during the long sleep');
  assert.throws(() => parseFaults('nap@1h/5m', H));
});

test('#7217: counts per fault: the answer after the lift, lost and served twice, the routine missed and listed', () => {
  const ev = [
    { at: 0, ev: 'run' },
    { at: 10 * M, ev: 'fault', phase: 'start', id: 'sleep-1', kind: 'sleep' },
    { at: 11 * M, ev: 'owner', id: 'a', fault: 'sleep-1', role: 'during' },
    { at: 20 * M, ev: 'fault', phase: 'end', id: 'sleep-1', kind: 'sleep' },
    { at: 20 * M + 1000, ev: 'owner', id: 'b', fault: 'sleep-1', role: 'after' },
    { at: 20 * M + 3000, ev: 'seen', run: 1, id: 'a' }, { at: 20 * M + 3000, ev: 'seen', run: 1, id: 'b' },
    { at: 20 * M + 9000, ev: 'answer', id: 'a', ok: true }, { at: 20 * M + 9100, ev: 'closed', id: 'a', state: 'done' },
    { at: 20 * M + 15000, ev: 'answer', id: 'b', ok: true }, { at: 20 * M + 15100, ev: 'closed', id: 'b', state: 'done' },
    { at: 21 * M, ev: 'seen', run: 2, id: 'a' }, // printed again after it was served
    { at: 20 * M + 2000, ev: 'missed-told', via: 'stream', ids: ['s2'] },
    { at: 30 * M, ev: 'fault', phase: 'start', id: 'listener-1', kind: 'listener' }, { at: 30 * M, ev: 'fault', phase: 'end', id: 'listener-1', kind: 'listener' },
    { at: 30 * M + 1000, ev: 'owner', id: 'c', fault: 'listener-1', role: 'after' },
    { at: 30 * M + 2000, ev: 'fault-left', id: 'listener-1', procs: [] },
    { at: 40 * M, ev: 'routine', entries: [
      { id: 's1', at: new Date(5 * M).toISOString(), status: 'sent' }, { id: 's2', at: new Date(12 * M).toISOString(), status: 'missed' },
      { id: 's3', at: new Date(17 * M).toISOString(), status: 'missed' }, { id: 's4', at: new Date(25 * M).toISOString(), status: 'sent' }] },
  ];
  const [sl, li] = faultCounts(ev, 40 * M);
  assert.equal(sl.answeredS, 15.1);
  assert.equal(sl.said, 2); assert.equal(sl.lost, 0); assert.equal(sl.servedTwice, 1);
  assert.deepEqual(sl.routine, { due: 2, ran: 0, listed: 1, notListed: ['s3:missed'] });
  assert.equal(li.answeredS, null); assert.equal(li.lost, 1); assert.deepEqual(li.left, []);
  assert.match(faultTable([sl, li]), /\| sleep-1 \| 0\.17 h, 600 s \| 15\.1 \| 2 \/ 0 \/ 1 \| 2 \/ 0 \/ 1 \/ 1 \(s3:missed\) \| - \|/);
});
