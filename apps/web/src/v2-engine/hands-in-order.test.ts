// #8850: a thing taken, set down and taken again at once is drawn exactly once on every frame: in a hand, or where it was
// set. The page's own pieces, put together by the page's own `wireHands`: the stream's parts go to the bridge (the
// bodies and what each holds), to the world's own things and to the creators' kinds; a timer makes the log of diffs five
// times a second; on each frame the entity layer applies it at the tick the bodies are drawn at.
// Offline: node --import=./tools/test-harness/web-loader.mjs --test apps/web/src/v2-engine/hands-in-order.test.ts
import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { registerHooks } from 'node:module';
import { WorldModel, applyBatch, coreLibrary } from '@souls/world-compiler';
import { V2Bridge } from './bridge.ts';
import { entityWithLook, defaultLookOf, seededLooksReady } from './take-bodies.ts';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { CarriedParts } from './take-parts.ts';
import { CreatorKinds, entityId } from './creator-kinds.ts';
import { EdgeLog, WorldState } from './world-state.ts';
import { wireHands } from './picture-hands.ts';
import { setHandStep } from './hand-step.ts';
await seededLooksReady();

const Q = 2 ** 30, T0 = 1_000_000_000_000, TICK = 50_000, PART = 0.5;
type V3 = [number, number, number];
const ONE: [number, number, number, number] = [Q, 0, 0, 0], IN_HAND: V3 = [0, 0, 100_000], ROLL = 'fixture:roll@1', TABLE = 'fixture:table@1';
const ENTRY = new TextEncoder().encode(JSON.stringify({ format: 'souls-entry/1', kind: 'fixture:roll', owner: 'thing',
  geometry: { bounds_mm: [120, 75, 120], parts: [{ kind: 'box', at: [0, 37, 0], size: [120, 75, 120], tint: 'crust' }], palette: { crust: '#c08040' } }, points: { grip: { role: 'grip', at_mm: [0, 40, 0] } } }));
const node = (id: string, kind: string, parent: string | null, pos: V3, extra: object = {}) => ({ id, kind, parent, slot: null as number | null, pos, rot: ONE, at: null, ...extra });
/** Where the thing is from `at` (s): a body's hand, the table's slot 1 or 2, or gone from the world. */
type Step = { at: number; to: 'b.7' | 'b.8' | 1 | 2 | 'gone' };

async function layerOf() {
  (globalThis as { location?: unknown }).location ??= new URL('http://offline.invalid/w/fixture');
  const index = new URL('../gen-mesh/index.ts', import.meta.url).href;
  const hook = registerHooks({ load(url, ctx, next) { return url === index ? { format: 'module', shortCircuit: true, source: "export { meshFor } from './registry.ts';" } : next(url, ctx); } });
  const { WorldEntityLayer } = await import('../WorldEntityLayer.ts').finally(() => hook.deregister()); await import('../gen-mesh/kit.mesh.ts');
  const model = new WorldModel({ constants: { ground: 'land', extent: 350 }, seed: 'hands' }); model.library = coreLibrary();
  const layer = new WorldEntityLayer((p) => p);
  Object.assign(layer, { model, seq: 1, now: 1000, signal: new AbortController().signal }); layer.active = true;
  return { layer, model };
}

/** A world in which the thing goes where `steps` say, and the page that draws it. `made`: of a creator's kind, not of the
 *  captured world. The picture is `delay` s behind the world: about 12 ticks
 *  behind the newest chunk, as the page's. `full`: what the part that begins then would say comes as a new full copy of the world, before an empty part. */
