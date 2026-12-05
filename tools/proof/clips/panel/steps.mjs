// Clip kit (#6091, task 3 of #5882): the join-once `panel` case of the ref, run in its own fake-mind world on this
// runner and filmed by the case's own take path (the world's canvas, uncut, at real speed) on the runner's GPU. The
// case needs its own world (a panel and two benches, drawn from the panel's entry), which no committed template has,
// so it runs before the recorder starts; the recorder's own short clip of the kit's template is a by-product.
//
// The take's own page is watched for device details exactly as the recorder watches its take (tools/proof/clip-privacy.mjs
// `watchTake`, page text every 500 ms): the take path launches its browser through the same Playwright module, so each
// page it opens while the case runs is watched until it closes. The take goes beside the recorder's clip
// (`panel-take.mp4`) with a sidecar of what it drew and that watch's record; the case's summary goes to clip.log (no
// addresses: the private report stays in the run's folder).
import { copyFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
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
const { watchTake, readPageText, hitSummary } = await from('tools/proof/clip-privacy.mjs');

// every page the case's take path opens is watched until it closes (the module capture.mjs requires, by the same path)
const chromium = createRequire(join(repo, 'mars/viewer/package.json'))('@playwright/test').chromium, launch = chromium.launch;
const watches = [];
chromium.launch = async function watched(...a) {
  const browser = await launch.apply(this, a), newContext = browser.newContext.bind(browser);
  browser.newContext = async (...c) => {
    const context = await newContext(...c);
    context.on('page', (page) => {
      const t0 = Date.now(), w = watchTake({ read: () => page.evaluate(readPageText), sinceSec: () => (Date.now() - t0) / 1000 });
      watches.push({ w, closed: new Promise((r) => page.once('close', r)) });
    });
    return context;
  };
  return browser;
};

const dir = join(work, 'panel'), t0 = Date.now();
let report = null, failure = null;
try { report = await runCase(CASES.panel, { dir, filmIt: true, bodies, log: (l) => { if (!/https?:\/\//.test(l)) console.error(`panel: ${l}`); } }); }
catch (e) { failure = String(e?.message ?? e).split('\n')[0].slice(0, 600); console.error(`panel: failed: ${failure.replace(/https?:\/\/\S+/g, '<url>')}`); }
chromium.launch = launch;
const r = report ?? JSON.parse(readFileSync(join(dir, 'report-private.json'), 'utf8'));
console.error(`panel summary: ${JSON.stringify({ complete: r.complete, failure: failure ? 'see the line above' : undefined, ms: Date.now() - t0, seats: r.seats, turns: r.turns, places: r.places,
  refusals: r.rows.filter((x) => x.refused || x.answer?.ok === false).map((x) => ({ person: x.person, words: x.words, code: x.answer?.code ?? x.refused })) })}`);
const take = r.take && typeof r.take === 'object' ? r.take : null;
if (take && existsSync(join(dir, 'take.mp4'))) {
  // each watch stops once its page has closed (the take closes its browser), or 6 s after the case ended at most
  const records = await Promise.all(watches.map(({ w, closed }) => Promise.race([closed, new Promise((r) => setTimeout(r, 6000))]).then(() => w.stop())));
  // the take's own page: one per take path; a watch that never read is a hit (`not-watched`), as the recorder's
  const privacy = records.length === 1 ? records[0] : { hits: [{ kind: records.length ? 'more-than-one-page' : 'not-watched', firstSec: 0, lastSec: 0, polls: 0 }] };
  const { size, seconds, fps, gpu, pacing, blackFrames, streams, pageErrors } = take;
  const side = { file: 'panel-take.mp4', tool: 'launch-video/capture (join-once --film)', size, seconds, fps, gpu,
    pacing: pacing && { fps: pacing.fps, frames: pacing.frames, ms: pacing.ms, over25ms: pacing.over25ms, heldBlack: pacing.heldBlack }, blackFrames, streams, pageErrors: pageErrors?.length ?? 0, privacy };
  console.error(`panel take: ${JSON.stringify({ ...side, privacy: { polls: privacy.polls, missed: privacy.missed, maxGapSec: privacy.maxGapSec, hits: hitSummary(privacy.hits) || 'none' } })}`);
  const to = join(dirname(out), 'panel-take.mp4');
  copyFileSync(join(dir, 'take.mp4'), to);
  writeFileSync(`${to}.json`, JSON.stringify(side, null, 1));
}

export default async function steps(page, { mark }) {
  mark(`the panel case ran in its own world: ${r.complete ? 'complete' : 'not complete'}; its take is panel-take.mp4`);
  await page.waitForTimeout(2000);
}
