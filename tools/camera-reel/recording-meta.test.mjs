// The camera reel's clip descriptions (#5779): the montage tool run on a tiny run folder (two scenes' side-by-side
// clips made by ffmpeg, no world), and a scene's clip fields, each checked against the file ffprobe reads.
//   node --test tools/camera-reel/recording-meta.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { montage } from './montage.mjs';
import { reelClipFields } from './reel.mjs';
import { metaPath, writeRecordingMeta } from '../recording-meta/meta.mjs';
import { hasFfmpeg, readBack, testDir, tinyClip } from '../recording-meta/test-clip.mjs';

const skip = !hasFfmpeg && 'ffmpeg and ffprobe are not installed';
const scene = { id: 'walk-open-hamlet', world: 'hello-hamlet', camera: { mode: 'follow', subject: 'a' }, shape: 'landscape', light: 'day', length_s: 2 };

test('M3/M4: montage.mjs writes <out>.meta.json, its size and fps read from the joined file', { skip }, () => {
  const run = testDir('reel-montage');
  for (const id of ['one', 'two']) {
    mkdirSync(join(run, id));
    tinyClip(join(run, id), { name: `${id}.side.mp4`, width: 64, height: 48, fps: 12, seconds: 1 });
    writeFileSync(join(run, id, 'scene.json'), JSON.stringify({ id, world: 'hello-hamlet', side: { file: `${id}.side.mp4`, order: ['old', 'new'] }, align: { lengthS: 1 } }));
  }
  writeFileSync(join(run, 'report.json'), JSON.stringify({ scenes: [{ id: 'one', side: true }, { id: 'two', side: true }] }));
  const { out } = montage({ run, size: '128x96' });
  const m = JSON.parse(readFileSync(metaPath(out), 'utf8')), back = readBack(out);
  assert.equal(m.producer.tool, 'camera-reel/montage');
  assert.equal(m.kind, 'staged');
  assert.deepEqual(m.world, { template: 'hello-hamlet' });
  assert.deepEqual(m.camera, { mode: 'montage', scenes: ['one', 'two'] });
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.deepEqual([m.width, m.height, m.fps], [128, 96, 25]);   // the montage's own 25 fps, not its parts' 12
});

test('M3/M4: a scene clip\'s fields: staged, the template, its ticks and wall span, the variants left to right', { skip }, () => {
  const clip = tinyClip(testDir('reel-side'), { name: 'walk-open-hamlet.side.mp4', width: 96, height: 32, fps: 20 });
  const startMs = Date.parse('2026-12-02T12:00:00Z');
  const fields = reelClipFields(scene, { startMs, startTick: 1000 }, [{ name: 'old', query: 'camera=old' }, { name: 'new', query: '' }]);
  const m = JSON.parse(readFileSync(writeRecordingMeta(clip, fields, { env: {}, denylist: [] }), 'utf8')), back = readBack(clip);
  assert.equal(m.producer.tool, 'camera-reel/run');
  assert.deepEqual(m.worldTime, { from: 1000, to: 1040, unit: 'tick' });
  assert.deepEqual(m.wallTime, { from: '2026-12-02T12:00:00.000Z', to: '2026-12-02T12:00:02.000Z' });
  assert.deepEqual(m.camera, { mode: 'follow', scene: 'walk-open-hamlet', shape: 'landscape', light: 'day', variants: [{ name: 'old', query: 'camera=old' }, { name: 'new' }] });
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.equal('place' in m, false);   // not known to the reel: left out
});
