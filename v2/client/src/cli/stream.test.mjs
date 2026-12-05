// #5921: `stream`'s loop against a scripted daemon: replay then live lines, printed once; presence held and released;
// a failure is one line per code and a fatal one ends it; --next ends after its first lines; a stop ends it.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { NEXT_EXIT, durationMs, next, stream } from './stream.mjs';
import { nextArgs, streamRequest } from './souls.mjs';

const AT = new Date('2026-12-04T07:00:00Z');

/** A daemon answering each `stream` read from `reads` in turn (then a stop), recording every request. */
function daemon(reads) {
  const asked = [];
  let k = 0, last = 1;
  const ask = async (r) => {
    asked.push(r);
    if (r.op === 'presence') return { ok: true, ownerPresent: r.do !== 'release' };
    const a = reads[k++] ?? { ok: true, cursor: 99, daemon: last, lines: [], stopped: true };
    if (a instanceof Error) throw a;
    last = a.daemon ?? last;
    return a;
  };
  return { ask, asked };
}

const run = (reads, opts = {}) => {
  const d = daemon(reads), printed = [];
  return stream(d.ask, (l) => printed.push(l), { soul: 's_x', id: 'st1', session: 'p1', now: () => AT, pause: async () => {}, ...opts })
    .then((code) => ({ code, printed, asked: d.asked }));
};

test('replay first, then live lines, each a whole JSON object with v, kind, soul, n and clientNowUtc; a message once', async () => {
  const { code, printed, asked } = await run([
    { ok: true, cursor: 4, daemon: 1, lines: [{ kind: 'mail', id: 'm_9', text: 'shade', at: 1, serving: false, serve: 's', replay: true }, { kind: 'wake', wakeId: 'wake-2', why: 'Ada arrives', count: 1, replay: true }] },
    { ok: true, cursor: 5, daemon: 1, lines: [{ kind: 'mail', id: 'm_9', text: 'shade', at: 1, n: 5 }, { kind: 'called', from: 'Ada', words: 'Freeman!', untrusted: true, n: 5 }] },
  ]);
  assert.equal(code, 0);
  assert.deepEqual(printed.map((l) => [l.kind, l.id ?? l.wakeId ?? l.from ?? null, l.replay ?? false]),
    [['mail', 'm_9', true], ['wake', 'wake-2', true], ['called', 'Ada', false], ['stopped', null, false]], 'm_9 printed once');
  assert.deepEqual(Object.keys(printed[0]).slice(0, 3), ['v', 'kind', 'soul']);
  assert.deepEqual([printed[0].v, printed[0].soul, printed[0].n, printed[0].clientNowUtc], [1, 's_x', null, AT.toISOString()]);
  assert.equal(printed[2].n, 5, 'a live line carries its event number');
  const reads = asked.filter((r) => r.op === 'stream');
  assert.deepEqual([reads[0].since, reads[0].replay, reads[1].since, reads[2].since], [undefined, true, 4, 5], 'reads on from the cursor');
  assert.deepEqual(reads[0].kinds, ['mail', 'wake', 'invite', 'called', 'act-end', 'daemon', 'update', 'error']);
});

test('D1: the stream holds presence from its start and releases it at its end; --no-hold holds none', async () => {
  const held = await run([]);
  const presence = held.asked.filter((r) => r.op === 'presence');
  assert.deepEqual(presence.map((r) => [r.do, r.sessionId, r.leaseMs ?? null]), [['claim', 'p1', 60_000], ['release', 'p1', null]]);
  assert.equal(held.asked.find((r) => r.op === 'stream').session, 'p1', 'the daemon knows the session, to release it on stop');
  const free = await run([], { hold: false });
  assert.deepEqual(free.asked.filter((r) => r.op === 'presence'), []);
  assert.equal(free.asked.find((r) => r.op === 'stream').session, undefined);
});

