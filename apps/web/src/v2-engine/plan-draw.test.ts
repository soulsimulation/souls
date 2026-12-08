// #5508 (E214): a viewer sees nothing of a building plan (no box, no marks), and its parts where they were. The world's
// creator has it drawn as before while God Mode's Build is open, where a thing is picked by what is drawn.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { CarriedParts, bundledEntries } from './take-parts.ts';
import { CreatorKinds, entityId } from './creator-kinds.ts';
import { moveOp, placeOp, removeOp, buildKinds, thingOf, turnOp } from './creator-build.ts';
import { entryLooks } from './source/stream-scene.ts';
import { planPlaces } from './plan-entry.ts';

const Q = 2 ** 30, HASH = '1220abcdef012345';
type Json = Record<string, unknown>;
type Entry = Json & { kind: string; slots: Record<string, { kinds: string[]; at_mm: number[] }>; geometry: { bounds_mm: number[] } };
type Node = { id: string; kind: string; parent: string | null; pos: [number, number, number]; rot: [number, number, number, number]; slot: number | null } & Json;
type Up = { id: string; def: string; p: number[] };
const content = (f: string) => JSON.parse(readFileSync(new URL(`../../../../content/kinds/${f}.json`, import.meta.url), 'utf8')) as Entry;
const PARTS = ['rack_upright', 'rack_upright_12ft', 'rack_beam', 'deck_beam', 'two_by_four', 'plywood_sheet', 'stair_flight'].map((f) => content(`construction/${f}`));
const PLANS = ['rack_bay', 'deck_bay', 'deck_row_2', 'deck_row_3'].map((f) => content(`construction/${f}`));
const bytes = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
const node = (id: string, kind: string, parent: string | null, pos: [number, number, number], extra: Json = {}): Node =>
  ({ id, kind: `${kind}@${HASH}`, parent, slot: null, pos, rot: [Q, 0, 0, 0], ...extra });
const ground = [node('w.0', 'souls:world', null, [0, 0, 0]), node('g.1', 'mars:ground', 'w.0', [0, 0, 0])];
const PLAN = 'a1.7', AT: [number, number, number] = [10_000_000, 0, 20_000_000];
/** A plan at (10, 0, 20) m and the first `filled` of its places with a part of the kind each admits. */
const placed = (e: Entry, filled: number): Node[] => [node(PLAN, e.kind, 'g.1', AT),
  ...Object.values(e.slots).slice(0, filled).map((s, i) => node(`b2.${i + 1}`, s.kinds[0], PLAN, [0, 0, 0], { slot: i + 1 }))];

/** The page's creator kinds and carried parts as use-v2-souls.ts runs them, with a layer that takes each diff. */
function page(entries: ReadonlyMap<string, Uint8Array>) {
  const kinds = new CreatorKinds(), parts = new CarriedParts(kinds, entries);
  const layer = { seq: 1, model: { entities: new Map<string, Up>(), defs: new Map<string, Json>() } };
  const step = () => {
    kinds.apply(parts.frames(0) as never, []);
    const made = kinds.next(layer as never, 0);
    for (const d of (made?.diff.defs ?? []) as { ref: string }[]) layer.model.defs.set(d.ref, d);
    for (const u of (made?.diff.upserts ?? []) as Up[]) layer.model.entities.set(u.id, u);
    for (const id of (made?.diff.removes ?? []) as string[]) layer.model.entities.delete(id);
    return made;
  };
  return { kinds, parts, layer, step,
    show(nodes: Node[]) { kinds.apply(nodes as never, []); parts.receive({ t: 'snapshot', s: { nodes, removed: [] } } as never); step(); },
    part(nodes: Node[], removed: string[]) { kinds.apply(nodes as never, removed); parts.receive({ t: 'part', p: { from: 0, to: 1, nodes, removed, samples: [] } } as never); step(); },
    build(on: boolean) { (kinds as { showPlans?: boolean }).showPlans = on; return step(); },
    /** The shapes a node's drawing has; null when the page draws nothing for it. */
    shapes(id: string) { const e = layer.model.entities.get(entityId(id)), d = e && layer.model.defs.get(e.def) as { make: { args?: { shapes: Json[] } } } | undefined; return d ? d.make.args?.shapes ?? [] : null; },
    drawn: () => [...layer.model.entities.values()].sort((a, b) => a.id.localeCompare(b.id)) };
}
const library = () => new Map([...entryLooks({}), ...bundledEntries(Object.fromEntries([...PARTS, ...PLANS].map((e) => [e.kind, e])))]);
/** How many of a plan's places are filled: none, half, all. */
const stages = (e: Entry) => { const n = Object.keys(e.slots).length; return [0, Math.ceil(n / 2), n]; };

