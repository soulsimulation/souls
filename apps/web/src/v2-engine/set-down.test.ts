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
import { carryHeadingAt, carryPageAt } from './carry-page.ts';
import { CreatorKinds, entityId } from './creator-kinds.ts';
import { V2Bridge } from './bridge.ts';
import { PERIOD_US } from './source/clock.ts';
import { RecordedCarry, worldPoint } from './recorded-carry.ts';
import type { NodeRec, PartRec, SampleRec } from './source/source.ts';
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
  n = w().start;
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
const FRONT = 5, BACK = 6, NEXT = 7, hold = (n: number, x: number) => m({ 1: idv(n), 2: `point:end_${n}`, 3: [x, 0, 0], 4: [[x, 0, -200_000], [x, 0, 200_000]] });
const HOLDS = [hold(FRONT, 1_000_000), hold(BACK, -1_000_000)];
/** The world's word of who holds the load, as a crew's node has it (field 6) and as its event says it. */
const grips = (phase: string, ms: number, holds = HOLDS, crew = CREW, load = LOAD) => m({ 1: idv(crew), 2: idv(load), 3: phase, 4: T0 + ms * 1000, 6: holds });
const said = (phase: string, ms: number, holds = HOLDS, crew = CREW, load = LOAD): Row => m({ 2: T0 + ms * 1000, 6: idv(crew), 8: [m({ 1: 'souls:carry-grips', 2: grips(phase, ms, holds, crew, load) })] });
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
type Change = { at: number; set?: Row[]; remove?: number[]; entries?: Row[]; samples?: unknown[][] };
type Hands = Record<string, { weight: number; left: number[]; right: number[]; phase: string }>;
type Bodies = Record<string, { pose: unknown; heading: number | null }>;
type Frame = { ms: number; hands: Hands; bodies: Bodies } & ({ y: number; scale: number; quaternion: number[] } | { gone: true });
type Msg = { t: 'part'; p: PartRec } | { t: 'snapshot'; s: { nodes: NodeRec[]; removed: string[] } } | { t: 'error'; message: string } | { t: 'pointer' };
/** `released`: when the world says the crew let go (its load's rest). `from`: the time drawn when the page opens, with
 *  the parts it would have by then. `late`: part `k` is not served until `ms` is drawn. `baseline`: at `ms`, a new
 *  generation whose baseline is the world at the start of part `k` (the parts before it are never played).
 *  `releasedHolds`: the holds the release lists. `under`: the frame the crew's node is in. */
type How = { flat?: boolean; released?: number; releasedHolds?: Row[]; under?: number; from?: number; late?: { k: number; ms: number }; baseline?: { k: number; ms: number }; nodes?: Row[] };

const BODIES = new Map([[key(FRONT), 'front'], [key(BACK), 'back'], [key(NEXT), 'next']]);

const layerModule = import('../WorldEntityLayer.ts').then(async (l) => { await import('../gen-mesh/kit.mesh.ts'); return l; });
let workers = 0;

