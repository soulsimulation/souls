// Offline: node --import=./tools/test-harness/web-loader.mjs --test apps/web/src/v2-engine/set-down.test.ts
// #5584: a set-down load is drawn all the way from its crew's hands to where it rests, also when the crew's node goes
// before the page has drawn the set-down. The rows go through the page's own stream worker and its carry decoder (its
// replica is a stand-in, as in source/reader.test.ts), then through CreatorKinds and CarriedParts as use-v2-souls.ts
// runs them, to a real WorldEntityLayer, looked at every 0.05 s.
//
// The order and times of the rows are the engine's (v2/crates/worldd/src): the last member's leave waits while its load
// is on its way down (engine.rs, `Verb::Leave`: `self.hold`); the tick the load rests, its change of parent is written
// and the leave is let run again (`Ok(true)` after `carry.lower`: `self.unhold`); that same tick runs it (answers.rs
// `tick`: `step_bodies`, then `start_forms` with `reruns`), and the last leave removes the crew's node
// (sim/src/activity/mod.rs `leave`: `Change::Remove`). So both are usually in one half-second part; a leave asked a
// little later is in the next one. The page gets a part when it draws 1.1 s before that part's end (bridge.ts: BEHIND_US
// on CHUNK's half-second grid, then PLAY_DELAY).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import * as THREE from 'three';
import { encode, decode } from 'cborg';
import { WorldModel, coreLibrary } from '@souls/world-compiler';
import { arrivalMark } from '../arrival-marks.ts';
import { carryPageAt } from './carry-page.ts';
import { CreatorKinds, entityId } from './creator-kinds.ts';
import { PERIOD_US } from './source/clock.ts';
import { CarriedParts, bundledEntries } from './take-parts.ts';
import { WorldState } from './world-state.ts';

arrivalMark('card-done');
(globalThis as { location?: unknown }).location ??= new URL('http://offline.invalid/w/fixture');
const index = new URL('../gen-mesh/index.ts', import.meta.url).href;
const replica = `data:text/javascript,${encodeURIComponent(`
const w = () => globalThis.__setDown;
export default async function init() {}
export const readPointer = (b) => new TextDecoder().decode(b);
export class StreamPlayer {
  static fromBaseline() { return new StreamPlayer(); }
  n = 0;
  next() { return BigInt(this.n); }
  play() { const k = this.n++; w().play(k); return JSON.stringify({ number: k, from: w().t0 + k * w().period, to: w().t0 + (k + 1) * w().period, version: k + 1, hash: true }); }
  playDeferred(b) { return this.play(b); }
  verify() {}
  query(q) { return w().query(q); }
  snapshot() { return w().snapshot(); }
  samples() { return JSON.stringify(w().samples); }
  events() { return new Uint8Array([0x80]); }
  publicHash() { return ''; }
  free() {}
}`)}`;
registerHooks({
  resolve: (s, c, next) => (s === 'replica' ? { url: replica, shortCircuit: true } : next(s, c)),
  load: (url, c, next) => (url === index ? { format: 'module', shortCircuit: true, source: "export { meshFor } from './registry.ts';" } : next(url, c)),
});

const T0 = 1_000_000_000_000, Q = 2 ** 30, SCOPE = new Uint8Array(16).fill(0x11);
const ROOT = 1, GROUND = 2, CREW = 3, LOAD = 4, idv = (n: number) => [SCOPE, n], key = (n: number) => `${'11'.repeat(16)}.${n}`;
type Row = Map<number, unknown>;
const m = (o: Record<number, unknown>): Row => new Map(Object.entries(o).map(([k, v]) => [+k, v]));
/** A node as the replica answers it: `fields`, then its pose in its frame (µm, Q30). */
const row = (n: number, kind: string, parent: number | null, pos: number[], rot: number[], slot?: number, fields: Record<number, unknown> = {}) =>
  m({ 1: idv(n), 2: kind, ...(parent === null ? {} : { 3: idv(parent) }), ...(slot === undefined ? {} : { 4: slot }), 6: m(fields), 7: m({ 2: pos, 3: rot }) });
const member = (role: string, n: number) => [role, idv(n), idv(n + 100), idv(n + 200), idv(n + 300)];
/** The bytes of a part with these entries, packed as the stream packs it (one run of literals). */
function partOf(entries: Row[]): Uint8Array {
  const body = encode(m({ 2: entries })), v = (n: number) => { const out = []; do { const b = n % 128; n = Math.floor(n / 128); out.push(b | (n ? 128 : 0)); } while (n); return out; };
  return encode(m({ 6: Uint8Array.from([...v(body.length), ...v(body.length), ...body, 0]) }));
}

