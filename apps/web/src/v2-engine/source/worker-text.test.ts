// #5816: exercise the actual worker on public-shaped records; only the WASM transport is a stand-in.
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { after, test } from 'node:test';
import { decode, encode } from 'cborg';
import type { PartRec } from './source.ts';

const scope = new Uint8Array(16).fill(17), id = (n: number) => [scope, n];
const ref = (n: number) => new Map([[21, id(n)]]);
const fake = `
export default async function init() {}
export const readPointer = b => new TextDecoder().decode(b);
export class StreamPlayer {
 constructor(){this.n=0;} next(){return BigInt(this.n);}
 snapshot(){return globalThis.__textFixture.empty;}
 play(){this.n++;return JSON.stringify({number:0,from:0,to:500000,version:1,hash:true});}
 playDeferred(){return this.play();} verify(){} free(){}
 query(q){return globalThis.__textFixture.query(q);}
 samples(){return '[]';} events(){return globalThis.__textFixture.empty;}
}`;
const hook = registerHooks({ resolve(s, c, next) {
  return s === 'replica' ? {url: 'data:text/javascript,' + encodeURIComponent(fake), shortCircuit: true} : next(s, c);
} });
after(() => hook.deregister());

test('worker preserves dependency slot 21 while resolving genuine text references', async (t) => {
 for (const malformed of [false, true]) await t.test(malformed ? 'malformed text identity remains an error' : 'reference envelopes resolve', async () => {
  const dependencies = new Map([[1, []], [21, [10, 11]]]);
  const fields = new Map<number, unknown>([[147, dependencies], [30, ref(2)], [31, ref(3)], [200, ref(4)]]);
  fields.set(201, new Map<number, unknown>([[21, id(4)], [23, new TextEncoder().encode('Instructions')]]));
  fields.set(202, new Map<number, unknown>([[21, id(4)], [22, 1]]));
  fields.set(203, new Map([[21, 0]]));
  if (malformed) fields.set(200, new Map([[21, [10, 11]]]));
  const node = new Map<number, unknown>([[1, id(1)], [2, 'test:assembly@1'], [6, fields]]);
  const empty = encode([]), text = new TextEncoder();
  const words = encode([[id(2), text.encode('Assembly')], [id(3), text.encode('A plan')], [id(4), text.encode('Instructions')]]);
  const fixture = {empty, query(bytes: Uint8Array) {
    const q = decode(bytes, {useMaps: true}) as Map<number, unknown>;
    if (q.get(1) === 5) return encode([[id(1), 1]]);
    if (q.get(1) === 7) return encode([node]);
    if (q.get(1) === 1) return encode(node);
    throw Error('unexpected query');
  }};
  const g = globalThis as typeof globalThis & {__textFixture?: typeof fixture; self?: unknown};
  const before = {fetch: g.fetch, interval: g.setInterval, self: (globalThis as {self?: unknown}).self};
  const messages: {t: string; message?: string; p?: PartRec}[] = [];
  let finished!: () => void;
  const done = new Promise<void>(resolve => {finished = resolve;});
  try {
    g.__textFixture = fixture;
    g.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname;
      if (path.endsWith('/pointer')) return new Response(JSON.stringify({newest: 0, newestTo: 500000, period: 500000, header: 'header', anchorWorld: 500000, anchorWallMs: 0}));
      if (path.endsWith('/headers/header')) return new Response('header');
      if (path.endsWith('/0.text')) return new Response(words);
      if (path.endsWith('/0')) return new Response(empty);
      return new Response(null, {status: 404});
    }) as typeof fetch;
    g.setInterval = (() => {finished(); return 1;}) as unknown as typeof setInterval;
    (globalThis as {self?: unknown}).self = {onmessage: null, postMessage(m: typeof messages[number]) {messages.push(m);}};
    await import(new URL(`./worker.ts?text-shape=${malformed}`, import.meta.url).href);
    ((globalThis as {self?: unknown}).self as {onmessage(e: unknown): void}).onmessage({data: {stream: 'https://stream.example.invalid/a/b/c/d/'}});
    await done;
    if (malformed) {
      assert.equal(messages.filter(m => m.t === 'error').length, 1);
      assert.match(messages.find(m => m.t === 'error')!.message!, /native id required/);
      assert.equal(messages.find(m => m.t === 'part'), undefined);
      return;
    }
    assert.deepEqual(messages.filter(m => m.t === 'error'), [], 'the production worker must not treat dependency slots as native IDs');
    const part = messages.find(m => m.t === 'part')?.p;
    assert(part, 'the actual worker posts the part');
    const got = part.nodes.find(n => n.id === '11'.repeat(16) + '.1');
    assert(got);
    assert.equal(got.name, 'Assembly');
    assert.equal(got.description, 'A plan');
    assert.equal(got.texts?.[30], 'Assembly', '#7902: the name field is a text field by its number too');
    assert.equal(got.texts?.[31], 'A plan', '#7902: and so is the description field');
    assert.equal(got.texts?.[200], 'Instructions');
    assert.equal(got.texts?.[201], 'Instructions');
    assert.equal(got.texts?.[202], 'Instructions');
    assert.equal(got.texts?.[203], undefined, 'a zero-valued ordinary field is not text');
    assert.equal(got.texts?.[147], undefined, 'dependencies are not text');
  } finally {
    g.fetch = before.fetch; g.setInterval = before.interval; (globalThis as {self?: unknown}).self = before.self;
    delete g.__textFixture;
  }
 });
});
