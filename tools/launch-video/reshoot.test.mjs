// #5780: a staged recording's moment filmed again with another camera. The command's settings, its span and metadata,
// and the two checks on what the page drew (same world within 1 cm at three ticks; the subject never off the frame 3 s,
// the eye never under the ground). The command itself runs on a kept scene world:
// `node tools/launch-video/reshoot.mjs --recording <id> --from 2 --to 22 --aspect 9:16 --camera orbit`.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { FRAMING, moveSpec, framingDistance } from '../../packages/camera/src/moves.ts';
import { recordingMeta } from '../recording-meta/meta.mjs';
import { captureFields } from './capture.mjs';
import { placesOfSeek, seekMessage } from './v2-history.mjs';
import { readFileSync } from 'node:fs';
import { bodyKey, framesOf, framing, lensFov, metaOf, movesOf, placesAt, sameWorld, settingsOf, sizeOf, spanOf } from './reshoot.mjs';

// the page's log fields (apps/web/src/camera/log.ts FRAME_FIELDS, SUBJECT_FIELDS)
const FRAME = ['t', 'dt', 'tick', 'ex', 'ey', 'ez', 'lx', 'ly', 'lz', 'fov', 'aspect', 'mode', 'user', 'shot', 'reason', 'high', 'cut', 'cost', 'sky', 'blocked', 'n'];
const SUBJECT = ['id', 'px', 'py', 'pz', 'fx', 'fz', 'hx', 'hy', 'hd', 'tx', 'ty', 'td', 'bx', 'by', 'hh', 'th', 'riding', 'indoors'];
/** A render's log: frames every `step` ticks from `t0`, two Souls walking (one at 1.2 m/s along x), the camera `eye`;
 *  `shift` ticks moves the world (a different world), `head(tick)` puts the first Soul's head on screen. */
function render({ t0 = 1000, ticks = 400, step = 1 / 3, shift = 0, eye = [0, 5, 10], head = () => [0, 0, 8], blocked = 0 } = {}) {
  const rows = [];
  for (let tick = t0; tick <= t0 + ticks; tick += step) {
    const w = tick + shift, a = [3 + 1.2 * (w - 1000) * 0.05, 0, 2], b = [-1, 0, 4 + 0.6 * Math.sin(w / 20)];
    const frame = Object.fromEntries(FRAME.map((k) => [k, 0]));
    Object.assign(frame, { t: (tick - t0) * 50, tick, ex: eye[0], ey: eye[1], ez: eye[2], blocked, n: 2 });
    const soul = (id, p, h) => SUBJECT.map((k) => ({ id, px: p[0], py: p[1], pz: p[2], hx: h[0], hy: h[1], hd: h[2] }[k] ?? 0));
    rows.push([...FRAME.map((k) => frame[k]), ...soul(0, a, head(tick)), ...soul(1, b, [0.2, 0.1, 9])]);
  }
  return { format: 'camera-reel-log/1', frame: FRAME, subject: SUBJECT, bodies: ['aa11.0', 'bb22.0'], rows };
}

test('R1: the command\'s settings pass through: camera, subject, aspect, lens, speed; a bad one is refused with its reason', () => {
  const s = settingsOf({ recording: 'hamlet', from: '2', to: '22' });
  assert.deepEqual({ ...s }, { recording: 'hamlet', from: 2, to: 22, camera: 'plan', subject: null, aspect: '16:9', lens: null, framing: null, speed: 1, short: 720 });
  assert.equal(settingsOf({ recording: 'h', from: '0', to: '5', camera: 'orbit,track', aspect: '9:16', lens: '85', speed: '2', subject: 'ada' }).lens, 85);
  assert.throws(() => settingsOf({ from: '5', to: '2', camera: 'zoom', aspect: '4:3', lens: '2', speed: '3' }), (e) =>
    ['--recording', '--from', '--camera', '--aspect', '--lens', '--speed'].every((w) => e.message.includes(w)));
  assert.equal(movesOf('plan'), undefined, 'plan: every move, the planner picks');
  assert.deepEqual(movesOf('follow'), ['track', 'lead']);
  assert.deepEqual(movesOf('orbit,pan'), ['orbit', 'pan']);
  assert.deepEqual(sizeOf('16:9'), [1280, 720]); assert.deepEqual(sizeOf('9:16'), [720, 1280]); assert.deepEqual(sizeOf('1:1'), [720, 720]);
  assert.ok(Math.abs(lensFov(50) - 26.99) < 0.01 && Math.abs(lensFov(24) - 53.13) < 0.01, `${lensFov(50)} ${lensFov(24)}`);
  const run = { take: { startedAtMs: 1_795_000_000_000, seconds: 24 } };
  assert.deepEqual(spanOf(run, 2, 22), { fromUs: 1_795_000_002_000_000, toUs: 1_795_000_022_000_000 });
  assert.throws(() => spanOf(run, 2, 30), /the take is 24 s long/);
  assert.equal(bodyKey('aa11.0'), 'aa11-0'); assert.equal(bodyKey('aa11:3'), 'aa11-3'); assert.equal(bodyKey('aa11-3'), 'aa11-3');
  assert.equal(bodyKey('v2_aa11_0'), bodyKey('aa11.0'), 'the page\'s camera log names the planner\'s subject (farm run 5: never matched)');
});

