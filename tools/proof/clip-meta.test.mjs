// The proof recorder's shared clip description (#5779): its own sidecar object, as record.mjs builds it, turned into
// <clip>.meta.json beside a tiny clip made by ffmpeg (no world, no browser), and checked against what ffprobe reads.
//   node --test tools/proof/clip-meta.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { proofClipFields, writeProofClipMeta } from './clip-meta.mjs';
import { metaPath } from '../recording-meta/meta.mjs';
import { hasFfmpeg, readBack, testDir, tinyClip } from '../recording-meta/test-clip.mjs';

const skip = !hasFfmpeg && 'ffmpeg and ffprobe are not installed';
// The recorder's own sidecar (record.mjs `meta`): local address and all. Its plan asks 1280x720; the file decides.
const recorded = { file: 'desktop.mp4', url: `http://${'127.0.0.1'}:4710/w/dev/?as=Ada&hour=12:00`, viewport: 'desktop', size: '1280x720', durationSec: 2.1,
  preset: 'pr-proof', plan: { out: { width: 1280, height: 720 }, fps: null }, videoSec: 2, start: 'arrival', startedAt: '2026-12-02T12:00:00.000Z',
  recordedAt: '2026-12-02T12:00:09.000Z', commit: 'x' };

test('M3/M4: a proof clip\'s description: the world from its address, the take\'s wall span, size and fps from the file', { skip }, () => {
  const clip = tinyClip(testDir('proof'), { name: 'desktop.mp4', width: 128, height: 72, fps: 24, seconds: 2 });
  assert.equal(writeProofClipMeta(clip, recorded, { env: {}, denylist: [] }), metaPath(clip));
  const m = JSON.parse(readFileSync(metaPath(clip), 'utf8')), back = readBack(clip);
  assert.equal(m.producer.tool, 'proof/record');
  assert.deepEqual(m.world, { id: 'dev' });
  assert.deepEqual(m.wallTime, { from: '2026-12-02T12:00:00.000Z', to: '2026-12-02T12:00:02.000Z' });
  assert.deepEqual(m.camera, { mode: 'page', preset: 'pr-proof', viewport: 'desktop', start: 'arrival' });
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.deepEqual([m.width, m.height, m.fps], [128, 72, 24]);     // not the plan's 1280x720
  assert.equal(JSON.stringify(m).includes('4710'), false);        // the local address is never copied
});

test('M3: an unknown start leaves the wall span\'s end out', () => {
  assert.deepEqual(proofClipFields({ ...recorded, startedAt: undefined }).wallTime, { from: undefined, to: undefined });
});