/** Plays the set-down of a `kind` and what else happens (`more`), and draws it. */
async function play(kind: string, more: Change[], { flat = false, released = REST, releasedHolds = HOLDS, under = GROUND, from = 0, late, baseline: jump, nodes: others = [] }: How = {}) {
  const { WorldEntityLayer } = await layerModule;
  const turn = flat ? FLAT : UPRIGHT, loadKind = `${kind}@1220aa`;
  const crew = row(CREW, 'mars:carry_activity@1220ab', under, [X, HELD_UM, Z], UPRIGHT, undefined, { 4: [member('souls:front', FRONT), member('souls:back', BACK)], 6: grips('souls:carry', 0), 15: [[1, 0, 0, 0]] });
  const body = (n: number, x: number) => row(n, 'souls:body@1', GROUND, [X + x, 0, Z], UPRIGHT);
  const nodes = new Map([row(ROOT, 'souls:place@1', null, [0, 0, 0], UPRIGHT), row(GROUND, 'eden:ground@2', ROOT, [0, 0, 0], UPRIGHT), crew,
    row(LOAD, loadKind, CREW, [0, 0, 0], turn, 1), body(FRONT, 1_500_000), body(BACK, -1_500_000), body(NEXT, 2_500_000), ...others].map((r) => [(r.get(1) as [Uint8Array, number])[1], r]));
  // the load's change of parent at its rest (a transfer's leave, with its exact pose and time), then what else happens
  const changes: Change[] = [{ at: REST, set: [row(LOAD, loadKind, GROUND, [X, 0, Z], turn)],
    entries: [m({ 2: T0 + REST * 1000, 9: m({ 1: 1, 3: idv(LOAD), 6: m({ 1: [idv(GROUND)], 2: [X, 0, Z], 3: turn }) }) })] },
    { at: released, entries: [said('souls:released', released, releasedHolds)] }, ...more].sort((a, b) => a.at - b.at);
  const inPart = (at: number, k: number) => at > k * 500 && at <= (k + 1) * 500;
  const changed = new Map<number, number>(), raw: unknown[][][] = [], drawable: Set<string>[] = [];
  const world = {
    t0: T0, period: PERIOD_US, samples: [] as unknown[][], start: 0,
    play(k: number) {
      for (const c of changes.filter((c) => inPart(c.at, k))) {
        for (const r of c.set ?? []) { const n = (r.get(1) as [Uint8Array, number])[1]; nodes.set(n, r); changed.set(n, k + 1); }
        for (const n of c.remove ?? []) { nodes.delete(n); changed.set(n, k + 1); }
      }
      this.samples = Array.from({ length: 10 }, (_, i) => k * 500 + (i + 1) * 50).filter((ms) => ms <= REST)
        .map((ms) => [key(CREW), key(under), null, T0 + ms * 1000, X, Math.round(height(ms) * 1e6), Z, UPRIGHT]);
      this.samples.push(...changes.filter((c) => inPart(c.at, k)).flatMap((c) => c.samples ?? []));
      raw[k] = this.samples;
      const up = (n: number): boolean => { const r = nodes.get(n); return !!r && (!r.has(3) || up(Number((r.get(3) as [Uint8Array, number])[1]))); };
      drawable[k] = new Set([...nodes.keys()].filter(up).map(key));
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
  const errors: string[] = [], messages: Msg[] = [];
  const receive = (msg: Msg) => {
    messages.push(msg);
    if (msg.t === 'error') errors.push(msg.message);
    state.receive(msg as never);
    if (msg.t === 'part' || msg.t === 'snapshot') { const c = msg.t === 'part' ? msg.p : msg.s; kinds.apply(c.nodes as never, c.removed); }
    parts.receive(msg as never);
  };
  const layer = new WorldEntityLayer((p: string) => p), model = new WorldModel({ constants: { ground: 'land', extent: 350 }, seed: 'set-down' });
  model.library = coreLibrary();
  const inner = layer as unknown as { model: WorldModel; seq: number; now: number; drawn: Map<string, { obj: THREE.Object3D; removing?: boolean }> };
  inner.model = model; inner.seq = 0; layer.active = true;

  const id = entityId(key(LOAD)), events: string[] = [], frames: Frame[] = [];
  const generationAt = (k: number) => { const baseline = encode(m({ 3: m({ 1: k }) })); return { baseline, generation: createHash('sha256').update(baseline).digest('hex') }; };
  let { baseline, generation } = generationAt(0), newest = -1, drawnNow = from;
  const due = (ms: number) => Math.min(PARTS - 1, Math.floor((ms + 1100) / 500) - 1);
  newest = from ? due(from) : -1;
  const pointer = () => JSON.stringify({ newest: newest < 0 ? null : newest, newestTo: newest < 0 ? null : T0 + (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: T0, anchorWallMs: 0, header: 'h', baseline: generation, generation });
  const ticks: (() => Promise<void>)[] = [], before = { fetch: globalThis.fetch, setInterval: globalThis.setInterval, self: (globalThis as { self?: unknown }).self };
  try {
    (globalThis as { __setDown?: unknown }).__setDown = world;
    globalThis.fetch = (async (input: string | URL) => {
      const path = new URL(String(input)).pathname, g = `/a/b/c/d/g/${generation}/`, n = path.startsWith(g) ? path.slice(g.length) : '';
      const body = path === '/a/b/c/d/pointer' ? pointer() : path === '/a/headers/h' ? 'header' : n === 'baseline' ? baseline : /^\d+$/.test(n) && Number(n) <= newest && !(late && Number(n) === late.k && drawnNow < late.ms) ? files[Number(n)] : null;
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

    for (let ms = from; ms <= 7800; ms += 50) {   // the time drawn
      drawnNow = ms;
      if (jump && ms === jump.ms) {
        for (let k = newest + 1; k < jump.k; k++) world.play(k);
        world.start = jump.k; newest = Math.max(newest, jump.k - 1);
        ({ baseline, generation } = generationAt(jump.k));
        await ticks[0]();
      }
      if (late && ms === late.ms) await ticks[0]();
      while (newest < due(ms)) { newest++; await ticks[0](); }
      const now = 100_000 + ms, at = T0 + ms * 1000;
      inner.now = now;
      if ((ms - from) % 200 === 0) {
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
      const page = carryPageAt(at, BODIES, parts)!;
      layer.nativeTransportPoses(page.loads);
      const hands: Hands = Object.fromEntries(Object.entries(page.bodies).map(([b, h]) => [b, { weight: h.weight, ...h.hands, phase: h.phase }]));
      const bodies: Bodies = Object.fromEntries([...BODIES].map(([k, e]) => [e, { pose: parts.recorded.pose(k, at), heading: carryHeadingAt(e, at, BODIES, parts) }]));
      layer.update(0.05, now);
      const d = inner.drawn.get(id);
      frames.push(d && !d.removing ? { ms, hands, bodies, y: d.obj.position.y, scale: d.obj.scale.x, quaternion: d.obj.quaternion.toArray() } : { ms, hands, bodies, gone: true });
    }
    assert.deepEqual(errors, []);
    assert.equal(parts.recorded.error, null, 'the carry rows decode');
  } finally {
    globalThis.fetch = before.fetch; globalThis.setInterval = before.setInterval; (globalThis as { self?: unknown }).self = before.self;
    layer.dispose();
  }
  return { events, frames, messages, raw, drawable, seen: kinds.seen };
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
      const r = await play(kind, [crewGone(at)], { flat });
      assert.deepEqual(r.events, FIRST, 'never taken out and drawn again');
      lowered(r, flat, kind);
      assert.equal(r.seen.has(key(CREW)), false, 'nothing is kept of the crew\'s node');
      assert.equal(r.seen.get(key(LOAD))?.parent, key(GROUND), 'the load is drawn from its own record');
    });
  }

  test(`control: a set-down ${kind} whose crew stays`, async () => {
    const r = await play(kind, [], { flat });
    assert.deepEqual(r.events, FIRST);
    lowered(r, flat, kind);
    assert.equal(r.seen.has(key(CREW)), true);
  });
}

test('control: one of the two lets go at the set-down, and the crew stays with the other', async () => {
  const one = row(CREW, 'mars:carry_activity@1220ab', GROUND, [X, 0, Z], UPRIGHT, undefined, { 4: [member('souls:back', BACK)], 6: grips('souls:released', REST), 15: [[1, 0, 0, 0]] });
  const r = await play('mars:stair_flight', [{ at: REST, set: [one], entries: [m({ 2: T0 + REST * 1000, 6: idv(CREW), 7: [m({ 1: 4, 2: idv(CREW), 3: 4, 4: [member('souls:back', BACK)] })] })] }]);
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

// ---- what the reader posts (option A): `samples` as before for every reader; a removed node's apart, for the recording ----

/** Two nodes beside the carry: 20, a thing that goes into a frame that is not public (it stays in the world, hidden), and
 *  21, a thing whose last sample is in that frame and which the same part removes. Both have samples in that part. */
const thing = (n: number, parent: number) => row(n, 'test:thing@1', parent, [0, 0, 0], UPRIGHT);
const sampled = (n: number, frame: number, ms: number) => [key(n), key(frame), null, T0 + ms * 1000, n, 0, 0, UPRIGHT];
const beside: Change = { at: 5250, set: [thing(20, 99)], remove: [21], samples: [sampled(20, 99, 5250), sampled(21, 99, 5250)] };

test('the reader posts every part\'s samples as before, and of the rest only a removed node\'s, in a drawn frame', async () => {
  const r = await play('mars:stair_flight', [crewGone(REST), beside], { nodes: [thing(20, GROUND), thing(21, GROUND)] });
  const posted = r.messages.filter((x) => x.t === 'part').map((x) => (x as { p: PartRec }).p);
  assert.equal(posted.length, 17, 'every part due by the last time drawn, 7.8 s');
  for (const p of posted) {
    assert.deepEqual(p.samples, r.raw[p.number].filter((s) => r.drawable[p.number].has(s[0] as string)), `part ${p.number}: samples of what is drawn after it, in order`);
    // only part 10 (5.0 to 5.5 s) removes a drawn node that had samples in it, and it holds just those of the crew's
    if (p.number !== 10) assert.equal('removedSamples' in p, false, `part ${p.number}: no field at all`);
  }
  assert.deepEqual(posted[10].removed.sort(), [key(CREW), key(20), key(21)].sort(), 'the crew\'s node, the hidden thing and the removed one are all drawn no more');
  assert.deepEqual(posted[10].removedSamples, r.raw[10].filter((s) => s[0] === key(CREW)));
  assert.deepEqual(posted[10].removedSamples!.map((s) => (s[3] - T0) / 1000), [5050, 5100, 5150, 5200, 5250, 5300], 'the last of its way down');
  assert.ok(posted[10].samples.every((s) => s[0] !== key(CREW)));
});

test('the bridge keeps and shows the same with the removed nodes\' samples posted as without', async () => {
  const r = await play('mars:stair_flight', [crewGone(REST), beside], { nodes: [thing(20, GROUND), thing(21, GROUND)] });
  const without = structuredClone(r.messages).map((x) => { if (x.t === 'part') delete x.p.removedSamples; return x; });
  assert.ok(r.messages.some((x) => x.t === 'part' && x.p.removedSamples), 'the input has the field');
  const fed = (messages: Msg[]) => {
    const b = new V2Bridge({ rulesVersion: 'test/1' }), shown: unknown[] = [];
    b.wallNow = () => 0;
    for (const x of messages) { b.receive(structuredClone(x) as never); shown.push(structuredClone({ ...b.view, takes: { ...b.view.takes, receivedAt: 0 } })); }
    const kept = b as unknown as { tracks: unknown; nodes: unknown; heldBy: unknown; places: unknown };
    return { shown, tracks: kept.tracks, nodes: kept.nodes, heldBy: kept.heldBy, places: kept.places };
  };
  assert.deepEqual(fed(r.messages), fed(without));
});

/** Every list, map and set the recording keeps, by its name, as the ids (or entries) in it. */
const held = (r: RecordedCarry) => Object.fromEntries(Object.entries(r).filter(([, v]) => v instanceof Map || v instanceof Set).map(([k, v]) => [k, [...(v as Map<string, unknown>).keys()]]));

test('nothing of a removed node is kept once its time is past, however many crews come and go', () => {
  const parts = new CarriedParts(new CreatorKinds(), bundledEntries({ s: JSON.parse(readFileSync(new URL('../../../../content/kinds/construction/stair_flight.json', import.meta.url), 'utf8')) }));
  const rec = (id: string, kind: string, parent: string | null, extra: object = {}) => ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot: UPRIGHT, at: null, ...extra });
  const part = (k: number, p: object) => parts.receive({ t: 'part', p: { number: k, from: k * PERIOD_US, to: (k + 1) * PERIOD_US, nodes: [], removed: [], samples: [], hash: true, ...p } } as never);
  parts.receive({ t: 'snapshot', s: { nodes: [rec('root', 'souls:place@1', null), rec('ground', 'eden:ground@2', 'root')], removed: [] } } as never);
  const sample = (crew: string, at: number): SampleRec => [crew, 'ground', null, at, 0, 0, 0, UPRIGHT as [number, number, number, number]];
  let k = 0, most = 0;
  for (let i = 0; i < 100; i++) {
    const crew = `crew${i}`, load = rec('load', 'mars:stair_flight@1220aa', crew, { slot: 1 });
    part(k, { nodes: [rec(crew, 'mars:carry_activity@1', 'ground', { slots: [[1, 0, 0, 0]] }), load], samples: [sample(crew, (k + 1) * PERIOD_US)] }); k++;
    const end = k * PERIOD_US + 300_000;
    part(k, { nodes: [{ ...load, parent: 'ground', slot: null }], removed: [crew], removedSamples: [sample(crew, end - 50_000), sample(crew, end)],
      carryChanges: [{ at: end, node: 'load', pose: { parent: 'ground', slot: null, pos: [0, 0, 0], rot: UPRIGHT } }] }); k++;
    parts.frames((k + 1) * PERIOD_US);
    most = Math.max(most, held(parts.recorded).samples.length, held(parts.recorded).records.length, held(parts.recorded).kept.length);
  }
  assert.ok(most <= 40, `only the crews of the last 30 s and what stays are kept at once, not ${most}`);
  for (let i = 0; i < 64; i++) part(k++, {});
  parts.frames((k + 1) * PERIOD_US);
  for (const [name, ids] of Object.entries(held(parts.recorded))) assert.deepEqual(ids.filter((x) => String(x).startsWith('crew')), [], `${name} keeps none of the crews`);
  assert.deepEqual(held(parts.recorded).kept, [], 'nor the time a load was drawn by');
  const own = parts as unknown as { nodes: Map<string, unknown>; prior: Map<string, unknown> };
  assert.deepEqual([[...own.nodes.keys()].sort(), own.prior.size], [['ground', 'load', 'root'], 0]);
  // a snapshot lets go of the rest at once
  part(k, { nodes: [rec('crewZ', 'mars:carry_activity@1', 'ground', { slots: [[1, 0, 0, 0]] }), rec('load', 'mars:stair_flight@1220aa', 'crewZ', { slot: 1 })] }); k++;
  part(k, { nodes: [rec('load', 'mars:stair_flight@1220aa', 'ground')], removed: ['crewZ'], removedSamples: [sample('crewZ', k * PERIOD_US + 100)] });
  assert.deepEqual(held(parts.recorded).kept, ['load']);
  parts.receive({ t: 'snapshot', s: { nodes: [rec('root', 'souls:place@1', null)], removed: [] } } as never);
  for (const [name, ids] of Object.entries(held(parts.recorded))) assert.deepEqual(ids.filter((x) => x !== 'root'), [], `${name} after a snapshot`);
  assert.equal(own.prior.size, 0);
});

// ---- no ghost: a page that joins late, a part that comes late, and a baseline that skips the set-down ----

const ways: [string, How][] = [
  ['a page that opens between the set-down\'s part and the time it is drawn', { from: 4400 }],
  ['a page that opens after it', { from: 6400 }],
  ['the set-down\'s part coming only after the page has drawn past it', { late: { k: 10, ms: 6500 } }],
  // the set-down's part, 10, comes when 4.4 s is drawn
  ['a new baseline in place of the set-down\'s part and the next two', { baseline: { k: 13, ms: 4300 } }],
  ['a new baseline in place of the next parts, before the set-down is drawn', { baseline: { k: 13, ms: 4800 } }],
];
for (const [way, how] of ways) {
  test(`${way}: the load is drawn at rest, and nothing of the crew's node`, async () => {
    const r = await play('mars:stair_flight', [crewGone(REST)], how);
    assert.ok(!r.events.some((e) => e.endsWith('taken out')), r.events.join('; '));
    const last = r.frames.at(-1)!;
    assert.ok(!('gone' in last) && Math.abs(last.y) < 1e-5, JSON.stringify(last));
    assert.equal(r.seen.has(key(CREW)), false);
    assert.equal(r.seen.get(key(LOAD))?.parent, key(GROUND));
  });
  test(`${way}: a load the world then removes is gone, and nothing is left`, async () => {
    const r = await play('mars:stair_flight', [crewGone(REST), loadGone(5700)], how);
    assert.ok('gone' in r.frames.at(-1)!, r.events.join('; '));
    assert.ok(r.frames.filter((f) => f.ms >= 6800).every((f) => 'gone' in f && !Object.keys(f.hands).length));
    assert.deepEqual([r.seen.has(key(LOAD)), r.seen.has(key(CREW))], [false, false]);
  });
}

// ---- hands: in the frames the load is now drawn in, only those of a hold the world says goes on ----

const X_M = X / 1e6, Z_M = Z / 1e6, hands = (r: Awaited<ReturnType<typeof play>>, who: string) => new Map(r.frames.filter((f) => f.ms >= FROM).map((f) => [f.ms, f.hands[who]]));
const between = <T>(at: Map<number, T>, from: number, to: number) => [...at].filter(([ms]) => ms >= from && ms < to);

test('hands stay on the load until the world releases them, and are then drawn just as when the crew stays', async () => {
  const gone = await play('mars:stair_flight', [crewGone(REST)]), stays = await play('mars:stair_flight', []);
  for (const [who, x] of [['front', 1], ['back', -1]] as const) {
    const h = hands(gone, who);
    for (const [ms, b] of between(h, FROM, REST)) {
      assert.equal(b?.weight, 1, `${who} at ${ms} ms: the world says it holds`);
      assert.equal(b.phase, 'souls:carry');
      const want = [-0.2, 0.2].map((z) => worldPoint({ p: [X_M, height(ms), Z_M], q: [1, 0, 0, 0] }, [x * 1e6, 0, z * 1e6]));
      const got = [b.left, b.right].sort((p, q) => p[2] - q[2]);
      want.forEach((p, i) => p.forEach((v, j) => assert.ok(Math.abs(v - got[i][j]) < 1e-6, `${who} at ${ms} ms: ${got[i]} on ${p}`)));
    }
    assert.ok(between(h, REST, 9999).every(([, b]) => !b || b.phase === 'souls:released'), `${who}: no hold after the release`);
    assert.ok(between(h, REST + 300, 9999).every(([, b]) => !b), `${who}: nothing once its fade is over`);
    assert.deepEqual([...h], [...hands(stays, who)], `${who}: every frame as when the crew stays`);
  }
});

test('in those frames no hand the world says is off the load is drawn: released early, one carrier\'s hold ended, or one not a member', async () => {
  // both released at 5.1 s, before the load rests
  const early = await play('mars:stair_flight', [crewGone(REST)], { released: 5100 });
  for (const who of ['front', 'back']) {
    assert.ok(between(hands(early, who), FROM, 5100).every(([, b]) => b?.weight === 1));
    assert.deepEqual(between(hands(early, who), 5100, REST).filter(([, b]) => b), [], `${who}: none from the release to the load's rest`);
  }
  lowered(early, false, 'released early');
  // a limit, as it is now: from the load's rest the page goes on with the fade of that release, where base does too
  for (const who of ['front', 'back']) {
    const late = between(hands(early, who), REST, 9999).filter(([, b]) => b).map(([ms, b]) => [ms, +b!.weight.toFixed(3), b!.phase]);
    assert.deepEqual(late, [[5300, 0.333, 'souls:released'], [5350, 0.167, 'souls:released']], `${who}: the rest of the fade, and no more`);
  }
  // the front's hold alone ends at 5.1 s (it left), and the back's goes on
  const one = await play('mars:stair_flight', [crewGone(REST), { at: 5100, entries: [said('souls:carry', 5100, [HOLDS[1]]),
    m({ 2: T0 + 5_100_000, 6: idv(CREW), 7: [m({ 1: 4, 2: idv(CREW), 3: 4, 4: [member('souls:back', BACK)] })] })] }]);
  assert.deepEqual(between(hands(one, 'front'), 5100, REST).filter(([, b]) => b), [], 'front: none, and no fade, once its hold ended');
  assert.ok(between(hands(one, 'back'), FROM, REST).every(([, b]) => b?.weight === 1), 'back: until the release');
  // the front leaves the crew at 5.1 s and the world still lists its hold: a member is needed too
  const left = await play('mars:stair_flight', [crewGone(REST), { at: 5100,
    entries: [m({ 2: T0 + 5_100_000, 6: idv(CREW), 7: [m({ 1: 4, 2: idv(CREW), 3: 4, 4: [member('souls:back', BACK)] })] })] }]);
  assert.deepEqual(between(hands(left, 'front'), 5100, REST).filter(([, b]) => b), [], 'front: not a member');
  assert.ok(between(hands(left, 'back'), FROM, REST).every(([, b]) => b?.weight === 1));
});

test('another crew\'s hold of the same load is not reached for early in those frames, and is drawn from its start', async () => {
  const CREW2 = 8, at = 5400, holds = [hold(NEXT, 1_000_000)];
  const crew2 = row(CREW2, 'mars:carry_activity@1220ab', GROUND, [X, 0, Z], UPRIGHT, undefined, { 4: [member('souls:front', NEXT)], 6: grips('souls:carry', at, holds, CREW2), 15: [[1, 0, 0, 0]] });
  const r = await play('mars:stair_flight', [crewGone(REST), { at, set: [crew2], entries: [m({ 2: T0 + at * 1000, 7: [m({ 1: 4, 2: idv(CREW2), 3: 4, 4: [member('souls:front', NEXT)] })] }), said('souls:carry', at, holds, CREW2)] }]);
  assert.deepEqual(between(hands(r, 'next'), FROM, REST).filter(([, b]) => b), []);
  assert.ok(between(hands(r, 'next'), at, 5900).every(([, b]) => b?.weight === 1));
});

test('a body that leaves a removed frame is recorded as before: its frame is gone from the start of the part', () => {
  const r = new RecordedCarry(), rot = UPRIGHT as [number, number, number, number];
  const n = (id: string, kind: string, parent: string | null, extra: object = {}) => ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot, at: null, ...extra }) as unknown as NodeRec;
  r.receive({ t: 'snapshot', s: { nodes: [n('ground', 'test:ground', null), n('boat', 'test:boat', 'ground'), n('rider', 'souls:body', 'boat', { soul: 's' })], removed: [] } });
  r.receive({ t: 'part', p: { number: 1, from: 1e6, to: 1_500_000, nodes: [n('rider', 'souls:body', 'ground', { soul: 's' })], removed: ['boat'], samples: [], hash: true,
    carryChanges: [{ at: 1_300_000, node: 'rider', pose: { parent: 'ground', slot: null, pos: [0, 0, 0], rot } }] } });
  assert.equal(r.nodeAt('boat', 1e6), null);
  assert.equal(r.pose('rider', 1_200_000), null);
  assert.deepEqual(held(r).kept, []);
});

// ---- the independent read of 4306eab9d ----

/** The front's hold on the load ends at 5.1 s, the load rests at 5.3 s, and its hold on another (node 9) begins at 5.4 s. */
const OTHER = 9, CREW_B = 8;
const onToAnother = () => {
  const held = [hold(FRONT, 1_000_000)];
  return {
    nodes: [row(OTHER, 'mars:stair_flight@1220aa', GROUND, [X + 6_000_000, 0, Z], UPRIGHT)],
    changes: [crewGone(REST), { at: 5100, entries: [said('souls:carry', 5100, [HOLDS[1]])] },
      { at: 5400, set: [row(CREW_B, 'mars:carry_activity@1220ab', GROUND, [X + 6_000_000, 0, Z], UPRIGHT, undefined, { 4: [member('souls:front', FRONT)], 6: grips('souls:carry', 5400, held, CREW_B, OTHER), 15: [[1, 0, 0, 0]] })],
        entries: [m({ 2: T0 + 5_400_000, 7: [m({ 1: 4, 2: idv(CREW_B), 3: 4, 4: [member('souls:front', FRONT)] })] }), said('souls:carry', 5400, held, CREW_B, OTHER)] }] as Change[],
  };
};

test('a hold that has ended is not drawn on its way to the next load, while the first is only there because it is kept', async () => {
  const { nodes, changes } = onToAnother();
  const r = await play('mars:stair_flight', changes, { nodes });
  assert.ok(between(hands(r, 'front'), FROM, 5000).every(([, b]) => b?.weight === 1), 'held before');
  assert.deepEqual(between(hands(r, 'front'), 5100, REST).filter(([, b]) => b), [], 'none from the end of the hold to the load\'s rest');
  assert.ok(between(hands(r, 'front'), 5400, 5900).every(([, b]) => b?.weight === 1), 'and the next hold from its start');
  lowered(r, false, 'the load still comes down');
});

test('a kept frame is only for the thing that left it: no body\'s pose changes, riding in the frame or on the thing', () => {
  const rot = UPRIGHT as [number, number, number, number];
  const n = (id: string, kind: string, parent: string | null, extra: object = {}) => ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot, at: null, ...extra }) as unknown as NodeRec;
  const left = (id: string) => ({ at: 1_300_000, node: id, pose: { parent: 'ground', slot: null, pos: [0, 0, 0] as [number, number, number], rot } });
  const start = [n('ground', 'test:ground', null), n('frame', 'test:frame', 'ground'), n('load', 'test:load', 'frame'),
    n('rider', 'souls:body', 'frame', { soul: 's1' }), n('sleeper', 'souls:body', 'frame'), n('standing', 'souls:body', 'load', { soul: 's2' })];
  const part = { number: 1, from: 1e6, to: 1_500_000, hash: true, samples: [], removed: ['frame'],
    nodes: [n('load', 'test:load', 'ground'), n('rider', 'souls:body', 'ground', { soul: 's1' }), n('sleeper', 'souls:body', 'ground')],
    carryChanges: ['load', 'rider', 'sleeper'].map(left) } as PartRec;
  const parts = new CarriedParts(new CreatorKinds());
  parts.receive({ t: 'snapshot', s: { nodes: start, removed: [] } } as never);
  parts.receive({ t: 'part', p: part } as never);
  for (const at of [1e6, 1_100_000, 1_200_000, 1_299_999]) {
    assert.ok(parts.recorded.pose('load', at), `the load is placed at ${at}`);
    for (const body of ['rider', 'sleeper', 'standing']) assert.equal(parts.recorded.pose(body, at), null, `${body} at ${at}: as on base`);
    assert.equal(parts.recorded.nodeAt('frame', at), null, 'and the frame itself is gone from the start of the part');
  }
  for (const body of ['rider', 'sleeper', 'standing']) assert.ok(parts.recorded.pose(body, 1_300_000), `${body} from its own change on`);
});