// The crew holds the load 0.9 m up until 4.8 s and lowers it, its node a sample a tick, to 5.3 s, where it rests.
const DOWN = 4800, REST = 5300, PARTS = 18, X = 10_000_000, Z = 2_000_000, HELD_UM = 900_000;
const height = (ms: number) => (HELD_UM / 1e6) * Math.max(0, Math.min(1, (REST - ms) / (REST - DOWN)));
/** Laid flat, as a crew carries a tall frame: a quarter turn about z. */
const FLAT = [Math.round(Math.SQRT1_2 * Q), 0, 0, -Math.round(Math.SQRT1_2 * Q)], UPRIGHT = [Q, 0, 0, 0];
type Change = { at: number; set?: Row[]; remove?: number[]; entries?: Row[] };
type Frame = { ms: number; y: number; scale: number; quaternion: number[] } | { ms: number; gone: true };

const layerModule = import('../WorldEntityLayer.ts').then(async (l) => { await import('../gen-mesh/kit.mesh.ts'); return l; });
let workers = 0;

/** Plays the set-down of a `kind` and what else happens (`more`), and draws it. */
async function play(kind: string, more: Change[], flat = false) {
  const { WorldEntityLayer } = await layerModule;
  const turn = flat ? FLAT : UPRIGHT, loadKind = `${kind}@1220aa`;
  const crew = row(CREW, 'mars:carry_activity@1220ab', GROUND, [X, HELD_UM, Z], UPRIGHT, undefined, { 4: [member('souls:front', 5), member('souls:back', 6)], 15: [[1, 0, 0, 0]] });
  const nodes = new Map([row(ROOT, 'souls:place@1', null, [0, 0, 0], UPRIGHT), row(GROUND, 'eden:ground@2', ROOT, [0, 0, 0], UPRIGHT), crew,
    row(LOAD, loadKind, CREW, [0, 0, 0], turn, 1)].map((r) => [(r.get(1) as [Uint8Array, number])[1], r]));
  // the load's change of parent at its rest (a transfer's leave, with its exact pose and time), then what else happens
  const changes: Change[] = [{ at: REST, set: [row(LOAD, loadKind, GROUND, [X, 0, Z], turn)],
    entries: [m({ 2: T0 + REST * 1000, 9: m({ 1: 1, 3: idv(LOAD), 6: m({ 1: [idv(GROUND)], 2: [X, 0, Z], 3: turn }) }) })] }, ...more];
  const inPart = (at: number, k: number) => at > k * 500 && at <= (k + 1) * 500;
  const changed = new Map<number, number>();
  const world = {
    t0: T0, period: PERIOD_US, samples: [] as unknown[],
    play(k: number) {
      for (const c of changes.filter((c) => inPart(c.at, k))) {
        for (const r of c.set ?? []) { const n = (r.get(1) as [Uint8Array, number])[1]; nodes.set(n, r); changed.set(n, k + 1); }
        for (const n of c.remove ?? []) { nodes.delete(n); changed.set(n, k + 1); }
      }
      this.samples = Array.from({ length: 10 }, (_, i) => k * 500 + (i + 1) * 50).filter((ms) => ms <= REST)
        .map((ms) => [key(CREW), key(GROUND), null, T0 + ms * 1000, X, Math.round(height(ms) * 1e6), Z, UPRIGHT]);
    },
    query(b: Uint8Array) {
      const q = decode(b, { useMaps: true }) as Row, arg = q.get(2);
      if (q.get(1) === 5) return encode([...changed].filter(([, v]) => v > Number(arg)).map(([n, v]) => [idv(n), v]));
      if (q.get(1) === 7) return encode((arg as [Uint8Array, number][]).map(([, n]) => Number(n)).filter((n) => nodes.has(n)).map((n) => nodes.get(n)!));
      throw new Error('not asked here');
    },
    snapshot: () => encode([...nodes.values()]),
  };
  const files = Array.from({ length: PARTS }, (_, k) => partOf(changes.filter((c) => inPart(c.at, k)).flatMap((c) => c.entries ?? [])));

  // the page (use-v2-souls.ts): the worker's messages to the world's state, the kinds and the parts, in that order
  const state = new WorldState(), kinds = new CreatorKinds(), file = `${kind.split(':')[1]}.json`;
  const parts = new CarriedParts(kinds, bundledEntries({ [file]: JSON.parse(readFileSync(new URL(`../../../../content/kinds/construction/${file}`, import.meta.url), 'utf8')) }));
  const errors: string[] = [];
  const receive = (msg: { t: string; message?: string; p?: never; s?: never }) => {
    if (msg.t === 'error') errors.push(msg.message!);
    state.receive(msg as never);
    if (msg.t === 'part' || msg.t === 'snapshot') { const c = (msg.p ?? msg.s) as unknown as { nodes: never[]; removed: string[] }; kinds.apply(c.nodes, c.removed); }
    parts.receive(msg as never);
  };
  const layer = new WorldEntityLayer((p: string) => p), model = new WorldModel({ constants: { ground: 'land', extent: 350 }, seed: 'set-down' });
  model.library = coreLibrary();
  const inner = layer as unknown as { model: WorldModel; seq: number; now: number; drawn: Map<string, { obj: THREE.Object3D; removing?: boolean }> };
  inner.model = model; inner.seq = 0; layer.active = true;

  const id = entityId(key(LOAD)), events: string[] = [], frames: Frame[] = [];
  const baseline = encode(m({ 3: m({ 1: 0 }) })), generation = createHash('sha256').update(baseline).digest('hex');
  let newest = -1;
  const pointer = () => JSON.stringify({ newest: newest < 0 ? null : newest, newestTo: newest < 0 ? null : T0 + (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: T0, anchorWallMs: 0, header: 'h', baseline: generation, generation });
  const ticks: (() => Promise<void>)[] = [], before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self };
  try {
    (globalThis as { __setDown?: unknown }).__setDown = world;
    globalThis.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname, g = `/a/b/c/d/g/${generation}/`, n = path.startsWith(g) ? path.slice(g.length) : '';
      const body = path === '/a/b/c/d/pointer' ? pointer() : path === '/a/headers/h' ? 'header' : n === 'baseline' ? baseline : /^\d+$/.test(n) && Number(n) <= newest ? files[Number(n)] : null;
      return body === null ? new Response(null, { status: 404 }) : new Response(body as BodyInit);
    }) as typeof fetch;
    (globalThis as { setInterval: unknown }).setInterval = (fn: () => Promise<void>) => (ticks.push(fn), 1);
    const scope = { onmessage: null as unknown as (e: unknown) => void, postMessage: receive };
    (globalThis as { self?: unknown }).self = scope;
    await import(new URL(`./source/worker.ts?set-down-${workers++}`, import.meta.url).href);
    scope.onmessage({ data: { stream: 'https://stream.example.invalid/a/b/c/d/' } });
    const until = Date.now() + 30_000;
    while (!ticks.length && !errors.length && Date.now() < until) await new Promise((r) => setTimeout(r, 5));
    assert.deepEqual(errors, []);
    assert.ok(ticks.length, 'the worker started');

    for (let ms = 0; ms <= 7800; ms += 50) {   // the time drawn
      while (newest + 1 < PARTS && (newest + 2) * 500 - 1100 <= ms) { newest++; await ticks[0](); }
      const now = 100_000 + ms, at = T0 + ms * 1000;
      inner.now = now;
      if (ms % 200 === 0) {
        const moving = parts.frames(at);
        state.frames(moving);
        const world1 = state.next(layer as never, 0);
        if (world1) layer.applyEdge([world1 as never]);
        kinds.apply(moving as never, []);
        const diff = kinds.next(layer as never, 0);
        if (diff) {
          const had = inner.drawn.get(id);
          layer.applyEdge([diff as never]);
          const s = `${(ms / 1000).toFixed(1)} s`;
          if (diff.diff.removes.includes(id)) events.push(`${s}: taken out`);
          const d = inner.drawn.get(id);
          if (d && !d.removing && (!had || had.removing)) events.push(`${s}: drawn new, at ${+d.obj.scale.x.toFixed(3)} of its size`);
        }
      }
      layer.nativeTransportPoses(carryPageAt(at, new Map(), parts)!.loads);
      layer.update(0.05, now);
      const d = inner.drawn.get(id);
      frames.push(d && !d.removing ? { ms, y: d.obj.position.y, scale: d.obj.scale.x, quaternion: d.obj.quaternion.toArray() } : { ms, gone: true });
    }
    assert.deepEqual(errors, []);
    assert.equal(parts.recorded.error, null, 'the carry rows decode');
  } finally {
    globalThis.fetch = before.fetch; globalThis.setInterval = before.setInterval; (globalThis as { self?: unknown }).self = before.self;
    layer.dispose();
  }
  return { events, frames, seen: kinds.seen };
}

