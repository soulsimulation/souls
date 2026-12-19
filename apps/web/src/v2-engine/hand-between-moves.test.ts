// #8653: a hand that takes or puts a thing while its body goes on with another move. The world's records go through the
// page's own bridge, takes and people onto the real rigs, as the live page draws them, window after window: a seated body
// tinkers at a bench with one hand and takes and puts a cup with the other. Nothing here is a meal and no kind is named
// in the code under test.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { V2Bridge } from './bridge.ts';
import { setKindEntries } from './kind-entries.ts';
import { seededLooksReady } from './take-bodies.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { CHARACTER_WIRE } from '../../../../mars/viewer/app/engine-view/character-wire.ts';
import { HumanViews, setHumanGround } from '../../../../mars/viewer/app/engine-view/humans.ts';
import { templateFromGltf } from '../../../../mars/viewer/app/engine-view/people.ts';
import { TakePeople } from '../../../../mars/viewer/app/engine-view/take-replay.ts';
import { sampleOne, sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';

await seededLooksReady();
const Q = 2 ** 30, T0 = 1_000_000_000_000, PART = 500_000, FRAME = 1_000_000 / 60;
const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/', import.meta.url));
async function template(name: string) {
  const loader = new GLTFLoader();
  loader.register(() => ({ name: 'hand-between-moves-material', loadMaterial: async () => new THREE.MeshStandardMaterial() }));
  const read = async (file: string) => { const b = await readFile(rigDir + '/' + file); return loader.parseAsync(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength), ''); };
  const wire = CHARACTER_WIRE[name as keyof typeof CHARACTER_WIRE], mesh = await read(wire.mesh);
  mesh.animations = (await read(wire.clips)).animations;
  return templateFromGltf(name, mesh);
}

const BENCH = 'fixture:bench@1', CUP = 'fixture:cup@1', BODY = 'souls:humanoid@1', enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
/** A bench with a seat facing +x and two places for things, 0.76 m up, in front of it and to its left and right. */
const BENCH_ENTRY = { owner: 'thing', points: { work: { role: 'contact', at_mm: [460, 790, 0] } }, slots: { seat: { admits: 'body', posture: 'sit', at_mm: [0, 460, 0], yaw_mdeg: 90000 } } };
const CUP_ENTRY = { owner: 'thing', points: { grip: { role: 'grip', at_mm: [0, 40, 0] } } };
const family = { kind: BODY, resources: [{ name: 'souls:hand-left', class: 2 as const, slot: 1 }, { name: 'souls:hand-right', class: 2 as const, slot: 2 }] };
/** The world's moments: the cup into the left hand and, later, out of it onto the bench's other place; the body's looped
 *  move begins again `again` after each (the other hand works, as the world's record says). */
const TAKE = T0 + 3_500_000;

