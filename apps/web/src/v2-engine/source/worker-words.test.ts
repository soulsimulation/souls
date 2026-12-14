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
  snapshot() { const s = globalThis.__snapshot; return typeof s === 'function' ? s(this.last) : s; }
  samples() { return '[]'; }
  events() { return globalThis.__events(this.last); }
  publicHash() { return 'state'; }
  cross() { this.n = 0; }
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

// #7986, the reader's half: a part's words file holds only the words new to a reader, so the page must get each one it
// needs, but never wait for one or go back for one. A stand-in stream whose words reads answer as each test says.
type Answer = Uint8Array | 'cut' | 'down' | number;
const enc = (rows: [unknown, string][]) => encode(rows.map(([ref, w]) => [ref, new TextEncoder().encode(w)]));
/** A 200 whose body breaks off after its first bytes. */
const cutBody = () => { let sent = false; return new Response(new ReadableStream({ pull(c) { if (sent) c.error(new TypeError('terminated')); else { sent = true; c.enqueue(new Uint8Array([0x81])); } } })); };
let streams = 0;

/** Plays a stream whose Soul has the name `nameAt(part)` and changes in the parts `changes` says. `textOf` answers
 *  `<n>.text`, `baseline.text` (n = -1) and that of the generation it crosses to (n = -2) at its `ask`th read. `run` moves the stream on and looks at what was posted. */
async function stream(o: {
  first: number | null; nameAt: (n: number) => unknown; changes: (n: number) => boolean; textOf: (n: number, ask: number) => Answer;
}, run: (s: { parts: PartRec[]; errors: string[]; shown: () => string | null | undefined; snapshots: () => number; newest: (n: number) => void; cross: () => void;
  until: (what: () => boolean, ms?: number) => Promise<boolean>; asks: Map<number, number>; }) => Promise<void>) {
  const g = globalThis as unknown as Record<string, unknown>;
  const node = (n: number) => new Map<number, unknown>([[1, SOUL], [2, 'body'], [6, new Map([[30, new Map([[21, o.nameAt(n)]])]])]]);
  let newest = o.first, crossed = false, snapshots = 0, shown: string | null | undefined;
  g.__query = (q: Uint8Array, last: number) => {
    const m = decode(q, { useMaps: true }) as Map<number, unknown>;
    if (m.get(1) === 5) return encode(o.changes(last) ? [[SOUL, 0]] : []);
    if (m.get(1) === 7) return encode((m.get(2) as unknown[]).map(() => node(last)));
    return encode(node(last));
  };
  g.__snapshot = (last: number) => encode([node(last)]);
  g.__events = () => encode([]);
  const baseline = encode(new Map([[3, new Map([[1, 0]])], [99, new Map([[1, ++streams]])]]));
  const generation = createHash('sha256').update(baseline).digest('hex'), second = 'e'.repeat(64);
  const pointer = () => {
    const to = ((newest ?? -1) + 1) * PERIOD_US, id = crossed ? second : generation;
    return JSON.stringify({ newest: crossed ? null : newest, newestTo: to, period: PERIOD_US, anchorWorld: to, anchorWallMs: Date.now(), header: 'h', baseline: id, generation: id,
      ...(crossed ? { legacyNext: newest! + 1, legacyVersion: newest! + 1, legacyHash: 'state', handoffFrom: generation } : {}) });
  };
  const g0 = `/a/b/c/d/g/${generation}/`, asks = new Map<number, number>();
  const words = (n: number) => {
    const ask = (asks.get(n) ?? 0) + 1;
    asks.set(n, ask);
    const a = o.textOf(n, ask);
    if (a === 'down') throw new TypeError('fetch failed');
    return a === 'cut' ? cutBody() : typeof a === 'number' ? new Response(null, { status: a }) : new Response(a as BodyInit);
  };
  const parts: PartRec[] = [], errors: string[] = [], polls: (() => Promise<void>)[] = [];
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: g.self };
  let on = true, polling: Promise<void> = Promise.resolve();
  try {
    globalThis.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname;
      if (path === '/a/b/c/d/pointer') return new Response(pointer());
      if (path === '/a/headers/h') return new Response('header');
      if (path === `${g0}baseline`) return new Response(baseline as BodyInit);
      const f = path.startsWith(g0) ? path.slice(g0.length) : '';
      if (f === 'baseline.text') return words(-1);
      if (path === `/a/b/c/d/g/${second}/baseline.text`) return words(-2);
      if (!/^\d+(\.text)?$/.test(f) || Number.parseInt(f, 10) > (newest ?? -1)) return new Response(null, { status: 404 });
      return f.endsWith('.text') ? words(Number.parseInt(f, 10)) : new Response(f);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    const see = (nodes: { name?: string | null }[]) => { for (const n of nodes) shown = n.name; };
    g.self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; p: PartRec; s: SnapshotRec; message: string }) => {
        if (m.t === 'part') { parts.push(m.p); see(m.p.nodes); }
        else if (m.t === 'snapshot') { snapshots++; see(m.s.nodes); }
        else if (m.t === 'error') errors.push(m.message);
      },
    };
    await import(new URL(`./worker.ts?late-${streams}`, import.meta.url).href);
    (g.self as { onmessage: (e: unknown) => void }).onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    polling = (async () => { while (on) { await polls[0]?.(); await new Promise((r) => setTimeout(r, 10)); } })();
    const until = async (what: () => boolean, ms = 6000) => { const end = Date.now() + ms; while (!what() && Date.now() < end) await new Promise((r) => setTimeout(r, 5)); return what(); };
    await run({ parts, errors, shown: () => shown, snapshots: () => snapshots, newest: (n) => { newest = n; }, cross: () => { crossed = true; }, until, asks });
  } finally {
    on = false;
    await polling;
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    g.self = before.self;
  }
}
const WREN = id(2, 3), NONE = enc([]), ORIEL = enc([[NAME, 'Oriel']]);
const renamedAt = (k: number) => ({ nameAt: (n: number) => (n >= k ? WREN : NAME), changes: (n: number) => n === k });