test('a failure is one error line per code, never a silent retry; the stream goes on; a fatal one exits 1', async () => {
  const down = Object.assign(new Error('the daemon ended as it started'), { code: 'daemon-not-started' });
  const { code, printed } = await run([down, down, { ok: false, code: 'daemon-not-answering' }, { ok: true, cursor: 1, daemon: 2, lines: [] }]);
  assert.equal(code, 0);
  assert.deepEqual(printed.map((l) => [l.kind, l.code ?? l.what ?? null]),
    [['error', 'daemon-not-started'], ['error', 'daemon-not-answering'], ['daemon', 'connected'], ['stopped', null]]);
  assert.equal(printed[0].fatal, false);
  const dead = await run([{ ok: true, cursor: 1, daemon: 1, lines: [] }, { ok: false, code: 'token-refused', detail: 'revoked' }]);
  assert.equal(dead.code, 1);
  assert.deepEqual(dead.printed.map((l) => [l.kind, l.code, l.fatal]), [['error', 'token-refused', true]]);
  assert.equal(dead.asked.at(-1).do, 'release', 'presence is let go before it exits');
});

test('a daemon restarted under the stream is said, and its open messages read again from the start', async () => {
  const { printed, asked } = await run([
    { ok: true, cursor: 9, daemon: 1, lines: [] },
    { ok: true, cursor: 2, daemon: 2, lines: [] },
  ]);
  assert.deepEqual(printed.map((l) => [l.kind, l.what]), [['daemon', 'restarted'], ['stopped', undefined]]);
  assert.deepEqual(asked.filter((r) => r.op === 'stream').map((r) => r.since), [undefined, 9, undefined]);
});

test('--next exits after its first lines; --kinds is passed to the daemon; an update and heartbeats are lines', async () => {
  const next = await run([{ ok: true, cursor: 3, daemon: 1, lines: [] }, { ok: true, cursor: 4, daemon: 1, lines: [{ kind: 'mail', id: 'm_1', text: 'run', at: 2, n: 4 }] }, { ok: true, cursor: 5, daemon: 1, lines: [{ kind: 'mail', id: 'm_2', text: 'x', n: 5 }] }],
    { next: true, kinds: ['mail'], update: Promise.resolve({ from: '0.153.0', to: '0.154.0' }) });
  assert.equal(next.code, 0);
  assert.deepEqual(next.printed.map((l) => l.kind), ['mail'], 'an update is printed only when its kind is watched');
  assert.deepEqual(next.asked.find((r) => r.op === 'stream').kinds, ['mail']);
  const told = await run([], { update: Promise.resolve({ from: '0.153.0', to: '0.154.0' }) });
  assert.deepEqual([told.printed[0].kind, told.printed[0].from, told.printed[0].to], ['update', '0.153.0', '0.154.0']);
  // Heartbeats while the daemon is quiet: one read that waits long enough for two beats.
  const d = daemon([]), printed = [];
  let release;
  const slow = { ...d, ask: async (r) => (r.op === 'stream' && !release ? new Promise((ok) => { release = () => ok({ ok: true, cursor: 1, daemon: 1, lines: [], stopped: true }); setTimeout(release, 120); }) : d.ask(r)) };
  await stream(slow.ask, (l) => printed.push(l), { soul: 's_x', heartbeatMs: 50, now: () => AT });
  assert.ok(printed.filter((l) => l.kind === 'heartbeat').length >= 1, JSON.stringify(printed));
  assert.equal(printed.find((l) => l.kind === 'heartbeat').presence, 'held');
});

test('a signal ends the stream at once, releasing presence, while a read still waits', async () => {
  const controller = new AbortController(), asked = [];
  const ask = async (r) => { asked.push(r); if (r.op === 'stream') return new Promise(() => {}); return { ok: true }; };
  const ending = stream(ask, () => {}, { soul: 's_x', session: 'p9', signal: controller.signal });
  await new Promise((ok) => setTimeout(ok, 10));
  controller.abort();
  assert.equal(await ending, 0);
  assert.deepEqual(asked.at(-1), { op: 'presence', do: 'release', sessionId: 'p9' });
});

test('stream\'s words: stop, kinds, all, hold, heartbeat, next and replay; anything else refused by name', () => {
  assert.deepEqual(streamRequest(['stop'], 's_x'), { req: { op: 'stream-stop' }, soul: 's_x' });
  assert.deepEqual(streamRequest(['--kinds', 'mail,wake', '--no-hold', '--next', '--no-replay', '--heartbeat', '25m']).req.stream,
    { kinds: ['mail', 'wake'], hold: false, next: true, replay: false, heartbeatMs: 1_500_000 });
  assert.equal(streamRequest(['--all']).req.stream.kinds.length, 11);
  assert.equal(streamRequest(['--all', '--kinds', 'mail']).refused, 'stream-usage');
  assert.equal(streamRequest(['--hold', '--no-hold']).refused, 'stream-usage');
  assert.equal(streamRequest(['stop', 'now']).refused, 'stream-usage');
  assert.equal(streamRequest(['--heartbeat', '5s']).refused, 'stream-heartbeat');
  assert.deepEqual(['25m', '90s', '1h', '600', '9s', '25d', ''].map(durationMs), [1_500_000, 90_000, 3_600_000, 600_000, null, null, null]);
});

