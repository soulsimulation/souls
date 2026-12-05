// K18 (#6069): a creator's name for a place (field 4 as words, `{21: id}`), its aliases (101) and description (106)
// reach the page from the stream's text files, as a body's name does; a named place's building (107) and a labelled
// part's box (108) are read as they are stored. And a renamed place's new words come with the part that renames it.
// The worker runs on a stand-in replica, as in worker-words.test.ts.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { decode, encode } from 'cborg';
import { PERIOD_US } from './clock.ts';
import type { NodeRec, PartRec, SnapshotRec } from './source.ts';

const work = mkdtempSync(join(tmpdir(), 'v2-worker-names-'));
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
    this.n++; this.last = k;
    return JSON.stringify({ number: k, from: k * ${PERIOD_US}, to: (k + 1) * ${PERIOD_US}, version: k + 1, hash: true });
  }
  play(b) { return this.played(b); }
  playDeferred(b) { return this.played(b); }
  verify() {}
  query(q) { return globalThis.__query(q, this.last); }
  snapshot() { return globalThis.__snapshot; }
  samples() { return '[]'; }
  events() { return new Uint8Array([0x80]); }
  publicHash() { return ''; }
  free() {}
}
`);
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: pathToFileURL(fake).href, shortCircuit: true } : next(s, c)) });

const id = (tag: number, n: number): [Uint8Array, number] => [new Uint8Array(16).fill(tag), n];
const ROOT = id(1, 1), PLACE = id(1, 2), PART = id(1, 3), HALL = id(1, 4);
const NAME = id(2, 1), ALIASES = id(2, 2), WHAT = id(2, 3), PART_NAME = id(2, 4), RENAMED = id(2, 5);
const ref = (r: [Uint8Array, number]) => new Map([[21, r]]);
const node = (i: [Uint8Array, number], kind: string, f: [number, unknown][]) => new Map<number, unknown>([[1, i], [2, kind], [3, ROOT], [6, new Map(f)]]);
const place = (name: [Uint8Array, number]) => node(PLACE, 'eden:place@1', [[4, ref(name)], [101, ref(ALIASES)], [106, ref(WHAT)], [11, [[0, 0], [4000, 0], [4000, 3000], [0, 3000]]], [107, [HALL, 1]]]);
const part = node(PART, 'eden:part@1', [[4, ref(PART_NAME)], [108, [0, 1200, 500, 900, 600, 100]]]);
const words = (rows: [[Uint8Array, number], string][]) => encode(rows.map(([r, w]) => [r, new TextEncoder().encode(w)]));

test('a creator\'s name, aliases and description reach the page, and a new name comes with its part', async () => {
  const g = globalThis as unknown as Record<string, unknown>;
  g.__snapshot = encode([new Map<number, unknown>([[1, ROOT], [2, 'world']]), place(NAME), part]);
  // Part 0 renames the place: it is the one node the part changed.
  g.__query = (q: Uint8Array) => {
    const m = decode(q, { useMaps: true }) as Map<number, unknown>;
    if (m.get(1) === 5) return encode([[PLACE, 0]]);
    if (m.get(1) === 7) return encode([place(RENAMED)]);
    return encode(place(RENAMED));
  };
  const baseline = encode(new Map([[3, new Map([[1, 0]])]]));
  const generation = createHash('sha256').update(baseline).digest('hex');
  let newest: number | null = null;
  const pointer = () => JSON.stringify({ newest, newestTo: newest === null ? null : (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: 0, anchorWallMs: Date.now(), header: 'h', baseline: generation, generation });
  const g0 = `/a/b/c/d/g/${generation}/`;
  const files = (path: string): Uint8Array | string | null => {
    if (path === '/a/b/c/d/pointer') return pointer();
    if (path === '/a/headers/h') return 'header';
    if (path === `${g0}baseline`) return baseline;
    if (path === `${g0}baseline.text`) return words([[NAME, 'Cinema'], [ALIASES, 'film room\npicture house'], [WHAT, 'Where the films are shown.'], [PART_NAME, 'Screen']]);
    if (newest === 0 && path === `${g0}0`) return '0';
    if (newest === 0 && path === `${g0}0.text`) return words([[RENAMED, 'Picture palace'], [ALIASES, 'film room\npicture house'], [WHAT, 'Where the films are shown.']]);
    return null;
  };
  const parts: PartRec[] = [], errors: string[] = [], polls: (() => Promise<void>)[] = [];
  let snapshot = null as SnapshotRec | null;
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: g.self, timeout: AbortSignal.timeout };
  try {
    AbortSignal.timeout = () => new AbortController().signal;
    globalThis.fetch = (async (input: string | URL) => {
      const body = files(new URL(String(input)).pathname);
      return body === null ? new Response(null, { status: 404 }) : new Response(body as BodyInit);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    g.self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; p: PartRec; s: SnapshotRec; message: string }) => {
        if (m.t === 'part') parts.push(m.p);
        else if (m.t === 'snapshot') snapshot ??= m.s;
        else if (m.t === 'error') errors.push(m.message);
      },
    };
    await import(new URL('./worker.ts?names', import.meta.url).href);
    (g.self as { onmessage: (e: unknown) => void }).onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    const until = Date.now() + 30_000;
    while (!polls.length && !errors.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    newest = 0;
    await polls[0]!();
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    g.self = before.self;
    AbortSignal.timeout = before.timeout;
  }
  assert.deepEqual(errors, []);
  const hex = (r: [Uint8Array, number]) => `${Buffer.from(r[0]).toString('hex')}.${r[1]}`;
  const of = (nodes: NodeRec[] | undefined, i: [Uint8Array, number]) => nodes?.find((n) => n.id === hex(i));
  const p = of(snapshot?.nodes, PLACE), q = of(snapshot?.nodes, PART);
  assert.equal(p?.placeName, 'Cinema', 'a creator\'s name (field 4 as words) is read');
  assert.equal(p?.creatorNamed, true, 'and known as a creator\'s, not the import\'s');
  assert.equal(p?.aliases, 'film room\npicture house', 'its aliases (field 101)');
  assert.equal(p?.what, 'Where the films are shown.', 'its description (field 106)');
  assert.deepEqual(p?.placeIn, { building: hex(HALL), level: 1 }, 'its building and storey (field 107)');
  assert.equal(q?.placeName, 'Screen', 'a labelled part\'s name');
  assert.deepEqual(q?.partBox, [0, 1200, 500, 900, 600, 100], 'its box (field 108)');
  assert.equal(of(parts.at(-1)?.nodes, PLACE)?.placeName, 'Picture palace', 'a new name comes with the part that sets it');
});