/** What the films of #5584 show: the front leaves the crew as the load comes down, and lets go; the back's leave waits and
 *  is taken as the load lands, when the crew's node goes and the release lists the back's hold alone. Both bodies turn. */
const turning = (n: number, x: number): unknown[][] => Array.from({ length: 160 }, (_, k) => k * 50).map((ms) => {
  const a = (ms / 8000) * Math.PI + n;
  return [key(n), key(GROUND), null, T0 + ms * 1000, X + x + ms * 10, 0, Z, [Math.round(Math.cos(a / 2) * Q), 0, Math.round(Math.sin(a / 2) * Q), 0]];
});
const bodiesMoving = (): Change[] => [...turning(FRONT, 1_500_000), ...turning(BACK, -1_500_000)].map((s) => ({ at: ((s[3] as number) - T0) / 1000, samples: [s] })).filter((c) => c.at > 0);
const FRONT_LEFT = 5150;
const asFilmed = (): Change[] => [...bodiesMoving(), crewGone(REST),
  { at: FRONT_LEFT, entries: [m({ 2: T0 + FRONT_LEFT * 1000, 6: idv(CREW), 7: [m({ 1: 4, 2: idv(CREW), 3: 4, 4: [member('souls:back', BACK)] })] })] }];

test('the order of the films: one carrier leaves on the way down, the other as the load lands', async () => {
  const r = await play('mars:stair_flight', asFilmed(), { releasedHolds: [HOLDS[1]] });
  assert.deepEqual(r.events, FIRST);
  lowered(r, false, 'as filmed');
  const front = hands(r, 'front'), back = hands(r, 'back');
  assert.ok(between(front, FROM, FRONT_LEFT).every(([, b]) => b?.weight === 1), 'the front holds until it leaves');
  assert.deepEqual(between(front, FRONT_LEFT, 9999).filter(([, b]) => b), [], 'and has no hands on it after, nor a fade');
  assert.ok(between(back, FROM, REST).every(([, b]) => b?.weight === 1 && b.phase === 'souls:carry'), 'the back holds until the release');
  assert.ok(between(back, REST, REST + 300).every(([, b]) => b?.phase === 'souls:released'), 'then fades, with no gap');
  assert.ok(between(back, REST + 300, 9999).every(([, b]) => !b));
  const at = (ms: number) => r.frames.find((f) => f.ms === ms)!.bodies as Record<string, { pose: { p: number[] }; heading: number | null }>;
  for (const ms of [4000, 5000, 5250, 5300, 5600]) for (const [who, x] of [['front', 1.5], ['back', -1.5]] as const) {
    assert.ok(Math.abs(at(ms)[who].pose.p[0] - (X_M + x + ms / 1e5)) < 1e-6, `${who} is where its samples have it at ${ms} ms`);
  }
});

