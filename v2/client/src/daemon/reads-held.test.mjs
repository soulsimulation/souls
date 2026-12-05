// K08 (#6058): reads answer at once from the copy, always with `age`; a sync runs behind them. Through the real gateway
// (`gatewayd`) from `worldd gateway-link`, over a proxy that can hold the connection (nothing passes either way, new
// connections included): with the world held up for 30 s, `look`, `find`, `inspect`, `query`, `catalog` and `context`
// each answer in under 100 ms, marked with their age (stale, with a gap, once the copy is older than FRESH_MS);
// `--fresh` waits for the world at most REFRESH_WITHIN. Connected, a read is not stale. And a restart that loads the
// saved copy (K07) answers its first look as `loaded`, listing no row as new. Run from v2/ after
//   cargo build -p gatewayd -p worldd --locked, and replica's wasm-bindgen package in target/wasm-load/pkg.

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { connect, createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, request, start } from './client.mjs';
import { FRESH_MS } from './age.mjs';
import { runtimeOf } from '../home/home.mjs';
import { stopAll } from '../../../tools/teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const GATEWAYD = process.env.GATEWAYD ?? join(v2, 'target/debug/gatewayd');
const WORLDD = process.env.WORLDD ?? join(v2, 'target/debug/worldd');
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const SOUL = 's_k08test';
const SCOPE = '2e'.repeat(16);
const HELD_MS = 30_000, READ_MOST_MS = 100, FRESH_MOST_MS = 2000;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const dir = mkdtempSync(join(tmpdir(), 'souls-k08-'));
const home = join(dir, '.souls');
const token = `soul-${SCOPE}-2.${randomBytes(32).toString('hex')}`; // the world's first body
const procs = [];
let rt, proxy, gatewayOut = '';

function tails() {
  let daemon = '';
  try { daemon = readFileSync(rt.log, 'utf8'); } catch { /* not started yet */ }
  return `daemon.log:\n${daemon.split('\n').slice(-30).join('\n')}\ngatewayd:\n${gatewayOut.split('\n').slice(-10).join('\n')}`;
}

async function waitFor(f, ms) {
  const until = Date.now() + ms;
  for (;;) {
    let v;
    try { v = await f(); } catch { /* the daemon not listening yet */ }
    if (v) return v;
    if (Date.now() > until) throw new Error(`timed out\n${tails()}`);
    await sleep(50);
  }
}

/** A proxy to the gateway that passes everything until held; while held, nothing passes either way (what came waits),
 *  and a new connection is accepted but nothing it sends reaches the gateway. Released, what waited is passed on. */
function holdingProxy(port, host) {
  let held = false;
  const waiting = [];
  const server = createServer((c) => {
    const u = connect(port, host);
    const pipe = (from, to) => from.on('data', (d) => { const go = () => { if (!to.destroyed) to.write(d); }; if (held) waiting.push(go); else go(); });
    pipe(c, u); pipe(u, c);
    c.on('error', () => u.destroy()); u.on('error', () => c.destroy());
    c.on('close', () => u.destroy()); u.on('close', () => c.destroy());
  });
  return Object.assign(server, {
    hold() { held = true; },
    release() { held = false; for (const go of waiting.splice(0)) go(); },
  });
}

const credentials = () => {
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [SOUL]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
};
const ask = (req, ms) => request(rt.socket, req, ms);
const current = () => waitFor(async () => { const s = await ask({ op: 'status' }); return s.connected && !s.syncing && s.syncs.length > 0 && s; }, 60_000);
/** One read and the milliseconds it took, round trip on the daemon's socket. */
async function timed(req) {
  const t0 = performance.now(), a = await ask(req, 10_000);
  return { a, ms: performance.now() - t0 };
}

after(async () => {
  if (rt) await request(rt.socket, { op: 'stop' }).catch(() => {});
  proxy?.release();
  proxy?.close();
  await stopAll(procs);
  rmSync(dir, { recursive: true, force: true, maxRetries: 10 }); // this test's own folder
});

