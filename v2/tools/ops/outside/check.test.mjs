// #8112 A1: the outside check against a stand-in for the site (a real HTTP server on this machine), run by the worker's own
// entry every five minutes on a stepped clock: a blocked stream pointer gives one alert within 15 minutes, and one
// recovery once it answers again.
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { FAILS_TO_TELL, STREAM_BEHIND_S, look, message, step } from './check.mjs';
import { decodeCbor, streamBehind } from '../../../../tools/ops/stream-pointer.mjs';
import worker from './worker.mjs';

/** CBOR for a map of small unsigned keys to unsigned values (a pointer's numbered fields). */
function cborMap(entries) {
  const out = [];
  const head = (major, n) => {
    if (n < 24) out.push((major << 5) | n);
    else if (n < 2 ** 8) out.push((major << 5) | 24, n);
    else if (n < 2 ** 16) out.push((major << 5) | 25, n >> 8, n & 255);
    else if (n < 2 ** 32) out.push((major << 5) | 26, ...[24, 16, 8, 0].map((s) => (n >>> s) & 255));
    else { const b = new DataView(new ArrayBuffer(8)); b.setBigUint64(0, BigInt(n)); out.push((major << 5) | 27, ...new Uint8Array(b.buffer)); }
  };
  head(5, entries.length);
  for (const [k, v] of entries) { head(0, k); head(0, v); }
  return Uint8Array.from(out);
}

const MIN = 60_000;

/** A stand-in for the site: the home page, Eden's bootstrap and stream pointer (written at `clock.t`), and the
 *  watcher's last success. `site.blocked` makes the pointer answer 503. */
async function standIn(clock) {
  const site = { blocked: false, asked: [] };
  const server = createServer((req, res) => {
    site.asked.push(req.url);
    const world = 1_000_000_000_000; // world µs at the anchor
    if (req.url === '/') return res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>Souls</title>');
    if (req.url === '/w/eden/v1/bootstrap') return res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ world: 'eden', stream: '/s/w/eden-0/everyone/' }));
    if (req.url === '/s/w/eden-0/everyone/pointer') {
      if (site.blocked) return res.writeHead(503).end();
      return res.writeHead(200, { 'content-type': 'application/cbor' }).end(cborMap([[1, 7], [4, world], [5, world], [6, clock.t]]));
    }
    if (req.url === '/ops/watch?last') return res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ last_success_ms: clock.t - 2 * MIN, now_ms: clock.t }));
    res.writeHead(404).end();
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  site.origin = `http://127.0.0.1:${server.address().port}`;
  site.close = () => new Promise((resolve) => server.close(resolve));
  return site;
}

test('the pointer reader and the shared rule: a fresh pointer is 0 s behind, a 90 s old one 90 s', () => {
  const world = 1_000_000_000_000, wall = 1_765_800_000_000;
  const p = decodeCbor(cborMap([[4, world], [5, world], [6, wall]]));
  assert.equal(streamBehind(p, wall), 0);
  assert.equal(streamBehind(p, wall + 90_000), 90);
  assert.throws(() => decodeCbor(Uint8Array.from([0xa1, 0x01])), /short/);
});