async function page(steps: Step[], { made = false, delay = 1.2, full = NaN } = {}) {
  const { layer, model } = await layerOf();
  const bridge = new V2Bridge({ rulesVersion: 'hands-in-order/1' }), world = new WorldState(), kinds = new CreatorKinds(), parts = new CarriedParts(kinds), edges = new EdgeLog();
  const step = wireHands(parts, world, kinds, edges, () => bridge.view.takes.chunks), said: unknown[] = [];
  let edge: readonly unknown[] = [];
  const ID = 'c.1', rest = { parent: 't.1', slot: 1, pos: [0, 0, 0] as V3, rot: ONE };
  const pose = (to: Step['to']) => (typeof to === 'number' ? { ...rest, slot: to } : { parent: to, slot: 5, pos: IN_HAND, rot: ONE });
  let eid = entityId(ID);
  if (!made) {
    const r = applyBatch(model, { ops: [{ op: 'place', def: 'core/chair@2', name: 'cup', p: [-0.4, 0] }] } as never, 'god', 1);
    assert.equal(r.result.accepted, true, JSON.stringify(r.result));
    const cup = { ...structuredClone(model.get('cup')!), p: [-0.4, 0.75, 0] }; eid = cup.id; model.delete(eid);
    layer.applyEdge([{ type: 'edge', kind: 'world-diff', seq: 2, by: 'engine', handed: [eid], diff: { upserts: [cup], removes: [], defs: [], tiles: [] } } as never]);
  }
  const thing = node(ID, made ? ROLL : 'eden:cup@1', 't.1', [0, 0, 0], { slot: 1, ...(made ? {} : { origin: eid }) });
  const heard: ((e: MessageEvent) => void)[] = [], reader = { addEventListener: (_: 'message', fn: (e: MessageEvent) => void) => { heard.push(fn); } };
  kinds.watch(world.watch(parts.watch(reader as never)) as never); // the queue first, as the page has it (`keeps`)
  const read = (m: object) => { for (const fn of heard) fn({ data: m } as MessageEvent); bridge.receive(m as never); };
  const body = (id: string, x: number) => node(id, 'souls:body@1', 'w.0', [x, 0, 600_000], { soul: `fixture-${id}`, at: T0 });
  const copy = (...things: object[]) => read({ t: 'snapshot', s: { nodes: [node('w.0', 'souls:place@1', null, [0, 0, 0]), node('k.1', 'souls:kind@1', null, [0, 0, 0], { defines: ROLL, entry: ENTRY }),
    node('t.1', TABLE, 'w.0', [0, 0, 0], { slots: [[1, -400, 750, 0, 0, 1], [2, 400, 750, 0, 0, 1]] }), body('b.7', 0), body('b.8', 800_000), ...things], removed: [] } });
  copy(thing);
  const E = ['b.7', 'b.8'].map((id) => [id, entityWithLook(`v2_${id.replace('.', '_')}`, defaultLookOf(id))]);
  let next = 0;
  /** The part that ends at `(next + 1) * PART` s, as the reader posts it: the thing's last record, and each change dated. */
  const part = () => {
    const from = next * PART, to = from + PART, now = steps.filter((s) => s.at >= from - 1e-9 && s.at < to - 1e-9), gone = now.some((s) => s.to === 'gone'), moved = now.filter((s) => s.to !== 'gone');
    if (Math.abs(from - full) < 1e-9) { const last = steps.filter((s) => s.at < to - 1e-9).at(-1)!; copy(...(last.to === 'gone' ? [] : [{ ...thing, ...pose(last.to) }])); read({ t: 'part', p: { number: next++, from: T0 + from * 1e6, to: T0 + to * 1e6, samples: [], removed: [], nodes: [] } }); return; }
    read({ t: 'part', p: { number: next, from: T0 + from * 1e6, to: T0 + to * 1e6, samples: [], removed: gone ? [ID] : [], nodes: !gone && moved.length ? [{ ...thing, ...pose(moved.at(-1)!.to) }] : [],
      carryChanges: moved.map((s) => ({ at: Math.round(T0 + s.at * 1e6), node: ID, pose: pose(s.to) })) } });
    next++;
  };
  /** Where the picture of world time `s` draws the thing: each body that holds it, and its place out of the hands. */
  const draw = (s: number) => {
    const tick = (T0 / TICK) + s / 0.05;
    layer.applyEdge(edge as never, tick);
    const chunk = bridge.view.takes.chunks.map((c) => c.take as unknown as Take).find((t) => t.startTick <= tick && tick < t.startTick + t.ticks);
    assert.ok(chunk, `a chunk holds ${s} s`);
    const all = sampleTake(chunk, (tick - chunk.startTick) * 0.05).entities, at: string[] = [];
    for (const [id, e] of E) if ((((all[e]?.state as { heldEntries?: { entries?: { id: string }[] } } | undefined)?.heldEntries?.entries) ?? []).some((x) => x.id === ID)) at.push(id);
    const there = model.entities.get(eid), drawn = (layer as unknown as { drawn: Map<string, { removing?: boolean; obj: THREE.Object3D }> }).drawn.get(eid);
    assert.equal(!!there, !!drawn && !drawn.removing, `${s} s: the layer draws what its model has`);
    if (there) at.push(model.worldPose(there).x < 0 ? '1' : '2');
    return at;
  };
  /** Where the world has it at the tick the picture of `s` is on. */
  const truth = (s: number) => { const was = steps.filter((x) => Math.ceil(Math.round(x.at * 1e6) / TICK) * 0.05 <= s + 1e-6).at(-1)?.to ?? 1; return was === 'gone' ? [] : [String(was)]; };
  /** Plays to the picture of `end` s, a frame every 1/60 s; `hidden`: the wall times (s) with no frames. Gives the frames that
   *  were wrong. */
  let wall = delay, tock = wall;
  const play = (end: number, hidden: [number, number] = [0, 0]) => {
    const wrong: string[] = [];
    for (; wall - delay <= end; wall += 1 / 60) {
      while ((next + 1) * PART <= wall) part();
      const s = wall - delay;
      if (wall >= tock) { edge = step(layer as never, T0 + s * 1e6, 0, said, false); tock += 0.2; }
      if (wall > hidden[0] && wall < hidden[1]) continue;
      const is = draw(s), want = truth(s);
      if (is.join() !== want.join()) wrong.push(`${s.toFixed(2)} s: ${is.join(' and ') || 'nowhere'}, not ${want.join() || 'gone'}`);
    }
    return wrong;
  };
  /** What body `id` is last said to hold (its prop). */
  const prop = (id: string) => (bridge as unknown as { tracks: Map<string, { held: { prop: unknown }[] }> }).tracks.get(id)!.held.at(-1)?.prop ?? null;
  return { play, draw, truth, parts, prop, end: () => { setHandStep(null); layer.dispose(); } };
}