/** The crew's node goes with its last member, `at` (ms). */
const crewGone = (at: number): Change => ({ at, remove: [CREW], entries: [m({ 2: T0 + at * 1000, 6: idv(CREW), 7: [m({ 1: 2, 2: idv(CREW) })] })] });
const KINDS = [['mars:stair_flight', false], ['mars:two_by_four', false], ['mars:deck_beam', false], ['mars:rack_upright_6m', true]] as const;
/** The load's first picture (the world's first snapshot) grows in over 2.5 s: frames are looked at once it has. */
const FROM = 3500;

/** Every frame from `FROM` to `to` has the load at its whole size, turned as it is, where the world has it then. */
function lowered(r: Awaited<ReturnType<typeof play>>, flat: boolean, what: string, to = Infinity) {
  const q = new THREE.Quaternion(0, 0, flat ? -Math.SQRT1_2 : 0, flat ? Math.SQRT1_2 : 1);
  for (const f of r.frames.filter((f) => f.ms >= FROM && f.ms < to)) {
    assert.ok(!('gone' in f), `${what}: drawn at ${f.ms} ms`);
    if ('gone' in f) return;
    assert.ok(Math.abs(f.scale - 1) < 1e-6, `${what}: its whole size at ${f.ms} ms, not ${f.scale}`);
    assert.ok(Math.abs(f.y - height(f.ms)) < 1e-5, `${what}: ${height(f.ms)} m up at ${f.ms} ms, not ${f.y}`);
    assert.ok(new THREE.Quaternion(...(f.quaternion as [number, number, number, number])).angleTo(q) < 1e-3, `${what}: its turn at ${f.ms} ms`);
  }
}
const FIRST = ['0.0 s: drawn new, at 0.2 of its size'];