test('a viewer sees nothing of a plan, empty, half built or built, and each part in its place', () => {
  for (const e of PLANS) for (const filled of stages(e)) {
    const p = page(library()), why = `${e.kind}, ${filled} places filled`;
    p.show([...ground, ...placed(e, filled)]);
    assert.equal(p.shapes(PLAN), null, `${why}: the plan is not drawn`);
    assert.equal(p.drawn().length, filled, `${why}: each part is, and nothing else`);
    Object.values(e.slots).slice(0, filled).forEach((s, i) => {
      const at = p.layer.model.entities.get(entityId(`b2.${i + 1}`))!.p.map((v) => Math.round(v * 1000));
      assert.deepEqual(at, [10_000 + s.at_mm[0], s.at_mm[1], 20_000 + s.at_mm[2]], `${why}: part ${i + 1} in its place`);
    });
  }
});

test('while God Mode\'s Build is open the plan is drawn as before; opening and closing it changes no part', () => {
  for (const e of PLANS) for (const filled of stages(e)) {
    const p = page(library()), why = `${e.kind}, ${filled} places filled`;
    p.show([...ground, ...placed(e, filled)]);
    const parts = p.drawn();
    const open = p.build(true)!;
    assert.deepEqual((open.diff.upserts as Up[]).map((u) => u.id), [entityId(PLAN)], `${why}: only the plan is sent`);
    const frame = p.shapes(PLAN)!;
    assert.equal(frame.length, 12, `${why}: the twelve edges of its bounds`);
    assert.ok(frame.every((s) => s.color === '#8a8f96'));
    assert.equal(p.build(true), null, `${why}: sent once`);
    const close = p.build(false)!;
    assert.deepEqual([close.diff.removes, close.diff.upserts], [[entityId(PLAN)], []], `${why}: only the plan goes`);
    assert.deepEqual(p.drawn(), parts, `${why}: the parts are as they were`);
  }
});

test('with Build open a creator picks a plan by its drawing, moves, turns and removes it, and places another', () => {
  for (const e of PLANS) for (const filled of stages(e)) {
    const p = page(library()), why = `${e.kind}, ${filled} places filled`;
    p.show([...ground, ...placed(e, filled)]);
    p.build(true);
    const nodes = p.kinds.seen as Parameters<typeof thingOf>[0];
    assert.ok(p.layer.model.entities.has(entityId(PLAN)), `${why}: there is something to pick`);
    assert.equal(thingOf(nodes, entityId(PLAN)), PLAN, `${why}: and it names the plan`);
    assert.deepEqual(moveOp(nodes, PLAN, [1, 0, 2]), { op: 'move', node: PLAN, at: { x: 1_000_000, y: 0, z: 2_000_000 }, rot: [Q, 0, 0, 0] }, why);
    assert.equal((turnOp(nodes, PLAN, 0.2) as { op?: string }).op, 'move', why);
    assert.deepEqual(removeOp(PLAN), { op: 'remove', node: PLAN });
    assert.ok(buildKinds(nodes).includes(`${e.kind}@${HASH}`), `${why}: its kind can be placed`);
    assert.equal((placeOp(nodes, `${e.kind}@${HASH}`, [30, 0, 30]) as { op?: string }).op, 'place', why);
    // the plan moved while Build is open is drawn where it went; the plan removed is gone, with or without Build
    p.part([{ ...placed(e, filled)[0], pos: [1_000_000, 0, 2_000_000] }], []);
    assert.deepEqual(p.layer.model.entities.get(entityId(PLAN))!.p, [1, 0, 2], why);
    p.part([], [PLAN]);
    assert.equal(p.shapes(PLAN), null, why);
  }
});

