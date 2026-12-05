import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { blackFrames } from './black-frames.mjs';

const ffmpeg = spawnSync('ffmpeg', ['-version']).status === 0;

// a 2 s, 24 fps picture with the frames `blackAt` black, encoded as capture.mjs encodes a take
function clip(dir, blackAt) {
  const out = join(dir, 'clip.mp4');
  const black = blackAt.map((n) => `eq(n,${n})`).join('+');
  const r = spawnSync('ffmpeg', ['-v', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=size=320x180:rate=24:duration=2',
    '-vf', black ? `drawbox=x=0:y=0:w=iw:h=ih:color=black:t=fill:enable='${black}'` : 'null',
    '-c:v', 'libx264', '-crf', '14', '-pix_fmt', 'yuv420p', out], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  return out;
}

test('counts the all-black frames of a clip and where they are', { skip: !ffmpeg && 'no ffmpeg' }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'black-frames-'));
  assert.deepEqual(blackFrames(clip(dir, [10, 30])), { frames: 48, black: 2, at: [10, 30] });
});

test('a clip with every frame drawn has none', { skip: !ffmpeg && 'no ffmpeg' }, () => {
  const dir = mkdtempSync(join(tmpdir(), 'black-frames-'));
  assert.deepEqual(blackFrames(clip(dir, [])), { frames: 48, black: 0, at: [] });
});

test('a take whose lit test was off has its few black frames held: the frame before stands in, the length is kept', { skip: !ffmpeg && 'no ffmpeg' }, async () => {
  const { holdFrames } = await import('./capture.mjs');
  const dir = mkdtempSync(join(tmpdir(), 'black-frames-')), out = clip(dir, [10, 30]);
  assert.equal(holdFrames(out, [10, 30], 24, 'veryfast').status, 0);
  assert.deepEqual(blackFrames(out), { frames: 48, black: 0, at: [] });
});