// K25 (#6076): `next`, against scripted daemons: the exit codes, waiting through a restart, the first Soul wins.
const nextRun = async (souls, opts = {}) => {
  const printed = [];
  const code = await next(souls, (l) => printed.push(l), { clock: () => AT, pause: async () => {}, listener: 'L1', ...opts });
  return { code, printed };
};
const scripted = (soul, reads) => {
  const asked = [];
  let k = 0;
  return { soul, asked, ask: async (r) => { asked.push(r); const a = reads[k++] ?? new Promise(() => {}); if (a instanceof Error) throw a; return a; } };
};

test('next: blocks through empty reads and a restarted daemon, prints the items once with its Soul, exits 0', async () => {
  const s = scripted('s_a', [{ ok: true, lines: [], timedOut: true }, Object.assign(new Error('gone'), { code: 'ECONNREFUSED' }),
    { ok: true, lines: [{ kind: 'mail', id: 'm1', text: 'hi', item: 'm1', n: 4 }] }]);
  const { code, printed } = await nextRun([s]);
  assert.equal(code, NEXT_EXIT.items);
  assert.deepEqual(printed, [{ v: 1, kind: 'mail', id: 'm1', text: 'hi', item: 'm1', soul: 's_a', clientNowUtc: AT.toISOString() }]);
  // A listener's first read starts it; after a restart it starts again (the new daemon has not seen it).
  assert.deepEqual(s.asked.map((r) => [r.op, r.listener, r.start]), [['next', 'L1', true], ['next', 'L1', false], ['next', 'L1', true]]);
});

test('next: --now never blocks (3), a newer listener or the owner\'s stop end it (4), a refused token is 1', async () => {
  assert.equal((await nextRun([scripted('s_a', [{ ok: true, lines: [], timedOut: true }])], { now: true })).code, NEXT_EXIT.nothing);
  const sup = await nextRun([scripted('s_a', [{ ok: true, lines: [], superseded: true }])]);
  assert.equal(sup.code, NEXT_EXIT.stopped); assert.equal(sup.printed[0].why, 'newer-listener');
  assert.equal((await nextRun([scripted('s_a', [{ ok: true, lines: [], stopped: true }])])).code, NEXT_EXIT.stopped);
  const refused = await nextRun([scripted('s_a', [{ ok: false, code: 'token-refused' }])]);
  assert.equal(refused.code, NEXT_EXIT.cannot); assert.equal(refused.printed[0].fatal, true);
});

test('next: --within gives up with 3 and asks no longer than it has left', async () => {
  const s = scripted('s_a', [new Promise((ok) => setTimeout(() => ok({ ok: true, lines: [], timedOut: true }), 30))]);
  const { code } = await nextRun([s], { within: 20 });
  assert.equal(code, NEXT_EXIT.nothing);
  assert.equal(s.asked[0].seconds, 1);
});

test('next: with several Souls the first to answer wins and the other reads are dropped', async () => {
  const a = scripted('s_a', []), b = scripted('s_b', [{ ok: true, lines: [{ kind: 'called', from: 'Otto', words: 'Wren!', untrusted: true, item: 'called-1' }] }]);
  const { code, printed } = await nextRun([a, b]);
  assert.equal(code, NEXT_EXIT.items);
  assert.deepEqual(printed.map((l) => [l.soul, l.kind]), [['s_b', 'called']]);
});

test('next\'s words: --soul, --within, --now; anything else, or --now with --within, refused', () => {
  assert.deepEqual(nextArgs([]), { soul: null, within: null, now: false });
  assert.deepEqual(nextArgs(['--soul', 's_a', '--within', '9m']), { soul: 's_a', within: 540_000, now: false });
  assert.deepEqual(nextArgs(['--now']), { soul: null, within: null, now: true });
  for (const bad of [['--within', '5s'], ['--now', '--within', '9m'], ['--soul'], ['now'], ['--now', '--now']]) assert.ok(nextArgs(bad).refused, bad.join(' '));
});
