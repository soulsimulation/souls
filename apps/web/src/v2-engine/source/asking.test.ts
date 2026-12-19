// #8089: the page asks for the next part when it is due, not when a second-old pointer names it. The page's worker
// (worker.ts) runs here on a stand-in for the replica WASM, against a made-up world, origin and edge, on a made-up clock:
// every timer, date and answer is the test's, so a minute of the stream takes no minute and is the same each time.
//
// The world writes a part 100 ms after its half second ends and names it 5 ms later. An edge keeps the pointer for its
// second and keeps no 404. The baseline's words file is never there, so some words file is always being asked for. An answer takes 50 ms, a pointer the edge must fetch again 150 ms (as tools/smooth/traces.mjs).
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { encode } from 'cborg';
import { V2Bridge } from '../bridge.ts';
import { PERIOD_US } from './clock.ts';
import type { PartRec } from './source.ts';

const work = mkdtempSync(join(tmpdir(), 'v2-asking-'));
after(() => rmSync(work, { recursive: true, force: true }));
// The stand-in replica: a part's file is JSON {n, to, v}; the public digest is `d<version>`; parts out of order are refused.
const fake = join(work, 'replica.mjs');
writeFileSync(fake, `
const text = (b) => new TextDecoder().decode(b);
export default async function init() {}
export const readPointer = (b) => text(b);
export const historyTimeline = undefined;
export class StreamPlayer {
  static fromBaseline(h, b) { const p = new StreamPlayer(); const l = b.length; p.v = b[l - 1] + (b[l - 3] === 0x19 ? b[l - 2] << 8 : 0); return p; }
  constructor() { this.n = 0; this.v = 0; this.copy = globalThis.__copies = (globalThis.__copies ?? 0) + 1; }
  next() { return BigInt(this.n); }
  play(b) {
    const r = JSON.parse(text(b));
    if (r.n !== this.n) throw new Error('stream-gap');
    if (globalThis.__refuses?.(r, this.copy)) throw new Error('field rows that replace no rows');
    this.n++; this.v = r.v; this.last = r;
    return JSON.stringify({ number: r.n, from: r.to - ${PERIOD_US}, to: r.to, version: r.v, hash: true });
  }
  playDeferred(b) { return this.play(b); }
  verify() {}
  query() { return new Uint8Array([0x80]); }
  snapshot() { globalThis.__shown?.(this.v); return new Uint8Array([0x80]); }
  samples() { return '[]'; }
  events() { return globalThis.__events?.(this.last) ?? new Uint8Array([0x80]); }
  publicHash() { return (globalThis.__drifted?.(this.copy) ? 'x' : 'd') + this.v; }
  cross(g, d) { if (d !== 'd' + this.v) throw new Error('stream-handoff-state'); this.n = 0; }
  free() {}
}
`);
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: pathToFileURL(fake).href, shortCircuit: true } : next(s, c)) });

const PERIOD = PERIOD_US / 1000, NAMED = 100, KEPT = 1000;
/** The world's clock when its time was 0. */
const ZERO = 1_900_000_000_000;

type Gen = { id: string; baseline: Uint8Array; first: number };
/** A part: its generation and number, the world ms it ends at, and when it and its words are there (world ms). */
type Part = { gen: Gen; n: number; v: number; end: number; at: number; words: number };
const genOf = (first: number, seed = 0, format?: number): Gen => {
  // a format this page cannot read comes with a baseline of 1 MB, as a busy world's
  const baseline = encode(new Map<number, unknown>([...(format ? [[1, format], [4, new Uint8Array(1 << 20)]] as [number, unknown][] : []), [9, seed], [3, new Map([[1, first]])]]));
  return { id: createHash('sha256').update(baseline).digest('hex'), baseline, first };
};

type Plan = {
  seconds: number;
  /** World ms at which no part is written (a half second the world is still for). */
  still?: (end: number) => boolean;
  /** Few Souls: the pointer says it is quiet up to 100 ms past the newest part, the world moving all the same. */
  sparse?: boolean;
  /** Ms a part is later than usual, by when its half second ends; and its words than it (Infinity: lost, and the pointer
   *  names the part all the same). */
  late?: (end: number) => number;
  words?: (end: number) => number;
  /** Parts a generation; and a world ms at which the world is replaced: a new generation that hands nothing over. */
  generation?: number;
  replacedAt?: number;
  pointerOnly?: boolean;
  /** The machine's clock less the world's, ms. */
  skew?: (t: number) => number;
  /** A part whose 404 the edge keeps. */
  keeps404?: number;
  /** What the page's chances come from. */
  seed?: number;
  /** #8808: the page's copies (the first is 1) that cannot play the part written as the world's `v`th. */
  refuses?: (v: number, copy: number) => boolean;
  /** #8808: the page's copies whose state is not the one the hand-off names. */
  drifted?: (copy: number) => boolean;
  /** The baseline format from this world ms on, at the next change of generation. */
  format?: { at: number; until?: number; format: number };
  /** The format of the generation the page opens on. */
  opened?: number;
  /** Two edges that disagree: every other pointer read is answered without the quiet time it names. */
  disagree?: boolean;
  /** The stream is read from the page's own origin, with no edge. */
  own?: boolean;
  /** How long the site's own origin takes to answer with its pointer (180 ms on 18 Dec, #8085); Infinity: it never does. */
  origin?: number;
  /** What each answer takes more or less, ms, and a time before which none comes (a gap in the viewer's line). */
  vary?: () => number;
  gap?: (t: number) => number;
  /** Ms from a generation's last part to the pointer that names the next one. */
  rollover?: number;
  /** Generations that end sooner or later than `generation` parts, by their place. */
  counts?: number[];
  /** How long any answer takes (50 ms), a pointer the edge must fetch again 100 ms more. */
  line?: number;
  /** How long a part's answer takes, by its number. */
  trip?: (n: number) => number;
  /** What happens to the page, at a world ms. */
  page?: { at: number; hidden: boolean }[];
};
/** The page's own origin, where the stream is read from no edge. */
const SITE = 'https://site.example.invalid';
type Read = { t: number; file: string };
type Ask = { t: number; gen: string; n: number; status: number };
type Played = { t: number; part: PartRec; written: number };