test('K08: reads answer from the copy at once with their age while the world is held up for 30 s; --fresh waits at most 2 s; a restart\'s first look is `loaded`, no row new', { timeout: 240_000 }, async () => {
  const world = join(dir, 'w.sock'), tokens = join(dir, 'tokens.txt');
  writeFileSync(tokens, `soul-${SCOPE}-2 ${createHash('sha256').update(token).digest('hex')}\n`);
  procs.push(spawn(WORLDD, ['gateway-link', '--socket', world, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1',
    '--rooms', '2', '--bodies', '5', '--items', '200', '--watchdog-ms', '10000'], { stdio: 'ignore' }));
  await waitFor(() => statSync(world).isSocket(), 30_000);
  const g = spawn(GATEWAYD, ['--listen', '127.0.0.1:0', '--world', world, '--tokens', tokens, '--build', `1220${'ab'.repeat(32)}`], { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(g);
  const addr = await new Promise((ok) => {
    g.stdout.on('data', (d) => { gatewayOut += d; const m = /listening (\S+)\n/.exec(gatewayOut); if (m) ok(m[1]); });
    g.stderr.on('data', (d) => { gatewayOut += d; });
  });
  const [gh, gp] = addr.split(':');
  proxy = holdingProxy(Number(gp), gh);
  await new Promise((ok) => proxy.listen(0, '127.0.0.1', ok));
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { gateway: `ws://127.0.0.1:${proxy.address().port}/v2/ws` } } }));
  credentials();
  rt = runtimeOf(home, SOUL);
  start(home, SOUL, PKG);
  await current();

  // Something to inspect: a row of the copy, by the client's own context read.
  const ctx = await ask({ op: 'context', words: '' });
  const id = ctx.targets?.find((t) => t.in !== undefined)?.ref ?? ctx.targets?.[0]?.ref;
  assert.ok(id, JSON.stringify(ctx).slice(0, 300));
  const reads = [
    { op: 'look' }, { op: 'find', words: 'item' }, { op: 'inspect', this: id },
    { op: 'query', questions: [{ find: 'item' }] }, { op: 'catalog' }, { op: 'context', words: '' },
  ];

  // Connected: a read answers from the copy and is not stale past FRESH_MS (the beat, and each read, confirm it).
  for (const until = performance.now() + FRESH_MS + 2000; performance.now() < until;) {
    for (const r of reads) {
      const { a } = await timed(r);
      assert.equal(typeof a.age, 'number', JSON.stringify(a).slice(0, 300));
      assert.ok(!a.stale && !a.gap, `connected, ${r.op} is not stale: ${JSON.stringify({ age: a.age, stale: a.stale, gap: a.gap })}`);
    }
    await sleep(500);
  }

  // Held up for 30 s: every read still answers, each in under 100 ms, with its age; stale with a gap once past FRESH_MS.
  proxy.hold();
  const heldAt = performance.now(), times = [];
  let staleSeen = 0;
  while (performance.now() - heldAt < HELD_MS) {
    for (const r of reads) {
      const { a, ms } = await timed(r);
      times.push(ms);
      assert.equal(typeof a.age, 'number', `${r.op}: ${JSON.stringify(a).slice(0, 300)}`);
      assert.ok(ms < READ_MOST_MS, `${r.op} answered in ${Math.round(ms)} ms with the world held up\n${tails()}`);
      if (performance.now() - heldAt > FRESH_MS + 1500) {
        assert.ok(a.stale === true && a.gap?.why, `${r.op} past FRESH_MS held up says it is stale: ${JSON.stringify({ age: a.age, stale: a.stale, gap: a.gap })}`);
        assert.ok(a.age >= FRESH_MS, `${r.op}'s age ${a.age}`);
        staleSeen++;
      }
    }
    await sleep(200);
  }
  assert.ok(staleSeen > 0 && times.length >= 60, `${times.length} reads, ${staleSeen} past FRESH_MS`);
  // `--fresh` waits for the world, at most REFRESH_WITHIN, then answers from the copy as it is, stale.
  const f = await timed({ op: 'look', fresh: true });
  assert.ok(f.ms < FRESH_MOST_MS + 500, `look --fresh held up took ${Math.round(f.ms)} ms`);
  assert.equal(f.a.stale, true);
  if (process.env.K08_REPORT) {
    const s = times.slice().sort((x, y) => x - y), q = (p) => Math.round(s[Math.min(s.length - 1, Math.floor(p * s.length))] * 10) / 10;
    console.log(JSON.stringify({ heldReads: s.length, p50: q(0.5), p95: q(0.95), most: q(1), freshHeldMs: Math.round(f.ms) }));
  }

  // Released: the client signs in again and the copy is confirmed; `--fresh` answers current.
  proxy.release();
  await current();
  const back = await timed({ op: 'look', fresh: true });
  assert.ok(!back.a.stale && !back.a.gap, JSON.stringify({ age: back.a.age, gap: back.a.gap }));

  // A clean stop saves the copy (K07). Started again with the world held up, the first look answers from the loaded
  // copy at once: `loaded`, as old as it was at the stop, and no row listed as new (they are known, not new).
  await ask({ op: 'stop' });
  await waitFor(async () => { try { await ask({ op: 'status' }); return false; } catch { return true; } }, 30_000);
  proxy.hold();
  credentials();
  start(home, SOUL, PKG);
  const first = await waitFor(async () => (await timed({ op: 'look' })), 30_000);
  assert.match(readFileSync(rt.log, 'utf8'), /copy: \d+ records loaded from disk/);
  assert.ok(first.ms < READ_MOST_MS, `the first look took ${Math.round(first.ms)} ms`);
  assert.equal(first.a.stale, true);
  assert.equal(first.a.gap?.why, 'loaded', JSON.stringify(first.a.gap));
  assert.ok(first.a.changed && !first.a.changed.more && !first.a.changed.names.some((n) => n.endsWith('(new)')),
    `the first look lists no row as new: ${JSON.stringify(first.a.changed)}`);
  proxy.release();
  const again = await waitFor(async () => { const a = await ask({ op: 'look', fresh: true }); return !a.stale && !a.gap && a; }, 60_000);
  assert.equal(typeof again.age, 'number');
});
