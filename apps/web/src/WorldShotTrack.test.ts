import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FOLLOW_WAIT_MS, NamedCamera, livePose, parseShotTrack, poseNow, shotCamera, shotPose, shotTrackUrl, type NamedCameraPage } from './WorldShotTrack.ts';

const sample = (t: number, x: number) => ({ t, position: [x, 2, 0], target: [x, 1, 5], fov: 42, key: 'desired', cut: false, valid: true, readability: 1 });
const shot = { schema: 'souls-shot/1', fromTick: 100, toTick: 120, dt: 0.05, aspect: 0.8, move: 'track:L:medium', track: { schema: 'mars-camera-track/1', hz: 10, duration: 1, samples: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(i => sample(i / 10, i)) } };

test('a shot track gives the camera only inside its ticks', () => {
  const s = parseShotTrack(structuredClone(shot)); assert.ok(s);
  assert.equal(shotPose(s, 99), null); assert.deepEqual(shotPose(s, 125)!.position, [10, 2, 0], 'the last pose holds briefly'); assert.equal(shotPose(s, 141), null);
  assert.deepEqual(shotPose(s, 100)!.position, [0, 2, 0]);
  assert.ok(Math.abs(shotPose(s, 110)!.position[0] - 5) < 1e-9);
  assert.equal(shotPose(s, 120)!.fov, 42);
});
test('malformed tracks and foreign urls are refused', () => {
  assert.equal(parseShotTrack({ ...shot, schema: 'other' }), null);
  assert.equal(parseShotTrack({ ...shot, toTick: 100 }), null);
  assert.equal(parseShotTrack({ ...shot, track: { ...shot.track, samples: [{ ...sample(0, 0), fov: NaN }] } }), null);
  assert.equal(shotTrackUrl('?track=/shots/a.json'), '/shots/a.json');
  for (const bad of ['?track=https://elsewhere.example/a.json', '?track=//elsewhere.example/a.json', '?other=1']) assert.equal(shotTrackUrl(bad), null);
});
test('a live track runs by the clock from play(), holds its last pose, and never answers a range', () => {
  const live = parseShotTrack({ schema: 'souls-shot/1', live: true, seconds: 1, aspect: 1.6, move: 'path', track: structuredClone(shot.track) }); assert.ok(live);
  assert.equal(parseShotTrack({ schema: 'souls-shot/1', live: true, aspect: 1, move: 'x', track: shot.track }), null, 'a live track names its seconds');
  assert.equal(livePose(live, null), null); assert.equal(shotPose(live, 110), null);
  assert.ok(Math.abs(livePose(live, 0.5)!.position[0] - 5) < 1e-9); assert.deepEqual(livePose(live, 9)!.position, [10, 2, 0]);
  const range = parseShotTrack(structuredClone(shot))!;
  assert.equal(poseNow(range, null, 0), null, 'a range is shown only in recorded time');
  assert.deepEqual(poseNow(range, 100, 0)!.position, [0, 2, 0]);
});

// #6515: a take names its camera, filmed by the page's own
const named = (camera: unknown) => ({ schema: 'souls-shot/1', fromTick: 100, toTick: 120, dt: 0.05, move: 'named', camera });
test('a shot may name the page\'s own camera in place of a track: exactly one of the two', () => {
  for (const camera of [{ follow: 'w-3' }, { wide: { thing: 'w-9' } }, { wide: { at: [4, -2] } }, { broadcast: true }]) {
    const s = parseShotTrack(named(camera)); assert.ok(s, JSON.stringify(camera)); assert.deepEqual(shotCamera(s), camera);
    assert.equal(shotPose(s, 110), null, 'a named camera has no poses of its own');
  }
  assert.equal(shotCamera(parseShotTrack(structuredClone(shot))!), null);
  assert.equal(parseShotTrack({ ...structuredClone(shot), camera: { broadcast: true } }), null, 'both a track and a camera');
  assert.equal(parseShotTrack({ ...named(undefined) }), null, 'neither');
  for (const bad of [{}, { follow: '' }, { broadcast: false }, { wide: { at: [1] } }, { wide: { thing: 'a', at: [1, 2] } }, { follow: 'a', broadcast: true }, { eyes: 'a' }, { overhead: true }])
    assert.equal(parseShotTrack(named(bad)), null, JSON.stringify(bad));
});

const pose = (x: number): NonNullable<ReturnType<NamedCameraPage['wide']>> => ({ position: [x, 10, 0], target: [x, 0, 0], fov: 45 });
function page(drawnAt: number | null) {
  const asked: string[] = [];
  const p: NamedCameraPage & { asked: string[] } = { asked,
    follow: body => { asked.push(`follow ${body}`); return drawnAt !== null; },
    broadcast: seed => { asked.push(`broadcast ${seed}`); },
    wide: of => { asked.push(`wide ${JSON.stringify(of)}`); return 'at' in of ? pose(of.at[0]) : of.thing === 'w-9' ? pose(9) : null; },
    known: () => [7, 1] };
  return p;
}
test('a named camera is set once its range is shown, as the viewer sets one', () => {
  const b = parseShotTrack(named({ broadcast: true }))!, cam = new NamedCamera(b, shotCamera(b)!), p = page(0);
  cam.frame(null, 0, p); cam.frame(99, 0, p); assert.deepEqual(p.asked, [], 'nothing before the range');
  cam.frame(100, 0, p); cam.frame(101, 16, p);
  assert.deepEqual(p.asked, ['broadcast 100'], 'Broadcast once, seeded by the range\'s first tick'); assert.equal(cam.said, 'broadcast:100');
  const w = parseShotTrack(named({ wide: { thing: 'w-9' } }))!, wide = new NamedCamera(w, shotCamera(w)!);
  wide.frame(100, 0, p); assert.deepEqual(wide.pose, pose(9)); assert.equal(wide.said, 'wide:w-9');
  const f = parseShotTrack(named({ follow: 'w-3' }))!, follow = new NamedCamera(f, shotCamera(f)!), q = page(0);
  follow.frame(100, 0, q); follow.frame(101, 16, q); assert.deepEqual(q.asked, ['follow w-3']); assert.equal(follow.said, 'follow:w-3'); assert.equal(follow.pose, null);
});
test('a followed body not drawn for 2 s is filmed wide at its first known place instead, and says so', () => {
  const f = parseShotTrack(named({ follow: 'w-3' }))!, cam = new NamedCamera(f, shotCamera(f)!), p = page(null);
  cam.frame(100, 1000, p); cam.frame(104, 1000 + FOLLOW_WAIT_MS - 1, p); assert.equal(cam.said, null, 'it waits');
  cam.frame(140, 1000 + FOLLOW_WAIT_MS + 500, p); assert.equal(cam.said, null, 'outside the range nothing is set');
  cam.frame(110, 1000 + FOLLOW_WAIT_MS, p);
  assert.equal(cam.said, 'wide:fallback:w-3'); assert.deepEqual(cam.pose, pose(7));
});
