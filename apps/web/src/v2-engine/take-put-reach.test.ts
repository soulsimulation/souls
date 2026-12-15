// #8364: a take or a put is one tick in the world (its transfer record: the thing into the hand, or out of it, at that
// time). The page draws the hand at the thing where it rests, the world's place: at a take the hand reaches the thing's
// grip where the thing lies, and the hand holds it from the take's own time; at a put the hand carries it to where the
// world sets it, to the put's own time. A take and a put of a thing that is not food: a cup, on a table's slots.
import test from 'node:test';
import assert from 'node:assert/strict';
import { V2Bridge } from './bridge.ts';
import { entityWithLook, defaultLookOf, seededLooksReady } from './take-bodies.ts';
import { REACH, REACH_HOLD, REACH_IN, REACH_OUT } from './take-gestures.ts';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
await seededLooksReady();

const Q = 2 ** 30, T0 = 1_000_000_000_000, HALF = Math.round(Math.SQRT1_2 * Q), E = entityWithLook('v2_b_7', defaultLookOf('b.7'));
const CUP = 'fixture:cup@1', TABLE = 'fixture:table@1', enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
/** The cup's grip, 60 mm up its side; the table's two places for things, 750 mm up, 0.8 m apart. */
const CUP_ENTRY = { owner: 'thing', points: { grip: { role: 'grip', at_mm: [40, 60, 0] }, rim: { role: 'contact', at_mm: [0, 95, 0] } } };
const TAKE = T0 + 1_300_000, PUT = T0 + 3_200_000, IN_HAND: [number, number, number] = [0, 0, 100_000];

function play() {
  const b = new V2Bridge({ rulesVersion: 'take-put/1' });
  const node = (id: string, parent: string | null, kind: string, pos: number[], extra = {}) => ({ id, parent, kind, pos: pos as [number, number, number], slot: null as number | null, rot: [Q, 0, 0, 0] as [number, number, number, number], at: null, ...extra });
  const cup = node('c.1', 't.1', CUP, [0, 0, 0], { slot: 1 });
  b.receive({ t: 'snapshot', s: { nodes: [node('w.0', null, 'souls:place@1', [0, 0, 0]),
    node('k.1', null, 'souls:kind@1', [0, 0, 0], { defines: CUP, entry: enc(CUP_ENTRY) }),
    node('t.1', 'w.0', TABLE, [0, 0, 0], { slots: [[1, -400, 750, 0, 0, 1], [2, 400, 750, 0, 0, 1]] }),
    // the body stands at the table's side, turned a quarter about +y (its +z along the world's +x)
    node('b.7', 'w.0', 'souls:body@1', [0, 0, 600_000], { soul: 'fixture-soul', rot: [HALF, 0, HALF, 0], at: T0 }), cup], removed: [] } as never });
  for (let n = 0; n < 16; n++) b.receive({ t: 'part', p: { number: n, from: T0 + n * 500_000, to: T0 + (n + 1) * 500_000, removed: [], samples: [],
    nodes: n === 2 ? [{ ...cup, parent: 'b.7', slot: 5, pos: IN_HAND }] : n === 6 ? [{ ...cup, slot: 2 }] : [],
    carryChanges: n === 2 ? [{ at: TAKE, node: 'c.1', pose: { parent: 'b.7', slot: 5, pos: IN_HAND, rot: [Q, 0, 0, 0] } }]
      : n === 6 ? [{ at: PUT, node: 'c.1', pose: { parent: 't.1', slot: 2, pos: [0, 0, 0], rot: [Q, 0, 0, 0] } }] : [],
    // the form that takes or puts ends on that tick (its run's end), as a take or a put at a form's end does
    runEnds: n === 2 ? [{ body: 'b.7', at: TAKE }] : n === 6 ? [{ body: 'b.7', at: PUT }] : [] } as never });
  const takes = b.view.takes.chunks.map((c) => c.take as unknown as Take);
  return (us: number) => {
    const tick = Math.round(us / 50_000), t = takes.find((x) => x.startTick <= tick && tick < x.startTick + x.ticks)!;
    assert.ok(t, `a chunk holds ${(us - T0) / 1e6} s`);
    const e = sampleTake(t, (tick - t.startTick) * 0.05).entities[E]!;
    return { activity: e.activity, ...(e.state as Record<string, unknown>) } as Record<string, unknown> & { activity?: string };
  };
}
const near = (p: unknown, want: number[], what: string) => {
  assert.ok(Array.isArray(p) && p.length === 3 && p.every((v, i) => Math.abs(v - want[i]) < 1e-6), `${what}: ${JSON.stringify(p)}, not ${JSON.stringify(want)}`);
};
const held = (s: Record<string, unknown>) => ((s.heldEntries as { entries?: { id: string }[] } | undefined)?.entries ?? []).map((e) => e.id);

