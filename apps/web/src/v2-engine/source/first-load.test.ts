// #6354: the page's stream reader tries its first load again until it holds. The worker (worker.ts) runs here on the
// stand-in replica of backoff.test.ts against a stream served from memory: a header or a baseline refused once at
// page start, or a baseline that never answers, is said to the page and tried again, and the reader then shows the
// world and polls; a baseline in a format this page cannot read is said once and not tried again. No build needed.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { encode } from 'cborg';
import { PERIOD_US } from './clock.ts';

const work = mkdtempSync(join(tmpdir(), 'v2-first-load-'));
after(() => rmSync(work, { recursive: true, force: true }));
const fake = join(work, 'replica.mjs');
writeFileSync(fake, `
const text = (b) => new TextDecoder().decode(b);
export default async function init() {}
export const readPointer = (b) => text(b);
export class StreamPlayer {
  static fromBaseline() { return new StreamPlayer(); }
  constructor() { this.n = 0; }
  next() { return BigInt(this.n); }
  play(b) {
    const k = Number(text(b));
    if (k !== this.n) throw new Error('stream-gap');
    this.n++;
    return JSON.stringify({ number: k, from: k * ${PERIOD_US}, to: (k + 1) * ${PERIOD_US}, version: k + 1, hash: true });
  }
  playDeferred(b) { return this.play(b); }
  verify() {}
  query() { return new Uint8Array([0x80]); }
  snapshot() { return globalThis.__snapshot; }
  samples() { return '[]'; }
  events() { return new Uint8Array([0x80]); }
  publicHash() { return ''; }
  free() {}
}
`);
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: pathToFileURL(fake).href, shortCircuit: true } : next(s, c)) });
(globalThis as { __snapshot?: Uint8Array }).__snapshot = encode([new Map<number, unknown>([[1, [new Uint8Array(16).fill(7), 1]], [2, 'world']])]);

const BASE = 'https://stream.example.invalid/a/b/c/d/';
type Read = { path: string; signal?: AbortSignal };
/** What the stream answers for one read: a Response, or a promise of one (a read that does not answer yet). */
type Edge = (read: Read, n: number, plain: () => Response) => Response | Promise<Response>;

/** Starts a fresh worker on a stream whose baseline is `baseline` and whose reads `edge` answers (`n`: how many reads
 *  of that path came before), and waits until it shows the world and polls, or `untilMs` passes. */
async function firstLoad(name: string, edge: Edge, o: { baseline?: Uint8Array; untilMs?: number; limits?: { ms: number; abort: (e: unknown) => void; path?: string }[]; onRead?: (r: Read) => void } = {}) {
  const baseline = o.baseline ?? encode(new Map([[3, new Map([[1, 0]])]]));
  const generation = createHash('sha256').update(baseline).digest('hex');
  const g = `/a/b/c/d/g/${generation}/`;
  const pointer = () => JSON.stringify({ newest: null, newestTo: null, period: PERIOD_US, anchorWorld: 0, anchorWallMs: Date.now(), header: 'h', baseline: generation, generation });
  const files = (path: string): Uint8Array | string | null =>
    path === '/a/b/c/d/pointer' ? pointer() : path === '/a/headers/h' ? 'header' : path === `${g}baseline` ? baseline : path === `${g}baseline.text` ? encode(new Map()) : null;
  const seen = new Map<string, number>();
  const posted: { t: string; message?: string; format?: number }[] = [];
  const polls: unknown[] = [];
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self, timeout: AbortSignal.timeout };
  try {
    globalThis.fetch = (async (input: string | URL, init?: RequestInit) => {
      const path = new URL(String(input)).pathname, n = seen.get(path) ?? 0;
      seen.set(path, n + 1);
      const read = { path, signal: init?.signal ?? undefined };
      o.onRead?.(read);
      await new Promise((r) => setTimeout(r, 1));
      return edge(read, n, () => { const b = files(path); return b === null ? new Response(null, { status: 404 }) : new Response(b as BodyInit); });
    }) as typeof fetch;
    if (o.limits) {
      const limits = o.limits;
      AbortSignal.timeout = (ms: number) => { const c = new AbortController(); limits.push({ ms, abort: (e) => c.abort(e) }); return c.signal; };
    }
    (globalThis as { setInterval: unknown }).setInterval = (fn: unknown) => (polls.push(fn), 1);
    (globalThis as { self?: unknown }).self = { onmessage: null, postMessage: (m: { t: string }) => posted.push(m) };
    await import(new URL(`./worker.ts?first-load-${name}`, import.meta.url).href);
    (globalThis as unknown as { self: { onmessage: (e: unknown) => void } }).self.onmessage({ data: { stream: BASE } });
    const until = Date.now() + (o.untilMs ?? 20_000);
    while (!(polls.length && posted.some((m) => m.t === 'snapshot')) && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    (globalThis as { self?: unknown }).self = before.self;
    AbortSignal.timeout = before.timeout;
  }
  return { posted, polls: polls.length, seen, errors: posted.filter((m) => m.t === 'error').map((m) => m.message ?? '') };
}

