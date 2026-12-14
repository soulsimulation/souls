// 0.135 P3: a staged scene's file, its camera as a live track, and its words bound in a Soul's own copy. The scene
// itself runs end to end with `node tools/launch-video/scene.mjs tools/launch-video/scenes/hamlet-stroll.json`.
import { strict as assert } from 'node:assert';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { bind, cameraShot, checkScene, historyCovering, momentOf, namedCamera, namedShot, rangeShot } from './scene.mjs';
import { parseShotTrack } from '../../apps/web/src/WorldShotTrack.ts';
import { shotCameraMeta } from '../recording-meta/meta.mjs';
import { capture, captureFields, takeSeconds, takeUrl } from './capture.mjs';

const scene = (over = {}) => ({ name: 'a', seconds: 10, world: { template: 'worlds/templates/hello-hamlet.json' }, souls: [{ id: 'ada' }, { id: 'bo' }],
  beats: [{ at: 0, souls: ['ada'], do: ['say', 'hi'] }], ...over });

test('the committed scenes are valid, and a bad one is refused with its reasons', () => {
  for (const f of ['hamlet-stroll', 'hamlet-cottage-dolly', 'hamlet-planned']) assert.deepEqual(checkScene(JSON.parse(readFileSync(new URL(`./scenes/${f}.json`, import.meta.url), 'utf8'))), [], f);
  assert.deepEqual(checkScene(scene()), []);
  assert.deepEqual(checkScene(scene({ music: true })), []);
  assert.ok(checkScene(scene({ music: 'on' })).some((e) => e.startsWith('music')));
  const errs = checkScene(scene({ name: 'A B', beats: [{ at: -1, souls: ['cy'], do: [] }], camera: { follow: 'cy' } }));
  for (const w of ['name', 'beats[0].souls', 'beats[0].do', 'beats[0].at', 'camera']) assert.ok(errs.some((e) => e.startsWith(w)), `${w}: ${errs}`);
});

test('the showcase scenes are valid; each Soul may have its own words, or several in order, and its own ground to dress on', () => {
  for (const f of ['lagoon-fire-circle', 'frost-ridge-line', 'salt-mesa-yoga-dance']) assert.deepEqual(checkScene(JSON.parse(readFileSync(new URL(`./scenes/showcase/${f}.json`, import.meta.url), 'utf8'))), [], f);
  const each = scene({ souls: [{ id: 'ada', look: 'punk', at: [1, 2] }, { id: 'bo', body: 'dog', at: [4, 2] }], setup: [{ each: { ada: ['act', 'walk:0,0', '--wait'], bo: [['act', 'walk:1,1'], ['act', 'rise']] } }], beats: [{ at: 1, each: { bo: ['say', 'hi'] } }] });
  assert.deepEqual(checkScene(each), []);
  const errs = checkScene(scene({ souls: [{ id: 'ada', at: [1] }, { id: 'bo' }], beats: [{ at: 0, each: { cy: ['say', 'hi'] } }, { at: 1, each: { bo: [] } }] }));
  for (const w of ['souls[].at', 'beats[0].each', 'beats[1].each']) assert.ok(errs.some((e) => e.startsWith(w)), `${w}: ${errs}`);
});

test('a fixed camera holds one pose; a path eases between its keyframes and holds the last', () => {
  const fixed = cameraShot({ fixed: { position: [1, 2, 3], target: [0, 0, 0], fov: 40 } }, 2, 16 / 9);
  assert.equal(fixed.live, true); assert.equal(fixed.seconds, 2); assert.equal(fixed.track.hz, 30);
  assert.ok(fixed.track.samples.every((s) => s.position.join() === '1,2,3' && s.fov === 40));
  const path = cameraShot({ path: [{ at: 2, position: [10, 0, 0], target: [0, 0, 0] }, { at: 0, position: [0, 0, 0], target: [0, 0, 0] }] }, 3, 1);
  const at = (t) => path.track.samples[Math.round(t * 30)];
  assert.deepEqual(at(0).position, [0, 0, 0]); assert.deepEqual(at(1).position, [5, 0, 0], 'eased: half way at half time');
  assert.ok(at(0.5).position[0] < 2.5, 'eased: slow out of the first key'); assert.deepEqual(at(3).position, [10, 0, 0], 'the last held');
});