test('a plan the page has only as its size and looks (the build\'s files) is not drawn for a viewer, before its looks come or after', () => {
  const e = content('carpentry/shade_site') as Entry & { looks: Json }, plan = planPlaces(e)!;
  const sizes = () => entryLooks({ [e.kind]: e.geometry.bounds_mm }, { [e.kind]: plan });
  const looks = new Map([[e.kind, bytes({ format: 'souls-entry/1', kind: e.kind, state: {}, slots: plan, geometry: e.geometry, looks: e.looks })]]);
  const p = page(sizes());
  p.show([...ground, node(PLAN, e.kind, 'g.1', AT)]);
  assert.equal(p.shapes(PLAN), null, 'no box while its looks are fetched');
  p.parts.addLooks(looks); p.step();
  assert.equal(p.shapes(PLAN), null, 'no marks after');
  p.build(true);
  assert.equal(p.shapes(PLAN)?.length, 8, 'the creator\'s, with Build open: its stakes and lines, as before');
});

const UPRIGHT = PARTS[0], BOUNDS = [1219, 2438, 2972];
/** A holder of two uprights, as a rack bay is, with the joins given. */
const holder = (kind: string, a: Json = {}, b: Json = {}) => ({ format: 'souls-entry/1', kind, owner: 'thing', geometry: { bounds_mm: BOUNDS },
  slots: { a: { admits: 'thing', kinds: [UPRIGHT.kind], at_mm: [0, 0, -1448], ...a }, b: { admits: 'thing', kinds: [UPRIGHT.kind], at_mm: [0, 0, 1448], ...b } } });

test('a kind with no model that is not a plan is drawn as before: a holder\'s frame, a thing\'s bounds box', () => {
  const entries: [string, Json][] = [['no joins', {}], ['its own place', { joins: [{ to: 'a' }] }], ['a place that is not there', { joins: [{ to: 'c' }] }],
    ['one that is and one that is not', { joins: [{ to: 'b' }, { to: 'c' }] }], ['an empty list', { joins: [] }], ['no list', { joins: 'b' }],
    ['no place named', { joins: [{ own: 'x' }] }], ['nothing in it', { joins: [null] }], ['an object\'s own word', { joins: [{ to: 'constructor' }] }]];
  for (const [why, a] of entries) {
    const p = page(bundledEntries({ u: UPRIGHT, h: holder('test:holder', a) }));
    p.show([...ground, node(PLAN, 'test:holder', 'g.1', AT)]);
    assert.equal(p.shapes(PLAN)?.length, 12, `joins: ${why}`);
  }
  const p = page(bundledEntries({ c: { format: 'souls-entry/1', kind: 'test:plain_thing', geometry: { bounds_mm: [800, 600, 400] } } }));
  p.show([...ground, node(PLAN, 'test:plain_thing', 'g.1', AT)]);
  assert.deepEqual(p.shapes(PLAN), [{ kind: 'box', at: [0, 0.3, 0], size: [0.8, 0.6, 0.4], color: '#b8a58a' }]);
});

test('a plan a creator defined is not drawn for a viewer either; one with a model or its own kit parts is', () => {
  const plan = holder('test:plan', {}, { joins: [{ to: 'a' }] }), marks = { shape: { shapes: [{ kind: 'box', at: [0, 5, 0], size: [1000, 10, 20] }] } };
  const define = (e: Json) => {
    const p = page(new Map());
    p.show([...ground, { ...node('k.1', 'souls:kind', 'w.0', [0, 0, 0]), kind: 'souls:kind', defines: `test:plan@${HASH}`, entry: bytes(e) }, node(PLAN, 'test:plan', 'g.1', AT)]);
    return p;
  };
  for (const [why, e] of [['its bounds box', plan], ['its marks', { ...plan, looks: marks }]] as [string, Json][]) {
    const p = define(e);
    assert.equal(p.shapes(PLAN), null, why);
    p.build(true);
    assert.equal(p.shapes(PLAN)?.length, 1, `${why}: the creator's, with Build open`);
  }
  const part = { kind: 'box', at: [0, 50, 0], size: [100, 100, 100] };
  assert.equal(define({ ...plan, geometry: { bounds_mm: BOUNDS, parts: [part] } }).shapes(PLAN)?.length, 1, 'its own kit parts');
  assert.notEqual(define({ ...plan, looks: { model: `upload:1220${'ab'.repeat(32)}` } }).shapes(PLAN), null, 'its model');
});
