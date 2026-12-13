// #6359: a hidden tab's reader read the pointer four times a second and a part twice a second for as long as the tab was
// open. The page tells its worker when it has been hidden a while (bridge.ts `hidden`): the worker reads nothing then,
// and on return reads the pointer at once and goes on, a generation that changed meanwhile installing its baseline. The
// page's worker (worker.ts) runs here on a stand-in for the replica WASM against a stream served from memory, the test
// calling its poll as its 250 ms timer would (as backoff.test.ts does). No build needed.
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

const work = mkdtempSync(join(tmpdir(), 'v2-hidden-'));
after(() => rmSync(work, { recursive: true, force: true }));
// The stand-in replica: part n's file holds the text `n`, played in order; a new baseline starts again from part 0.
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

test('#6359: a minute hidden reads nothing; on return the pointer is read at once, the stream goes on, and a new generation installs', async () => {
  (globalThis as { __snapshot?: Uint8Array }).__snapshot = encode([new Map<number, unknown>([[1, [new Uint8Array(16).fill(7), 1]], [2, 'world']])]);
  const baselineOf = (n: number) => encode(new Map<number, unknown>([[3, new Map([[1, 0]])], [9, n]]));
  const hash = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
  let baseline = baselineOf(1), generation = hash(baseline);
  const start = Date.now();
  let newest = 0, written = 0;
  const pointer = () => JSON.stringify({ newest, newestTo: (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: (newest + 1) * PERIOD_US, anchorWallMs: start, header: 'h', baseline: generation, generation });
  const base = 'https://stream.example.invalid/a/b/c/d/';
  const files = (path: string): Uint8Array | string | null => {
    const g = `/a/b/c/d/g/${generation}/`;
    if (path === '/a/b/c/d/pointer') return pointer();
    if (path === '/a/headers/h') return 'header';
    if (path === `${g}baseline`) return baseline;
    const n = path.startsWith(g) ? path.slice(g.length) : '';
    // #7986: the writer puts a words file beside its baseline and every part: here they hold none
    if (n === 'baseline.text' || (/^\d+\.text$/.test(n) && Number.parseInt(n, 10) <= written)) return encode([]);
    return /^\d+$/.test(n) && Number(n) <= written ? n : null;
  };
  const errors: string[] = [], polls: (() => Promise<void>)[] = [], posted: string[] = [];
  let requests = 0, pointers = 0, parts = 0, baselines = 0;
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self };
  const self = () => (globalThis as unknown as { self: { onmessage: (e: unknown) => void } }).self;
  const settle = async () => { for (let k = 0; k < 20; k++) await new Promise((r) => setTimeout(r, 2)); };
  /** `ticks` polls of the reader's 250 ms timer; the requests they made. */
  const run = async (ticks: number) => { const from = requests; for (let k = 0; k < ticks; k++) await polls[0](); return requests - from; };
  try {
    globalThis.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname;
      requests++;
      if (path.endsWith('/pointer')) pointers++;
      if (path.endsWith('/baseline')) baselines++;
      await new Promise((r) => setTimeout(r, 1));
      const body = files(path);
      if (body !== null && /\/\d+$/.test(path)) parts++;
      return body === null ? new Response(null, { status: 404 }) : new Response(body as BodyInit);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    (globalThis as { self?: unknown }).self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; message: string }) => { posted.push(m.t); if (m.t === 'error') errors.push(m.message); },
    };
    await import(new URL('./worker.ts?hidden', import.meta.url).href);
    self().onmessage({ data: { stream: base } });
    const until = Date.now() + 30_000;
    while (!polls.length && !errors.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    assert.deepEqual(errors, []);
    assert.equal(parts, 1, 'the first part is played');

    // A minute visible: the pointer at every poll (240), as before.
    const visible = await run(240);
    assert.ok(visible >= 240, `a minute visible reads at every poll (${visible} requests)`);

    // Hidden: a minute of polls makes no request, while the world goes on and even starts a new generation.
    self().onmessage({ data: { hidden: true } });
    newest = 2; written = 2;
    assert.equal(await run(240), 0, 'a minute hidden reads nothing (main: about 360)');
    baseline = baselineOf(2); generation = hash(baseline); newest = 0; written = 0;
    assert.equal(await run(240), 0, 'nor while the stream moves to a new generation');

    // Shown again: the pointer is read at once, without waiting for the timer, and the new generation is installed.
    const [p0, b0] = [pointers, baselines];
    posted.length = 0;
    self().onmessage({ data: { hidden: false } });
    await settle();
    assert.equal(pointers, p0 + 1, 'the pointer is read at once on return');
    assert.equal(baselines, b0 + 1, 'the generation that changed while hidden installs its baseline');
    assert.ok(posted.includes('snapshot'), 'the new baseline reaches the page');
    assert.deepEqual(errors, []);

    // The stream goes on: a part written after the return is played at the next poll.
    const before1 = parts;
    newest = 1; written = 1;
    await run(1);
    assert.equal(parts, before1 + 1, 'a new part is played after the return');
    assert.ok((await run(4)) >= 4, 'and the reader is back at its pace');
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    (globalThis as { self?: unknown }).self = before.self;
  }
});