test("words are bound in the Soul's own copy: ?<words> is the first thing found, @<soul> a body", async () => {
  const asked = [];
  const seat = { cli: async (...w) => { asked.push(w); return { found: [{ id: 'b-1', kind: 'souls:body@1' }, { id: 't-9', kind: 'eden:bench' }] }; } };
  assert.deepEqual(await bind(seat, ['act', '?the bench', '@bo', '--wait'], { bo: 'b-2' }), ['act', 't-9', 'b-2', '--wait']);
  assert.deepEqual(asked, [['find', 'the', 'bench']]);
  assert.deepEqual(await bind(seat, ['act', 'sit:?fire log', 'walk:@bo'], { bo: 'b-2' }), ['act', 'sit:t-9', 'walk:b-2'], 'a verb keeps its thing found');
  await assert.rejects(bind({ cli: async () => ({ found: [] }) }, ['act', '?nothing'], {}), /nothing found/);
});

test('a take is as long as its range, its live track or its seconds, and its address carries the hour and track', () => {
  assert.equal(takeSeconds({ fromTick: 100, toTick: 300, dt: 0.05 }, 9), 10);
  assert.equal(takeSeconds({ live: true, seconds: 4 }, 9), 4);
  assert.equal(takeSeconds(null, 9), 9);
  assert.equal(takeUrl('http://127.0.0.1:1/w/a/', { hour: '17:30', shot: true }), 'http://127.0.0.1:1/w/a/?dpr=1&hour=17%3A30&track=%2F__lv%2Fshot.json');
  assert.equal(takeUrl('http://127.0.0.1:1/w/a/?dpr=2', {}), 'http://127.0.0.1:1/w/a/?dpr=2', 'a pinned ratio is kept');
  assert.equal(takeUrl('http://127.0.0.1:1/w/a/', { sound: true }), 'http://127.0.0.1:1/w/a/?dpr=1&sound=1', 'a take with sound asks the page for it');
});

test('a span is named by moments as the page names them, and its camera is a range of take ticks', async () => {
  assert.equal(momentOf('1795452630320000'), 1795452630320000);
  assert.equal(momentOf('http://127.0.0.1:1/w/a/#t=1795452630320000'), 1795452630320000);
  assert.equal(momentOf('2026-11-23T16:00:00Z'), Date.parse('2026-11-23T16:00:00Z') * 1000);
  const dir = mkdtempSync(join(tmpdir(), 'span-'));
  try {
    for (const [day, f] of [['00000000', '00000000000000000000-aa'], ['00020780', '00001795452600000000-bb'], ['00020780', '00001795452540000000-cc']]) { mkdirSync(join(dir, 'history/bundles', day), { recursive: true }); writeFileSync(join(dir, 'history/bundles', day, f), ''); }
    assert.equal(momentOf('first', { worldDir: dir }), 1795452540000000, 'the first bundle after the seeded record at 0');
  } finally { rmSync(dir, { recursive: true, force: true }); }
  assert.throws(() => momentOf('first'), /world-dir/); assert.throws(() => momentOf('soon'), /not a moment/);
  const s = rangeShot({ path: [{ at: 0, position: [0, 5, 0], target: [1, 0, 0] }, { at: 4, position: [4, 5, 0], target: [1, 0, 0] }] }, { fromUs: 1_000_000_000, toUs: 1_004_000_000, aspect: 1.6 });
  assert.equal(s.live, undefined); assert.equal(s.fromTick, 20_000); assert.equal(s.toTick, 20_080); assert.equal(s.dt, 0.05);
  await assert.rejects(capture({ url: 'http://127.0.0.1:1/w/a/', out: join(tmpdir(), 'x.mp4'), speed: 3, shot: s }), /--speed/);
  await assert.rejects(capture({ url: 'http://127.0.0.1:1/w/a/', out: join(tmpdir(), 'x.mp4'), speed: 2 }), /for a range of history/);
});