test('A1: a blocked stream pointer gives one alert within 15 minutes, and one recovery', async () => {
  const clock = { t: Date.UTC(2026, 11, 15, 12, 0) };
  const site = await standIn(clock);
  const sent = [], kv = new Map();
  const env = {
    ORIGIN: site.origin, WORLD: 'eden', GITHUB_REPOSITORY: 'soulsimulation/soulsimulation', GITHUB_TOKEN: 'test-token',
    GITHUB_API_URL: 'https://api.github.invalid',
    STATE: { get: async (k) => kv.get(k) ?? null, put: async (k, v) => void kv.set(k, v) },
  };
  // The worker's fetch: the stand-in for the site, and a stand-in GitHub that keeps the comments it is given.
  const fetchBefore = globalThis.fetch, nowBefore = Date.now;
  globalThis.fetch = async (input, init = {}) => {
    const url = new URL(String(input));
    if (url.hostname !== 'api.github.invalid') return fetchBefore(input, init);
    assert.equal(init.headers?.authorization, 'Bearer test-token');
    if (url.pathname === '/search/issues') return Response.json({ items: [{ number: 5640, title: 'Souls watcher' }] });
    if (url.pathname === '/repos/soulsimulation/soulsimulation/issues/5640/comments') { sent.push({ at: clock.t, text: JSON.parse(init.body).body }); return Response.json({}, { status: 201 }); }
    return new Response(null, { status: 404 });
  };
  Date.now = () => clock.t;
  const logs = [], logBefore = console.log;
  console.log = (l) => logs.push(l);
  const runAt = async () => {
    const waits = [];
    await worker.scheduled({ cron: '*/5 * * * *', scheduledTime: clock.t }, env, { waitUntil: (p) => waits.push(p) });
    await Promise.all(waits);
    clock.t += 5 * MIN;
  };
  try {
    for (let i = 0; i < 3; i++) await runAt();
    assert.deepEqual(sent, [], 'all well: nothing is said');
    const blockedAt = clock.t;
    site.blocked = true;
    for (let i = 0; i < 6; i++) await runAt();   // 30 minutes blocked
    assert.equal(sent.length, 1, 'one alert, however long it lasts');
    assert.ok(sent[0].at - blockedAt <= 15 * MIN, `the alert came ${(sent[0].at - blockedAt) / MIN} min after the block`);
    assert.equal(sent[0].at - blockedAt, (FAILS_TO_TELL - 1) * 5 * MIN, 'at the second failed look');
    assert.match(sent[0].text, /^Souls alert \(outside check\): soul\.game does not answer from outside\n- eden's stream pointer answered 503\n/);
    assert.ok(!sent[0].text.includes(new URL(site.origin).host), 'it names no address');
    site.blocked = false;
    for (let i = 0; i < 3; i++) await runAt();
    assert.equal(sent.length, 2, 'one recovery');
    assert.match(sent[1].text, /^Souls recovered \(outside check\):\n- soul\.game answers again from outside \(failing since 2026-12-15 12:15 UTC, 30 min\)/);
    assert.ok(logs.some((l) => l === "outside check: eden's stream pointer answered 503 (told)"));
    assert.ok(site.asked.includes('/ops/watch?last') && site.asked.includes('/'));
  } finally {
    globalThis.fetch = fetchBefore;
    Date.now = nowBefore;
    console.log = logBefore;
    await site.close();
  }
});

test('one failed look says nothing; a message not delivered is sent again at the next run', async () => {
  let t = 0, delivered = false;
  const sent = [], send = async (text) => (sent.push(text), delivered);
  const bad = { ok: false, problems: ['the home page answered 502'] }, good = { ok: true, problems: [] };
  let s = await step({}, bad, send, { now: () => t });
  s = await step(s, good, send, { now: () => (t += 5 * MIN) });
  assert.deepEqual(sent, [], 'one failure alone is not told');
  s = await step(s, bad, send, { now: () => (t += 5 * MIN) });
  s = await step(s, bad, send, { now: () => (t += 5 * MIN) });
  assert.equal(sent.length, 1); assert.equal(s.told, false, 'not delivered');
  delivered = true;
  s = await step(s, bad, send, { now: () => (t += 5 * MIN) });
  assert.equal(sent.length, 2); assert.equal(s.told, true);
  s = await step(s, bad, send, { now: () => (t += 5 * MIN) });
  assert.equal(sent.length, 2, 'told once');
});

test('the look tells each kind of trouble in one line', async () => {
  const now = Date.UTC(2026, 11, 15, 12, 0), world = 5e12;
  const answers = {
    '/': () => new Response('x', { status: 502 }),
    '/w/eden/v1/bootstrap': () => Response.json({ stream: '/s/w/e/' }),
    '/s/w/e/pointer': () => new Response(cborMap([[4, world], [5, world], [6, now - (STREAM_BEHIND_S + 30) * 1000]])),
    '/ops/watch?last': () => Response.json({ last_success_ms: now - 47 * MIN }),
  };
  const fetchImpl = async (u) => answers[new URL(u).pathname + new URL(u).search]();
  const r = await look({ origin: 'https://soul.game', world: 'eden' }, { fetchImpl, now: () => now });
  assert.deepEqual(r, { ok: false, problems: ['the home page answered 502', "eden's stream pointer is 90 s behind (the limit is 60 s)", "the watcher's last success was 47 min ago (one is due every 5 min)"] });
  const down = await look({ origin: 'https://soul.game', world: 'eden' }, { fetchImpl: async () => { throw Object.assign(new Error('x'), { cause: { code: 'ECONNREFUSED' } }); }, now: () => now });
  assert.equal(down.problems.length, 3);
  assert.equal(down.problems[0], 'the home page: no answer (ECONNREFUSED)');
  assert.match(message('alert', { since: now, problems: down.problems }, now), /what to do: v2\/docs\/runbook\/alerts\.md, "The outside check"$/);
});