/** How high the bench's places are, mm. */
const TOP = 760;
/** How often the page asked for the held thing only to work out the pose a fade starts from, in the last `play`. */
let probes = 0, takesPlayed: Take[] = [], wholeReads = 0;
type Frame = { at: number; activity: string; palm: Record<'left' | 'right', THREE.Vector3>; cup: THREE.Vector3 | null; low: number };
/** The lowest point of the left hand's own drawn surface (its skin, posed), m up. */
function handLow(body: THREE.Object3D): number {
  let low = Infinity; const p = new THREE.Vector3(), hand = new Set<THREE.Object3D>();
  body.updateMatrixWorld(true); body.getObjectByName('WristL')!.traverse((o) => hand.add(o));
  body.traverse((o) => { const m = o as THREE.SkinnedMesh; if (!m.isSkinnedMesh || !m.visible) return; const { skinIndex: si, skinWeight: sw } = m.geometry.attributes;
    for (let k = 0; k < si.count; k++) { let w = 0; for (let j = 0; j < 4; j++) if (hand.has(m.skeleton.bones[si.getComponent(k, j)])) w += sw.getComponent(k, j); if (w > .5) low = Math.min(low, m.localToWorld(m.getVertexPosition(k, p)).y); } });
  return low;
}
function play(tpl: Awaited<ReturnType<typeof template>>, again: number, contact = 'work', PUT = T0 + 9_500_000, phase = 0, shelf = TOP, drift = (_t: number) => 0, up = Infinity): Frame[] {
  const b = new V2Bridge({ rulesVersion: 'hand-between-moves/1' });
  const node = (id: string, parent: string | null, kind: string, pos: number[], extra = {}) => ({ id, parent, kind, pos: pos as [number, number, number], slot: null as number | null, rot: [Q, 0, 0, 0] as [number, number, number, number], at: null, ...extra });
  const cup = node('c.1', 't.1', CUP, [0, 0, 0], { slot: 2 }), rot = [Q, 0, 0, 0] as const;
  b.receive({ t: 'snapshot', s: { nodes: [node('w.0', null, 'souls:place@1', [0, 0, 0], { family }),
    node('k.1', null, 'souls:kind@1', [0, 0, 0], { defines: CUP, entry: enc(CUP_ENTRY) }), node('k.2', null, 'souls:kind@1', [0, 0, 0], { defines: BENCH, entry: enc(BENCH_ENTRY) }),
    node('t.1', 'w.0', BENCH, [0, 0, 0], { slots: [[1, 0, 460, 0, 90_000, 1], [2, 400, 760, -300, 0, 1], [3, 400, shelf, 250, 0, 1]] }),
    node('b.7', 't.1', BODY, [0, 0, 0], { soul: 'fixture-soul', slot: 1, at: T0 }), cup], removed: [] } as never });
  const work = (start: number, limb: string, run: string) => ({ body: 'b.7', name: 'souls:dine', target: 't.1', limbs: [limb, 'souls:eyes'], contact, run, start, ends: [start + 400_000, start + 3_600_000_000] });
  const moves = [work(T0, 'souls:hand-left', 'r1'), work(TAKE + again, 'souls:hand-right', 'r2'), work(PUT + again, 'souls:hand-left', 'r3')];
  const ends = [{ body: 'b.7', run: 'r1', at: TAKE }, { body: 'b.7', run: 'r2', at: PUT }];
  // `up`: it gets up then, as the world records a rise and where it lands, and nothing else goes on
  if (up < Infinity) { moves.splice(1, 2, { body: 'b.7', name: 'souls:rise', target: 't.1', limbs: ['souls:leg-left', 'souls:leg-right'], contact: 'souls:stand', run: 'up', start: up, ends: [up + 500_000, up + 800_000], land: { at: up + 1_100_000, on: 'w.0', position: [-600, 0, 0] } } as never); ends.splice(1, 1, { body: 'b.7', run: 'up', at: up + 1_100_000 }); }
  const hand = { parent: 'b.7', slot: 1, pos: [0, 0, 0] as [number, number, number], rot }, rest = { parent: 't.1', slot: 3, pos: [0, 0, 0] as [number, number, number], rot };
  for (let n = 0; n < 26; n++) {
    const from = T0 + n * PART, to = from + PART, here = (t: number) => t >= from && t < to;
    b.receive({ t: 'part', p: { number: n, from, to, removed: [], samples: [], moves: moves.filter((m) => here(m.start)), runEnds: ends.filter((e) => here(e.at)),
      nodes: here(up + 550_000) ? [node('b.7', 'w.0', BODY, [-600, 0, 0], { soul: 'fixture-soul' })] : here(TAKE) ? [{ ...cup, parent: 'b.7', slot: 1 }] : here(PUT) ? [{ ...cup, slot: 3 }] : [],
      carryChanges: here(TAKE) ? [{ at: TAKE, node: 'c.1', pose: hand }] : here(PUT) ? [{ at: PUT, node: 'c.1', pose: rest }] : [] } } as never);
  }
  const takes = b.view.takes.chunks.map((c) => c.take as unknown as Take).sort((x, y) => x.startTick - y.startTick);
  probes = 0; wholeReads = 0; takesPlayed = takes;
  // (a read of every body in a window lists them; a read of one does not)
  const counted = new Map(takes.map((take) => [take, { ...take, tracks: new Proxy(take.tracks, { ownKeys: (of) => { wholeReads++; return Reflect.ownKeys(of); } }) } as Take]));
  // the page's order in a frame: the people are posed, then its world layer gives up the cup it drew at the place (from
  // then on a hand's picture is made), then the people are asked again
  let inLayer = true;
  const picture = (_entry?: unknown, mode?: string) => { if (mode === 'probe') probes++; else if (inLayer) return null; const object = new THREE.Mesh(new THREE.BoxGeometry(.08, .08, .08), new THREE.MeshBasicMaterial()); return { object, grip: [0, .04, 0] as [number, number, number], bounds: { min: [-.04, 0, -.04] as [number, number, number], max: [.04, .08, .04] as [number, number, number] }, dispose() { object.geometry.dispose(); } }; };
  const people = new TakePeople(counted.get(takes[0])!, { heldPicture: picture as never }), views = (people as unknown as { humans: HumanViews }).humans, out: Frame[] = [];
  const setFrame = views.setFrame.bind(views); let off = 0;
  views.setFrame = (s, ...more) => setFrame(s.map(({ bodyModel: _, ...p }) => ({ ...p, p: [p.p[0], p.p[1], p.p[2] + off] }) as never), ...more); // each rig in turn, whatever look the id picks
  people.setTemplates([tpl]);
  try {
    for (let t = T0 + 2_000_000; t < T0 + 12_000_000; t += FRAME) {
      const tick = t / 50_000, take = takes.find((x) => x.startTick <= tick && tick < x.startTick + x.ticks);
      assert.ok(take, 'a window holds each frame');
      off = drift(t);
      people.setTake(counted.get(take)!); people.setWaterHistory(takes.filter((x) => x.startTick <= take.startTick && x.startTick + x.ticks >= tick - 80).map((x) => counted.get(x)!)); // the four seconds the live page keeps (WorldMotionHistory)
      people.show((tick - take.startTick) * 0.05, t / 1e6 + phase);
      inLayer = !people.heldEntriesOf(Object.keys(views.bones())[0])?.entries.length; people.heldAgain();
      const [id, bones] = Object.entries(views.bones())[0], arms = (bones as unknown as { arms: { side: 'left' | 'right'; palm: [number, number, number] }[] }).arms;
      const held = [...((views as unknown as { heldPictures: Map<string, Map<string, { picture: { object: THREE.Object3D } }>> }).heldPictures.get(id)?.values() ?? [])][0];
      out.push({ at: t, activity: people.frame!.entities[id].activity!, palm: Object.fromEntries(arms.map((a) => [a.side, new THREE.Vector3(...a.palm)])) as Frame['palm'],
        cup: held ? held.picture.object.getWorldPosition(new THREE.Vector3()) : null, low: Math.abs(t - TAKE) < 800_000 || Math.abs(t - PUT) < 800_000 ? handLow(views.bodyObject(id)!) : Infinity });
    }
  } finally { people.dispose(); }
  return out;
}
const steps = (f: Frame[], side: 'left' | 'right') => f.slice(1).map((x, i) => ({ at: x.at, d: x.palm[side].distanceTo(f[i].palm[side]), act: x.activity }));
/** The farthest a hand goes in one frame at 60 a second, m: 4.8 m/s. The reach itself, 0.5 m eased over 0.4 s, peaks below
 *  half of it; the jumps this guards against were 0.2 to 0.5 m. */
