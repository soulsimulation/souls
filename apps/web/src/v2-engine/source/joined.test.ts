// #5239: a page that joins a world's stream reads a generation's parts and their words in a few joined objects, not one
// read a file, and plays each part exactly as before. The objects end at a cut-off every page shares; the few parts
// after it are read on their own. The page's worker (worker.ts) runs here on a stand-in for the
// replica WASM that records each part it is given, and a stream served from memory. No build needed.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { registerHooks } from 'node:module';
import type { AddressInfo } from 'node:net';
import { test } from 'node:test';
import { encode } from 'cborg';
import { PERIOD_US } from './clock.ts';
import { JoinedError, readJoined } from './joined.ts';

// The stand-in replica: part n's file holds the text `n`; it plays them in order and keeps what it was given.
const fake = `data:text/javascript,${encodeURIComponent(`
const text = (b) => new TextDecoder().decode(b);
export default async function init() { globalThis.__joined.log.push('init'); await new Promise((r) => setTimeout(r, 20)); globalThis.__joined.log.push('ready'); }
export const readPointer = (b) => text(b);
export class StreamPlayer {
  static fromBaseline() { return new StreamPlayer(); }
  constructor() { this.n = 0; }
  next() { return BigInt(this.n); }
  played(b) {
    const k = Number(text(b));
    if (k !== this.n) throw new Error('stream-gap');
    this.n++;
    globalThis.__joined.played.push(k);
    return JSON.stringify({ number: k, from: k * ${PERIOD_US}, to: (k + 1) * ${PERIOD_US}, version: k + 1, hash: true });
  }
  play(b) { return this.played(b); }
  playDeferred(b) { return this.played(b); }
  verify() {}
  query() { return new Uint8Array([0x80]); }
  snapshot() { return globalThis.__joined.snapshot; }
  samples() { return '[]'; }
  events() { return new Uint8Array([0x80]); }
  publicHash() { return 'state'; }
  cross() { this.n = 0; globalThis.__joined.log.push('cross'); }
  free() {}
}`)}`;
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: fake, shortCircuit: true } : next(s, c)) });

