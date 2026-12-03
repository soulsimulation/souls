// A playtest camera's recording description (#5779): the observer's own writeRecording run on a tiny WebM made by
// ffmpeg (as Playwright leaves one: a file in the recording folder), then the sidecar checked against what ffprobe reads.
//   node --test tools/playtest/record/recording-meta.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { writeRecording } from '../observer/browser.mjs';
import { metaPath } from '../../recording-meta/meta.mjs';
import { hasFfmpeg, readBack, testDir, tinyClip } from '../../recording-meta/test-clip.mjs';

const skip = !hasFfmpeg && 'ffmpeg and ffprobe are not installed';

test('M3/M4: writeRecording writes <camera>.webm.meta.json beside the recording, size and fps from the file', { skip }, () => {
  const dir = testDir('playtest'), video = tinyClip(dir, { name: 'raw-take.webm', width: 80, height: 50, fps: 25, seconds: 2 });
  const o = { base: `http://${'127.0.0.1'}:4710/w/dev/`, kind: 'wide', viewport: { width: 1280, height: 800 }, record: { dir } };
  const opened = { at: '2026-12-02T12:00:00.000Z', mono: 1000 }, closed = { at: '2026-12-02T12:00:02.000Z', mono: 3000 };
  const rec = writeRecording({ name: 'wide', o, cam: { opened, start: { start: 'arrival', startRequested: 'arrival', startedAt: '2026-12-02T12:00:00.500Z', mono: 1500, marks: [] }, worldTime: { clock: 720 } }, r: { video, opened, closed } });
  const clip = join(dir, 'wide.webm');
  assert.equal(rec.file, 'wide.webm');
  const m = JSON.parse(readFileSync(metaPath(clip), 'utf8')), back = readBack(clip);
  assert.equal(m.producer.tool, 'playtest/observer');
  assert.deepEqual(m.world, { id: 'dev' });                // the page's address itself is not written
  assert.deepEqual(m.worldTime, { from: 720 });
  assert.deepEqual(m.wallTime, { from: '2026-12-02T12:00:00.500Z', to: '2026-12-02T12:00:02.000Z' });
  assert.equal(m.camera.mode, 'wide');
  assert.equal(m.camera.start, 'arrival');
  assert.deepEqual([m.width, m.height, m.fps], [back.width, back.height, back.rate]);
  assert.deepEqual([m.width, m.height, m.fps], [80, 50, 25]);
  assert.equal('kind' in m, false);                        // a playtest does not say live or staged: left out
});

test('M3: a recording with no file gets no description', () => {
  const dir = testDir('playtest-none'), o = { base: `http://${'127.0.0.1'}:4710/w/dev/`, kind: 'wide', record: { dir } };
  const rec = writeRecording({ name: 'wide', o, r: { video: null }, closedBy: 'open-failed', error: 'no page' });
  assert.equal(rec.file, null);
  assert.equal(existsSync(metaPath(join(dir, 'wide.webm'))), false);
});