async function watch(plan: Plan) {
  const TRIP = plan.line ?? 50, REFRESH = TRIP + 100;
  // the world, worked out beforehand
  const parts: Part[] = [];
  let gen = genOf(0, 0, plan.opened), n = 0, v = 0;
  const handoffs = new Map<string, { from: Gen; count: number; v: number }>(), START = -5 * PERIOD;
  for (let end = START + PERIOD; end <= plan.seconds * 1000; end += PERIOD) {
    if (plan.replacedAt !== undefined && end - PERIOD < plan.replacedAt && end >= plan.replacedAt) { gen = genOf(v, 99); n = 0; }
    if (plan.still?.(end)) continue;
    if (plan.generation && n === (plan.counts?.[handoffs.size] ?? plan.generation)) { const from = gen; gen = genOf(v, v, plan.format && end >= plan.format.at && end < (plan.format.until ?? Infinity) ? plan.format.format : undefined); handoffs.set(gen.id, { from, count: n, v }); n = 0; }
    // one after the other: a part, its words, the next part
    const last = parts.at(-1), at = Math.max(end + NAMED + (plan.late?.(end) ?? 0), last ? (last.words === Infinity ? last.at : last.words) : -Infinity);
    parts.push({ gen, n: n++, v: ++v, end, at, words: at + (plan.words?.(end) ?? 2) });
  }
  const pointerAt = (t: number) => {
    const there = parts.filter((p) => (p.words === Infinity ? p.at : p.words) + 3 <= t), full = there.at(-1)!, after = parts[parts.indexOf(full) + 1];
    // a generation's last part is named by no pointer: the next one after it names the new generation, which has no part
    // yet (worldd view_out `flush`)
    const turns = !!after && handoffs.get(after.gen.id)?.from === full.gen;
    if (turns && t >= full.words + 3 + (plan.rollover ?? 30)) {
      const h = handoffs.get(after.gen.id)!;
      return JSON.stringify({ newest: null, newestTo: full.end * 1000, period: PERIOD_US, anchorWorld: 0, anchorWallMs: ZERO, quietUntil: null, header: 'h', baseline: after.gen.id, generation: after.gen.id, legacyVersion: h.v, legacyNext: h.count, legacyHash: `d${h.v}`, handoffFrom: h.from.id });
    }
    const p = turns && there.length > 1 ? there.at(-2)! : full, h = handoffs.get(p.gen.id);
    // the world says it is quiet up to a half second it has ended with nothing in it
    const ended = Math.floor((t - NAMED) / PERIOD) * PERIOD, quiet = ended > p.end && plan.still?.(ended) ? ended : plan.sparse && t >= p.at + 100 ? p.end + 100 : null;
    return JSON.stringify({ newest: p.n, newestTo: p.end * 1000, period: PERIOD_US, anchorWorld: 0, anchorWallMs: ZERO, quietUntil: quiet === null ? null : quiet * 1000, header: 'h', baseline: p.gen.id, generation: p.gen.id,
      ...(h ? { legacyVersion: h.v, legacyNext: h.count, legacyHash: `d${h.v}`, handoffFrom: h.from.id } : {}) });
  };
  // the clock
  const real = { fetch: globalThis.fetch, setTimeout: globalThis.setTimeout, clearTimeout: globalThis.clearTimeout, setInterval: globalThis.setInterval, dateNow: Date.now, perf: performance.now, random: Math.random, limit: AbortSignal.timeout,
    self: (globalThis as { self?: unknown }).self, crypto: Object.getOwnPropertyDescriptor(globalThis, 'crypto') };
  let now = 0, id = 0, seed = plan.seed ?? 7;
  const queue = new Map<number, { at: number; fn: () => void }>();
  const later = (ms: number, fn: () => void) => { queue.set(++id, { at: now + Math.max(0, ms), fn }); return id; };
  const settle = async () => { for (let k = 0; k < 6; k++) await new Promise<void>((r) => setImmediate(r)); };
  const asks: Ask[] = [], words: Ask[] = [], pointers: number[] = [], played: Played[] = [], errors: string[] = [], told: { asked: number; early: number; fallbacks: number; looks: number; lateTurns: number }[] = [], kept404 = new Set<string>();
  const reads: Read[] = [], shown: { t: number; v: number }[] = [], formats: number[] = [], steps: number[] = [];
  const copies = (globalThis as { __copies?: number }).__copies ?? 0;
  /** The version the player's last whole picture was read at, and the bytes of baselines taken. */
  let read = 0, baselineBytes = 0;
  let snapshots = 0, edge: { body: string; until: number } | null = null, out = 0, most = 0;
  const bridge = new V2Bridge({ rulesVersion: 'test/1' });
  bridge.reloadFor = () => true;
  const looks: number[] = [];
  const answer = (path: string, own = false): Promise<{ status: number; body: Uint8Array | string | null }> => new Promise((ok) => {
    const reply = (ms: number, status: number, body: Uint8Array | string | null) => { const at = now + Math.max(0, ms + (plan.vary?.() ?? 0)); later((plan.gap?.(at) ?? at) - now, () => ok({ status, body })); };
    reads.push({ t: now, file: path.split('/').slice(-3).join('/') });
    const file = path.split('/').pop()!, g = /\/g\/([0-9a-f]{64})\//.exec(path)?.[1];
    if (own && file === 'pointer') { looks.push(now); const trip = plan.origin ?? TRIP + 130; return void later(trip / 2, () => reply(trip / 2, 200, pointerAt(now))); }
    if (file === 'pointer') {
      pointers.push(now);
      if (plan.disagree && pointers.length % 2) return void reply(TRIP, 200, JSON.stringify({ ...JSON.parse(pointerAt(now)), quietUntil: null }));
      if (edge && edge.until > now + TRIP / 2) return void reply(TRIP, 200, edge.body);
      return void later(REFRESH / 2, () => { const body = pointerAt(now); edge = { body, until: now + REFRESH / 2 + KEPT }; reply(REFRESH / 2, 200, body); });
    }
    if (path.includes('/headers/')) return void reply(TRIP, 200, 'header');
    if (file === 'baseline') return void reply(TRIP, 200, parts.find((p) => p.gen.id === g)?.gen.baseline ?? null);
    const isPart = /^\d+$/.test(file), k = Number.parseInt(file, 10), trip = isPart ? plan.trip?.(k) ?? TRIP : TRIP;
    later(trip / 2, () => {
      const p = parts.find((x) => x.gen.id === g && x.n === k), there = !!p && (isPart ? p.at : p.words) <= now && !kept404.has(path);
      if (isPart && !there && k === plan.keeps404) kept404.add(path);
      if (/^\d/.test(file)) (isPart ? asks : words).push({ t: now - trip / 2, gen: g!, n: k, status: there ? 200 : 404 });
      const body = !there ? null : isPart ? JSON.stringify({ n: p.n, to: p.end * 1000, v: p.v }) : encode([[[new Uint8Array(16).fill(3), p.v], new TextEncoder().encode(`line ${p.v}`)]]);
      reply(trip / 2, there ? 200 : 404, body);
    });
  });
  try {
    // without it the worker works out a baseline's digest at once, so nothing here waits on another thread
    Object.defineProperty(globalThis, 'crypto', { configurable: true, value: {} });
    Date.now = () => ZERO + now + (plan.skew?.(now) ?? 0);
    performance.now = () => now;
    AbortSignal.timeout = (ms) => { const c = new AbortController(); later(ms, () => c.abort(new DOMException('the read took too long', 'TimeoutError'))); return c.signal; };
    Math.random = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647; };
    Object.assign(globalThis, {
      setTimeout: (fn: () => void, ms = 0) => later(ms, fn),
      clearTimeout: (t: number) => { queue.delete(t); },
      setInterval: (fn: () => void, ms: number) => { const again = () => { later(ms, again); fn(); }; return later(ms, again); },
      __refuses: plan.refuses && ((r: { v: number }, copy: number) => plan.refuses!(r.v, copy - copies)), __drifted: plan.drifted && ((copy: number) => plan.drifted!(copy - copies)), __shown: (v: number) => { read = v; },
      fetch: async (input: string | URL, init?: RequestInit) => {
        most = Math.max(most, ++out);
        const late = new Promise<never>((_, no) => init?.signal?.addEventListener('abort', () => no(init.signal!.reason as Error)));
        const { status, body } = await Promise.race([answer(new URL(String(input)).pathname, new URL(String(input)).origin === SITE), late]).finally(() => { out--; });
        const bytes = typeof body === 'string' ? new TextEncoder().encode(body) : body ?? new Uint8Array();
        const isBaseline = String(input).endsWith('/baseline'), ranged = !!init?.headers;
        if (isBaseline && ranged) baselineBytes += 16;
        let sent = 0;
        // a baseline comes a kilobyte at a time, counted as it is taken
        const body1 = isBaseline && !ranged ? new ReadableStream<Uint8Array>({ pull: (c) => { if (sent >= bytes.length) return c.close(); const b = bytes.slice(sent, sent += 1024); baselineBytes += b.length; c.enqueue(b); } }, { highWaterMark: 0 }) : undefined;
        return { ok: status === 200, status, body: body1, arrayBuffer: async () => { if (isBaseline && !ranged) baselineBytes += bytes.length; return bytes.slice(0, ranged ? 16 : undefined).buffer; } };
      },
      self: { location: { origin: SITE }, onmessage: null, postMessage: (m: { t: string; waits?: boolean; p: PartRec & { asks?: typeof told[0] }; message: string }) => {
        if (m.t === 'error') errors.push(m.message);
        if (m.t === 'snapshot') { snapshots++; shown.push({ t: now, v: read }); }
        if (m.t === 'format') formats.push(now);
        if (m.t === 'out-of-step' && m.waits) steps.push(now);
        if (m.t === 'pointer' && m.p.asks) told.push(m.p.asks);
        if (m.t === 'part') played.push({ t: now, part: m.p, written: parts.find((p) => p.end * 1000 === m.p.to)!.at });
        bridge.receive(m as unknown as Parameters<V2Bridge['receive']>[0]);
      } },
    });
    await import(new URL(`./${process.env.SOULS_TEST_WORKER ?? 'worker.ts'}?asking-${real.random()}`, import.meta.url).href);
    const send = (data: unknown) => (globalThis as unknown as { self: { onmessage: (e: unknown) => void } }).self.onmessage({ data });
    for (const p of plan.page ?? []) later(p.at, () => send({ hidden: p.hidden }));
    send({ stream: `${plan.own ? SITE : 'https://stream.example.invalid'}/a/b/c/d/${plan.pointerOnly ? '#ask=pointer' : ''}` });
    for (;;) {
      await settle();
      let next: [number, { at: number; fn: () => void }] | null = null;
      for (const e of queue) if (!next || e[1].at < next[1].at) next = e;
      if (!next || next[1].at > plan.seconds * 1000) break;
      queue.delete(next[0]);
      now = next[1].at;
      next[1].fn();
    }
  } finally {
    Object.assign(globalThis, { fetch: real.fetch, setTimeout: real.setTimeout, clearTimeout: real.clearTimeout, setInterval: real.setInterval, self: real.self, __refuses: undefined, __drifted: undefined, __shown: undefined });
    Date.now = real.dateNow; performance.now = real.perf; Math.random = real.random; AbortSignal.timeout = real.limit;
    if (real.crypto) Object.defineProperty(globalThis, 'crypto', real.crypto);
  }
  return { looks, reads, shown, formats, steps, baselineBytes, asks, words, pointers, played, errors, told, snapshots, parts, view: bridge.view, most };
}
type Run = Awaited<ReturnType<typeof watch>>;

