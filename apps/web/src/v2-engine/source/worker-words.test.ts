// A page left open on a busy world (Broadcast for hours): the stream worker (worker.ts) used to keep every word it had
// read, every line every Soul said, for as long as the page was open. A said line is resolved in its own part, from
// that part's text file, and handed on as text; only the words a known node names (its name, description, place
// name) can be asked for again by a later part. Here the worker runs on a stand-in replica (as in catch-up.test.ts)
// through two hours of parts, each with one long said line: its heap stays level, the newest lines still come with
// their words, and a Soul's name given only in the baseline still resolves when it changes two hours later, as do the
// words of its text field (a board's or a sign's, field 40: #7986, a part no longer repeats them).
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { decode, encode } from 'cborg';
import { PERIOD_US } from './clock.ts';
import type { PartRec, SnapshotRec } from './source.ts';

setFlagsFromString('--expose-gc');
const gc = runInNewContext('gc') as () => void;

const HOURS = 2;
const PARTS = (HOURS * 3600_000_000) / PERIOD_US; // 14,400 parts of half a second
const STEP = 40; // parts a poll finds new: live play, not a catch-up (that starts some 44 behind)
const LINE = 'x'.repeat(4000); // a long said line: 4 kB of words a part, 58 MB over the two hours if all are kept

const work = mkdtempSync(join(tmpdir(), 'v2-worker-words-'));
after(() => rmSync(work, { recursive: true, force: true }));
const fake = join(work, 'replica.mjs');
writeFileSync(fake, `
const text = (b) => new TextDecoder().decode(b);
export default async function init() {}
export const readPointer = (b) => text(b);
export class StreamPlayer {
  static fromBaseline() { return new StreamPlayer(); }
  constructor() { this.n = 0; this.last = -1; }
  next() { return BigInt(this.n); }
  played(b) {
    const k = Number(text(b));
    if (k !== this.n) throw new Error('stream-gap');
    this.n++; this.last = k;
    return JSON.stringify({ number: k, from: k * ${PERIOD_US}, to: (k + 1) * ${PERIOD_US}, version: k + 1, hash: true });
  }
  play(b) { return this.played(b); }
  playDeferred(b) { return this.played(b); }
  verify() {}
  query(q) { return globalThis.__query(q, this.last); }
  snapshot() { return globalThis.__snapshot; }
  samples() { return '[]'; }
  events() { return globalThis.__events(this.last); }
  publicHash() { return ''; }
  free() {}
}
`);
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: pathToFileURL(fake).href, shortCircuit: true } : next(s, c)) });

const id = (tag: number, n: number): [Uint8Array, number] => [new Uint8Array(16).fill(tag), n];
const SOUL = id(1, 1), NAME = id(2, 1), BOARD = id(2, 2);
const said = (n: number) => id(3, n);
const words = (n: number) => `line ${n} ${LINE}`;
const soul = () => new Map<number, unknown>([[1, SOUL], [2, 'body'], [6, new Map([[30, new Map([[21, NAME]])], [40, new Map([[21, BOARD]])]])]]);

test(`${HOURS} hours of said lines: the worker's heap stays level, the newest lines keep their words, a name given at the start still resolves`, async (t) => {
  const g = globalThis as unknown as Record<string, unknown>;
  g.__snapshot = encode([soul()]);
  // Only the last part changes the Soul; its text file holds that part's line, not the name (given in baseline.text).
  g.__query = (q: Uint8Array, last: number) => {
    const m = decode(q, { useMaps: true }) as Map<number, unknown>;
    if (m.get(1) === 5) return encode(last === PARTS - 1 ? [[SOUL, 0]] : []);
    if (m.get(1) === 7) return encode([soul()]);
    return encode(soul());
  };
  g.__events = (n: number) => encode([new Map<number, unknown>([[1, 'souls:said'], [2, new Map<number, unknown>([[1, new Map([[21, said(n)]])], [2, 10], [4, 3_000_000]])], [3, SOUL], [4, n * PERIOD_US]])]);
  const baseline = encode(new Map([[3, new Map([[1, 0]])]]));
  const generation = createHash('sha256').update(baseline).digest('hex');
  let newest = 0;
  const pointer = () => JSON.stringify({ newest, newestTo: (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: (newest + 1) * PERIOD_US, anchorWallMs: Date.now(), header: 'h', baseline: generation, generation });
  const g0 = `/a/b/c/d/g/${generation}/`;
  const files = (path: string): Uint8Array | string | null => {
    if (path === '/a/b/c/d/pointer') return pointer();
    if (path === '/a/headers/h') return 'header';
    if (path === `${g0}baseline`) return baseline;
    if (path === `${g0}baseline.text`) return encode([[NAME, new TextEncoder().encode('Oriel')], [BOARD, new TextEncoder().encode('Board words')]]);
    const f = path.startsWith(g0) ? path.slice(g0.length) : '';
    const n = Number(f.replace(/\.text$/, ''));
    if (!/^\d+(\.text)?$/.test(f) || n > newest) return null;
    return f.endsWith('.text') ? encode([[said(n), new TextEncoder().encode(words(n))]]) : String(n);
  };
  const last: PartRec[] = [], errors: string[] = [], polls: (() => Promise<void>)[] = [];
  let snapshot = null as SnapshotRec | null;
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: g.self, timeout: AbortSignal.timeout };
  let heapAt200 = 0, heapAtEnd = 0;
  const heap = () => { gc(); gc(); return process.memoryUsage().heapUsed; };
  try {
    // Two hours of parts play here in about a second, so each read's 5 s give-up timer would still be waiting at the end
    // and count as growth; these reads always answer, so none is set.
    AbortSignal.timeout = () => new AbortController().signal;
    globalThis.fetch = (async (input: string | URL) => {
      const body = files(new URL(String(input)).pathname);
      return body === null ? new Response(null, { status: 404 }) : new Response(body as BodyInit);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    g.self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; p: PartRec; s: SnapshotRec; message: string }) => {
        if (m.t === 'part') { last.push(m.p); if (last.length > 3) last.shift(); }
        else if (m.t === 'snapshot') snapshot ??= m.s;
        else if (m.t === 'error') errors.push(m.message);
      },
    };
    await import(new URL('./worker.ts?words', import.meta.url).href);
    (g.self as { onmessage: (e: unknown) => void }).onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    const until = Date.now() + 120_000;
    while (!polls.length && !errors.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    while (newest < PARTS - 1 && !errors.length && Date.now() < until) {
      newest = Math.min(PARTS - 1, newest + STEP);
      await polls[0]!();
      if (!heapAt200 && newest >= 200) heapAt200 = heap();
    }
    heapAtEnd = heap();
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    g.self = before.self;
    AbortSignal.timeout = before.timeout;
  }
  assert.deepEqual(errors, []);
  assert.equal(snapshot?.nodes[0]?.name, 'Oriel', 'the baseline names the Soul');
  const end = last.at(-1)!;
  assert.equal(end.number, PARTS - 1, 'every part is played, live');
  // The name came only in baseline.text, two hours of parts ago: still known, as the Soul is.
  assert.equal(end.nodes.find((n) => n.name !== undefined)?.name, 'Oriel', 'a known Soul keeps its name');
  assert.equal(end.nodes.find((n) => n.texts?.[40] !== undefined)?.texts?.[40], 'Board words', '#7986: and its text field keeps its words');
  for (const p of last) assert.equal(p.said?.[0]?.words, words(p.number), `part ${p.number}'s line comes with its words`);
  const grew = (heapAtEnd - heapAt200) / 1e6;
  t.diagnostic(`heap grew ${grew.toFixed(1)} MB from part 200 to part ${PARTS - 1}`);
  assert.ok(grew < 12, `the worker's heap stays level over ${HOURS} hours of said lines (grew ${grew.toFixed(1)} MB; all kept would be some 58 MB)`);
});

