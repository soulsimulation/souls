// Clip kit (#6091, task 3 of #5882): the join-once `panel` case of the ref, run in its own fake-mind world on this
// runner and filmed by the case's own take path (the world's canvas, uncut, at real speed) on the runner's GPU. The
// case needs its own world (a panel and two benches, drawn from the panel's entry), which no committed template has,
// so it runs before the recorder starts; the recorder's own short clip of the kit's template is a by-product. The take
// goes beside the recorder's clip (`panel-take.mp4`); the case's summary goes to clip.log (no addresses: the private
// report stays in the run's folder).
import { copyFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';

const repo = process.env.CLIP_CHECKOUT, work = process.env.CLIP_WORK, out = process.argv[process.argv.indexOf('--out') + 1];
const from = (p) => import(pathToFileURL(join(repo, p)).href);
// the take's browser on the card, as the recorder's first hardware candidate (record.mjs: angle-vulkan)
process.env.LV_CHROME_ARGS = ['--no-sandbox', '--disable-dev-shm-usage', '--ignore-gpu-blocklist', '--enable-gpu', '--enable-gpu-rasterization',
  '--use-gl=angle', '--use-angle=vulkan', '--enable-features=Vulkan', '--disable-vulkan-surface'].join(' ');
const { importPresets } = await from('v2/tools/import-body/presets.ts');
const bodies = join(work, 'bodies');
await importPresets(bodies);
const { runCase } = await from('tools/playtest/join-once/join-once.mjs'), { CASES } = await from('tools/playtest/join-once/cases.mjs');
const dir = join(work, 'panel'), t0 = Date.now();
let report = null, failure = null;
try { report = await runCase(CASES.panel, { dir, filmIt: true, bodies, log: (l) => console.error(`panel: ${l}`) }); }
catch (e) { failure = String(e?.message ?? e).split('\n')[0].slice(0, 600); console.error(`panel: failed: ${failure}`); }
const { readFileSync, existsSync } = await import('node:fs');
const r = report ?? JSON.parse(readFileSync(join(dir, 'report-private.json'), 'utf8'));
console.error(`panel summary: ${JSON.stringify({ complete: r.complete, failure: failure ?? undefined, ms: Date.now() - t0, seats: r.seats, turns: r.turns, places: r.places,
  refusals: r.rows.filter((x) => x.refused || x.answer?.ok === false).map((x) => ({ person: x.person, words: x.words, code: x.answer?.code ?? x.refused })) })}`);
const take = r.take && typeof r.take === 'object' ? r.take : null;
if (take) {
  const { size, seconds, fps, gpu, pacing, blackFrames, streams, pageErrors } = take;
  console.error(`panel take: ${JSON.stringify({ size, seconds, fps, gpu, pacing: pacing && { fps: pacing.fps, frames: pacing.frames, ms: pacing.ms, over25ms: pacing.over25ms, heldBlack: pacing.heldBlack }, blackFrames, streams, pageErrors: pageErrors?.length ?? 0 })}`);
}
if (existsSync(join(dir, 'take.mp4'))) copyFileSync(join(dir, 'take.mp4'), join(dirname(out), 'panel-take.mp4'));

export default async function steps(page, { mark }) {
  mark(`the panel case ran in its own world: ${r.complete ? 'complete' : 'not complete'}; its take is panel-take.mp4`);
  await page.waitForTimeout(2000);
}