/** Every part the world wrote, up to a second before the end, reached the page once, in order. */
function whole(r: Run, seconds: number, from = -Infinity) {
  assert.deepEqual(r.errors, []);
  const got = r.played.map((p) => p.part.to / 1000).filter((end) => end > from), want = r.parts.filter((p) => p.at < seconds * 1000 - 2000 && p.end > from && p.end >= (got[0] ?? Infinity)).map((p) => p.end);
  assert.deepEqual(got.slice(0, want.length), want);
}
const gaps = (r: Run, from: number) => r.played.filter((p) => p.t > from).map((p, i, l) => (i ? p.t - l[i - 1].t : 0)).slice(1);
const SETTLED = 20_000;
/** Parts no further apart than this give no freeze: the page holds 0.6 s, and a freeze is 50 ms or more (#8086). */
const EVEN = 650;

test('A1: through an edge the page has each part within 250 ms of its being written; by the pointer alone, in twos and threes', async () => {
  const pointer = await watch({ seconds: 80, pointerOnly: true }), asked = await watch({ seconds: 80 });
  whole(pointer, 80); whole(asked, 80);
  assert.ok(gaps(pointer, SETTLED).filter((g) => g === 0).length > 30 && Math.max(...gaps(pointer, SETTLED)) > 900, 'the rule before: parts come together, over 0.9 s apart');
  const after = asked.played.filter((p) => p.t > SETTLED).map((p) => p.t - p.written);
  assert.ok(Math.max(...after) <= 250, `the latest came ${Math.max(...after)} ms after it was written`);
  assert.ok(Math.max(...gaps(asked, SETTLED)) < EVEN, `two parts are ${Math.max(...gaps(asked, SETTLED))} ms apart`);
  // what it costs: the pointer no more often than before, about one ask in thirty too early
  const rate = (l: number[]) => l.filter((t) => t > SETTLED).length / 60;
  assert.ok(rate(asked.pointers) <= 1, `${rate(asked.pointers)} pointer reads a second (${rate(pointer.pointers)} before)`);
  assert.ok(asked.asks.filter((a) => a.t > SETTLED && a.status === 404).length / 60 <= 0.1, 'at most 0.1 early asks a second (#8090)');
  // counted on the page
  assert.ok(asked.view.directAsks > 100);
  assert.equal(asked.view.askFallbacks, 0);
});