const bytes = (s: string) => new TextEncoder().encode(s);
/** Files joined as the origin joins them: each a 4-byte length, then its bytes. `null`: a length with no such bytes. */
function joined(files: (Uint8Array | null)[]): Uint8Array {
  const out: number[] = [];
  for (const f of files) {
    const n = f === null ? 0xffffffff : f.length;
    out.push((n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255, ...(f ?? []));
  }
  return new Uint8Array(out);
}

type Answer = Response | Promise<Response> | null;
type Seen = { asked: string[]; played: number[]; errors: string[]; posted: string; log: string[]; names: (string | null)[] };
let runs = 0;
/**
 * A cold join of a generation of `parts` parts, each with a words file and every third with words in it: what the worker asked for (its files'
 * names in the generation, in order), played and posted. `answer` answers a joined object's file name, or `null` for a
 * 404 (an origin that has none); by default as the new origin does.
 */
async function coldJoin(parts: number, answer?: (file: string, from: number, to: number) => Answer,
  more: { polls?: number; next?: (pointerRead: number) => { parts: number; handoff?: boolean } | null } = {}): Promise<Seen> {
  const node = [new Uint8Array(16).fill(7), 1], ref = [new Uint8Array(16).fill(9), 5];
  const seen: Seen = { asked: [], played: [], errors: [], posted: '', log: [], names: [] };
  const body = new Map<number, unknown>([[1, node], [2, 'world'], [6, new Map([[30, new Map([[21, ref]])]])]]);
  (globalThis as { __joined?: unknown }).__joined = { played: seen.played, log: seen.log, snapshot: encode([body]) };
  const baseline = encode(new Map([[3, new Map([[1, 0]])]]));
  const baseline2 = encode(new Map<number, unknown>([[3, new Map([[1, 0]])], [9, 'the next']]));
  const sha = (b: Uint8Array) => createHash('sha256').update(b).digest('hex');
  const generation = sha(baseline), second = sha(baseline2);
  const pointerOf = (id: string, count: number, rest = {}) => bytes(JSON.stringify({ newest: count ? count - 1 : null,
    newestTo: count * PERIOD_US, period: PERIOD_US, anchorWorld: count * PERIOD_US, anchorWallMs: Date.now(),
    header: 'h', baseline: id, generation: id, ...rest }));
  let pointerReads = 0;
  const pointer = () => {
    const next = more.next?.(pointerReads++);
    if (!next) return pointerOf(generation, parts);
    return pointerOf(second, next.parts, next.handoff ? { legacyNext: parts, legacyVersion: parts, legacyHash: 'state', handoffFrom: generation } : {});
  };
  const part = (n: number) => bytes(String(n));
  const words = (n: number) => encode(n % 3 ? [] : [[ref, bytes(`said by ${n}`)]]);
  const g = `/a/b/c/d/g/${generation}/`;
  const whole = (b: Uint8Array | null) => (b ? new Response(b as BodyInit) : new Response(null, { status: 404 }));
  const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, k) => from + k);
  const respond = (path: string): Response | Promise<Response> => {
    if (path === '/a/b/c/d/pointer') return whole(pointer());
    if (path === `/a/b/c/d/g/${second}/baseline`) return whole(baseline2);
    if (path === '/a/headers/h') return whole(bytes('header'));
    const in2 = path.startsWith(`/a/b/c/d/g/${second}/`);
    if (!path.startsWith(g) && !in2) return whole(null);
    const file = path.slice(g.length);
    const j = /^(\d+)-(\d+)\.(parts|words)$/.exec(file);
    if (j) {
      const [from, to] = [Number(j[1]), Number(j[2])];
      if (answer && !in2) return answer(file, from, to) ?? whole(null);
      return whole(joined(range(from, to).map(j[3] === 'parts' ? part : words)));
    }
    // #7986: as the writer does, the baseline's words file holds the name its state gives the node
    if (path.endsWith('/baseline.text')) return whole(encode([[ref, bytes('named at first')]]));
    if (file === 'baseline') return whole(baseline);
    const m = /^(\d+)(\.text)?$/.exec(file);
    return whole(m && (in2 || Number(m[1]) < parts) ? (m[2] ? words : part)(Number(m[1])) : null);
  };
  const before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self };
  const polls: (() => Promise<void>)[] = [], posted: unknown[] = [];
  try {
    globalThis.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname;
      seen.asked.push(path.startsWith(g) ? path.slice(g.length) : path.includes(`/${second}/`) ? `next/${path.split('/').at(-1)}` : path.split('/').at(-1)!);
      seen.log.push(`ask ${seen.asked.at(-1)}`);
      await new Promise((r) => setTimeout(r, 1));
      return respond(path);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (polls.push(fn), 1);
    (globalThis as { self?: unknown }).self = {
      onmessage: null as null | ((e: unknown) => void),
      postMessage: (m: { t: string; p?: unknown; s?: { nodes: { name?: string | null }[] }; message?: string }) => {
        if (m.t === 'error') seen.errors.push(m.message!);
        if (m.t === 'part' || m.t === 'snapshot') posted.push(m);
        if (m.t === 'snapshot') for (const n of m.s!.nodes) seen.names.push(n.name ?? null);
      },
    };
    await import(new URL(`./worker.ts?joined-${runs++}`, import.meta.url).href);
    (globalThis as unknown as { self: { onmessage: (e: unknown) => void } }).self.onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    const until = Date.now() + 20_000;
    while (!polls.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    for (let k = 0; k < (more.polls ?? 0); k++) await polls[0]!();
  } finally {
    globalThis.fetch = before.fetch;
    globalThis.setInterval = before.setInterval;
    (globalThis as { self?: unknown }).self = before.self;
  }
  seen.posted = JSON.stringify(posted, (_, v) => (typeof v === 'bigint' ? Number(v) : v));
  return seen;
}
const all = (n: number) => Array.from({ length: n }, (_, k) => k);
const NO_WORDS = encode([]);
const singles = (s: Seen) => s.asked.filter((f) => /^\d+(\.text)?$/.test(f));
const none = () => null;

test('#5239 a cold join of 240 parts takes 8 reads, and plays, posts and says exactly what it does one file at a time', async () => {
  const now = await coldJoin(240), before = await coldJoin(240, none);
  assert.deepEqual([now.errors, before.errors], [[], []]);
  assert.deepEqual([...now.asked].sort(), ['0-127.parts', '0-239.words', '128-239.parts', 'baseline', 'baseline.text', 'h', 'pointer', 'pointer']);
  assert.deepEqual(now.played, all(240));
  assert.deepEqual(before.played, all(240));
  assert.equal(now.posted, before.posted, 'the same snapshots and parts, with the same words');
  assert.ok(now.names.some((n) => n?.startsWith('said by ')), `the joined words are used (${now.names.join(', ')})`);
  assert.ok(singles(before).length > 240, `one file at a time it takes ${before.asked.length} reads`);
});

