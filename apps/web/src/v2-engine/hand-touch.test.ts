// #8301: drawing follows the world's contacts. A move whose record names a contact point of its target's kind (a diner's
// `dine` at its own bowl) is drawn with the hand there: the take carries that point, in world metres, while it runs.
import test from 'node:test';
import assert from 'node:assert/strict';
import { V2Bridge } from './bridge.ts';
import { entityWithLook, defaultLookOf, seededLooksReady } from './take-bodies.ts';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
await seededLooksReady();

const Q = 2 ** 30, T0 = 1_000_000_000_000, E = entityWithLook('v2_b_7', defaultLookOf('b.7'));
// a table turned a quarter about +y (its +x along the world's -z), 4 m along +z, with two bowls; a defined kind
const TABLE = 'fixture:meal_table@1', HALF = Math.SQRT1_2 * Q;
const ENTRY = { owner: 'thing', points: { bowl_a: { role: 'contact', at_mm: [-270, 790, -400] }, bowl_b: { role: 'contact', at_mm: [270, 790, 300] },
  pot: { role: 'stand', at_mm: [0, 0, 0] } }, slots: { seat: { admits: 'body', posture: 'sit', at_mm: [-720, 460, -400] } } };

function take(contact: string, touch?: { on: string; at: [number, number, number]; to: [number, number, number] }) {
  const b = new V2Bridge({ rulesVersion: 'hand-touch/1' });
  const node = (id: string, parent: string | null, pos: number[], extra = {}) => ({ id, parent, pos: pos as [number, number, number], kind: 'souls:place@1', slot: null, rot: [Q, 0, 0, 0] as [number, number, number, number], at: null, ...extra });
  b.receive({ t: 'snapshot', s: { nodes: [node('w.0', null, [0, 0, 0]),
    node('k.1', null, [0, 0, 0], { kind: 'souls:kind@1', defines: TABLE, entry: new TextEncoder().encode(JSON.stringify(ENTRY)) }),
    node('t.1', 'w.0', [0, 0, 4_000_000], { kind: TABLE, rot: [HALF, 0, HALF, 0] }),
    node('b.7', 't.1', [0, 0, 0], { kind: 'souls:body@1', soul: 'fixture-diner', slot: 1, at: T0 })], removed: [] } });
  for (let n = 0; n < 16; n++) b.receive({ t: 'part', p: { number: n, from: T0 + n * 500_000, to: T0 + (n + 1) * 500_000, nodes: [], removed: [], samples: [],
    moves: n === 1 ? [{ body: 'b.7', name: 'souls:dine', target: 't.1', limbs: ['souls:hand-right'], contact, ...(touch ? { touch } : {}), run: 'eat', start: T0 + 600_000, ends: [T0 + 1_000_000, T0 + 1_400_000] }] : [] } });
  const takes = b.view.takes.chunks.map((c) => c.take as unknown as Take);
  return (seconds: number) => {
    const tick = T0 / 50_000 + seconds / 0.05, t = takes.find((x) => x.startTick <= tick && tick < x.startTick + x.ticks)!;
    return sampleTake(t, (T0 / 50_000 - t.startTick) * 0.05 + seconds).entities[E]?.state.handAt;
  };
}

test('#8301: an eating hand is drawn at the bowl its move record names, where the table has it in the world', () => {
  const at = take('bowl_a');
  assert.equal(at(0.4) ?? null, null, 'nothing before the move');
  const p = at(0.9) as number[];
  // bowl_a [-0.27, 0.79, -0.4] in the table's frame, turned a quarter about +y (x' = z, z' = -x), from the table at z 4
  assert.ok(Array.isArray(p) && p.length === 3, `the take carries the point: ${JSON.stringify(p)}`);
  for (const [i, want] of [-0.4, 0.79, 4.27].entries()) assert.ok(Math.abs(p[i] - want) < 1e-6, `[${p}] is the bowl in the world`);
  assert.equal(at(3.5) ?? null, null, 'and nothing once the move and its hold are over');
});

test('#8301: a contact the kind does not declare (or not as a contact) gives no point, and the hand is drawn as before', () => {
  for (const contact of ['souls:argument', 'pot']) {
    const at = take(contact);
    assert.equal(at(0.9) ?? null, null, contact);
  }
});

test("#8301: a record with a touch (#8300) is drawn where its touch says, the world's own point first", () => {
  const at = take('bowl_a', { on: 't.1', at: [100_000, 900_000, 0], to: [100_000, 900_000, 0] });
  const p = at(0.9) as number[];
  // [0.1, 0.9, 0] in the table's frame, turned a quarter about +y, from the table at z 4: not bowl_a's own place
  for (const [i, want] of [0, 0.9, 3.9].entries()) assert.ok(Math.abs(p[i] - want) < 1e-6, `[${p}] is the touch in the world`);
});