test('#7986 a words file cut off in its body is read again, not taken as no words: live, its part has the name', async () => {
  await stream({ first: 6, ...renamedAt(3), textOf: (n, ask) => (n === -1 ? ORIEL : n !== 3 ? NONE : ask === 1 ? 'cut' : enc([[WREN, 'Wren']])) }, async (s) => {
    assert.ok(await s.until(() => s.parts.at(-1)?.number === 6), 'every part is played');
    assert.equal(s.parts.find((p) => p.number === 3)?.nodes[0]?.name, 'Wren');
    assert.deepEqual(s.errors, []);
  });
});

test('#7986 the same in a catch-up: the page goes live, and has the name with a later part', async () => {
  await stream({ first: 200, ...renamedAt(20), textOf: (n, ask) => (n === -1 ? ORIEL : n !== 20 ? NONE : ask === 1 ? 'cut' : enc([[WREN, 'Wren']])) }, async (s) => {
    assert.ok(await s.until(() => s.parts.at(-1)?.number === 200), 'the page goes live');
    let newest = 200;
    assert.ok(await s.until(() => { if (s.parts.at(-1)?.number === newest) s.newest(++newest); return s.shown() === 'Wren'; }), `the name comes (shown: ${s.shown()})`);
  });
});

for (const [how, bad] of [['always answers 503', 503], ['is not there', 404], ['always breaks off', 'cut']] as const) {
  test(`#7986 a words file that ${how}: a live page plays on, never goes back, and has the words when they come`, async () => {
    let mended = false;
    await stream({ first: 2, ...renamedAt(3), textOf: (n) => (n === -1 ? ORIEL : n !== 3 ? NONE : mended ? enc([[WREN, 'Wren']]) : bad) }, async (s) => {
      assert.ok(await s.until(() => s.parts.at(-1)?.number === 2));
      s.newest(8);
      assert.ok(await s.until(() => s.parts.at(-1)?.number === 8, 3000), `it plays past the part (at ${s.parts.at(-1)?.number})`);
      assert.equal(s.snapshots(), 1, 'the baseline is put in place once');
      assert.deepEqual(s.parts.map((p) => p.number), [0, 1, 2, 3, 4, 5, 6, 7, 8], 'each part once');
      mended = true;
      const asked = s.asks.get(3)!;
      assert.ok(await s.until(() => s.asks.get(3)! > asked, 8000), 'it is asked for again');
      await new Promise((r) => setTimeout(r, 20));
      s.newest(9);
      assert.ok(await s.until(() => s.parts.at(-1)?.number === 9));
      assert.equal(s.shown(), 'Wren', 'the page has the name, though its Soul did not change in a part');
    });
  });

  test(`#7986 a words file that ${how}: a joining page still goes live`, async () => {
    await stream({ first: 200, ...renamedAt(20), textOf: (n) => (n === -1 ? ORIEL : n !== 20 ? NONE : bad) }, async (s) => {
      assert.ok(await s.until(() => s.parts.at(-1)?.number === 200, 3000), 'it reaches the newest part');
      assert.equal(s.snapshots(), 2, 'the baseline, then the catch-up');
    });
  });
}

