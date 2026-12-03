// black-frames.mjs — counts the all-black frames in a clip (#5798). A frame is black when its brightest pixel is no
// brighter than video black (luma 16 of 255) plus the encoder's noise: nothing in it was drawn. A world's picture always
// has a lit pixel (sky, ground, people), so such a frame is a capture fault, and capture.mjs refuses a clip that has one.
//
//   node tools/launch-video/black-frames.mjs <clip.mp4>   → {"frames": n, "black": n, "at": [frame index, …]}
import { spawnSync } from 'node:child_process';
import { isMain } from '../lib/is-main.mjs';

export const BLACK_LUMA_MAX = 20;

/** → { frames, black, at: the black frames' indexes (the first 50) }; throws when ffmpeg cannot read the clip. */
export function blackFrames(file) {
  const r = spawnSync('ffmpeg', ['-v', 'error', '-i', file, '-map', '0:v:0', '-vf', 'signalstats,metadata=print:key=lavfi.signalstats.YMAX:file=-', '-f', 'null', '-'], { encoding: 'utf8', maxBuffer: 1 << 28 });
  if (r.status !== 0) throw Error(`ffmpeg could not read ${file}: ${r.stderr.slice(0, 300)}`);
  const peaks = [...r.stdout.matchAll(/lavfi\.signalstats\.YMAX=(\d+)/g)].map((m) => Number(m[1]));
  const at = peaks.flatMap((y, i) => (y <= BLACK_LUMA_MAX ? [i] : []));
  return { frames: peaks.length, black: at.length, at: at.slice(0, 50) };
}

if (isMain(import.meta.url)) {
  const r = blackFrames(process.argv[2]);
  console.log(JSON.stringify(r));
  process.exit(r.black ? 1 : 0);
}
