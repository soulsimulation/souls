// #5365: the new camera films the past. In a past range the page's Follow is the planner's, the Soul filmed alone by
// where it is and where it walks (the world's facts are of the present); a jump of the tick is a cut.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import * as THREE from 'three';
import type { NodeRec, PartRec, SnapshotRec } from '../v2-engine/source/source.ts';
import { entityOf } from '../v2-engine/bridge.ts';

// what the page lends the camera's chunk: a worker for the space map, the address (the planner's seed)
const g = globalThis as unknown as Record<string, unknown>;
g.Worker ??= class { addEventListener() {} postMessage() {} terminate() {} };
g.location ??= { search: '', pathname: '/w/test/', href: 'http://127.0.0.1/w/test/' };
g.window ??= globalThis;
const { NewFollow, groupsIn, plannerFilms, handTakes } = await import('./follow-page.ts');
const { steerFollow } = await import('./stream-tap.ts');
const plannerModule = await import('./planner/planner.ts');
type Entity = import('./follow-page.ts').Entity;
type ChunkLike = import('./follow-page.ts').ChunkLike;

test('A1: a Follow of a Soul is the planner\'s in the past as live (main\'s switch had !past)', () => {
  const follow = { following: true, viewing: 'follow', focus: true, soul: true, flight: false, shot: false, eyes: false };
  assert.equal(plannerFilms(follow), true, 'a past moment is filmed by the planner: the switch has no past in it');
  // what still hands the camera elsewhere
  for (const k of ['flight', 'shot', 'eyes'] as const) assert.equal(plannerFilms({ ...follow, [k]: true }), false, k);
  for (const k of ['following', 'focus', 'soul'] as const) assert.equal(plannerFilms({ ...follow, [k]: false }), false, k);
  assert.equal(plannerFilms({ ...follow, viewing: 'broadcast' }), false);
});

test('#5389 A3: with ?steer=1 the planner keeps the camera after a drag; without it the old Follow takes it, as before', () => {
  const g = globalThis as { location?: unknown }, was = g.location, at = (search: string) => { g.location = { search, pathname: '/w/x/' }; };
  try {
    at(''); assert.equal(steerFollow(), false, 'off by default');
    assert.equal(handTakes({ steer: steerFollow(), plannerFilms: true }), 'old', 'off: a drag hands the camera to the old Follow');
    at('?steer=1'); assert.equal(steerFollow(), true);
    assert.equal(handTakes({ steer: steerFollow(), plannerFilms: true }), 'planner', 'on: the planner films on, steered');
    assert.equal(handTakes({ steer: true, plannerFilms: false }), 'old', 'a Follow the planner does not film is the old one\'s either way');
    at('?steer=0'); assert.equal(steerFollow(), false);
  } finally { g.location = was; }
  // and the planner, steered, films on: the frame after the drag is the planner's, at the hand's bearing
  const space = { sight: () => 0, clearance: () => 9, groundAt: () => 0, roomAt: () => 0 };
  const { FollowPlanner } = plannerModule;
  const planner = new FollowPlanner(space), input = { kind: 'soul' as const, members: [{ id: 'a', p: [0, 0, 0] as [number, number, number], future: [], facing: 0 }] };
  let view = { eye: [-6, 3, 6] as [number, number, number], look: [0, 1, 0] as [number, number, number], fov: 45, aspect: 16 / 9 };
  for (let i = 0; i < 300; i++) { const p = planner.update(i / 60, 1 / 60, input, view); view = { ...view, eye: p.eye, look: p.look }; }
  assert.equal(planner.steer(Math.PI / 3, 1), true);
  const p = planner.update(5, 1 / 60, input, view);
  assert.equal(p.reason, 'hand');
});

const Q = 2 ** 30;
const node = (id: string, kind: string, parent: string | null, extra: Partial<NodeRec> = {}): NodeRec =>
  ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null, ...extra });
const crew = (role: string, body: string) => ({ role, body, soul: `soul-${body}`, link: `l-${body}`, intent: `i-${body}` });
const A = entityOf('a'), B = entityOf('b');