test('a few Souls walking: a pointer that says quiet for a moment past the newest part stops no ask', async () => {
  const r = await watch({ seconds: 80, sparse: true });
  whole(r, 80);
  assert.ok(Math.max(...gaps(r, SETTLED)) < EVEN, `two parts are ${Math.max(...gaps(r, SETTLED))} ms apart`);
});

test('?ask=pointer: nothing is asked for before the pointer names it', async () => {
  const r = await watch({ seconds: 30, pointerOnly: true });
  assert.ok(r.asks.every((a) => a.status === 200));
  assert.equal(r.view.directAsks, 0);
});

test('a part that is late is asked for again and got; one later than the waits gets five asks, spread, and comes by the pointer', async () => {
  const late = await watch({ seconds: 50, late: (end) => (end === 30_000 ? 400 : 0) });
  whole(late, 50);
  const n = late.parts.find((p) => p.end === 30_000)!.n, asks = late.asks.filter((a) => a.n === n);
  assert.ok(asks.length >= 2 && asks.length <= 5 && asks.at(-1)!.status === 200, `${asks.length} asks`);
  assert.ok(late.played.find((p) => p.part.number === n)!.t - late.parts.find((p) => p.n === n)!.at <= 350, 'got soon after it was there');

  const later = await watch({ seconds: 50, late: (end) => (end === 30_000 ? 3000 : 0) });
  whole(later, 50);
  const tried = later.asks.filter((a) => a.n === n && a.status === 404);
  assert.equal(tried.length, 5, 'at most five');
  assert.ok(tried.at(-1)!.t - tried[0].t >= 700, `over ${tried.at(-1)!.t - tried[0].t} ms`);
  assert.ok(later.asks.filter((a) => a.t > 40_000 && a.status === 200).length >= 18, 'and direct asks go on after it');
});

test('a world that falls behind by a second and stays there costs each viewer a handful of asks, not five a part', async () => {
  const r = await watch({ seconds: 90, late: (end) => (end >= 30_000 ? 1000 : 0) });
  whole(r, 90);
  assert.ok(r.asks.filter((a) => a.status === 404 && a.t >= 30_000 && a.t < 45_000).length <= 15, `${r.asks.filter((a) => a.status === 404 && a.t >= 30_000 && a.t < 45_000).length} early asks while it finds the new pace`);
  assert.ok(r.asks.filter((a) => a.status === 404 && a.t >= 45_000).length <= 5, 'and then about none');
  assert.ok(Math.max(...gaps(r, 60_000)) < EVEN, 'parts come evenly again');
});

test('a still world gets no direct ask', async () => {
  const r = await watch({ seconds: 60, still: (end) => end > 0 });
  assert.deepEqual(r.errors, []);
  assert.equal(r.asks.filter((a) => a.status === 404).length, 0);
});

test('a world that stops in the middle of an ask gets at most five for the part that never came, then none until it moves', async () => {
  const r = await watch({ seconds: 70, still: (end) => end > 30_000 && end <= 50_000 });
  whole(r, 70);
  assert.ok(r.asks.filter((a) => a.status === 404 && a.t >= 30_000 && a.t < 33_000).length <= 5);
  assert.equal(r.asks.filter((a) => a.t >= 33_000 && a.t < 50_000).length, 0, 'none while it is still');
  assert.ok(Math.max(...gaps(r, 55_000)) < EVEN, 'and the parts come evenly once it moves');
});

/** A line said in each part, its words in the part's words file. */
async function saying(plan: Plan) {
  (globalThis as { __events?: unknown }).__events = (r: { v: number; to: number }) => encode([new Map<number, unknown>([[1, 'souls:said'], [2, new Map<number, unknown>([[1, new Map([[21, [new Uint8Array(16).fill(3), r.v]]])], [2, 8000], [4, 1_000_000]])], [3, [new Uint8Array(16).fill(5), 1]], [4, r.to]])]);
  try { return await watch(plan); } finally { delete (globalThis as { __events?: unknown }).__events; }
}
test('a part here before its words file still gets its words: "not there" is final only once the pointer names the part', async () => {
  for (const ms of [40, 300, 1500, Infinity]) {
    const r = await saying({ seconds: 45, words: (end) => (end === 30_000 ? ms : 2) });
    whole(r, 45);
    const p = r.parts.find((x) => x.end === 30_000)!, said = r.played.find((x) => x.part.number === p.n)!;
    assert.equal(said.part.said![0].words, ms === Infinity ? null : `line ${p.v}`, `${ms} ms`);
    assert.ok(said.t - p.at < (ms === Infinity ? 0 : ms) + 1800, `${ms} ms: the part is shown after ${said.t - p.at} ms`);
    assert.ok(r.played.filter((x) => x.part.number !== p.n).every((x) => x.part.said![0].words !== null));
  }
});