test('a limit, as it is now: the crew\'s node goes with the frame it is in, so the load has no way down: not taken out, but late, then dropped to its rest', async () => {
  const PLATFORM = 10;
  const both: Change = { at: REST, remove: [CREW, PLATFORM] };
  const r = await play('mars:stair_flight', [both], { under: PLATFORM, nodes: [row(PLATFORM, 'test:platform@1', GROUND, [0, 0, 0], UPRIGHT)] });
  assert.deepEqual(r.events, FIRST, 'never taken out and drawn again');
  const ys = r.frames.filter((f) => f.ms >= FROM).map((f) => ('gone' in f ? null : [f.ms, +f.y.toFixed(3), f.scale])) as [number, number, number][];
  assert.ok(ys.every((y) => y && y[2] === 1), 'drawn at its whole size in every frame');
  assert.ok(ys.filter(([ms]) => ms < 5000).every(([ms, y]) => Math.abs(y - height(ms)) < 1e-3), 'on its way until the part that removes both');
  assert.ok(ys.filter(([ms]) => ms >= REST).every(([, y]) => y === 0), 'at rest from its rest on');
  // the layer eases it towards its rest from where it was last placed
  assert.deepEqual(ys.filter(([ms]) => ms >= 5000 && ms <= REST).map(([ms, y]) => [ms, y]), [[5000, 0.63], [5050, 0.593], [5100, 0.557], [5150, 0.523], [5200, 0.491], [5250, 0.459], [5300, 0]]);
});

