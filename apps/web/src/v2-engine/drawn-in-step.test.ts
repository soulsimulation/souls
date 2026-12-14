// #8127: the members of one activity are drawn in step, on the world's beat: the world's records through the page's own
// bridge and takes onto a real rig. A body outside any activity keeps its own phase.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { V2Bridge } from './bridge.ts';
import { seededLooksReady } from './take-bodies.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { CHARACTER_WIRE } from '../../../../mars/viewer/app/engine-view/character-wire.ts';
import { danceStyle } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';
import { HumanViews, setHumanGround, type SampledHuman } from '../../../../mars/viewer/app/engine-view/humans.ts';
import { templateFromGltf } from '../../../../mars/viewer/app/engine-view/people.ts';
import { TakePeople } from '../../../../mars/viewer/app/engine-view/take-replay.ts';

await seededLooksReady();
const Q = 2 ** 30, T0 = 1_000_000_000_000, HALF = 500_000, DT = 0.05; // T0: world µs, a whole beat
const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/', import.meta.url));
async function templates() {
  const loader = new GLTFLoader();
  loader.register(() => ({ name: 'in-step-test-material', loadMaterial: async () => new THREE.MeshStandardMaterial() }));
  const read = async (file: string) => { const b = await readFile(rigDir + '/' + file); return loader.parseAsync(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength), ''); };
  const mesh = await read(CHARACTER_WIRE.woman.mesh);
  mesh.animations = (await read(CHARACTER_WIRE.woman.clips)).animations;
  return Object.keys(CHARACTER_WIRE).map((name) => templateFromGltf(name, mesh)); // one rig for every body, so poses compare
}

type Extra = Record<string, unknown>;
const node = (id: string, parent: string | null, pos: number[], extra: Extra = {}) => ({ id, kind: 'eden:floor@1', parent, slot: null, pos, rot: [Q, 0, 0, 0], at: null, ...extra });
const body = (id: string, x: number, extra: Extra = {}) => node(id, 'w.1', [x * 1e6, 0, 0], { kind: 'souls:body@1', soul: 'soul-' + id, name: id, at: T0, ...extra });
const things = [node('w.0', null, [0, 0, 0], { kind: 'souls:place@1' }), node('w.1', 'w.0', [0, 0, 0])];
const ENDS: Record<string, number[]> = { dance: [400_000, 800_000], jumping_jacks: [600_000, 4_200_000] };
const move = (id: string, name: string, start: number, run: string, length?: number) =>
  ({ body: id, name: 'souls:' + name, start, ends: length ? [start + 400_000, start + length] : ENDS[name].map((e) => start + e), target: id, run });
type Move = ReturnType<typeof move>;

/** The page: what it has drawn of `bodies` at `at` (world µs) when it opened at part `opened`. */
async function page(bodies: ReturnType<typeof body>[], moves: Move[], at: number, opened = 0, later: Record<number, Extra> = {}) {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  type Msg = Parameters<V2Bridge['receive']>[0];
  b.receive({ t: 'snapshot', s: { nodes: [...things, ...bodies], removed: [] } } as unknown as Msg);
  let take: Take | undefined;
  for (let n = opened; T0 + n * HALF < at + 4_000_000; n++) {
    const from = T0 + n * HALF, to = from + HALF;
    const samples = n === opened ? bodies.map((x) => [x.id, x.parent, null, from, ...x.pos]) : [];
    b.receive({ t: 'part', p: { number: n, from, to, nodes: [], removed: [], samples, moves: moves.filter((m) => m.start >= from && m.start < to), ...later[n] } } as unknown as Msg);
    for (const c of b.view.takes.chunks) if (c.fromTick * 50_000 <= at && at < c.toTick * 50_000) take = c.take as unknown as Take;
  }
  assert.ok(take, 'the page has the chunk');
  const people = new TakePeople(take), views = (people as unknown as { humans: HumanViews }).humans, frames: SampledHuman[][] = [];
  people.setTemplates(await templates());
  const setFrame = views.setFrame.bind(views);
  // every body on the one rig, whatever body its id would get, so that poses compare
  views.setFrame = (s, ...rest) => { const on = s.map(({ bodyModel: _, ...p }) => p as SampledHuman); frames.push(structuredClone(on)); return setFrame(on, ...rest); };
  try {
    // the live page's own call: the place in the take, and the world's clock
    people.show(at / 1e6 - take.startTick * DT, at / 1e6);
    return new Map(bodies.map((x) => {
      const s = frames.at(-1)!.find((p) => p.id.startsWith('v2_' + x.id.replace('.', '_')))!, root = views.bodyObject(s.id)!;
      root.updateMatrixWorld(true);
      const inverse = new THREE.Matrix4().makeTranslation(...s.p).multiply(new THREE.Matrix4().makeRotationY(-s.yaw)).invert();
      const all = (part: RegExp) => views.meshPoints(s.id, 12).filter((p) => part.test(p.part)).map((p) => new THREE.Vector3(...p.p).applyMatrix4(inverse));
      return [x.id, { id: s.id, onBeat: s.onBeat, activity: s.activity, legs: all(/^(leg|foot)/), whole: all(/./) }] as const;
    }));
  } finally { people.dispose(); }
}
const apart = (a: THREE.Vector3[], b: THREE.Vector3[]) => { assert.ok(a.length > 10 && a.length === b.length); return Math.max(...a.map((p, i) => p.distanceTo(b[i]))); };
const SAME = 1e-3; // m
const six = ['b.1', 'b.2', 'b.3', 'b.4', 'b.5', 'b.6'];
/** One record a second from each body's start: the world's dance on the beat. */
const cycles = (ids: string[], run: string, from: (id: string) => number, every = 1_000_000, name = 'dance') =>
  ids.flatMap((id) => Array.from({ length: 12 }, (_, k) => move(id, name, from(id) + k * every, run))).sort((a, b) => a.start - b.start);