const ONE_FRAME = 0.08;
/** Reads of a whole window a picture may take, on average (20 when a fade's look back read everybody). */
const WHOLE = 2;
const s = (t: number) => ((t - T0) / 1e6).toFixed(2);

test('#8653: a hand that takes or puts a thing while the body\'s other move begins again never jumps, and the thing is in view while held', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      // with the other move's own contact known to the page, and with one it cannot place; the put at moments whose reach
      // begins or ends just before one of the page's half-second windows does, and the other move (it repeats about every
      // 7 s of the page's clock) with its hand down, on its way and up
      for (const [again, contact, after, phase] of [[150_000, 'work', 6, 0], [350_000, 'work', 6, 0], [350_000, 'unknown', 6, 0], [350_000, 'work', 5.85, 0], [350_000, 'work', 5.85, 3.5], [350_000, 'work', 6.1, 1.7], [450_000, 'work', 6.35, 5.2]] as const) await t.test(`${name}, the move again after ${again / 1e6} s at ${contact}, put after ${after} s, phase ${phase}`, () => {
        const PUT = TAKE + after * 1e6;
        const f = play(tpl, again, contact, PUT, phase), at = (us: number) => f.reduce((a, b) => (Math.abs(b.at - us) < Math.abs(a.at - us) ? b : a));
        for (const side of ['left', 'right'] as const) {
          const far = steps(f, side).filter((x) => x.d > ONE_FRAME);
          assert.deepEqual(far.map((x) => `${s(x.at)} s ${x.d.toFixed(2)} m ${x.act}`), [], `the ${side} palm, frame by frame`);
        }
        // the palm is at the cup's grip where the world has it rest: at the take's moment, and at the put's
        for (const [moment, want] of [[TAKE, [0.4, 0.8, -0.3]], [PUT, [0.4, 0.8, 0.25]]] as const) assert.ok(at(moment).palm.left.distanceTo(new THREE.Vector3(...want)) < 0.03, `at ${s(moment)} s the palm is at ${at(moment).palm.left.toArray()}`);
        // in the hand on each frame from the take's moment to the put's, and no longer
        for (const x of f) if (Math.abs(x.at - TAKE) > 1 && Math.abs(x.at - PUT) > 1) assert.equal(!!x.cup, x.at > TAKE && x.at < PUT, `${s(x.at)} s: in the hand or not`);
        // once the hand is back with it, the cup's foot is kept above the place the other hand works at (0.79 m)
        for (const x of f) if (x.at > TAKE + 1_300_000 && x.at < PUT - 450_000) assert.ok(x.cup!.y > 0.785, `${s(x.at)} s: the cup's foot at ${x.cup!.y.toFixed(3)} m is in the bench`);
        // the pose a fade starts from is worked out once for the fade, not on each of its frames, nor again when one of the
        // page's half-second windows begins in the middle of it (6 to 8 times)
        assert.ok(probes <= 4, `${probes} times`);
        // the body goes on with its move with the other hand
        assert.equal(at(TAKE + 1_500_000).activity, 'eat');
      });
    }
  } finally { setHumanGround(null); }
});