test('a cache that keeps an early 404: direct asks are switched off and counted, and the pointer brings the rest', async () => {
  const clean = await watch({ seconds: 60 }), n = clean.asks.find((a) => a.status === 404)!.n;
  const r = await watch({ seconds: 60, keeps404: n });
  assert.deepEqual(r.errors, []);
  assert.equal(r.view.askFallbacks, 1);
  const off = r.asks.filter((a) => a.n === n + 1 || a.n === n).at(-1)!;
  assert.ok(off.n === n, 'nothing past the part it hides is asked for');
  assert.equal(r.told.at(-1)!.asked, r.told[r.told.findIndex((x) => x.fallbacks === 1)].asked, 'no direct ask after that');
});

test('a change of generation: asks stop at its end, the pointer crosses, and they go on in the new one', async () => {
  const r = await watch({ seconds: 80, generation: 60 });
  whole(r, 80);
  assert.equal(r.snapshots, 1, 'nothing is shown whole again');
  assert.equal(r.view.askFallbacks, 0, 'the safety net does not fire');
  const ends = r.parts.filter((p, i) => r.parts[i + 1] && r.parts[i + 1].gen !== p.gen && p.end > 20_000);
  assert.ok(ends.length >= 2);
  for (const e of ends) assert.ok(r.asks.filter((a) => a.gen === e.gen.id && a.n === e.n + 1).length <= 5);
  const last = r.parts.at(-1)!.gen.id;
  assert.ok(r.told.at(-1)!.asked > r.told[Math.floor(r.told.length / 2)].asked, 'asks go on');
  assert.ok(r.asks.filter((a) => a.gen === last && a.status === 200).length > 3);
});

test('a world replaced while an ask is out: the new one is shown from its baseline and asked for in its own numbers', async () => {
  for (const replacedAt of [30_000, 30_140, 30_300]) {
    const r = await watch({ seconds: 60, replacedAt, trip: (n) => (n > 60 ? 200 : 50) });
    assert.deepEqual(r.errors, []);
    assert.equal(r.snapshots, 2, 'the old world, then the new');
    const fresh = r.parts.at(-1)!.gen.id, then = r.played.filter((p) => p.part.to / 1000 > 32_000);
    assert.deepEqual(then.map((p) => p.part.number), then.map((_, i) => then[0].part.number + i), 'each part once, in order');
    assert.ok(r.asks.filter((a) => a.gen !== fresh && a.t > 34_000).length === 0, 'nothing more of the old one');
    assert.ok(Math.max(...gaps(r, 50_000)) < EVEN);
  }
});

test('a slow answer: the pointer does not bring the part a second time, and each is played once', async () => {
  const r = await watch({ seconds: 60, trip: (n) => (n % 10 === 0 ? 900 : 50) });
  whole(r, 60);
  assert.equal(new Set(r.played.map((p) => p.part.number)).size, r.played.length);
  assert.ok(r.asks.filter((a) => a.n === 70).length <= 1, 'asked for once');
});

test('a hidden tab asks for nothing; shown again, the pointer comes first and there is no burst', async () => {
  const r = await watch({ seconds: 110, page: [{ at: 30_000, hidden: true }, { at: 90_000, hidden: false }] });
  assert.deepEqual(r.errors, []);
  assert.equal(r.asks.filter((a) => a.t > 30_100 && a.t < 90_000).length + r.pointers.filter((t) => t > 30_100 && t < 90_000).length, 0);
  assert.equal(r.pointers.find((t) => t >= 90_000), 90_000, 'the pointer at once');
  assert.ok(r.asks.filter((a) => a.status === 404 && a.t >= 90_000 && a.t < 95_000).length <= 5);
  const times = r.asks.filter((a) => a.t > 90_000).map((a) => `${a.gen}/${a.n}`);
  assert.equal(new Set(times).size >= times.length - 5, true, 'no part is asked for over and over');
  assert.ok(Math.max(...gaps(r, 100_000)) < EVEN, 'and the stream is even again');
});

test('a machine whose clock is wrong by seconds, either way, or that is put right, is served the same', async () => {
  for (const [name, skew] of [['7 s fast', () => 7000], ['7 s slow', () => -7000], ['put right by 4 s', (t: number) => (t > 30_000 ? 0 : -4000)], ['put back by 4 s', (t: number) => (t > 30_000 ? 0 : 4000)]] as const) {
    const r = await watch({ seconds: 80, skew });
    whole(r, 80);
    assert.ok(Math.max(...r.played.filter((p) => p.t > 55_000).map((p) => p.t - p.written)) <= 300, `${name}: ${Math.max(...r.played.filter((p) => p.t > 55_000).map((p) => p.t - p.written))} ms`);
    assert.ok(r.asks.filter((a) => a.status === 404).length <= 20, `${name}: ${r.asks.filter((a) => a.status === 404).length} early asks in 80 s`);
  }
});

/** The reads made in the minute from `from` (ms), all of them and those of the part written as the world's `v`th. */
const minute = (r: Run, from: number, v: number) => {
  const l = r.reads.filter((x) => x.t >= from && x.t < from + 60_000), p = r.parts.find((x) => x.v === v)!;
  return { all: l.length, part: l.filter((x) => x.file.endsWith(`${p.gen.id}/${p.n}`)).length, baselines: l.filter((x) => x.file.endsWith('/baseline')).length };
};
/** What is shown never goes back: each whole picture and each part is no older than the last. */
function neverBack(r: Run) {
  const l = [...r.shown.map((s) => ({ t: s.t, v: s.v })), ...r.played.map((p) => ({ t: p.t, v: r.parts.find((x) => x.end * 1000 === p.part.to)!.v }))].sort((a, b) => a.t - b.t);
  for (let i = 1; i < l.length; i++) assert.ok(l[i].v >= l[i - 1].v, `at ${l[i].t} ms the page shows ${l[i].v} after ${l[i - 1].v}`);
}