test('a planned take waits until the world\'s history covers it, and names the gap if it never does (#5780)', async () => {
  const answers = [Error('no history in the year before 5000000 µs'), { last: 0, next: null }, { last: 0, next: 9_000_000 }, { last: 0, next: 12_000_000, places: [] }];
  let reads = 0, paused = 0;
  const r = await historyCovering({ history: 'h', fromUs: 1_000_000, toUs: 10_000_000, read: async () => { const a = answers[reads++]; if (a instanceof Error) throw a; return a; }, pause: async () => { paused++; } });
  assert.equal(r.next, 12_000_000, 'covered once a bundle starts after the take'); assert.equal(reads, 4); assert.equal(paused, 3);
  await assert.rejects(historyCovering({ history: 'h', fromUs: 1_000_000, toUs: 10_000_000, waitS: 2, read: async () => ({ last: 4_000_000, next: null }), pause: async () => {} }),
    /does not cover the take after 2 s: it ends in the bundle from 3.0 s into the take, with none after its end at 9.0 s/);
  await assert.rejects(historyCovering({ history: 'h', fromUs: 0, toUs: 1, waitS: 1, read: async () => { throw Error('no history in the year before 0 µs'); }, pause: async () => {} }), /nothing at its start/);
  await assert.rejects(historyCovering({ history: 'h', fromUs: 0, toUs: 1, read: async () => { throw Error('bad header'); }, pause: async () => {} }), /bad header/, 'another error is not waited on');
});

test('a still world, which never writes a later bundle, is covered once its last bundle reaches the take\'s end (#5780)', async () => {
  // The open bundle grows; no bundle after it is ever written, so next stays null throughout.
  const answers = [{ last: 0, next: null, start: 0, length: 6_000_000 }, { last: 0, next: null, start: 0, length: 10_000_000 }];
  let reads = 0, paused = 0;
  const r = await historyCovering({ history: 'h', fromUs: 1_000_000, toUs: 10_000_000, read: async () => answers[reads++], pause: async () => { paused++; } });
  assert.equal(r.length, 10_000_000, 'start + length = toUs covers it'); assert.equal(reads, 2); assert.equal(paused, 1);
  await assert.rejects(historyCovering({ history: 'h', fromUs: 1_000_000, toUs: 10_000_000, waitS: 2, read: async () => ({ last: 0, next: null, start: 0, length: 6_000_000 }), pause: async () => {} }),
    /does not cover the take after 2 s: it ends 5.0 s into the take, before its end at 9.0 s/);
});

test('#6515: --span --camera names a camera of the page\'s own in the shot file, and the clip\'s description names it', () => {
  assert.deepEqual(namedCamera('follow:w-3'), { follow: 'w-3' });
  assert.deepEqual(namedCamera('wide:w-9'), { wide: { thing: 'w-9' } });
  assert.deepEqual(namedCamera('wide:4.5,-2'), { wide: { at: [4.5, -2] } });
  assert.deepEqual(namedCamera('broadcast'), { broadcast: true });
  for (const other of ['{"follow":"w-3"}', 'camera.json', '', null]) assert.equal(namedCamera(other), null, String(other));
  for (const bad of ['follow', 'follow:', 'wide:', 'broadcast:x']) assert.throws(() => namedCamera(bad), /--camera/, bad);
  const fromUs = 5_000_000, toUs = 25_000_000;
  for (const [text, mode] of [['follow:w-3', { mode: 'follow', body: 'w-3' }], ['wide:w-9', { mode: 'wide', thing: 'w-9' }], ['wide:4,2', { mode: 'wide', at: [4, 2] }], ['broadcast', { mode: 'broadcast', seed: 100 }]]) {
    const shot = namedShot(namedCamera(text), { fromUs, toUs });
    assert.deepEqual([shot.fromTick, shot.toTick, shot.dt], [100, 500, 0.05]);
    assert.ok(parseShotTrack(JSON.parse(JSON.stringify(shot))), `the page reads ${text}`);
    assert.deepEqual(captureFields({ shot, meta: { camera: shotCameraMeta(shot) } }).camera, { ...mode, move: shot.move, live: false, speed: 1, hour: null }, text);
  }
  const follow = namedShot({ follow: 'w-3' }, { fromUs, toUs });
  assert.equal(shotCameraMeta(follow, 'follow:v2_w_3').fallback, undefined);
  assert.deepEqual(shotCameraMeta(follow, 'wide:fallback:w-3'), { mode: 'follow', body: 'w-3', fallback: 'wide', why: 'the body was not drawn within 2 s of the start: a wide of its first known place' });
});

test('#6992: a stepped take is a range of history; a live track or no shot is refused before a browser starts', async () => {
  const url = 'http://127.0.0.1:1/w/x/';
  await assert.rejects(capture({ url, out: '/nonexistent/x.mp4', step: true }), /--step: a range of history/);
  await assert.rejects(capture({ url, out: '/nonexistent/x.mp4', step: true, shot: { schema: 'souls-shot/1', live: true, seconds: 5 } }), /--step: a range of history/);
});