test('a crew\'s node that is only hidden posts no samples: its load stays drawn, waits where they end, and rests on time', async () => {
  const r = await play('mars:stair_flight', [{ at: REST, set: [row(CREW, 'mars:carry_activity@1220ab', 99, [X, 0, Z], UPRIGHT, undefined, { 15: [[1, 0, 0, 0]] })] }]);
  const parts = r.messages.filter((x) => x.t === 'part').map((x) => (x as { p: PartRec }).p);
  assert.ok(parts[10].removed.includes(key(CREW)) && !parts.some((p) => 'removedSamples' in p), 'not drawn any more, with no samples of its own');
  assert.deepEqual(r.events, FIRST);
  const ys = new Map(r.frames.map((f) => [f.ms, 'gone' in f ? null : +f.y.toFixed(6)]));
  assert.deepEqual([4950, 5000, 5100, 5250, 5300, 5500].map((ms) => ys.get(ms)), [0.63, 0.54, 0.54, 0.54, 0, 0]);
});

const at1 = (id: string, parent: string, at: number, y: number): SampleRec => [id, parent, null, at, 0, y, 0, UPRIGHT as [number, number, number, number]];
const unit = (id: string, parent: string | null, pos: number[] = [0, 0, 0]) => ({ id, kind: 'test:thing', parent, slot: null, pos, rot: UPRIGHT, at: null }) as unknown as NodeRec;