test('#8808 a part this page\'s own copy cannot play: it moves again within seconds, from a new baseline', async () => {
  for (const pointerOnly of [false, true]) {
    const V = 60, r = await watch({ seconds: 110, pointerOnly, refuses: (v, copy) => v === V && copy === 1 });
    const at = r.parts.find((p) => p.v === V)!.at, next = r.played.find((p) => p.part.to / 1000 === r.parts.find((q) => q.v === V)!.end)!;
    // up to 4 s of it a wait of random length, so the viewers of a world do not all ask for its baseline at once
    assert.ok(next && next.t - at < 5000, `the part is shown ${next?.t - at} ms after it was written`);
    const n = minute(r, at, V);
    assert.equal(n.baselines, 1, 'one new baseline');
    assert.ok(n.part <= 3, `${n.part} reads of the refused part`);
    assert.equal(r.errors.length, 1);
    assert.equal(r.steps.length, 0, 'never out of step');
    assert.equal(new Set(r.played.map((p) => p.part.to)).size, r.played.length, 'no part is shown twice');
    assert.deepEqual(r.played.map((p) => p.part.to / 1000).filter((end) => end >= next.part.to / 1000).slice(0, 100), r.parts.filter((p) => p.v >= V).map((p) => p.end).slice(0, 100), 'and none is missed');
    neverBack(r);
  }
});

test('#8808 a part nobody can play: one new baseline, then out of step and ever fewer reads until the next generation, which plays at once', async () => {
  // a generation each 60 s; the part is 10 s into one, so 50 s pass before the next
  const V = 120 + 10 + 20, r = await watch({ seconds: 150, generation: 120, refuses: (v) => v === V });
  const bad = r.parts.find((p) => p.v === V)!, fresh = r.parts.find((p) => p.gen !== bad.gen && p.v > V)!;
  const n = minute(r, bad.at, V);
  assert.ok(n.part <= 4, `${n.part} reads of the refused part in a minute`);
  assert.equal(n.baselines, 2, 'a new copy once, and the next generation\'s');
  assert.equal(r.steps.length, 1, 'it says once that it is out of step');
  // the second time the part can come in a joined object, and is then read on its own before it is given up
  assert.ok(r.errors.length <= 3, r.errors.join());
  // the baseline's words are never there in this world, and are asked for on their own (late-words.ts)
  const quiet = r.reads.filter((x) => x.t > r.steps[0]! + 1000 && x.t < fresh.at && !x.file.endsWith('/baseline.text'));
  assert.ok(quiet.length <= 25, `${quiet.length} reads while it waits`);
  assert.ok(quiet.every((x) => x.file.endsWith('/pointer')), `the pointer alone, not ${[...new Set(quiet.map((x) => x.file))]}`);
  const back = r.played.find((p) => p.part.to / 1000 >= fresh.end)!;
  assert.ok(back.t - fresh.at <= 12_000, `moving ${back.t - fresh.at} ms after the next generation began`);
  assert.equal(r.view.outOfStep, undefined, 'and it no longer says so');
  neverBack(r);
});

test('#8808 a copy that is not what the hand-off says it is: the new generation\'s baseline is taken, once', async () => {
  // refused at the first part of the next generation, as a copy that went wrong unseen is
  const r = await watch({ seconds: 100, generation: 60, refuses: (v, copy) => v === 61 && copy === 1 });
  const at = r.parts.find((p) => p.v === 61)!.at;
  assert.equal(r.errors.length, 1);
  assert.ok(r.played.find((p) => p.t > at && p.part.number === 0)!.t - at < 5000, 'the same random wait, then at once');
  const g = r.parts.find((p) => p.v === 61)!.gen.id;
  assert.equal(r.reads.filter((x) => x.file.endsWith(`${g}/baseline`)).length, 2, 'the first bytes at the crossing, then the baseline once');
  neverBack(r);
});

test('#8808 the pages of a world that all meet a bad part do not ask for its baseline at the same moment', async () => {
  // the part as written, the first of a generation, and a hand-off that does not fit: 60 pages each, alike but for their chances
  for (const [v, generation, drifts] of [[60, undefined, false], [61, 60, false], [61, 60, true]] as const) {
    const asked: number[] = [];
    for (let seed = 1; seed <= 60; seed++) {
      const r = await watch({ seconds: 37, seed, generation, ...(drifts ? { drifted: (copy: number) => copy === 1 } : { refuses: (x: number, copy: number) => x === v && copy === 1 }) }), p = r.parts.find((x) => x.v === v)!;
      const whole = r.reads.filter((x) => x.t > p.at && x.file.endsWith(`${p.gen.id}/baseline`)).at(-1)!;
      asked.push(whole.t - p.at);
    }
    const most = Math.max(...asked.map((t) => asked.filter((x) => x >= t && x < t + 250).length));
    assert.ok(most <= 12, `${most} of 60 pages ask within one 250 ms`);
    assert.ok(Math.max(...asked) < 5000 && Math.max(...asked) - Math.min(...asked) > 3000, `from ${Math.min(...asked)} to ${Math.max(...asked)} ms`);
  }
});

test('#8808 a page hidden on a format it cannot read asks for nothing until it is shown', async () => {
  const r = await watch({ seconds: 120, opened: 9, page: [{ at: 5000, hidden: true }, { at: 100_000, hidden: false }] });
  assert.equal(r.reads.filter((x) => x.t > 16_000 && x.t < 100_000).length, 0, 'but the try it was waiting for');
  assert.equal(r.formats.filter((t) => t > 16_000 && t < 100_000).length, 0, 'and is not told to reload');
  assert.ok(r.reads.some((x) => x.t >= 100_000 && x.t < 102_000), 'shown again, it looks at once');
});

test('#8808 a slow spell of three seconds on a good line costs a few uneven parts, not half a minute of them', async () => {
  // six parts in a row that take 700 ms each, on a line of 50
  for (const from of [60, 70, 80]) {
    const r = await watch({ seconds: 100, trip: (n) => (n >= from && n < from + 6 ? 700 : 50) });
    const after = gaps(r, r.played.find((p) => p.part.number === from + 7)!.t).filter((g) => g > 650).length;
    assert.ok(after <= 4, `${after} uneven parts after a spell at part ${from}`);
    whole(r, 100);
  }
});

test('#8808 parts that are refused one after another from each fresh copy cost three baselines a generation, no more', async () => {
  const r = await watch({ seconds: 100, refuses: (v, copy) => v === 40 + 5 * copy });
  assert.equal(minute(r, 20_000, 45).baselines, 3);
  assert.equal(r.steps.length, 1);
});

