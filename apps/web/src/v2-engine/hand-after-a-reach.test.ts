// #8856: the hands of a standing body around a take and a put. The world's records go through the page's own bridge,
// takes and people onto the real rigs, window after window as the live page draws them. Whatever idle turn the body was in
// (folded arms, a hand at the hair) and whatever cuts the reach short, neither hand jumps, and the thing stays in the hand.
// No kind is named in the code under test.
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
import { HumanViews, setHumanGround } from '../../../../mars/viewer/app/engine-view/humans.ts';
import { templateFromGltf } from '../../../../mars/viewer/app/engine-view/people.ts';
import { RecordedGaitContinuity } from '../../../../mars/viewer/app/engine-view/recorded-gait-continuity.ts';
import { TakePeople } from '../../../../mars/viewer/app/engine-view/take-replay.ts';

await seededLooksReady();
const Q = 2 ** 30, T0 = 1_000_000_000_000, PART = 500_000, FRAME = 1_000_000 / 60, AT = T0 + 6_000_000;
const TABLE = 'fixture:table@1', CUP = 'fixture:cup@1', BODY = 'souls:humanoid@1', enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
const family = { kind: BODY, resources: [{ name: 'souls:hand-left', class: 2 as const, slot: 1 }, { name: 'souls:hand-right', class: 2 as const, slot: 2 }] };
const rigDir = process.env.HUMAN_RIG_DIR ?? fileURLToPath(new URL('../../../../mars/viewer/public/modular/environment/', import.meta.url));
async function template(name: string) {
  const loader = new GLTFLoader();
  loader.register(() => ({ name: 'hand-after-a-reach-material', loadMaterial: async () => new THREE.MeshStandardMaterial() }));
  const read = async (file: string) => { const b = await readFile(rigDir + '/' + file); return loader.parseAsync(b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength), ''); };
  const wire = CHARACTER_WIRE[name as keyof typeof CHARACTER_WIRE], mesh = await read(wire.mesh);
  mesh.animations = (await read(wire.clips)).animations;
  return templateFromGltf(name, mesh);
}

/** A take or a put by a standing body: the hand (1 left, 2 right), how far ahead and to the right the thing is (mm), and what cuts the reach
 *  short, µs after the world's moment: a walk, or another move. */