/** #7986: a part's words file holds only the words new to a reader, so a lost one is not repaired by the next part.
 *  One `<n>.text` that answers 503 once is read again before its part is shown: the renamed Soul has its new name. */
test('a part words read refused once is read again before its part is shown', async () => {
  const g = globalThis as unknown as Record<string, unknown>;
  const LAST = 6, RENAMED = 3, NEW_NAME = id(2, 3);
  const named = (n: number) => new Map<number, unknown>([[1, SOUL], [2, 'body'], [6, new Map([[30, new Map([[21, n >= RENAMED ? NEW_NAME : NAME]])]])]]);
  g.__snapshot = encode([named(0)]);
  g.__query = (q: Uint8Array, last: number) => {
    const m = decode(q, { useMaps: true }) as Map<number, unknown>;
    if (m.get(1) === 5) return encode(last === RENAMED ? [[SOUL, 0]] : []);
    if (m.get(1) === 7) return encode([named(last)]);
    return encode(named(last));
  };
  g.__events = () => encode([]);
  const baseline = encode(new Map([[3, new Map([[1, 0]])]]));
  const generation = createHash('sha256').update(baseline).digest('hex');
  const pointer = () => JSON.stringify({ newest: LAST, newestTo: (LAST + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: (LAST + 1) * PERIOD_US, anchorWallMs: Date.now(), header: 'h', baseline: generation, generation });
  const g0 = `/a/b/c/d/g/${generation}/`;
  let refusedOnce = false;
  const files = (path: string): Uint8Array | string | number | null => {
    if (path === '/a/b/c/d/pointer') return pointer();
    if (path === '/a/headers/h') return 'header';
    if (path === `${g0}baseline`) return baseline;
    if (path === `${g0}baseline.text`) return encode([[NAME, new TextEncoder().encode('Oriel')]]);
    const f = path.startsWith(g0) ? path.slice(g0.length) : '';
    if (!/^\d+(\.text)?$/.test(f) || Number(f.replace(/\.text$/, '')) > LAST) return null;
    if (f === `${RENAMED}.text`) {
      if (!refusedOnce) { refusedOnce = true; return 503; }
      return encode([[NEW_NAME, new TextEncoder().encode('Wren')]]);
    }
    return f.endsWith('.text') ? encode([]) : f;
  };
  const parts: PartRec[] = [], errors: string[] = [], polls: (() => Promise<void>)[] = [];
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: g.self, timeout: AbortSignal.timeout };
  try {
    AbortSignal.timeout = () => new AbortController().signal;
    globalThis.fetch = (async (input: string | URL) => {
      const body = files(new URL(String(input)).pathname);
      if (typeof body === 'number') return new Response(null, { status: body });
      return body === null ? new Response(null, { status: 404 }) : new Response(body as BodyInit);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    g.self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; p: PartRec; message: string }) => {
        if (m.t === 'part') parts.push(m.p);
        else if (m.t === 'error') errors.push(m.message);
      },
    };
    await import(new URL('./worker.ts?words-refused', import.meta.url).href);
    (g.self as { onmessage: (e: unknown) => void }).onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    const until = Date.now() + 30_000;
    while (parts.at(-1)?.number !== LAST && !errors.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    g.self = before.self;
    AbortSignal.timeout = before.timeout;
  }
  assert.deepEqual(errors, []);
  assert.ok(refusedOnce, 'the words read was refused once');
  const renamed = parts.find((p) => p.number === RENAMED);
  assert.equal(renamed?.nodes.find((n) => n.name !== undefined)?.name, 'Wren', 'the renamed Soul has its new name');
});