// The cup is held by its grip, 40 mm above its foot: drawn lower than that over a place, it is drawn in the bench. Both ways
// there were real: the hand came up to an empty place's cup from beside the body, through the top, and the fade from the
// pose before a put drew the hand under the straight way down.
test('#8653: between the place it rests at and the hand, a thing never goes below the surface it leaves or is put on, nor does the hand', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      for (const [again, phase, shelf] of [[350_000, 0, TOP], [150_000, 3.5, TOP], [350_000, 1.7, 860]] as const) await t.test(`${name}, the move again after ${again / 1e6} s at ${phase} s of its turn, put ${shelf} mm up`, () => {
        const PUT = TAKE + 6_000_000, f = play(tpl, again, 'work', PUT, phase, shelf), mm = (x: number) => Math.round(x * 1000);
        const over = (x: Frame, z: number) => Math.hypot(x.palm.left.x - .4, x.palm.left.z - z) < .2;
        const bad = { thing: [] as string[], palm: [] as string[], hand: [] as string[] };
        for (const x of f) for (const [moment, top, z] of [[TAKE, TOP, -.3], [PUT, shelf, .25]] as const) {
          if (Math.abs(x.at - moment) > 800_000 || x.activity !== 'reach') continue;
          const at = `${((x.at - moment) / 1000).toFixed(0)} ms`;
          if (x.cup && (moment === TAKE || over(x, z)) && mm(x.cup.y) < top - 2) bad.thing.push(`${at} ${mm(x.cup.y) - top} mm`);
          // (the hand comes from beside the body, below the bench: it is up within the first 0.12 s of its 0.4 s way, and goes down the last third of its 0.5 s back)
          if (x.at < moment - 280_000 || x.at > moment + 580_000) continue;
          if (over(x, z) && mm(x.palm.left.y) < top + 38) bad.palm.push(`${at} ${mm(x.palm.left.y) - top - 40} mm`);
          if (over(x, z) && mm(x.low) < top - 10) bad.hand.push(`${at} ${mm(x.low) - top} mm`);
        }
        assert.deepEqual(bad, { thing: [], palm: [], hand: [] }, 'the cup\'s foot under its surface; the palm under the grip\'s height; the hand\'s own skin more than 10 mm under the surface');
      });
    }
  } finally { setHumanGround(null); }
});