type Reach = { mode: 'take' | 'put'; hand: 1 | 2; ahead?: number; aside?: number; walk?: number; move?: [name: string, after: number, lasts: number] };
function takesOf(r: Reach) {
  const b = new V2Bridge({ rulesVersion: 'hand-after-a-reach/1' }), rot = [Q, 0, 0, 0] as const;
  const node = (id: string, parent: string | null, kind: string, pos: number[], extra = {}) => ({ id, parent, kind, pos, slot: null as number | null, rot, at: null, ...extra });
  const onTable = { parent: 't.1', slot: 2, pos: [0, 0, 0], rot }, inHand = { parent: 'b.7', slot: r.hand, pos: [0, 0, 0], rot }, cup = node('c.1', 't.1', CUP, [0, 0, 0], { slot: 2 });
  const to = r.mode === 'take' ? inHand : onTable;
  b.receive({ t: 'snapshot', s: { nodes: [node('w.0', null, 'souls:place@1', [0, 0, 0], { family }),
    node('k.1', null, 'souls:kind@1', [0, 0, 0], { defines: CUP, entry: enc({ owner: 'thing', points: { grip: { role: 'grip', at_mm: [0, 40, 0] } } }) }),
    node('k.2', null, 'souls:kind@1', [0, 0, 0], { defines: TABLE, entry: enc({ owner: 'thing', slots: {} }) }), node('t.1', 'w.0', TABLE, [0, 0, 0], { slots: [[2, r.ahead ?? 450, 760, r.aside ?? 0, 0, 1]] }),
    node('b.7', 'w.0', BODY, [0, 0, 0], { soul: 'fixture-soul' }), r.mode === 'put' ? { ...cup, parent: 'b.7', slot: r.hand } : cup], removed: [] } } as never);
  const moves = r.move ? [{ body: 'b.7', name: r.move[0], start: AT + r.move[1], ends: [AT + r.move[1] + r.move[2] / 2, AT + r.move[1] + r.move[2]], target: null, run: 'm' }] : [];
  for (let n = 0; n < 20; n++) {
    const from = T0 + n * PART, here = (t: number) => t >= from && t < from + PART, samples: unknown[] = [];
    if (r.walk !== undefined) for (let t = AT + r.walk; t <= AT + r.walk + 3_000_000; t += 50_000) if (here(t)) samples.push(['b.7', 'w.0', null, t, 0, 0, -Math.round((t - AT - r.walk) * 1.3)]);
    b.receive({ t: 'part', p: { number: n, from, to: from + PART, removed: [], samples, moves: moves.filter((m) => here(m.start)), runEnds: [],
      nodes: here(AT) ? [{ ...cup, parent: to.parent, slot: to.slot }] : [], carryChanges: here(AT) ? [{ at: AT, node: 'c.1', pose: to }] : [] } } as never);
  }
  const chunks = (b.view.takes.chunks as unknown as { take: Take }[]).slice().sort((x, y) => x.take.startTick - y.take.startTick), gait = new RecordedGaitContinuity();
  return chunks.map((c) => ({ take: c.take, walked: gait.offsets(chunks as never, c as never) }));
}
type Frame = { ms: number; activity: string; palm: Record<'left' | 'right', THREE.Vector3>; holds: boolean; body: HumanViews; root: THREE.Object3D };
/** Every picture from 0.6 s before the world's moment to 2.4 s after it, at 60 a second, `phase` s into the idle turns. */
function play(tpl: Awaited<ReturnType<typeof template>>, r: Reach, phase: number, each?: (f: Frame) => void): Frame[] {
  const takes = takesOf(r); let inLayer = true;
  const picture = (_entry?: unknown, mode?: string) => { if (mode !== 'probe' && inLayer) return null; const object = new THREE.Mesh(new THREE.BoxGeometry(.08, .08, .08), new THREE.MeshBasicMaterial()); return { object, grip: [0, .04, 0] as [number, number, number], bounds: { min: [-.04, 0, -.04] as [number, number, number], max: [.04, .08, .04] as [number, number, number] }, dispose() { object.geometry.dispose(); } }; };
  const people = new TakePeople(takes[0].take, { heldPicture: picture as never }), views = (people as unknown as { humans: HumanViews }).humans, out: Frame[] = [];
  const setFrame = views.setFrame.bind(views); views.setFrame = (s, ...more) => setFrame(s.map(({ bodyModel: _, ...p }) => p as never), ...more); // each rig in turn, whatever look the id picks
  people.setTemplates([tpl]);
  try {
    for (let t = AT - 600_000; t < AT + 2_400_000; t += FRAME) {
      const tick = t / 50_000, { take, walked } = takes.find((x) => x.take.startTick <= tick && tick < x.take.startTick + x.take.ticks)!;
      people.setTake(take, walked); people.setWaterHistory(takes.map((x) => x.take).filter((x) => x.startTick <= take.startTick + take.ticks && x.startTick + x.ticks >= tick - 80)); // the windows the live page keeps (WorldMotionHistory)
      people.show((tick - take.startTick) * 0.05, t / 1e6 + phase);
      inLayer = !people.heldEntriesOf(Object.keys(views.bones())[0])?.entries.length; people.heldAgain();
      const [id, bones] = Object.entries(views.bones())[0], root = views.bodyObject(id)!, arms = (bones as unknown as { arms: { side: 'left' | 'right'; palm: [number, number, number] }[] }).arms;
      const held = (views as unknown as { heldPictures: Map<string, Map<string, unknown>> }).heldPictures.get(id);
      const f = { ms: (t - AT) / 1000, activity: people.frame!.entities[id].activity!, palm: Object.fromEntries(arms.map((a) => [a.side, new THREE.Vector3(...a.palm).sub(root.position)])) as Frame['palm'], holds: !!held?.size, body: views, root };
      out.push(f); each?.(f);
    }
  } finally { people.dispose(); }
  return out.slice(4); // (a held thing's picture is made from the second frame on)
}
/** The farthest a hand goes in one frame, m. Lowered out of the hair into a reach, a hand peaks at 0.11; the jumps were 0.25 to 0.91. */
const ONE_FRAME = 0.12;
const REACHES: [string, Reach][] = [['a take with the left hand', { mode: 'take', hand: 1 }], ['a take with the right hand', { mode: 'take', hand: 2 }], ['a put', { mode: 'put', hand: 1 }],
  ['a take a walk cuts short', { mode: 'take', hand: 1, walk: 100_000 }], ['a put a walk cuts short', { mode: 'put', hand: 1, walk: 400_000 }],
  ['a take a wave cuts short', { mode: 'take', hand: 1, move: ['souls:wave', 400_000, 2_000_000] }], ['a nod just after a take', { mode: 'take', hand: 1, move: ['souls:nod', 900_000, 1_500_000] }],
  // beyond the arm, the body leans over for it (below): in, out, and straightening when cut short
  ['a far take', { mode: 'take', hand: 1, ahead: 900, aside: 350 }], ['a far put', { mode: 'put', hand: 2, ahead: 900, aside: 350 }], ['a far take a walk cuts short', { mode: 'take', hand: 1, ahead: 900, walk: 100_000 }],
  ['a far take a wave cuts short', { mode: 'take', hand: 1, ahead: 900, move: ['souls:wave', 400_000, 2_000_000] }]];