test('#8808 a generation in a format this page cannot read: one small read of it, then the pointer alone ever less often', async () => {
  const r = await watch({ seconds: 150, generation: 60, format: { at: 60_000, format: 9 } });
  const from = r.formats[0]!;
  assert.ok(from < 100_000, `refused at ${from} ms`);
  const late = r.reads.filter((x) => x.t > from && x.file.endsWith('/baseline')), gens = new Set(r.parts.filter((p) => p.end >= 60_000).map((p) => p.gen.id)).size;
  assert.ok(late.length <= gens, `${late.length} reads of ${gens} baselines`);
  assert.ok(r.baselineBytes < 32 * 1024, `${r.baselineBytes} bytes of baselines, each 1 MB`);
  const l = r.reads.filter((x) => x.t > from && x.t <= from + 60_000);
  // but for the words a node still lacks, which are read again by a pace of their own (#7986), with chance in it
  const own = l.filter((x) => !x.file.endsWith('/baseline.text'));
  assert.ok(own.length <= 20, `${own.length} reads in a minute`);
  assert.equal(r.view.reloading, 9, 'the page was told');
});

test('#8808 a page opened on a format it cannot read takes a kilobyte of its baseline, not all of it, and waits', async () => {
  const r = await watch({ seconds: 60, opened: 9 });
  assert.ok(r.baselineBytes <= 1024, `${r.baselineBytes} bytes of a 1 MB baseline`);
  assert.equal(r.reads.filter((x) => x.file.endsWith('/baseline')).length, 1);
  assert.ok(r.formats.length > 3, 'told at each try, so a later reload can be made');
  assert.ok(r.reads.length <= 35, `${r.reads.length} reads in a minute`);
  assert.equal(r.snapshots, 0);
});

test('#8808 two caches that disagree about quiet: a part that never comes is still asked for at most five times', async () => {
  const r = await watch({ seconds: 70, disagree: true, still: (end) => end > 30_000 && end <= 50_000 });
  const tries = new Map<string, number>();
  for (const a of r.asks) if (a.status === 404 && a.t >= 30_000 && a.t < 50_000) tries.set(`${a.gen}/${a.n}`, (tries.get(`${a.gen}/${a.n}`) ?? 0) + 1);
  assert.ok(Math.max(0, ...tries.values()) <= 5, `${Math.max(...tries.values())} asks`);
});

test('#8808 a clock put back by an hour does not stop the pointer\'s reads', async () => {
  const r = await watch({ seconds: 80, pointerOnly: true, skew: (t) => (t > 30_000 ? -3_600_000 : 0) });
  whole(r, 80);
  assert.ok(Math.max(...r.pointers.map((t, i) => t - (r.pointers[i - 1] ?? 0))) < 2000);
});

test('#8808 a line too slow for one ask at a time goes back to the pointer, and tries again every half minute', async () => {
  const r = await watch({ seconds: 110, line: 700 }), pointer = await watch({ seconds: 110, line: 700, pointerOnly: true });
  const age = (x: Run) => { const l = x.played.filter((p) => p.t > 40_000).map((p) => p.t - p.written); return l.reduce((a, b) => a + b, 0) / l.length; };
  assert.ok(age(r) <= age(pointer) + 60, `${Math.round(age(r))} ms old on average, ${Math.round(age(pointer))} by the pointer alone`);
  assert.ok(r.told.at(-1)!.asked >= 1 && r.told.at(-1)!.asked <= 10, `${r.told.at(-1)!.asked} direct asks`);
  assert.deepEqual(r.errors, []);
});

test('the past: a seek and a read ahead ask for the history\'s own files, and nothing is asked for after them', async () => {
  const real = { fetch: globalThis.fetch, setTimeout: globalThis.setTimeout, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self };
  const asked: string[] = [], timers: number[] = [], DAY = 86_400_000_000;
  try {
    const answered = new Promise<void>((ok) => { Object.assign(globalThis, {
      self: { onmessage: null, postMessage: () => ok() },
      setTimeout: (_: () => void, ms = 0) => timers.push(ms), setInterval: (_: () => void, ms: number) => timers.push(ms),
      fetch: async (u: URL) => {
        asked.push(u.pathname.replace('/w/history/', ''));
        if (u.pathname.endsWith('/index')) return new Response(encode(new Map([[3, [[0, new TextEncoder().encode('bundles/00000000/0'), new Uint8Array(32)]]]])) as BodyInit);
        return new Response(null, { status: 404 });
      },
    }); });
    await import(new URL('../history-worker.ts', import.meta.url).href);
    const send = (data: unknown) => (globalThis as unknown as { self: { onmessage: (e: unknown) => void } }).self.onmessage({ data });
    send({ base: 'https://stream.example.invalid/w/history/', seq: 1, at: 5_000_000, now: DAY / 2 });
    await answered;
    send({ base: 'https://stream.example.invalid/w/history/', seq: 2, at: 5_000_000, now: DAY / 2, ahead: true });
    for (let k = 0; k < 20; k++) await new Promise<void>((r) => setImmediate(r));
  } finally { Object.assign(globalThis, real); }
  assert.ok(asked.length >= 3);
  assert.deepEqual([...new Set(asked)].sort(), ['bundles/00000000/0', 'bundles/00000000/index', 'header'], 'no pointer and no part');
  assert.deepEqual(timers, [], 'and it waits for nothing');
});

/** Where the page goes on to a new generation: ms since the part before it, since its first part was written, and the
 *  requests a cache passes on to the origin from the old one's last part to then: parts not there, and its own pointer. */
const turns = (r: Run) => r.played.flatMap((p, i) => (i && p.part.number === 0 ? [{ gap: p.t - r.played[i - 1]!.t, late: p.t - p.written,
  origin: r.asks.filter((a) => a.status === 404 && a.t > r.played[i - 1]!.t && a.t <= p.t).length + r.looks.filter((t) => t > r.played[i - 1]!.t && t <= p.t).length }] : []));

test('#8096 a change of generation is on time: the origin\'s pointer is asked for where the last generation ended, and no part that will never be', async () => {
  const r = await watch({ seconds: 340, generation: 60 }), [first, ...rest] = turns(r);
  whole(r, 340);
  assert.equal(rest.length, 10);
  assert.ok(rest.every((t) => t.late <= 250 && t.gap < EVEN), rest.map((t) => `${t.gap} ms after the part before, ${t.late} after it was written`).join('; '));
  assert.ok(rest.every((t) => t.origin <= 2), `the origin is asked ${rest.map((t) => t.origin).join(', ')} times at each`);
  assert.ok(first!.late <= 600, `the first, whose place the page cannot know: ${first!.late} ms`);
  assert.ok(first!.origin <= 4, `${first!.origin} requests at the origin`);
  assert.equal(r.view.askFallbacks, 0, 'the safety net stays off');
  // counted on the page
  assert.ok(r.view.originLooks >= 9 && r.view.originLooks <= 10, `${r.view.originLooks} reads of the origin's pointer`);
  assert.equal(r.view.lateTurns, first!.late > 290 ? 1 : 0);
});