test('two things that leave a removed frame are each placed through it until each has left, and where no time is given until the part\'s end', () => {
  const r = new RecordedCarry(), rot = UPRIGHT as [number, number, number, number];
  r.receive({ t: 'snapshot', s: { nodes: [unit('ground', null), unit('frame', 'ground'), unit('a', 'frame'), unit('b', 'frame', [0, 1_000_000, 0]), unit('c', 'frame')], removed: [] } });
  r.receive({ t: 'part', p: { number: 0, from: 500_000, to: 1e6, nodes: [], removed: [], samples: [at1('frame', 'ground', 1e6, 1_000_000)], hash: true } });
  const leaves = (node: string, at: number) => ({ at, node, pose: { parent: 'ground', slot: null, pos: [0, 0, 0] as [number, number, number], rot } });
  r.receive({ t: 'part', p: { number: 1, from: 1e6, to: 1_500_000, nodes: [unit('a', 'ground'), unit('b', 'ground'), unit('c', 'ground')], removed: ['frame'], samples: [], hash: true,
    removedSamples: [at1('frame', 'ground', 1_500_000, 0)], carryChanges: [leaves('a', 1_200_000), leaves('b', 1_400_000)] } });
  const y = (id: string, at: number) => { const p = r.pose(id, at); return p && +p.p[1].toFixed(6); };
  assert.deepEqual([1_100_000, 1_199_999, 1_200_000].map((t) => y('a', t)), [0.8, +(1 - 0.199999 * 2).toFixed(6), 0], 'a: until 1.2 s');
  assert.deepEqual([1_100_000, 1_300_000, 1_400_000].map((t) => y('b', t)), [1.8, 1.4, 0], 'b: until 1.4 s');
  assert.deepEqual([1_100_000, 1_400_000, 1_500_000].map((t) => y('c', t)), [0.8, 0.2, 0], 'c: until the part\'s end');
});