test('#8364: at a take the hand reaches the cup\'s grip where it rests, and holds it from the world\'s moment of the take', () => {
  const at = play();
  assert.notEqual(at(TAKE - REACH_IN - 50_000).activity, REACH, 'no reach before it begins');
  assert.equal(at(TAKE - REACH_IN).activity, REACH, 'the reach begins REACH_IN before the take');
  // the grip [0.04, 0.06, 0] on the table's slot 1 [-0.4, 0.75, 0], less the cup's place in the hand (0.1 m along the
  // body's +z, the world's +x)
  for (const t of [TAKE - REACH_IN, TAKE, TAKE + REACH_HOLD]) near(at(t).handAt, [-0.46, 0.81, 0], `the hand's point at ${(t - T0) / 1e6} s`);
  assert.equal(at(TAKE + REACH_HOLD).activity, REACH, 'the hand stays at the cup past the take, though the form ends on it');
  assert.deepEqual(held(at(TAKE - 50_000)), [], 'not in the hand before the take');
  assert.deepEqual(held(at(TAKE)), ['c.1'], 'in the hand from the take\'s own tick, not its part\'s end');
  assert.notEqual(at(TAKE + REACH_HOLD + REACH_OUT).activity, REACH, 'and the reach is over');
});

test('#8364: at a put the hand carries the cup to where the world sets it, and holds it to the world\'s moment of the put', () => {
  const at = play();
  assert.equal(at(PUT - REACH_IN).activity, REACH);
  // the grip on slot 2 [0.4, 0.75, 0], less the cup's place in the hand as it was
  for (const t of [PUT - REACH_IN, PUT, PUT + REACH_HOLD]) near(at(t).handAt, [0.34, 0.81, 0], `the hand's point at ${(t - T0) / 1e6} s`);
  assert.equal(at(PUT + REACH_HOLD).activity, REACH, 'the hand stays where it set the cup, though the form ends on the put');
  for (const t of [PUT - REACH_IN, PUT - 50_000]) assert.deepEqual(held(at(t)), ['c.1'], `in the hand at ${(t - T0) / 1e6} s`);
  assert.deepEqual(held(at(PUT)), [], 'and let go on the put\'s own tick, not its part\'s start');
});

// The layer draws a thing out of a hand. Its records reach the page about a second before the picture reaches them; a
// thing a hand takes stays where it rests until the picture reaches the take, and one a hand puts down is not drawn
// where it is set until the picture reaches the put (CarriedParts, as use-v2-souls.ts runs it five times a second, a
// take or a put HAND_AHEAD early). Each diff that hands it over says so (`handed`), with the take tick of the world's
// change (`handTick`): the layer waits for that tick, then lets go of it, or draws it on its place, at once.
const node2 = (id: string, kind: string, parent: string | null, pos: [number, number, number], extra: object = {}) =>
  ({ id, kind, parent, slot: null as number | null, pos, rot: [Q, 0, 0, 0] as [number, number, number, number], at: null, ...extra });
const ROLL = 'fixture:roll@1', ROLL_ENTRY = { format: 'souls-entry/1', kind: 'fixture:roll', owner: 'thing',
  geometry: { bounds_mm: [120, 75, 120], parts: [{ kind: 'box', at: [0, 37, 0], size: [120, 75, 120], tint: 'crust' }], palette: { crust: '#c08040' } }, points: { grip: { role: 'grip', at_mm: [0, 40, 0] } } };
const hands = [node2('w.0', 'souls:place@1', null, [0, 0, 0]), node2('t.1', TABLE, 'w.0', [0, 0, 0], { slots: [[1, -400, 750, 0, 0, 1], [2, 400, 750, 0, 0, 1]] }),
  node2('b.7', 'souls:body@1', 'w.0', [0, 0, 600_000], { soul: 'fixture-soul' })];
const handPart = (n: number, nodes: object[], carry: object[]) => ({ t: 'part', p: { number: n, from: T0 + n * 500_000, to: T0 + (n + 1) * 500_000, nodes, removed: [], samples: [], carryChanges: carry } });
const into = (id: string, at: number, parent: string, slot: number) => ({ at, node: id, pose: { parent, slot, pos: [0, 0, 0], rot: [Q, 0, 0, 0] } });