test('#8127: six dancers of one activity have one phase, one who joins late and a page opened mid-dance included; a lone body has its own', async () => {
  setHumanGround(() => 0);
  try {
    const bodies = [...six, 'b.7'].map((id, i) => body(id, i * 2));
    const late = (id: string) => (id === 'b.6' ? T0 + 2_500_000 : T0 + HALF); // an odd beat after the others
    const moves = [...cycles(six, 'a1.4', late), move('b.7', 'dance', T0 + 130_000, '9', 30_000_000)].sort((a, b) => a.start - b.start);
    for (const at of [T0 + 5_200_000, T0 + 5_700_000, T0 + 6_350_000]) {
      const drawn = await page(bodies, moves, at), first = drawn.get('b.1')!;
      for (const id of six) {
        const d = drawn.get(id)!;
        assert.equal(d.activity, 'dance'); assert.equal(d.onBeat, 'dance', id);
        assert.ok(apart(d.legs, first.legs) < SAME, `${id} steps with b.1 at ${at - T0} µs: ${apart(d.legs, first.legs)} m apart`);
      }
      const lone = drawn.get('b.7')!;
      assert.equal(lone.activity, 'dance'); assert.equal(lone.onBeat, undefined);
      assert.ok(apart(lone.legs, first.legs) > 0.02, `the lone dancer keeps its own phase: ${apart(lone.legs, first.legs)} m`);
      // a page that opened 3.5 s in, after every first record
      const opened = await page(bodies.slice(0, 6), moves, at, 7);
      for (const id of six) assert.ok(apart(opened.get(id)!.whole, drawn.get(id)!.whole) < SAME, `${id} as on the page open from the start`);
    }
    const styles = new Set(six.map((id) => danceStyle('v2_' + id)));
    assert.ok(styles.size > 1, 'the six dance in more than one style');
  } finally { setHumanGround(null); }
});

