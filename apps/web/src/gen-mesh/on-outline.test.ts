// #6895: a thing placed on an outline is drawn as the world lays it (import-eden `OnOutline`): one dance floor entry on
// a 4 m square, a 16 m square and a 16 by 4 m outline. Its tiles fill the floor stretched to the box; the deck keeps
// its size and stands at its point laid as the world lays the DJ's; a square is never turned, a long outline across
// the entry is.
import test from 'node:test'; import assert from 'node:assert/strict'; import { readFileSync } from 'node:fs';
import { kindDef } from '../v2-engine/creator-kinds.ts';
import { laidParts, lookKey, onOutlineOf, type OnOutline } from './vocab-look.ts';
import type { MeshCtx } from './registry.ts';

const bytes = readFileSync(new URL('../../../../content/kinds/together/dance_floor.json', import.meta.url));
const def = kindDef('eden:dance_floor@0123456789abcdef', new Uint8Array(bytes))!.def;
const args = (def.make as { args: Record<string, unknown> }).args;
type Shape = { kind: string; at: number[]; size?: number[]; tint?: string };
const ctx = (outline?: number[][]) => ({ def, args, params: {}, baked: { box: def.size.box }, entity: { id: 'floor', def: def.ref, in: { parent: 'world' }, ...(outline ? { params: { outline } } : {}) } }) as unknown as MeshCtx;
const rect = (cx: number, cz: number, w: number, d: number) => [[cx - w / 2, cz - d / 2], [cx + w / 2, cz - d / 2], [cx + w / 2, cz + d / 2], [cx - w / 2, cz + d / 2]];
const near = (a: number, b: number, what: string) => assert.ok(Math.abs(a - b) < 1e-6, `${what}: ${a} vs ${b}`);
/** A point of the entry's frame where the drawn picture puts it in the thing's frame: laid, at the middle, turned. */
const drawn = (o: OnOutline, p: number[]) => { const x = p[0] * o.stretch[0], z = p[2] * o.stretch[1]; return o.turned ? [o.middle[0] + z, o.middle[1] - x] : [o.middle[0] + x, o.middle[1] + z]; };

test('the entry is drawn as before with no outline', () => {
  assert.equal(onOutlineOf(ctx()), null);
  assert.equal(onOutlineOf({ ...ctx(rect(0, 0, 4, 4)), args: {} }), null, 'only a kit\'s parts are laid');
});

for (const [name, outline, turned] of [['4 m square', rect(-20, 30, 4, 4), false], ['16 m square', rect(0, 0, 16, 16), false], ['16 by 4 m', rect(5, 0, 16, 4), true]] as const) {
  test(`on a ${name} its tiles fill the stretched floor, the deck keeps its size, ${turned ? 'turned' : 'never turned'}`, () => {
    const o = onOutlineOf(ctx(outline as unknown as number[][]))!;
    assert.ok(o, 'laid on its outline');
    assert.equal(o.turned, turned);
    const lo = [0, 1].map((k) => Math.min(...outline.map((p) => p[k]))), hi = [0, 1].map((k) => Math.max(...outline.map((p) => p[k])));
    const shapes = (laidParts(args, o).shapes as Shape[]), before = args.shapes as Shape[];
    const tiles = shapes.filter((s) => s.tint?.startsWith('tile_'));
    assert.equal(tiles.length, 25);
    // the tiles' corners, drawn, span the entry's floor stretched as the world stretches it, and lie in the box
    const corners = (list: Shape[], o: OnOutline) => list.flatMap((t) => [-1, 1].flatMap((sx) => [-1, 1].map((sz) => drawn(o, [t.at[0] + sx * t.size![0] / 2, 0, t.at[2] + sz * t.size![2] / 2]))));
    const got = corners(tiles, { ...o, stretch: [1, 1] }), want = corners(before.filter((s) => s.tint?.startsWith('tile_')), o);
    for (const k of [0, 1]) for (const f of [Math.min, Math.max]) near(f(...got.map((c) => c[k])), f(...want.map((c) => c[k])), `the tiles' ${f.name} ${'xz'[k]}`);
    for (const c of got) for (const k of [0, 1]) assert.ok(c[k] >= lo[k] - 1e-9 && c[k] <= hi[k] + 1e-9, 'inside the outline');
    // and they still meet edge to edge: their drawn area is the stretched floor's
    const area = tiles.reduce((a, t) => a + t.size![0] * t.size![2], 0);
    near(area, 100 * o.stretch[0] * o.stretch[1], 'the tiles cover the stretched 10 by 10 m floor');
    // the deck: its size kept, its middle laid as the world lays a point there
    const i = before.findIndex((s) => s.tint === 'deck'), deck = shapes[i];
    assert.deepEqual(deck.size, before[i].size, 'the deck keeps its size');
    const at = drawn({ ...o, stretch: [1, 1] }, deck.at), laid = drawn(o, before[i].at);
    near(at[0], laid[0], "deck x"); near(at[1], laid[1], "deck z");
    if (!turned) assert.ok(at[1] < o.middle[1] && Math.abs(at[0] - o.middle[0]) < 1e-9, 'the deck behind the floor (toward -z), as the entry has it');
    assert.notEqual(lookKey(ctx(outline as unknown as number[][])), '', 'never merged with the plain instances');
  });
}