test('#8856: around a standing take or put neither hand jumps, whatever the body did before and does next, and the thing stays in the hand', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      for (const [what, r] of REACHES) await t.test(`${name}: ${what}`, () => {
        for (const phase of [0, 2.5, 5, 10, 17.5]) {
          const f = play(tpl, r, phase), far: string[] = [];
          for (let i = 1; i < f.length; i++) for (const side of ['left', 'right'] as const) { const d = f[i].palm[side].distanceTo(f[i - 1].palm[side]); if (d > ONE_FRAME) far.push(`${side} ${d.toFixed(2)} m at ${f[i].ms.toFixed(0)} ms, ${f[i - 1].activity} to ${f[i].activity}`); }
          assert.deepEqual(far, [], `${phase} s into the idle turns`);
          for (const x of f) if (Math.abs(x.ms) > 1) assert.equal(x.holds, r.mode === 'take' ? x.ms > 0 : x.ms < 0, `${x.ms.toFixed(0)} ms: the thing in the hand or not`);
        }
      });
    }
  } finally { setHumanGround(null); }
});

/** At one moment, in the body's own frame (m, rad): the palm from the thing's grip, how far the chest is bent forward, where the
 *  head is and how far it looks from the thing, and the feet. */
function stance(f: Frame, grip: THREE.Vector3) {
  const v = [...(f.body as unknown as { views: Map<string, { spine: { body: THREE.Object3D; torso: THREE.Object3D; head: THREE.Object3D }; legs: { foot: THREE.Object3D }[] }> }).views.values()][0];
  const at = (o: THREE.Object3D) => o.getWorldPosition(new THREE.Vector3()).sub(f.root.position), head = at(v.spine.head), hips = at(v.spine.body);
  const faces = new THREE.Vector3(0, 0, 1).applyQuaternion(v.spine.head.getWorldQuaternion(new THREE.Quaternion()));
  return { short: f.palm.left.distanceTo(grip), bent: Math.atan2(head.x - hips.x, head.y - hips.y), hips, looksOff: faces.angleTo(grip.clone().sub(head)), feet: v.legs.map((l) => at(l.foot)) };
}
const DEG = Math.PI / 180;
test('#8856: a standing body leans over for a thing beyond its arm, its feet where they were and its eyes on it, and hardly for a near one', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      const lean = (ahead: number, aside: number) => {
        const grip = new THREE.Vector3(ahead / 1000, 0.8, aside / 1000), seen: { ms: number; s: ReturnType<typeof stance> }[] = [];
        play(tpl, { mode: 'take', hand: 1, ahead, aside }, 17.5, (f) => seen.push({ ms: f.ms, s: stance(f, grip) }));
        const near = (ms: number) => seen.reduce((a, b) => (Math.abs(b.ms - ms) < Math.abs(a.ms - ms) ? b : a)).s;
        return { before: near(-500), out: near(0), after: near(1_000), seen };
      };
      await t.test(`${name}: 0.97 m away`, () => {
        const { before, out, after, seen } = lean(900, 350);
        assert.ok(out.bent > 35 * DEG && out.bent < 60 * DEG, `bent ${(out.bent / DEG).toFixed(0)} degrees`);
        assert.ok(out.short < 0.3, `the palm ${out.short.toFixed(2)} m short of it`); // 0.49 to 0.50 before: the rest is for the world, which lets a thing be taken from here
        assert.ok(out.looksOff < 0.35, `the head looks ${(out.looksOff / DEG).toFixed(0)} degrees past it`);
        assert.ok(out.hips.x < before.hips.x && before.hips.y - out.hips.y < 0.03, 'the hips go back, not down');
        for (const { ms, s } of seen) s.feet.forEach((foot, i) => assert.ok(foot.distanceTo(before.feet[i]) < 0.02, `${ms.toFixed(0)} ms: a foot ${(foot.distanceTo(before.feet[i]) * 1000).toFixed(0)} mm from where it stood`));
        for (let i = 1; i < seen.length; i++) assert.ok(Math.abs(seen[i].s.bent - seen[i - 1].s.bent) < 6 * DEG, `${seen[i].ms.toFixed(0)} ms: the body bends ${((seen[i].s.bent - seen[i - 1].s.bent) / DEG).toFixed(0)} degrees in one frame`);
        assert.ok(Math.abs(after.bent - before.bent) < 3 * DEG, 'upright again');
      });
      await t.test(`${name}: within the arm`, () => {
        const { out } = lean(350, -100);
        assert.ok(out.short < 0.03, `the palm ${out.short.toFixed(2)} m from it`);
        assert.ok(out.bent < 15 * DEG, `bent ${(out.bent / DEG).toFixed(0)} degrees`);
      });
    }
  } finally { setHumanGround(null); }
});