const refusedOnce = (which: string): Edge => (read, n, plain) => (read.path.endsWith(which) && n === 0 ? new Response(null, { status: 503 }) : plain());

test('A1: a header refused once at page start is said, tried again, and the reader shows the world and polls', async () => {
  const r = await firstLoad('header', refusedOnce('/headers/h'));
  assert.ok(r.posted.some((m) => m.t === 'snapshot'), `a snapshot is posted (${JSON.stringify(r.posted.map((m) => m.t))})`);
  assert.equal(r.polls, 1, 'the poll timer is set');
  assert.equal(r.errors.length, 1, 'the failed try is said once');
  assert.match(r.errors[0], /no header/);
  assert.equal(r.seen.get('/a/headers/h'), 2, 'the header is asked for again');
  assert.ok((r.seen.get('/a/b/c/d/pointer') ?? 0) >= 2, 'the pointer is read again before the next try');
});

test('A2: a baseline refused once is said as refused, not as a bad hash, and the next try loads', async () => {
  const r = await firstLoad('baseline', refusedOnce('/baseline'));
  assert.ok(r.posted.some((m) => m.t === 'snapshot'));
  assert.equal(r.polls, 1);
  assert.equal(r.errors.length, 1);
  assert.match(r.errors[0], /stream-baseline-refused/);
  assert.doesNotMatch(r.errors[0], /stream-baseline-hash/);
});

test('A3: a baseline that never answers is given up after BASELINE_MS (90 s) and tried again; the next try loads', async () => {
  const limits: { ms: number; abort: (e: unknown) => void; path?: string }[] = [];
  let stalled: Read | null = null;
  const edge: Edge = (read, n, plain) => {
    if (!(read.path.endsWith('/baseline') && n === 0)) return plain();
    stalled = read;
    // never answers, unless its time limit gives it up
    return new Promise<Response>((_, reject) => read.signal?.addEventListener('abort', () => reject(read.signal!.reason)));
  };
  // The test's clock: once the stalled read is in flight, its 90 s pass and its limit gives it up.
  const pass = (async () => {
    const until = Date.now() + 10_000;
    while (!stalled && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    const limit = limits.find((l) => l.path === '/baseline');
    limit?.abort(new DOMException('The operation timed out.', 'TimeoutError'));
    return limit?.ms ?? null;
  })();
  const r = await firstLoad('stalled', edge, { limits, untilMs: 15_000, onRead: (read) => { const l = limits.at(-1); if (l && !l.path && read.signal) l.path = read.path.slice(read.path.lastIndexOf('/')); } });
  assert.equal(await pass, 90_000, 'the stalled baseline read had a 90 s limit');
  assert.ok(r.posted.some((m) => m.t === 'snapshot'), 'the next try loads');
  assert.equal(r.polls, 1);
  assert.equal(r.errors.length, 1);
  assert.match(r.errors[0], /TimeoutError|timed out/);
  assert.equal([...r.seen].find(([p]) => p.endsWith('/baseline'))?.[1], 2, 'the baseline is asked for again');
});

test('A4: a baseline in a format this page cannot read is read once, and said as its format at each try', async () => {
  const r = await firstLoad('format', (_, __, plain) => plain(), { baseline: encode(new Map<number, unknown>([[1, 9], [3, new Map([[1, 0]])]])), untilMs: 1500 });
  // #8808: again at each try, ever less often: the page may reload once more when a minute has passed (reloadForFormat)
  assert.deepEqual([...new Set(r.posted.filter((m) => m.t === 'format').map((m) => m.format))], [9]);
  assert.ok(r.posted.filter((m) => m.t === 'format').length <= 7, 'at the first-load loop\'s pace at most');
  assert.ok(!r.posted.some((m) => m.t === 'snapshot'));
  assert.equal(r.polls, 0, 'no poll timer');
  assert.equal([...r.seen].find(([p]) => p.endsWith('/baseline'))?.[1], 1, 'the baseline is asked for once');
});