test('#5239 the objects end at a shared cut-off each 4 parts; each 128 parts more take one read more', async () => {
  // Four joins in a row, a part apart, ask for the same objects; only the parts after the cut-off are theirs alone.
  for (const parts of [240, 241, 242, 243]) {
    const s = await coldJoin(parts);
    assert.deepEqual([s.errors, s.played], [[], all(parts)]);
    assert.deepEqual(s.asked.filter((f) => /^\d+-/.test(f)).sort(), ['0-127.parts', '0-239.words', '128-239.parts'], `${parts} parts`);
    assert.deepEqual(singles(s), all(parts).slice(240).map(String), `${parts} parts: only those after the cut-off`);
    assert.ok(s.asked.length <= 11, `${parts} parts: ${s.asked.length} reads`);
  }
  assert.ok((await coldJoin(244)).asked.includes('128-243.parts'), 'the next cut-off');
  const most: number[] = [];
  for (const parts of [128, 131, 256, 384, 512, 515, 1100]) most.push((await coldJoin(parts)).asked.length);
  assert.deepEqual(most, [7, 10, 8, 9, 10, 13, 5 + 9 + 2], 'not bounded by 10 for a long generation');
  const few = await coldJoin(7);
  assert.deepEqual([few.errors, few.played, few.asked.filter((f) => f.includes('-'))], [[], all(7), []]);
});

test('#5239 an older origin (404) costs three small reads, then each part is read on its own as before', async () => {
  const s = await coldJoin(240, none);
  assert.deepEqual([s.errors, s.played], [[], all(240)]);
  assert.deepEqual(s.asked.filter((f) => f.includes('-')).sort(), ['0-127.parts', '0-239.words', '128-239.parts']);
});

test('#5239 what does not come, or comes wrong, is read on its own: nothing is lost, played twice or out of order', async () => {
  const files = (from: number, to: number) => all(to + 1).slice(from).map((n) => bytes(String(n)));
  const noWords = (from: number, to: number) => joined(files(from, to).map(() => NO_WORDS));
  const cases: Record<string, (file: string, from: number, to: number) => Answer> = {
    'the parts end early': (f, from, to) => new Response((f.endsWith('parts') ? joined(files(from, to)).slice(0, 300) : noWords(from, to)) as BodyInit),
    'the parts say more than there are': (f, from, to) => new Response((f.endsWith('parts') ? joined([...files(from, to), bytes('999')]) : noWords(from, to)) as BodyInit),
    'a length is far more than there is': (f, from, to) => new Response((f.endsWith('parts') ? joined(files(from, to).map((b, k) => (k === 9 ? null : b))) : noWords(from, to)) as BodyInit),
    'a page in place of each object': () => new Response('<!doctype html><title>Souls</title>'),
    'nothing at all': () => new Response(new Uint8Array() as BodyInit),
    'each is refused': () => new Response(null, { status: 403 }),
    'each connection fails': () => Promise.reject(new TypeError('failed')),
  };
  for (const [what, answer] of Object.entries(cases)) {
    const s = await coldJoin(240, answer);
    assert.deepEqual(s.errors, [], what);
    assert.deepEqual(s.played, all(s.played.length), `${what}: in order, each once`);
    if (what !== 'each is refused' && what !== 'each connection fails') assert.equal(s.played.length, 240, what);
    // Each file asked for came before the object that says too much was seen to; nothing is left to read on its own.
    if (what !== 'the parts say more than there are') assert.ok(singles(s).length > 0, `${what}: the rest is read on its own`);
  }
});

test('#5239 wrong bytes for parts: one error, and all that is left of the joined objects is read on its own', async () => {
  // Each of the joined parts from 10 on is the one before it: the player refuses a part that is not the next.
  const wrong = (f: string, from: number, to: number) => new Response(joined(all(to + 1).slice(from)
    .map((n) => (f.endsWith('words') ? NO_WORDS : bytes(String(n < 10 ? n : n - 1))))) as BodyInit);
  const s = await coldJoin(240, wrong, { polls: 3 });
  assert.equal(s.errors.length, 1, s.errors.join('\n'));
  assert.match(s.errors[0]!, /stream-gap/);
  assert.deepEqual(s.played, all(240));
});

test('#5239 a new baseline before the first parts: only its own are joined, and nothing of the older one is played', async () => {
  // The page puts the first generation's picture in place; by its first poll the pointer names the next one, which a
  // page this new to it starts again from.
  const s = await coldJoin(240, undefined, { next: (read) => (read === 0 ? null : { parts: 20 }) });
  assert.deepEqual([s.errors, s.played], [[], all(20)]);
  assert.deepEqual(s.asked.filter((f) => /\d+-\d+\./.test(f)).sort(), ['next/0-19.parts', 'next/0-19.words']);
});