test('#8127: an exercise class is in lockstep: every member the same move at the same instant, a late one too', async () => {
  setHumanGround(() => 0);
  try {
    const bodies = [...six, 'b.7'].map((id, i) => body(id, i * 2));
    const jacks = cycles(six, 'a1.5', (id) => (id === 'b.6' ? T0 + 5_000_000 : T0 + HALF), 4_500_000, 'jumping_jacks').filter((m) => m.start < T0 + 30_000_000);
    const moves = [...jacks, move('b.7', 'jumping_jacks', T0 + 130_000, '9', 30_000_000)].sort((a, b) => a.start - b.start);
    for (const at of [T0 + 6_200_000, T0 + 6_650_000, T0 + 7_500_000]) {
      const drawn = await page(bodies, moves, at), first = drawn.get('b.1')!;
      for (const id of six) { assert.equal(drawn.get(id)!.activity, 'jumping-jacks'); assert.ok(apart(drawn.get(id)!.whole, first.whole) < SAME, `${id}: ${apart(drawn.get(id)!.whole, first.whole)} m from b.1`); }
      assert.ok(apart(drawn.get('b.7')!.whole, first.whole) > 0.02, 'the body alone keeps its own phase');
    }
    // Between two sets (4.2 s each, one every 4.5 s) a member who joined on another beat is still in step with the rest,
    // and so it is when the world also ends each set's run as it finishes.
    const odd = cycles(six, 'a1.5', (id) => (id === 'b.6' ? T0 + 2_000_000 : T0 + HALF), 4_500_000, 'jumping_jacks').filter((m) => m.start < T0 + 30_000_000);
    const sets = Object.fromEntries(Array.from({ length: 20 }, (_, n) => [n, { runEnds: odd.filter((m) => m.ends[1] >= T0 + n * HALF && m.ends[1] < T0 + (n + 1) * HALF).map((m) => ({ body: m.body, at: m.ends[1], run: m.run, how: 'done' })) }]));
    for (const at of [T0 + 6_250_000, T0 + 6_400_000]) {
      const drawn = await page(bodies, odd, at, 0, sets), first = drawn.get('b.1')!;
      assert.equal(drawn.get('b.6')!.activity, 'jumping-jacks', `b.6 between its sets at ${at - T0} µs`);
      assert.ok(apart(drawn.get('b.6')!.whole, first.whole) < SAME, `b.6 between its sets: ${apart(drawn.get('b.6')!.whole, first.whole)} m from b.1`);
    }
  } finally { setHumanGround(null); }
});

test('#8127: a role on the thing a body stands in puts its move on the beat; without the link it keeps its own phase, and leaving mid-move does not jump', async () => {
  setHumanGround(() => 0);
  try {
    // Both do the same dance from the same beat on the same thing; only b.1 and b.2 have a role there (a kind's own link).
    const link = { links: [['acme:mover', 'w.1']] }, elsewhere = { links: [['acme:mover', 'w.0']] };
    const bodies = [body('b.1', 0, link), body('b.2', 2, link), body('b.3', 4), body('b.4', 6, elsewhere)];
    const start: Record<string, number> = { 'b.1': T0 + HALF, 'b.2': T0 + 3 * HALF, 'b.3': T0 + HALF, 'b.4': T0 + HALF };
    const moves = bodies.map((b, i) => move(b.id, 'dance', start[b.id], String(20 + i), 30_000_000)).sort((a, b) => a.start - b.start);
    const at = T0 + 5_300_000, drawn = await page(bodies, moves, at);
    assert.ok(apart(drawn.get('b.1')!.legs, drawn.get('b.2')!.legs) < SAME, 'two members whose runs began a second apart');
    for (const id of ['b.3', 'b.4']) { assert.equal(drawn.get(id)!.onBeat, undefined, id); assert.ok(apart(drawn.get(id)!.legs, drawn.get('b.1')!.legs) > 0.02, id); }
    // A page opened 7 s in has only the records the world writes again, each at the first 0.8 s repeat past 15 s: off the beat.
    const rewritten = [...moves, ...['b.1', 'b.2', 'b.3'].map((id) => move(id, 'dance', start[id] + 15_200_000, moves.find((m) => m.body === id)!.run, 15_600_000))].sort((a, b) => a.start - b.start);
    const then = T0 + 18_300_000, open = await page(bodies, rewritten, then), opened = await page(bodies, rewritten, then, 14);
    for (const id of ['b.1', 'b.2']) { assert.equal(opened.get(id)!.activity, 'dance'); assert.ok(apart(opened.get(id)!.whole, open.get(id)!.whole) < SAME, `${id} as on the page open from the start`); }
    assert.equal(opened.get('b.3')!.onBeat, undefined);
    // b.1's link goes at 4 s, and the world writes its running move again after that.
    const left = { 8: { nodes: [{ ...bodies[0], links: undefined }] } }, again = move('b.1', 'dance', T0 + 4_500_000, '20', 26_000_000);
    const after = await page(bodies, [...moves, again], at, 0, left);
    assert.equal(after.get('b.1')!.onBeat, 'dance');
    assert.ok(apart(after.get('b.1')!.whole, drawn.get('b.1')!.whole) < SAME, 'the same place in the same move as if it had stayed');
  } finally { setHumanGround(null); }
});