/** The hand that holds, as it is drawn: how far the middle of its palm (between the wrist and the middle knuckle, not the
 *  rig's fixed palm point) is from the thing's grip, m, and how far the hand is bent against the forearm, rad. */
function grasp(f: Frame, side: 'left' | 'right') {
  type ArmBones = { side: number; lower: THREE.Object3D; hand: THREE.Object3D; fingers: THREE.Object3D[] };
  const inner = f.body as unknown as { views: Map<string, { arms: ArmBones[] }>; heldPictures: Map<string, Map<string, { picture: { object: THREE.Object3D } }>> };
  const at = (o: THREE.Object3D) => o.getWorldPosition(new THREE.Vector3()), arm = [...inner.views.values()][0].arms.find((a) => (a.side > 0 ? 'left' : 'right') === side)!;
  const thing = [...[...inner.heldPictures.values()][0].values()][0].picture.object, grip = thing.localToWorld(new THREE.Vector3(0, .04, 0));
  const wrist = at(arm.hand), knuckle = at(arm.fingers[5]);
  return { off: wrist.clone().lerp(knuckle, .5).distanceTo(grip), bent: wrist.clone().sub(at(arm.lower)).angleTo(knuckle.clone().sub(wrist)) };
}
test('#8856: from the moment of a take the grip of the thing is at the middle of the hand as it is drawn, and the wrist stays straight, whatever the idle turn does with the arms', async (t) => {
  setHumanGround(() => 0);
  try {
    for (const name of Object.keys(CHARACTER_WIRE)) {
      const tpl = await template(name);
      for (const [what, r] of [['the left hand', { mode: 'take', hand: 1 }], ['the right hand', { mode: 'take', hand: 2 }], ['the left hand, far', { mode: 'take', hand: 1, ahead: 900, aside: 350 }]] as [string, Reach][]) await t.test(`${name}: ${what}`, () => {
        // the idle turns at these moments: none, folded arms, looking round (a hand at the hair), hands on the hips
        for (const phase of [8, 36, 76, 1]) {
          const off: string[] = [], bent: string[] = [];
          play(tpl, r, phase, (f) => {
            if (f.ms < 1 || !f.holds) return;
            const g = grasp(f, r.hand === 1 ? 'left' : 'right');
            if (g.off > 0.015) off.push(`${(g.off * 1000).toFixed(0)} mm at ${f.ms.toFixed(0)} ms`);
            if (f.ms > 800 && g.bent > 20 * DEG) bent.push(`${(g.bent / DEG).toFixed(0)} degrees at ${f.ms.toFixed(0)} ms`); // (over the table the hand lies level)
          });
          assert.deepEqual([off.length, off[0], off.at(-1)], [0, undefined, undefined], `${phase} s into the idle turns: the thing beside the palm`);
          assert.deepEqual([bent.length, bent[0], bent.at(-1)], [0, undefined, undefined], `${phase} s into the idle turns: the wrist`);
        }
      });
    }
  } finally { setHumanGround(null); }
});
