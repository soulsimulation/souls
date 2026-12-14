import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import * as THREE from 'three';
import { WorldFound, type BuildNode } from '../v2-engine/creator-build.ts';
import { LOOK_MS, batchFocus, freshThings, inView, watchFreshBuilds } from './fresh-build.ts';

const Q = 2 ** 30, R: [number, number, number, number] = [Q, 0, 0, 0];
const node = (id: string, kind: string, parent: string | null, at: [number, number, number] = [0, 0, 0], more: Partial<BuildNode> = {}): BuildNode =>
  ({ id, kind, parent, pos: at.map((v) => v * 1e6) as [number, number, number], rot: R, ...more });
const world = (...extra: BuildNode[]) => new Map([node('w.0', 'souls:place', null), node('w.1', 'eden:ground', 'w.0'), ...extra].map((n) => [n.id, n]));

test('#6933: a new thing standing in the world is fresh; the world as found, bodies and what a body holds are not', () => {
  const ada = node('s.1', 'souls:humanoid', 'w.1', [5, 0, 5], { soul: 'grant-1' });
  const nodes = world(node('t.1', 'eden:park_bench', 'w.1', [9, 0, 9]), ada, node('t.2', 'eden:exercise_chair', 'w.1'),
    node('t.3', 'eden:hearth', 'w.1', [1.5, 0, 0]), node('t.4', 'eden:cup', 's.1'));
  assert.deepEqual(freshThings(nodes, new Set(['w.0', 'w.1', 't.1'])), ['t.2', 't.3']);
  assert.deepEqual(freshThings(nodes, new Set(nodes.keys())), [], 'nothing new');
});

test('#6933: a batch is framed at the middle of its things, with their spread', () => {
  assert.deepEqual(batchFocus([[0, 0, 0], [1.5, 0, 0]]), { x: 0.75, y: 0, z: 0, span: 1.5 });
  assert.equal(batchFocus([]), null);
});

test('#6933: things are in view only inside the picture and near enough to read', () => {
  const cam = new THREE.PerspectiveCamera(50, 16 / 9, 0.1, 5000);
  cam.position.set(0, 12, 20); cam.lookAt(0, 0, 0);
  assert.equal(inView(cam, [[0, 0, 0], [1.5, 0, 0]]), true, 'a few metres ahead');
  assert.equal(inView(cam, [[0, 0, 0], [0, 0, 60]]), false, 'one behind the camera');
  cam.position.set(0, 180, 160); cam.lookAt(0, 0, 0);
  assert.equal(inView(cam, [[0, 0, 0]]), false, 'in the picture of an overview, but too far to read');
});

test('#8060: the world as found is what the stream shows once it has played the parts its first pointer named', () => {
  const f = new WorldFound();
  f.take({ t: 'snapshot', s: { nodes: [], removed: [] } });
  f.take({ t: 'pointer', p: { newest: 7 } });
  f.take({ t: 'part', p: { number: 6 } });
  assert.equal(f.found, false, 'still catching up');
  f.take({ t: 'pointer', p: { newest: 9 } });
  f.take({ t: 'part', p: { number: 7 } });
  assert.equal(f.found, true, 'the newest part there was when the page opened');
  const none = new WorldFound();
  none.take({ t: 'pointer', p: { newest: null } });
  assert.equal(none.found, true, 'a stream with no parts to play');
});

test('#8060: God Mode opened while the stream catches up stays open; a build after the world as found is flown to', (t) => {
  t.mock.timers.enable({ apis: ['setInterval'] });
  const cam = new THREE.PerspectiveCamera(50, 16 / 9, 0.1, 5000);
  cam.position.set(0, 12, 200); cam.lookAt(0, 0, 0);
  const g = globalThis as unknown as { window?: unknown; requestAnimationFrame?: unknown };
  const had = { window: g.window, raf: g.requestAnimationFrame };
  let flights = 0;
  g.window = { __soulsEntity: { camera: cam, controls: { target: new THREE.Vector3() } } };
  g.requestAnimationFrame = () => { flights++; return 0; };
  t.after(() => { g.window = had.window; g.requestAnimationFrame = had.raf; });
  let nodes = world(), found = false, closed = 0;
  // the store's close is within reach, as GodPanel has it: a watcher that called it would close God Mode
  const god = { open: () => true, close: () => { closed++; } };
  const stop = watchFreshBuilds(god, { nodes: () => nodes, found: () => found });
  t.after(stop);
  t.mock.timers.tick(LOOK_MS);
  // the parts since the last checkpoint: the things that stood there before the page opened
  nodes = world(node('t.1', 'eden:park_bench', 'w.1', [9, 0, 9]), node('t.2', 'eden:hearth', 'w.1', [1.5, 0, 0]));
  t.mock.timers.tick(LOOK_MS);
  found = true;
  t.mock.timers.tick(LOOK_MS);
  t.mock.timers.tick(LOOK_MS);
  assert.equal(flights, 0, 'the world as found is not a fresh build');
  nodes = new Map([...nodes, ['t.3', node('t.3', 'eden:camp_chair', 'w.1', [2, 0, 0])]]);
  t.mock.timers.tick(LOOK_MS);
  assert.equal(flights, 1, 'a thing placed after it is flown to');
  // #8254: a build the owner asked for in God Mode keeps God Mode open, so its ticket is seen reaching Done there
  assert.equal(closed, 0, 'God Mode stays open through the build');
});
