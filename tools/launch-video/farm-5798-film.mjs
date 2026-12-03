// Test farm filming for #5798 (job branch only, removed before ready): the same 70 s staged scene filmed twice, first
// with the page's own drawing buffer (LV_PRESERVE=0: the clip is refused, its sidecar kept), then kept by the take.
// Prints each take's black frames (the clip and the page's own raw recording), frame rate, frame times and GPU.
//   node tools/launch-video/farm-5798-film.mjs <out> <bodies catalogue>
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { blackFrames } from './black-frames.mjs';
import { stage } from './scene.mjs';

const [out, bodies] = process.argv.slice(2);
const scene = (name, seconds) => ({
  name, seconds, hour: '17:30', size: '1280x720',
  world: { template: 'worlds/templates/hello-hamlet.json', add: [{ op: 'place', def: 'core/bench@1', name: 'meadow-bench', p: [24, 0, -2], r: 1.2 }] },
  souls: [{ id: 'ada', body: 'pip' }, { id: 'bo', body: 'verdelis' }, { id: 'cy', body: 'monster' }],
  setup: [{ souls: '*', do: ['act', '?bench', '--wait'] }],
  beats: [
    { at: 0, souls: ['ada'], do: ['act', '?meadow-bench'] }, { at: 3, souls: ['bo'], do: ['act', '?meadow-bench'] }, { at: 6, souls: ['cy'], do: ['act', '?meadow-bench'] },
    { at: 30, souls: ['ada', 'bo', 'cy'], stagger: 2, do: ['act', '?bench'] }, { at: 50, souls: ['ada', 'bo', 'cy'], stagger: 2, do: ['act', '?meadow-bench'] },
  ],
  camera: { follow: 'ada' },
});
let code = 0;
// run 2: the page's own frames sampled as drawn (kept buffer), then the take recorded from a 2D copy of the canvas
for (const [name, preserve, sample, mirror, seconds] of [['diag-sample', '1', '1', '0', 45], ['diag-mirror', '1', '0', '1', 70]]) {
  Object.assign(process.env, { LV_PRESERVE: preserve, LV_SAMPLE: sample, LV_MIRROR: mirror });
  let refused = null;
  try { await stage(scene(name, seconds), { out, bodies }); } catch (e) { refused = e.message.split('\n')[0]; }
  const dir = join(out, name), clip = join(dir, `${name}.mp4`), raw = join(dir, `${name}.webm`);
  const side = existsSync(`${clip}.json`) ? JSON.parse(readFileSync(`${clip}.json`, 'utf8')) : null;
  const video = side?.streams?.find((s) => s.codec_type === 'video');
  console.log(JSON.stringify({ name, preserveDrawingBuffer: side?.preserveDrawingBuffer, refused, gpu: side?.gpu, size: video ? [video.width, video.height] : null,
    fps: side?.fps, frames: video?.nb_frames, seconds: video?.duration, pageFps: side?.pacing?.fps, frameMs: side?.pacing?.ms, over25ms: side?.pacing?.over25ms, attrs: side?.pacing?.attrs, mirror: side?.pacing?.mirror, sampled: side?.pacing?.sampled, pageBlack: side?.pacing?.pageBlack,
    blackClip: side?.blackFrames, blackRaw: existsSync(raw) ? blackFrames(raw) : null }));
  if (mirror === '1' && (refused || side?.blackFrames?.black !== 0)) code = 2;
}
process.exit(code);