test('a load of the captured world, which the layer draws itself, comes down with its crew and rests when it is drawn to', () => {
  const ws = new WorldState(), parts = new CarriedParts({ apply: () => {} }), entities = new Map<string, { id: string; p: number[] }>([['e_couch1', { id: 'e_couch1', in: { parent: 'world' }, p: [10, 0.9, 0], r: 0 } as never]]);
  const layer = { seq: 1, model: { entities } }, removed: string[] = [];
  const rec = (id: string, parent: string | null, pos: number[], extra: object = {}) => ({ id, kind: 'test:thing', parent, slot: null, pos, rot: UPRIGHT, at: null, ...extra });
  const both = (msg: object) => { ws.receive(msg as never); parts.receive(msg as never); };
  const step = (ms: number) => {
    ws.frames(parts.frames(ms * 1000) as never);
    const d = ws.next(layer as never, 0);
    if (d) { layer.seq = d.seq; removed.push(...d.diff.removes); for (const e of d.diff.upserts as { id: string; p: number[] }[]) entities.set(e.id, e); }
    return +entities.get('e_couch1')!.p[1].toFixed(6);
  };
  const couch = rec('load', 'crew', [0, 0, 0], { origin: 'e_couch1' });
  both({ t: 'snapshot', s: { nodes: [rec('ground', null, [0, 0, 0]), rec('crew', 'ground', [10_000_000, 900_000, 0]), couch], removed: [] } });
  both({ t: 'part', p: { number: 0, from: 0, to: 500_000, nodes: [], removed: [], samples: [at1('crew', 'ground', 0, 900_000)].map((s) => { s[4] = 10_000_000; return s; }), hash: true } });
  assert.equal(step(400), 0.9);
  const down = (t: number, yy: number): SampleRec => { const s = at1('crew', 'ground', t, yy); s[4] = 10_000_000; return s; };
  both({ t: 'part', p: { number: 1, from: 500_000, to: 1e6, nodes: [{ ...couch, parent: 'ground', pos: [10_000_000, 0, 0] }], removed: ['crew'], samples: [], hash: true,
    removedSamples: [down(500_000, 900_000), down(800_000, 0)], carryChanges: [{ at: 800_000, node: 'load', pose: { parent: 'ground', slot: null, pos: [10_000_000, 0, 0], rot: UPRIGHT } }] } });
  assert.deepEqual([500, 600, 700, 800, 1200].map(step), [0.9, 0.6, 0.3, 0, 0]);
  assert.deepEqual(removed, []);
});
