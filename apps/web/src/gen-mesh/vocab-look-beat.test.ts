// S03 (#6220): a thing tagged `beat` turns its `wheel` (a mirror ball) and pulses its `light` parts while it is playing,
// as a pure function of world time; stopped, or untagged, nothing moves.
import test from 'node:test'; import assert from 'node:assert/strict'; import * as THREE from 'three';
import { applyLook, beatAt, BEAT_S, BEAT_TURN_S, setLooksClock } from './vocab-look.ts';
import type { MeshCtx } from './registry.ts';

const part = (role: string) => {
  const pivot = new THREE.Group(); pivot.userData.role = role;
  pivot.add(new THREE.Mesh(new THREE.SphereGeometry(1), new THREE.MeshStandardMaterial({ emissive: '#ffffff', emissiveIntensity: 1 })));
  return pivot;
};
function draw(playing: boolean, tags = ['dance', 'beat']) {
  const root = new THREE.Group(), ball = part('wheel'), light = part('light'); root.add(ball, light);
  const looks_table = [{ part: 'light', field: 'playing', do: 'glow', at: { true: 1000, false: 200 } }];
  const ctx = { def: { params: {}, tags, state: { playing: { type: 'bool', default: false } }, components: {} }, params: {},
    entity: { id: 'floor-1', state: { playing } }, args: { looks_table }, baked: { box: [8, 0.2, 8] } } as unknown as MeshCtx;
  applyLook(root, ctx);
  const frame = (o: THREE.Object3D) => { const m = o.children[0] as THREE.Mesh; m.onBeforeRender(null as never, null as never, null as never, null as never, null as never, null as never); return m; };
  return { ball, light, frame };
}
const glow = (m: THREE.Mesh) => (m.material as THREE.MeshStandardMaterial).emissiveIntensity;

test('beatAt: the ball turns once every BEAT_TURN_S and the lights peak on each whole beat, the same at the same time', () => {
  assert.equal(beatAt(0).turn, 0);
  assert.ok(Math.abs(beatAt(BEAT_TURN_S / 4).turn - Math.PI / 2) < 1e-9);
  assert.equal(beatAt(1_765_000_000).level, 1, 'brightest on a whole beat');
  assert.ok(beatAt(1_765_000_000 + BEAT_S * 0.75).level < 0.5, 'dim late in the beat');
  assert.deepEqual(beatAt(1_765_000_000.3), beatAt(1_765_000_000.3));
  for (let t = 0; t < 2; t += 0.01) { const { level } = beatAt(t); assert.ok(level >= 0.25 && level <= 1, String(level)); }
});

test('while playing, the ball turns with world time and the lights pulse; stopped, they rest', () => {
  let now = 1_765_000_000_000_000; setLooksClock(() => now);
  try {
    const on = draw(true);
    now += 2_000_000; on.frame(on.ball);
    assert.ok(Math.abs(on.ball.rotation.y - Math.PI / 2) < 1e-6, `a quarter turn in 2 s: ${on.ball.rotation.y}`);
    assert.equal(on.ball.userData.animates, true, 'a turning ball keeps its thing from freezing its matrices');
    const peak = glow(on.frame(on.light));
    now += 400_000; const late = glow(on.frame(on.light));
    assert.ok(late < peak * 0.5, `the light dims through the beat: ${peak} then ${late}`);
    now += 100_000; assert.equal(glow(on.frame(on.light)), peak, 'and is bright again on the next beat');

    const off = draw(false), before = glow(off.light.children[0] as THREE.Mesh);
    now += 1_234_567; off.frame(off.ball); off.frame(off.light);
    assert.equal(off.ball.rotation.y, 0, 'a stopped ball does not turn');
    assert.equal(glow(off.light.children[0] as THREE.Mesh), before, 'a stopped light does not pulse');

    const plain = draw(true, ['dance']);
    now += 2_000_000; plain.frame(plain.ball);
    assert.equal(plain.ball.rotation.y, 0, 'a thing not tagged beat keeps still');
  } finally { setLooksClock(() => null); }
});