test('#8653: a holder whose seat moves away from where it took the thing (a boat) lowers it with the way, not in one step', async () => {
  setHumanGround(() => 0);
  try {
    const drift = (t: number) => Math.max(0, (t - TAKE - 2_000_000) / 1e6); // 1 m/s, from 2 s after the take
    const f = play(await template('casual'), 350_000, 'unknown', T0 + 12_800_000, 0, TOP, drift).filter((x) => x.at > TAKE + 1_300_000 && x.at < T0 + 12_000_000);
    const inSeat = f.map((x) => ({ ...x, palm: { left: x.palm.left.clone().setZ(x.palm.left.z - drift(x.at)), right: x.palm.right } }));
    const far = Math.max(...steps(inSeat, 'left').map((x) => x.d));
    assert.ok(drift(f.at(-1)!.at) > 3 && f[0].palm.left.y - f.at(-1)!.palm.left.y > .1, 'the seat went out of the place\'s reach, and the hand came down');
    assert.ok(far < .02, `the holding hand's largest step in one frame, in the seat's own frame: ${far.toFixed(3)} m`);
  } finally { setHumanGround(null); }
});

// The page drew a body getting up as half seated all the way, so what kept the thing over the place and the lap was halved in
// the first frame and gone after the last: it sank 31 to 44 mm into the bench, and the smallest body's hand fell 0.11 m.
test('#8653: a body that gets up with the thing just taken keeps it above the place it left, and its hand comes to standing without a jump', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      for (const after of [200_000, 900_000]) await t.test(`${name}, up ${after / 1e6} s after the take`, () => {
        const f = play(tpl, 350_000, 'work', T0 + 30_000_000, 0, TOP, undefined, TAKE + after), held = f.filter((x) => x.at > TAKE + 50_000);
        assert.ok(held.every((x) => x.cup) && held.at(-1)!.palm.left.y > .7, 'it stands with the thing in its hand');
        assert.deepEqual(held.filter((x) => Math.hypot(x.cup!.x - .4, x.cup!.z + .3) < .45 && x.cup!.y < TOP / 1000 - .002).map((x) => `${s(x.at)} s ${Math.round(x.cup!.y * 1000) - TOP} mm`), [], 'the cup\'s foot in the bench');
        assert.deepEqual(steps(held, 'left').filter((x) => x.d > ONE_FRAME).map((x) => `${s(x.at)} s ${x.d.toFixed(2)} m`), [], 'the holding hand, frame by frame');
      });
    }
  } finally { setHumanGround(null); }
});

test('#8653: one body read alone is the same body read with all the others, and a body the window has not is none', async () => {
  play(await template('casual'), 350_000);
  let read = 0;
  for (const take of takesPlayed) for (const id of Object.keys(take.tracks)) for (let t = 0; t <= take.ticks; t += .37) { assert.deepEqual(sampleOne(take, id, t * take.dt), sampleTake(take, t * take.dt).entities[id]); read++; }
  assert.ok(read > 100);
  assert.equal(sampleOne(takesPlayed[0], 'nobody', 0), undefined); assert.equal(sampleOne(takesPlayed[0], 'toString', 0), undefined);
});

test('#8653: each picture reads every body of its window once; what a body did before is read for that body alone', async () => {
  const f = play(await template('casual'), 350_000);
  assert.ok(wholeReads / f.length < WHOLE, `${(wholeReads / f.length).toFixed(2)} whole reads a frame`);
});

/** A thing 40 mm up its grip (`kind`, its entry in the stream or not) on a place 0.76 m up, before a standing body. */
function stand(kind: string, inStream: boolean, grip = 40) {
  const b = new V2Bridge({ rulesVersion: 'hand-between-moves/2' }), rot = [Q, 0, 0, 0] as const;
  const node = (id: string, parent: string | null, of: string, pos: number[], extra = {}) => ({ id, parent, kind: of, pos, slot: null as number | null, rot, at: null, ...extra });
  const thing = node('c.1', 't.1', kind, [0, 0, 0], { slot: 2 }), entry = enc({ owner: 'thing', points: { grip: { role: 'grip', at_mm: [0, grip, 0] } } });
  b.receive({ t: 'snapshot', s: { nodes: [node('w.0', null, 'souls:place@1', [0, 0, 0], { family }), ...(inStream ? [node('k.1', null, 'souls:kind@1', [0, 0, 0], { defines: kind, entry })] : []),
    node('t.1', 'w.0', BENCH, [0, 0, 0], { slots: [[2, 0, TOP, 300, 0, 1]] }), node('b.7', 'w.0', BODY, [0, 0, 0], { soul: 'fixture-soul' }), thing], removed: [] } } as never);
  let n = 0;
  /** Windows up to world µs `until`, with what changes hands in them. */
  const run = (until: number, changes: { at: number; into: boolean }[]) => { for (; T0 + n * PART < until; n++) { const from = T0 + n * PART, c = changes.filter((x) => x.at >= from && x.at < from + PART);
    b.receive({ t: 'part', p: { number: n, from, to: from + PART, removed: [], samples: [], moves: [], runEnds: [], nodes: c.map((x) => ({ ...thing, parent: x.into ? 'b.7' : 't.1', slot: x.into ? 1 : 2 })),
      carryChanges: c.map((x) => ({ at: x.at, node: 'c.1', pose: { parent: x.into ? 'b.7' : 't.1', slot: x.into ? 1 : 2, pos: [0, 0, 0], rot } })) } } as never); } };
  return { b, run, entry, takes: () => b.view.takes.chunks.map((c) => c.take as unknown as Take).sort((x, y) => x.startTick - y.startTick) };
}