for (const [kind, flat] of KINDS) {
  for (const [when, at] of [['in the tick the load rests', REST], ['in the part after', 5700]] as const) {
    test(`a set-down ${kind} stays drawn, on its way down, when the crew's node goes ${when}`, async () => {
      const r = await play(kind, [crewGone(at)], flat);
      assert.deepEqual(r.events, FIRST, 'never taken out and drawn again');
      lowered(r, flat, kind);
      assert.equal(r.seen.has(key(CREW)), false, 'nothing is kept of the crew\'s node');
      assert.equal(r.seen.get(key(LOAD))?.parent, key(GROUND), 'the load is drawn from its own record');
    });
  }

  test(`control: a set-down ${kind} whose crew stays`, async () => {
    const r = await play(kind, [], flat);
    assert.deepEqual(r.events, FIRST);
    lowered(r, flat, kind);
    assert.equal(r.seen.has(key(CREW)), true);
  });
}

test('control: one of the two lets go at the set-down, and the crew stays with the other', async () => {
  const one = row(CREW, 'mars:carry_activity@1220ab', GROUND, [X, 0, Z], UPRIGHT, undefined, { 4: [member('souls:back', 6)], 15: [[1, 0, 0, 0]] });
  const r = await play('mars:stair_flight', [{ at: REST, set: [one], entries: [m({ 2: T0 + REST * 1000, 6: idv(CREW), 7: [m({ 1: 4, 2: idv(CREW), 3: 4, 4: [member('souls:back', 6)] })] })] }]);
  assert.deepEqual(r.events, FIRST);
  lowered(r, false, 'one lets go');
  assert.equal(r.seen.has(key(CREW)), true);
});

const loadGone = (at: number): Change => ({ at, remove: [LOAD], entries: [m({ 2: T0 + at * 1000, 6: idv(LOAD), 7: [m({ 1: 2, 2: idv(LOAD) })] })] });

test('control: a load the world removes just after its set-down, its crew staying, still goes', async () => {
  const r = await play('mars:stair_flight', [loadGone(5700)]);
  // the part that removes it (5.5 to 6 s) comes when 4.9 s is drawn; the next diff is at 5.0 s
  assert.deepEqual(r.events, [...FIRST, '5.0 s: taken out']);
  lowered(r, false, 'until it goes', 4900);
  assert.ok(r.frames.filter((f) => f.ms >= 5000).every((f) => 'gone' in f), 'and it is not drawn again');
  assert.equal(r.seen.has(key(LOAD)), false);
});

test('a load the world removes just after its crew\'s node has gone still goes, and nothing of either is left', async () => {
  const r = await play('mars:stair_flight', [crewGone(REST), loadGone(5700)]);
  assert.ok(r.events.at(-1)?.endsWith('taken out'), r.events.join('; '));
  assert.ok(r.frames.filter((f) => f.ms >= 5000).every((f) => 'gone' in f), 'and it is not drawn again');
  assert.deepEqual([r.seen.has(key(LOAD)), r.seen.has(key(CREW))], [false, false]);
});