test('a lens passes through the planner: its field of view, the framing\'s size kept by standing further back', () => {
  const track = [0, 0.25, 0.5].map((t) => ({ t, p: [0, 0, 0], heading: 0, frame: 0, radius: 0.45, height: 1.75, speed: 0, present: true }));
  const opts = { duration: 0.5, aspect: 16 / 9, framing: 'medium', side: 1 };
  assert.equal(moveSpec('track', track, ['a'], opts).fov, FRAMING.medium.fov, 'no lens: the framing\'s own, as before');
  assert.equal(moveSpec('track', track, ['a'], { ...opts, fov: 27 }).fov, 27);
  const near = framingDistance(track[0], 'medium', 16 / 9), far = framingDistance(track[0], 'medium', 16 / 9, 1, 27);
  const fill = (d, fov) => 1.75 / (2 * d * Math.tan((fov * Math.PI) / 360));
  assert.ok(far > near && Math.abs(fill(near, FRAMING.medium.fov) - fill(far, 27)) < 1e-9, 'the subject fills the same part of the frame');
});

test('R3: a re-shoot\'s metadata names the recording, its world ticks and the new camera\'s settings', () => {
  const rec = { id: 'hamlet-reshoot', run: { scene: { world: { template: 'worlds/templates/hello-hamlet.json' } } } };
  const s = settingsOf({ recording: 'hamlet-reshoot', from: '2', to: '22', aspect: '9:16', camera: 'orbit', lens: '35', subject: 'ada' });
  const shot = { fromTick: 35_900_040, toTick: 35_900_440, live: false, move: 'orbit:L:medium', score: 0.81, subjects: ['aa11.0'] };
  const meta = recordingMeta('x.mp4', captureFields({ shot, speed: 1, hour: '17:30', playedAt: 0, endedAt: 20_000, meta: metaOf(rec, s, shot) }), { probe: () => ({ width: 720, height: 1280, fps: 60 }), commit: () => 'c'.repeat(40) });
  assert.deepEqual(meta.recording, { id: 'hamlet-reshoot' });
  assert.deepEqual(meta.worldTime, { from: 35_900_040, to: 35_900_440, unit: 'tick' });
  assert.deepEqual(meta.world, { template: 'hello-hamlet' }); assert.equal(meta.kind, 'staged');
  assert.deepEqual(meta.camera, { mode: 'shot', move: 'orbit:L:medium', live: false, speed: 1, hour: '17:30', asked: 'orbit', subject: 'ada', aspect: '9:16', lens: 35, fov: lensFov(35), take: { from: 2, to: 22 }, score: 0.81 });
  assert.deepEqual([meta.width, meta.height, meta.fps], [720, 1280, 60]);
});