const sorts = [['a thing of the captured world', false], ["a thing of a creator's kind", true]] as const;
for (const [what, made] of sorts) {
  const run = async (steps: Step[], end: number, hidden?: [number, number], full?: number) => { const p = await page(steps, { made, full }); try { return { wrong: p.play(end, hidden), p }; } finally { p.end(); } };

  for (const gap of [0.3, 0.5, 1]) {
    test(`#8850: ${what} taken, set down and taken again ${gap} s later is drawn once on every frame`, async () => {
      for (const put of [3.02, 3.2, 3.4]) assert.deepEqual((await run([{ at: 2.3, to: 'b.7' }, { at: put, to: 2 }, { at: put + gap, to: 'b.7' }, { at: 5.6, to: 1 }], 7)).wrong, [], `set down at ${put} s`);
    });
    test(`#8850: ${what} set down by one Soul and taken by another ${gap} s later is drawn once on every frame`, async () => {
      for (const put of [3.02, 3.2, 3.4]) assert.deepEqual((await run([{ at: 2.3, to: 'b.7' }, { at: put, to: 2 }, { at: put + gap, to: 'b.8' }, { at: 5.6, to: 1 }], 7)).wrong, [], `set down at ${put} s`);
    });
  }

  test(`#8850: ${what} taken and set down twice in a burst is drawn once on every frame, also all in one part`, async () => {
    for (const at of [3.05, 3.3]) assert.deepEqual((await run([{ at, to: 'b.7' }, { at: at + 0.1, to: 2 }, { at: at + 0.2, to: 'b.7' }, { at: at + 0.3, to: 1 }], 5)).wrong, [], `from ${at} s`);
  });

  test(`#8850: ${what} that leaves the world with changes to come is drawn through them, until it leaves`, async () => {
    // it leaves with the part that ends at 4 s, which is as near as the stream says
    assert.deepEqual((await run([{ at: 2.3, to: 'b.7' }, { at: 3.1, to: 2 }, { at: 3.4, to: 'b.7' }, { at: 3.45, to: 2 }, { at: 3.999, to: 'gone' }], 5.5)).wrong, []);
  });

  // it goes with the part that ends at 4 s; `back`: on the table again, or into a hand
  const away = (back: Step['to']): Step[] => [{ at: 2.3, to: 'b.7' }, { at: 3.15, to: 2 }, { at: 3.999, to: 'gone' }, { at: 4.42, to: back }, { at: 5.6, to: 'b.8' }, { at: 6.2, to: 1 }];
  for (const back of [2, 'b.7'] as const) {
    test(`#8850: ${what} put into a closed container and out again (${back === 2 ? 'set down' : 'in a hand'}) before the picture is there is drawn until it goes and from when it is back`, async () => {
      assert.deepEqual((await run(away(back), 7.5)).wrong, []);
    });
    test(`#8850: ${what} gone and back (${back === 2 ? 'set down' : 'in a hand'}) while the tab is hidden is right on the first frame after`, async () => {
      for (const shown of [4.7, 5.4, 5.9, 8]) assert.deepEqual((await run(away(back), 8.5, [2.5, shown])).wrong, [], `hidden until ${shown} s`);
    });
  }

  test(`#8850: ${what} gone and back in a new full copy of the world is drawn from then on`, async () => {
    const p = await page(away(2).slice(0, 4), { made, full: 4 });
    try { assert.deepEqual(p.play(7).filter((w) => parseFloat(w) >= 4.5), []); } finally { p.end(); }
  });

  test(`#8850: ${what} taken, or taken, set down and taken, in the very part it leaves the world in is in the hand until then`, async () => {
    const go: Step = { at: 3.999, to: 'gone' }, on: Step[] = [{ at: 2.3, to: 'b.7' }, { at: 3.1, to: 2 }];
    for (const last of [[{ at: 3.55, to: 'b.8' }], [{ at: 3.55, to: 'b.7' }, { at: 3.65, to: 1 }, { at: 3.8, to: 'b.7' }], [{ at: 3.55, to: 'b.7' }, { at: 3.8, to: 1 }]] as Step[][]) {
      const p = await page([...on, ...last, go], { made });
      try { assert.deepEqual(p.play(6), []); for (const b of ['b.7', 'b.8']) assert.equal(p.prop(b), null, `${b} lets go of it as it leaves`); } finally { p.end(); }
    }
    assert.deepEqual((await run([{ at: 3.55, to: 'b.7' }, go, { at: 4.42, to: 2 }], 6)).wrong, [], 'its only change, and back later');
  });

  test(`#8850: ${what} that goes, comes back and goes again is drawn only while it is there`, async () => {
    const twice: Step[] = [...away(2).slice(0, 4), { at: 4.999, to: 'gone' }];
    assert.deepEqual((await run(twice, 7)).wrong, []);
    assert.deepEqual((await run([...twice, { at: 5.2, to: 1 }], 7.5)).wrong, []);
  });

  test(`#8850: ${what} is where it was then when the picture goes back in time, and again where it is now`, async () => {
    const p = await page([{ at: 2.3, to: 'b.7' }, { at: 3.1, to: 2 }, { at: 3.4, to: 'b.8' }, { at: 3.9, to: 1 }], { made });
    try {
      assert.deepEqual(p.play(5), []);
      for (const s of [3.5, 3.2, 2.5, 2.2, 3.15, 2.6, 4.2, 3.6, 4.6, 2.3 - 1e-8]) assert.deepEqual(p.draw(s), p.truth(s), `back at ${s} s`);
    } finally { p.end(); }
  });

  test(`#8850: ${what} handed about while the tab is hidden is right on the first frame after`, async () => {
    const steps: Step[] = [{ at: 2.3, to: 'b.7' }, { at: 3.1, to: 2 }, { at: 3.4, to: 'b.8' }, { at: 4.2, to: 1 }, { at: 4.7, to: 'b.7' }, { at: 6.1, to: 2 }];
    for (const back of [3.95, 4.5, 5.2, 6.4]) assert.deepEqual((await run(steps, 7.5, [2.5, back])).wrong, [], `hidden until ${back} s`);
  });

  test(`#8850: at most 64 changes of ${what} are kept, the oldest dropped first, and where it ends up is right`, async () => {
    const steps: Step[] = Array.from({ length: 90 }, (_, i) => ({ at: 2.05 + i * 0.1, to: i % 2 ? 2 : 'b.7' }) as Step);
    const p = await page(steps, { made });
    try {
      const last = p.play(12.5, [2.4, 12]);
      assert.deepEqual(last, [], 'right on the first frame and after');
      const kept = [...(p.parts as unknown as { hands: Map<string, { line: { changes: unknown[] } }> }).hands.values()].map((h) => h.line.changes.length);
      assert.ok(kept.length === 1 && kept[0] <= 64, `${kept} changes kept`);
    } finally { p.end(); }
  });
}