// At full stretch a hand held level adds no length to the arm: levelled all the same, it stopped 0.16 to 0.21 m short of the place.
test('#8653: a standing body that just gets to the thing is not kept from it, and its hand rises to it no faster than it reaches', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) for (const [grip, short, fast] of [[40, .105, .08], [305, .01, .095]] as const) await t.test(`${name}, a grip ${grip} mm up`, async () => {
      const w = stand('fixture:late@1', true, grip); w.run(T0 + 6_000_000, [{ at: TAKE, into: true }]);
      const takes = w.takes(), people = new TakePeople(takes[0], {}), views = (people as unknown as { humans: HumanViews }).humans, setFrame = views.setFrame.bind(views);
      views.setFrame = (s, ...more) => setFrame(s.map(({ bodyModel: _, ...p }) => p as never), ...more); people.setTemplates([await template(name)]);
      let before: THREE.Vector3 | null = null, most = 0, miss = Infinity, deepest = -Infinity;
      try {
        for (let at = TAKE - 60 * FRAME; at < TAKE + 800_000; at += FRAME) {
          const tick = at / 50_000, take = takes.find((x) => x.startTick <= tick && tick < x.startTick + x.ticks)!;
          people.setTake(take); people.setWaterHistory(takes.filter((x) => x.startTick <= take.startTick)); people.show((tick - take.startTick) * 0.05, at / 1e6);
          const arms = (Object.values(views.bones())[0] as unknown as { arms: { side: string; palm: [number, number, number] }[] }).arms, palm = new THREE.Vector3(...arms.find((a) => a.side === 'left')!.palm);
          // (from the arm's second frame: in its first it leaves whatever this body's idle turn had it at)
          const off = palm.distanceTo(new THREE.Vector3(0, (TOP + grip) / 1000, .3)), under = TOP / 1000 - handLow(views.bodyObject(Object.keys(views.bones())[0])!);
          if (at < TAKE + 1) { if (before && at > TAKE - 390_000) most = Math.max(most, palm.distanceTo(before)); before = palm; miss = off; }
          // (beside the place, over the table; further back the hand hangs beside the body, off it)
          if (off < .2) deepest = Math.max(deepest, under);
        }
      } finally { people.dispose(); }
      assert.ok(miss < short, `the palm is ${miss.toFixed(3)} m from the grip at the take`);
      assert.ok(most < fast, `its largest step in one frame: ${most.toFixed(3)} m`);
      assert.ok(deepest < .01, `the hand's skin is ${deepest.toFixed(3)} m under the surface`);
    });
  } finally { setHumanGround(null); }
});

test('#8653: a thing taken before the page has its kind is reached for by its grip once the page has it', () => {
  const kind = 'fixture:unread@1', w = stand(kind, false), heights = () => [...new Set(w.takes().flatMap((x) => x.changes).filter((c) => c[2] === 'handAt' && c[3]).map((c) => Math.round((c[3] as number[])[1] * 1000)))];
  try {
    w.run(T0 + 5_000_000, [{ at: TAKE, into: true }]);
    assert.deepEqual(heights(), [TOP], 'not known yet: the place itself');
    setKindEntries(new Map([['fixture:unread', w.entry]]));
    w.run(T0 + 9_000_000, [{ at: T0 + 7_000_000, into: false }]);
    assert.ok(heights().includes(TOP + 40), `the hand's heights: ${heights()} mm`);
  } finally { setKindEntries(new Map()); }
});