/** One NewFollow whose live facts say: a and b dance together (started), and a has reserved the bench it stands at. */
function staged() {
  const nf = new NewFollow(), w = nf.world;
  const world: SnapshotRec = { removed: [], nodes: [
    node('ground', 'eden:ground@1', null),
    node('bench', 'core/bench@1', 'ground', { solids: [[0, 0, 900, 250, 0, 0, 450, 0, 0]], links: [['souls:reserves', 'a']] }),
    node('dance', 'souls:dance@abc', 'ground', { crewMembers: [crew('lead', 'a'), crew('follow', 'b')], fields: { 2: 2 } }),
    node('a', 'souls:body@1', 'ground', { soul: 'soul-a', links: [['souls:member', 'dance']] }),
    node('b', 'souls:body@1', 'ground', { soul: 'soul-b', links: [['souls:member', 'dance']] }),
  ] };
  w.facts.snapshot(world);
  w.nodeOf.set(A, 'a'); w.nodeOf.set(B, 'b');
  const entities: Record<string, Entity> = { [A]: { p: [0, 0, 0.6], yaw: 0, activity: 'dance' }, [B]: { p: [1.5, 0, 0.6], yaw: Math.PI, activity: 'dance' } };
  return { nf, w, entities };
}
const frame = (entities: Record<string, Entity>, past: boolean, chunks: readonly ChunkLike[] = [], tick = 100) =>
  ({ id: A, entities, chunks, tick, dt: 0.05, step: 1 / 60, fov: 50, aspect: 16 / 9, roots: [], past });

test('A2: in the past a body with an activity, a partner and a reserved thing in the live facts is one subject, no things', () => {
  const { nf, w, entities } = staged();
  // live: the facts are used (so the past's empty subject is the past's doing, not a world that says nothing)
  const live = nf.subject(frame(entities, false))!;
  assert.equal(w.facts.of('a')!.reserved!.id, 'bench');
  assert.deepEqual(live.company!.map((m) => m.id), [B], 'live: its dance partner is its company');
  assert.deepEqual(live.things!.map((t) => t.id), ['bench'], 'live: the bench it reserved and stands at is a thing in use');
  assert.match(live.doing ?? '', /dance/);
  // the past: the Soul alone
  const past = nf.subject(frame(entities, true))!;
  assert.deepEqual(past.members.map((m) => m.id), [A]);
  assert.deepEqual(past.things, []);
  assert.deepEqual(past.company, []);
  assert.equal(past.goal, null);
  assert.equal(past.kind, 'soul');
  assert.equal(past.doing, 'dance', 'what it is drawn doing is of the past, and stays');
  assert.equal(nf.interior.goal, null, 'no room goal from a reservation of the present');
  // the group finder (Broadcast's stage): bodies as drawn, their own activity kept, no published activity
  const gLive = groupsIn(w, entities, [], 100, 0.05, null), gPast = groupsIn(w, entities, [], 100, 0.05, null, true);
  assert.deepEqual(gLive.activities!.map((a) => a.id), ['dance']);
  assert.deepEqual(gPast.activities, []);
  assert.deepEqual(gPast.bodies.map((b) => [b.id, b.active ?? 0]), [[A, 1], [B, 1]], 'drawn doing something: of the past, kept');
});

/** A chunk of a walk along +x at 1.4 m/s, samples `every` ticks apart (mm). */
function walk(from: number, to: number, every: number): ChunkLike {
  const tracks: number[][] = [];
  for (let k = 0; k <= to - from; k += every) tracks.push([k, (from + k) * 0.05 * 1400, 0, 0]);
  return { fromTick: from, toTick: to, take: { startTick: from, tracks: { [A]: tracks } } };
}

