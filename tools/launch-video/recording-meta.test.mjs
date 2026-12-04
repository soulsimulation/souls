// A staged scene's take description (#5779): capture.mjs's fields, written beside a tiny clip made by ffmpeg (no world,
// no browser), and checked against the file ffprobe reads. The take itself runs end to end with scene.mjs.
//   node --test tools/launch-video/recording-meta.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { captureFields } from './capture.mjs';
import { writeRecordingMeta } from '../recording-meta/meta.mjs';
import { hasFfmpeg, readBack, testDir, tinyClip } from '../recording-meta/test-clip.mjs';

const skip = !hasFfmpeg && 'ffmpeg and ffprobe are not installed';
const at = Date.parse('2026-12-02T12:00:00Z');

test('M3/M4: a staged scene\'s take: staged, its template, the camera, and fps read from the file, not the asked 60', { skip }, () => {
  const clip = tinyClip(testDir('launch-video'), { name: 'hamlet-stroll.mp4', width: 72, height: 90, fps: 15 });
  const fields = captureFields({ follow: 's_x-1', hour: '12:00', playedAt: at, endedAt: at + 10_000, meta: { kind: 'staged', world: { template: 'hello-hamlet' } } });
  const m = JSON.parse(readFileSync(writeRecordingMeta(clip, fields, { env: {}, denylist: [] }), 'utf8')), back = readBack(clip);
  assert.equal(m.producer.tool, 'launch-video/capture');
  assert.equal(m.kind, 'staged');
  assert.deepEqual(m.world, { template: 'hello-hamlet' });
  assert.deepEqual(m.camera, { mode: 'follow', hour: '12:00' });    // the followed Soul's id is not written
  assert.deepEqual(m.wallTime, { from: '2026-12-02T12:00:00.000Z', to: '2026-12-02T12:00:10.000Z' });
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.deepEqual([m.width, m.height, m.fps], [72, 90, 15]);
  assert.equal('worldTime' in m, false);   // a live take names no range of ticks
});

test('M3: a range of history gives its ticks and speed; nothing staged is claimed when the caller does not say', () => {
  const f = captureFields({ shot: { move: 'dolly', fromTick: 200, toTick: 400, dt: 0.05 }, speed: 2 });
  assert.deepEqual(f.worldTime, { from: 200, to: 400, unit: 'tick' });
  assert.deepEqual(f.camera, { mode: 'shot', move: 'dolly', live: false, speed: 2, hour: null });
  assert.equal(f.kind, undefined);
});