test('#8364: a made roll stays drawn where it rests until the picture reaches its take, and is drawn where it is put from the put', async () => {
  const { CreatorKinds, entityId } = await import('./creator-kinds.ts'), { CarriedParts, HAND_AHEAD } = await import('./take-parts.ts');
  const kinds = new CreatorKinds(), parts = new CarriedParts(kinds), eid = entityId('r.1');
  const layer = { seq: 1, model: { entities: new Map<string, { id: string; p?: number[] }>(), defs: new Map<string, unknown>() } };
  const read = (m: object) => { const c = (m as { p?: { nodes: never[]; carryChanges?: never[] }; s?: { nodes: never[] } }); kinds.transfers(c.p?.carryChanges); kinds.apply((c.p ?? c.s)!.nodes, []); parts.receive(m as never); };
  /** The picture at `s` s, a take or a put `ahead` s early: what the layer is sent, and what it then draws. */
  const draw = (s: number, ahead = 0) => {
    kinds.apply(parts.frames(T0 + s * 1e6, ahead * 1e6) as never, []);
    const d = kinds.next(layer as never, 0);
    if (d) { layer.seq = d.seq; for (const id of d.diff.removes) layer.model.entities.delete(id); for (const e of d.diff.upserts as { id: string }[]) layer.model.entities.set(e.id, e); for (const x of d.diff.defs as { ref: string }[]) layer.model.defs.set(x.ref, x); }
    return { handed: d?.handed ?? [], tick: d?.handTick ?? null, at: layer.model.entities.get(eid)?.p ?? null };
  };
  const roll = node2('r.1', ROLL, 't.1', [0, 0, 0], { slot: 1 });
  read({ t: 'snapshot', s: { nodes: [...hands, node2('k.1', 'souls:kind@1', null, [0, 0, 0], { defines: ROLL, entry: enc(ROLL_ENTRY) }), roll], removed: [] } });
  assert.deepEqual(draw(0).at, [-0.4, 0.75, 0], 'on the table');
  // the take at 1.3 s, read at 0.2 s (the part ending at 1.5 s, about a second before the picture reaches it)
  read(handPart(2, [{ ...roll, parent: 'b.7', slot: 5 }], [into('r.1', TAKE, 'b.7', 5)]));
  for (const s of [0.2, 0.8, 1.2]) assert.deepEqual(draw(s).at, [-0.4, 0.75, 0], `still where it rests at ${s} s`);
  const taken = draw(1.3);
  assert.equal(taken.at, null, 'in the hand from the take: not the layer\'s');
  assert.deepEqual(taken.handed, [eid], 'and handed over: the layer lets go of it at once');
  assert.equal(taken.tick, Math.ceil(TAKE / 50_000), 'on the take\'s own tick');
  // the put at 3.2 s, onto slot 2, read at 2.0 s
  read(handPart(6, [{ ...roll, slot: 2 }], [into('r.1', PUT, 't.1', 2)]));
  for (const s of [2.0, 2.6]) assert.equal(draw(s, HAND_AHEAD / 1e6).at, null, `still in the hand at ${s} s`);
  const put = draw(3.0, HAND_AHEAD / 1e6);
  assert.deepEqual(put.at, [0.4, 0.75, 0], 'where the world sets it, sent HAND_AHEAD before the put');
  assert.deepEqual(put.handed, [eid], 'drawn there at once');
  assert.equal(put.tick, Math.ceil(PUT / 50_000), 'from the put\'s own tick, which the layer waits for');
  assert.deepEqual(draw(4).handed, [], 'and only once');
});

test('#8364: a cup of the captured world goes into the hand at the take\'s time, and back onto the table at the put\'s', async () => {
  const { WorldState } = await import('./world-state.ts'), { CarriedParts } = await import('./take-parts.ts');
  const ws = new WorldState(), parts = new CarriedParts({ apply: () => {} });
  const entities = new Map<string, { id: string; p?: number[]; in?: { parent: string } }>([['e_cup', { id: 'e_cup', in: { parent: 'world' }, p: [-0.4, 0.75, 0], r: 0 } as never]]);
  const layer = { seq: 1, model: { entities } };
  const read = (m: object) => { parts.receive(m as never); ws.receive(m as never); };
  const draw = (s: number) => {
    ws.frames(parts.frames(T0 + s * 1e6));
    const d = ws.next(layer as never, 0);
    if (d) { layer.seq = d.seq; for (const id of d.diff.removes) entities.delete(id); for (const e of d.diff.upserts as { id: string }[]) entities.set(e.id, e as never); }
    return { handed: d?.handed ?? [], tick: d?.handTick ?? null, at: entities.get('e_cup')?.p ?? null };
  };
  const cup = node2('c.1', 'eden:cup@1', 't.1', [0, 0, 0], { slot: 1, origin: 'e_cup' });
  read({ t: 'snapshot', s: { nodes: [...hands, cup], removed: [] } });
  assert.deepEqual(draw(0).at, [-0.4, 0.75, 0]);
  read(handPart(2, [{ ...cup, parent: 'b.7', slot: 5 }], [into('c.1', TAKE, 'b.7', 5)]));
  for (const s of [0.2, 1.2]) assert.deepEqual(draw(s).at, [-0.4, 0.75, 0], `on the table at ${s} s`);
  const taken = draw(1.3);
  assert.equal(taken.at, null, 'in the hand from the take');
  assert.deepEqual(taken.handed, ['e_cup']);
  assert.equal(taken.tick, Math.ceil(TAKE / 50_000));
  read(handPart(6, [{ ...cup, slot: 2 }], [into('c.1', PUT, 't.1', 2)]));
  for (const s of [2.0, 3.0]) assert.equal(draw(s).at, null, `in the hand at ${s} s`);
  const put = draw(3.2);
  assert.deepEqual(put.at, [0.4, 0.75, 0], 'on the table\'s other place, from the put');
  assert.deepEqual(put.handed, ['e_cup']);
  assert.equal(put.tick, Math.ceil(PUT / 50_000));
});