test('#5239 a generation that ended while its baseline came: its parts are joined too, then the page crosses', async () => {
  const s = await coldJoin(243, undefined, { next: (read) => (read === 0 ? null : { parts: 6, handoff: true }) });
  assert.deepEqual([s.errors, s.played], [[], [...all(243), ...all(6)]]);
  assert.ok(s.log.includes('cross'), 'crossed, not started again');
  assert.deepEqual(s.asked.filter((f) => /\d+-\d+\./.test(f)).sort(), ['0-127.parts', '0-239.words', '128-239.parts']);
  assert.deepEqual(singles(s), ['240', '241', '242'], 'only those after the cut-off are read on their own');
  assert.equal(s.asked.filter((f) => !f.startsWith('next/')).length, 11, s.asked.join(' '));
});

test('#5239 a generation that ends while its parts are joined is finished, each part once, then crossed with no second join', async () => {
  // The parts' first object stops after 50 parts; the pointer then names the next generation, handed over from this one.
  const some = (f: string, from: number, to: number) => new Response(joined(all(to + 1).slice(from, f === '0-127.parts' ? 50 : undefined)
    .map((n) => (f.endsWith('words') ? NO_WORDS : bytes(String(n))))) as BodyInit);
  const s = await coldJoin(243, some, { polls: 2, next: (read) => (read < 2 ? null : { parts: 6, handoff: true }) });
  assert.deepEqual(s.errors, []);
  assert.deepEqual(s.played, [...all(243), ...all(6)], 'all of the first, then the next');
  assert.ok(s.log.includes('cross'), 'crossed, not started again');
  assert.deepEqual(s.asked.filter((f) => /\d+-\d+\./.test(f)).sort(), ['0-127.parts', '0-239.words', '128-239.parts']);
});

test('#5239 a joined object is played as it comes, and one that stops coming is given up for the rest alone', async () => {
  const files = (from: number, to: number) => all(to + 1).slice(from).map((n) => bytes(String(n)));
  const sent = joined(all(100).map((n) => bytes(String(n))));
  let ended = 0;
  const s = await coldJoin(240, (f, from, to) => (f.endsWith('words')
    ? new Response(joined(all(to - from + 1).map(() => NO_WORDS)) as BodyInit)
    : from > 0 ? new Response(joined(files(from, to)) as BodyInit)
      : new Response(new ReadableStream({ start: (c) => c.enqueue(sent), cancel: () => { ended++; } }))));
  assert.deepEqual(s.errors, []);
  assert.deepEqual(s.played, all(240));
  assert.ok(!singles(s).some((f) => Number.parseInt(f, 10) < 100 && !f.endsWith('.text')), 'what came is not read again');
  assert.deepEqual(singles(s).filter((f) => !f.endsWith('.text')), all(128).slice(100).map(String), 'only what did not is read on its own');
  assert.equal(ended, 1, 'the read that stopped is let go');
});

test('#5239 over a real connection, an object that stops coming, or never starts, has stalled: it is not a refused read', async () => {
  // A refused read makes the page read what is left one part at a time. Giving up a real fetch makes its body's read throw.
  const server = createServer((req, res) => {
    if (req.url === '/none') return;
    res.writeHead(200, { 'content-length': 1000 });
    res.write(joined([bytes('0'), bytes('1')]));
  });
  await new Promise<void>((ok) => { server.listen(0, '127.0.0.1', ok); });
  try {
    for (const [path, want] of [['/some', [0, 1]], ['/none', []]] as const) {
      const came: number[] = [];
      await assert.rejects(readJoined(`http://127.0.0.1:${(server.address() as AddressInfo).port}${path}`, { from: 0, to: 7, kind: 'parts' }, (n) => came.push(n), 200),
        (e: unknown) => e instanceof JoinedError && e.status === undefined, path);
      assert.deepEqual(came, want, path);
    }
  } finally {
    server.closeAllConnections();
    server.close();
  }
});

test('#4898 the pointer is asked for while the WASM loads, and the baseline\'s words with the baseline', async () => {
  const { log } = await coldJoin(1);
  assert.ok(log.indexOf('ask pointer') >= 0 && log.indexOf('ask pointer') < log.indexOf('ready'), log.join(', '));
  assert.ok(log.indexOf('ask baseline.text') >= 0 && log.indexOf('ask baseline.text') < log.indexOf('ask baseline'), log.join(', '));
});