test('A3: after a jump of the tick the page releases the planner, and its next pose is a cut, not a blend', () => {
  const { nf } = staged();
  const camera = new THREE.PerspectiveCamera(50, 16 / 9, 0.1, 1000), target = new THREE.Vector3();
  camera.position.set(8, 3, 8);
  const chunks = [walk(0, 400, 20), walk(5000, 5400, 20)];
  const at = (tick: number) => ({ [A]: { p: [tick * 0.05 * 1.4, 0, 0], yaw: 0 } as Entity });
  const run = (tick: number) => nf.frame({ ...frame(at(tick), true, chunks, tick), camera, target });
  for (let t = 20; t < 200; t += 1.2) assert.ok(run(t));
  const before = camera.position.clone();
  // no jump: the next pose moves on from the one before (a blend)
  run(201.2);
  assert.equal(nf.pose!.cut, false, 'a frame later, no cut');
  assert.ok(camera.position.distanceTo(before) < 1, 'the camera moved on from where it stood');
  // a seek in the past, as the page does it (LiveWorld: a jump of the tick makes the Follow fresh: release())
  nf.release();
  run(5100);
  assert.equal(nf.pose!.cut, true, 'the first pose after the jump is a cut');
  assert.ok(camera.position.distanceTo(new THREE.Vector3(5100 * 0.05 * 1.4, 0, 0)) < 30, 'set down by the Soul where it is now');
});

test('#5389: a gesture asks a turn and a change of ground distance; a tilt asks no change of distance', async () => {
  const { handOf } = await import('./follow-page.ts');
  const near = (a: number, b: number) => Math.abs(a - b) < 1e-9;
  // a tilt: the camera swings up round the look point at the same range (5 m out, 2 m up, to 3 m out, 4 m up, about)
  const r = Math.hypot(5, 2), up = { x: Math.sqrt(r * r - 16), y: 4, z: 0 };
  const tilt = handOf({ x: 5, y: 2, z: 0 }, up);
  assert.ok(near(tilt.daz, 0) && Math.abs(tilt.ddist) < 1e-9, `tilt asked ${tilt.ddist.toFixed(3)} m`);
  // a zoom out by half again: the ground distance 5 m grows by 2.5 m
  const zoom = handOf({ x: 5, y: 2, z: 0 }, { x: 7.5, y: 3, z: 0 });
  assert.ok(near(zoom.ddist, 2.5) && near(zoom.daz, 0));
  // a turn of 30 degrees at the same range, across the half-turn line too
  const at = (deg: number) => ({ x: 5 * Math.cos(deg * Math.PI / 180), y: 2, z: 5 * Math.sin(deg * Math.PI / 180) });
  assert.ok(near(handOf(at(0), at(30)).daz, Math.PI / 6) && near(handOf(at(170), at(-160)).daz, Math.PI / 6));
  assert.ok(Math.abs(handOf(at(0), at(30)).ddist) < 1e-9);
});

test("#7588: a walking Soul is filmed on the world's clock as the page plays it: where the page's clock stands at a part's end, so does the camera", () => {
  // a walk along +x at 1.4 m/s; the page's clock stands 0.15 s at the end of every half-second part (the next part
  // late), then runs double to catch up: what a busy machine's page does once or twice a second
  const chunks = [walk(0, 1000, 2)];
  const shown = (i: number) => { const t = i / 60, part = Math.floor(t / 0.5), u = t - part * 0.5; return part * 0.5 + (u < 0.15 ? 0 : ((u - 0.15) * 0.5) / 0.35); };
  const nf = new NewFollow(), camera = new THREE.PerspectiveCamera(50, 16 / 9, 0.1, 1000), target = new THREE.Vector3();
  camera.position.set(-6, 3, 4);
  let glide = 0, moved = 0;
  for (let i = 0; i < 20 * 60; i++) {
    const tick = 20 + shown(i) / 0.05, x = tick * 0.05 * 1.4, before = camera.position.clone();
    assert.ok(nf.frame({ id: A, entities: { [A]: { p: [x, 0, 0], yaw: 0 } }, chunks, tick, dt: 0.05, step: 1 / 60, fov: 50, aspect: 16 / 9, roots: [], past: false, camera, target }));
    if (i < 2 * 60) continue;
    const d = camera.position.distanceTo(before);
    if (shown(i) === shown(i - 1)) glide = Math.max(glide, d); else moved = Math.max(moved, d);
  }
  // (on the frames' own clock it glided on while the Soul stood, 30 mm a frame, and was caught up again: the reel's
  // jump at each part's end)
  assert.ok(glide < 1e-6, `while the Soul stands the camera stands (it moved ${(glide * 1000).toFixed(1)} mm in a frame)`);
  assert.ok(moved > 0.01, 'and it moves with the Soul');
});