test('#8096 a generation that ends sooner or later than the last: found as it was before, by the edge\'s pointer, with no more than five requests at the origin', async () => {
  const r = await watch({ seconds: 250, generation: 60, counts: [60, 40, 75, 60, 60, 61, 60] }), all = turns(r);
  whole(r, 250);
  assert.ok(all.length >= 6);
  // none does while a world runs; the read is for the count alone, so that a part that is only late never waits for the origin
  assert.ok(all.every((t) => t.late <= 1500 && t.origin <= 5), all.map((t) => `${t.late} ms, ${t.origin}`).join('; '));
  assert.equal(r.view.askFallbacks, 0);
});

test('#8096 a world slow to name its next generation: the origin\'s pointer at most five times, spread', async () => {
  const r = await watch({ seconds: 150, generation: 60, rollover: 2000 });
  assert.deepEqual(r.errors, []);
  for (const c of r.parts.filter((p, i) => i && p.n === 0)) {
    const l = r.looks.filter((t) => t > c.at - 1500 && t < c.at + 4000);
    assert.ok(l.length <= 5, `${l.length} reads`);
  }
  assert.ok(turns(r).length >= 3, 'and it goes on');
});

test('#8096 the viewers of a world do not ask the origin at the same moment', async () => {
  const at: number[] = [];
  for (let seed = 1; seed <= 60; seed++) {
    const r = await watch({ seconds: 40, seed, generation: 30, line: 50 }), last = r.parts.filter((p) => p.n === 29)[1]!;
    at.push(r.looks.find((t) => t > last.at && t < last.at + 1000)! - last.at);
  }
  assert.ok(at.every((t) => t > 0), 'each asks');
  const most = Math.max(...at.map((t) => at.filter((x) => x >= t && x < t + 50).length));
  assert.ok(most <= 28, `${most} of 60 pages ask within one 50 ms, from ${Math.min(...at)} to ${Math.max(...at)} ms after the last part`);
});

test('#8096 a world read from its own origin: a change costs no request for a part that will never be', async () => {
  const still = await watch({ seconds: 200, own: true }), r = await watch({ seconds: 200, own: true, generation: 60 }), all = turns(r);
  whole(r, 200);
  assert.ok(all.slice(1).every((t) => t.late <= 250), all.map((t) => t.late).join(', '));
  const of = (x: Run, what: RegExp) => x.reads.filter((y) => what.test(y.file)).length;
  assert.ok(of(r, /\/(pointer|\d+)$/) <= of(still, /\/(pointer|\d+)$/), 'pointers and parts: as many as with no change');
  assert.equal(of(r, /\/baseline$/) - of(still, /\/baseline$/), all.length, 'and the first bytes of each new baseline');
});

test('#8096 a new generation in a format this page cannot read plays nothing, and the next it can read plays', async () => {
  const r = await watch({ seconds: 170, generation: 60, format: { at: 55_000, until: 85_000, format: 9 } });
  const bad = r.parts.find((p) => p.gen.id === r.parts.find((x) => x.n === 0 && x.end >= 55_000)!.gen.id)!, next = r.parts.find((p) => p.n === 0 && p.at > bad.at)!;
  assert.ok(r.formats.length > 0);
  assert.equal(r.played.filter((p) => p.t >= bad.at && p.t < next.at).length, 0);
  const back = r.played.find((p) => p.t >= next.at)!;
  assert.ok(back && back.t - next.at < 12_000, `${back?.t - next.at} ms after it began`);
});

test('#8096 an origin that never answers holds a change up for its second, no more', async () => {
  const r = await watch({ seconds: 340, generation: 60, origin: Infinity }), all = turns(r);
  whole(r, 340);
  assert.ok(all.every((t) => t.gap < 1650), `${all.map((t) => t.gap).join(', ')} ms between two parts`);
  assert.ok(r.looks.length >= 6 && all.length >= 10, `${r.looks.length} reads, ${all.length} changes`);
});

test('#8096 parts that are late away from a change never wait for the origin, however slow it is', async () => {
  // one part in thirty is late, in the part of a first generation before its likely end
  for (const line of ['steady', 'jitter']) for (const by of [150, 300]) {
    const run = async (origin: number) => {
      let k = 3;
      const chance = () => (k = (k * 16807) % 2147483647) / 2147483647;
      const r = await watch({ seconds: 110, origin, late: (end) => (end % 15_000 === 0 ? by : 0), ...(line === 'jitter' ? { line: 90, vary: () => (2 * chance() - 1) * 80 } : {}) });
      whole(r, 110);
      return r;
    };
    const usual = await run(180), most = Math.max(...gaps(usual, SETTLED));
    assert.ok(most <= by + 850, `${line}, ${by} ms late: ${most} ms between two parts`);
    for (const origin of [700, Infinity]) {
      const r = await run(origin);
      assert.deepEqual(gaps(r, SETTLED), gaps(usual, SETTLED), `${line}, ${by} ms late, the origin ${origin === 700 ? 'takes 0.7 s' : 'silent'}`);
      assert.equal(r.looks.length, 0);
    }
  }
});

test('#8096 a world\'s first change of generation is on time too, though no pointer has said where it comes', async () => {
  const r = await watch({ seconds: 150, generation: 240 }), [first] = turns(r);
  whole(r, 150);
  assert.ok(first!.late <= 250 && first!.gap < EVEN, `${first!.gap} ms after the part before, ${first!.late} after it was written`);
  assert.ok(first!.origin <= 2, `${first!.origin} requests at the origin`);
  assert.equal(r.view.lateTurns, 0);
  // the guess is wrong: one read of the origin's pointer, and the parts go on as they did
  const on = await watch({ seconds: 150 });
  whole(on, 150);
  assert.equal(on.looks.length, 1);
  assert.ok(Math.max(...gaps(on, SETTLED)) < EVEN);
});