test('#7986 while one words file keeps failing it is asked for ever less often', async () => {
  await stream({ first: 2, ...renamedAt(1), textOf: (n) => (n === -1 ? ORIEL : n === 1 ? 503 : NONE) }, async (s) => {
    let newest = 2;
    await s.until(() => { if (s.parts.at(-1)?.number === newest) s.newest(++newest); return false; }, 4000);
    assert.ok(newest > 20, `the page plays on (${newest})`);
    assert.ok(s.asks.get(1)! >= 3 && s.asks.get(1)! < 20, `asked ${s.asks.get(1)} times in 4 s`);
  });
});

test('#7986 words restored after a hide reach an open page whose Soul does not change', async () => {
  await stream({ first: 2, nameAt: () => NAME, changes: () => false, textOf: (n) => (n === 5 ? ORIEL : NONE) }, async (s) => {
    assert.ok(await s.until(() => s.parts.at(-1)?.number === 2));
    assert.equal(s.shown(), null, 'joined while its name is hidden');
    for (let n = 3; n <= 7; n++) { s.newest(n); assert.ok(await s.until(() => s.parts.at(-1)?.number === n)); await new Promise((r) => setTimeout(r, 10)); }
    assert.equal(s.shown(), 'Oriel');
    assert.equal(s.parts.filter((p) => p.nodes.length).length, 1, 'said once, not with every part');
  });
});

test("#7986 a baseline's words refused once are read again before its picture is shown; refused for good, the page goes live", async () => {
  await stream({ first: 2, nameAt: () => NAME, changes: () => false, textOf: (n, ask) => (n !== -1 ? NONE : ask === 1 ? 503 : ORIEL) }, async (s) => {
    assert.ok(await s.until(() => s.parts.at(-1)?.number === 2));
    assert.equal(s.shown(), 'Oriel');
  });
  await stream({ first: 2, nameAt: () => NAME, changes: () => false, textOf: (n) => (n !== -1 ? NONE : 503) }, async (s) => {
    assert.ok(await s.until(() => s.parts.at(-1)?.number === 2, 3000), 'live without them');
  });
});

for (const [what, first] of [['that has written no part', null], ['that has gone still', 2]] as const) {
  test(`#7986 a still world ${what}: its baseline's words fail three times by the network, and its names are shown when they come, with no part`, async () => {
    await stream({ first, nameAt: () => NAME, changes: () => false, textOf: (n, ask) => (n !== -1 ? NONE : ask <= 3 ? 'down' : ORIEL) }, async (s) => {
      assert.ok(await s.until(() => s.shown() === 'Oriel', 5000), `the name is shown (shown: ${s.shown()}, asked ${s.asks.get(-1)} times)`);
      assert.deepEqual(s.parts.map((p) => p.number), first === null ? [] : [0, 1, 2], 'no part was needed');
      const was = s.snapshots();
      await new Promise((r) => setTimeout(r, 300));
      assert.equal(s.snapshots(), was, 'shown once, not again and again');
    });
  });
}

test('#7986 a world that goes on writing parts is never shown whole again for late words: they come with a part', async () => {
  await stream({ first: 2, ...renamedAt(1), textOf: (n, ask) => (n === -1 ? ORIEL : n !== 1 ? NONE : ask <= 4 ? 503 : enc([[WREN, 'Wren']])) }, async (s) => {
    let newest = 2;
    assert.ok(await s.until(() => { if (s.parts.at(-1)?.number === newest) s.newest(++newest); return s.shown() === 'Wren'; }));
    assert.equal(s.snapshots(), 1, 'the baseline only');
  });
});

test('#7986 a words file that is never there is made good at a hand-off, by the new baseline\'s words', async () => {
  await stream({ first: 3, ...renamedAt(1), textOf: (n) => (n === -2 ? enc([[WREN, 'Wren']]) : n === -1 ? ORIEL : n === 1 ? 404 : NONE) }, async (s) => {
    const random = Math.random;
    Math.random = () => 0.02; // short waits
    try {
      assert.ok(await s.until(() => s.asks.get(1)! >= 12, 8000), `asked for again as long as its generation lasts (${s.asks.get(1)})`);
      s.cross();
      assert.ok(await s.until(() => s.shown() === 'Wren'), `shown: ${s.shown()}`);
    } finally { Math.random = random; }
  });
});