test('R2: the same world drawn by two cameras matches within 1 cm at three ticks; a different world does not', () => {
  const a = framesOf(render()), b = framesOf(render({ t0: 1100, ticks: 300, step: 0.29, eye: [8, 2, -6] }));
  const same = sameWorld(a, b, [1000, 1400], [1100, 1400]);
  assert.equal(same.pass, true, JSON.stringify(same));
  assert.deepEqual(same.ticks, [1175, 1250, 1325], 'a quarter, half and three quarters of the overlap');
  assert.equal(new Set(same.rows.map((r) => r.body)).size, 2, 'every Soul drawn in both');
  assert.ok(same.maxM < 0.01, `${same.maxM}`);
  const other = sameWorld(a, framesOf(render({ shift: 2 })), [1000, 1400], [1000, 1400]);
  assert.equal(other.pass, false); assert.ok(other.maxM > 0.1, `two ticks later is ${other.maxM} m`);
  assert.equal(sameWorld(a, b, [1000, 1050], [1100, 1400]).pass, null, 'no overlap: nothing to compare');
  // a seek between two frames is not interpolated across
  assert.deepEqual(placesAt([{ tick: 10, souls: { x: { p: [0, 0, 0] } } }, { tick: 50, souls: { x: { p: [9, 0, 0] } } }], 20), {});
  // a ×2 take with a slow frame (2.7 ticks between two frames) is still a span (farm run 10's 1:1 ×2)
  const x2 = framesOf(render({ step: 2 / 3 })).filter((f) => !(f.tick > 1249 && f.tick < 1251.6));
  const fast = sameWorld(a, x2, [1000, 1400], [1000, 1400]);
  assert.equal(fast.pass, true, JSON.stringify(fast)); assert.ok(fast.maxM < 0.01, `${fast.maxM}`);
});

test('R4: the subject off the frame under 3 s passes, 3 s or more fails; an eye under the ground or through something drawn fails', () => {
  const offFor = (s) => (tick) => (tick >= 1100 && tick < 1100 + s / 0.05 ? [1.4, 0, 8] : [0.1, 0.2, 8]);
  const ok = framing(framesOf(render({ head: offFor(2.5) })), 'aa11-0', [1000, 1400]);
  assert.equal(ok.pass, true, JSON.stringify(ok)); assert.ok(ok.longestOffS >= 2.4 && ok.longestOffS < 2.5, `${ok.longestOffS}`);
  assert.equal(framing(framesOf(render({ head: offFor(3.2) })), 'aa11-0', [1000, 1400]).pass, false);
  assert.equal(framing(framesOf(render({ head: () => [0, 0, -2] })), 'aa11-0', [1000, 1400]).pass, false, 'behind the eye is off the frame');
  const under = framing(framesOf(render({ eye: [0, 0.2, 10] })), 'aa11-0', [1000, 1400], () => 0.5);
  assert.equal(under.pass, false); assert.ok(under.underGround > 0);
  assert.equal(framing(framesOf(render({ blocked: 1 })), 'aa11-0', [1000, 1400]).pass, false);
  assert.equal(framing(framesOf(render()), 'aa11-0', [5000, 6000]).pass, false, 'no frame in the range: nothing proved');
});

test('Also fixed: the history reader sends the worker the world\'s time now, which its walk over days needs (#5144)', () => {
  const worker = readFileSync(new URL('../../apps/web/src/v2-engine/history-worker.ts', import.meta.url), 'utf8');
  assert.match(worker, /const \{ base, seq, at, now, floor, ahead \} = e\.data;/, 'the worker still reads now from a seek');
  assert.deepEqual(seekMessage({ base: 'file:///h/', seq: 1, at: 5, toUs: 9, nowMs: 2 }), { base: 'file:///h/', seq: 1, at: 5, now: 2000 });
  assert.equal(seekMessage({ base: 'b', seq: 1, at: 5, toUs: 9_000, nowMs: 2 }).now, 9_000, 'never before the span\'s end');
  assert.ok(seekMessage({ base: 'b', seq: 1, at: 5, toUs: 9 }).now >= Date.now() * 1000 - 1e6, 'by default the wall clock');
});

test('Also fixed: a seek\'s places include every move in its timeline\'s transitions, not only the bundle\'s start', () => {
  const nodes = [{ id: 'z', kind: 'eden:zone', parent: null, pos: [0, 0, 0] }, { id: 'b', kind: 'souls:body@1', parent: 'z', pos: [1e6, 0, 0] }];
  const seek = { nodes, samples: [['b', 'z', null, 0, 1e6, 0, 0]],
    timeline: { from: 0, transitions: [{ at: 5e6, samples: [['b', 'z', null, 5e6, 2e6, 0, 0]] }, { at: 20e6, samples: [['b', 'z', null, 20e6, 9e6, 0, 0]] }] } };
  const at = (ps) => ps.map((p) => [p.at, p.p[0]]);
  assert.deepEqual(at(placesOfSeek(seek, { fromUs: 0, toUs: 10e6 })), [[0, 1], [5e6, 2]], 'the move at 5 s is read; the one after the span is not');
  assert.deepEqual(at(placesOfSeek(seek, { fromUs: 1e6, toUs: 10e6, first: true })), [[1e6, 1], [5e6, 2]], 'the first seek adds where each body stands');
});
