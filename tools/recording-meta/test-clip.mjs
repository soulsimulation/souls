// recording-meta/test-clip.mjs — tests only: a tiny clip made by ffmpeg (a test pattern, no world, no browser) and an
// independent ffprobe read of it, so a sidecar's size and frame rate can be checked against the file itself.
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const hasFfmpeg = spawnSync('ffmpeg', ['-version']).status === 0 && spawnSync('ffprobe', ['-version']).status === 0;
const LOCAL = fileURLToPath(new URL('../../.local/recording-meta-tests/', import.meta.url));

/** A fresh folder for one test's files, under the ignored .local/ (kept: nothing here deletes). */
export function testDir(name) { mkdirSync(LOCAL, { recursive: true }); return mkdtempSync(join(LOCAL, `${name}-`)); }

/** tinyClip(dir, {name, width, height, fps, seconds}) → its path. The extension picks the codec (.mp4 H.264, .webm VP9). */
export function tinyClip(dir, { name = 'clip.mp4', width = 64, height = 48, fps = 12, seconds = 1 } = {}) {
  const out = join(dir, name), webm = name.endsWith('.webm');
  const r = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-f', 'lavfi', '-i', `testsrc=size=${width}x${height}:rate=${fps}:duration=${seconds}`,
    ...(webm ? ['-c:v', 'libvpx-vp9', '-b:v', '100k'] : ['-c:v', 'libx264', '-pix_fmt', 'yuv420p']), out], { encoding: 'utf8' });
  if (r.status !== 0) throw Error(`ffmpeg: ${r.stderr}`);
  return out;
}

/** The file's first video stream as ffprobe states it: {width, height, rate (its frame rate as a number)}. */
export function readBack(file) {
  const r = spawnSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height,r_frame_rate', '-of', 'json', file], { encoding: 'utf8' });
  const s = JSON.parse(r.stdout).streams[0], [n, d] = s.r_frame_rate.split('/').map(Number);
  return { width: s.width, height: s.height, rate: n / d };
}
