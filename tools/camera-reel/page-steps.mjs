// The steps module run.mjs hands the proof recorder (.claude/skills/proof/record.mjs --steps) for each camera variant's
// page. It drives nothing: it puts the camera on the scene's subject (as Follow does, `sim:follow-soul`), logs which
// world tick the page shows and when, and holds the take open until run.mjs asks it to end.
//
// Set by run.mjs, one page each:
//   REEL_TICKS   file to write the tick log to (JSON: [{at: epoch ms, tick}], one row per change of the page's
//                `.viewer-history[data-viewer-tick]`, stamped in the page when it changed)
//   REEL_READY   file written once the take runs and the page draws the world moving
//   REEL_STOP    the take ends once this file exists
//   REEL_FOLLOW  optional: a Soul id (`s_…`) to follow
import { existsSync, writeFileSync } from 'node:fs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export default async function reelSteps(page, { mark }) {
  const { REEL_TICKS: ticks, REEL_READY: ready, REEL_STOP: stop, REEL_FOLLOW: follow } = process.env;
  if (!ticks || !ready || !stop) throw Error('page-steps: REEL_TICKS, REEL_READY and REEL_STOP must be set (run.mjs sets them)');
  await page.evaluate(() => {
    const log = (window.__reelTicks = []);
    const read = () => {
      const v = document.querySelector('.viewer-history'), t = Number(v?.getAttribute('data-viewer-tick'));
      if (v?.getAttribute('data-viewer-tick') && Number.isFinite(t) && log.at(-1)?.tick !== t) log.push({ at: performance.timeOrigin + performance.now(), tick: t });
    };
    read();
    new MutationObserver(read).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['data-viewer-tick'] });
  });
  // the recorder starts at arrival, which can come while the world's title card still covers it, or while the page is
  // still catching up with the world, on a busy machine: the take is ready once the page plays steadily, its lag behind
  // the world (a tick is a world moment, 50 ms) changing by under 0.5 s over 2 s; the frames before are cut by run.mjs
  await page.waitForFunction(() => {
    const log = window.__reelTicks, last = log.at(-1), now = performance.timeOrigin + performance.now();
    const back = log.findLast((r) => r.at <= now - 2000);
    return !!last && !!back && last.at - back.at >= 1500 && Math.abs((last.at - last.tick * 50) - (back.at - back.tick * 50)) < 500;
  }, null, { timeout: 180_000, polling: 250 });
  if (follow) await page.evaluate((id) => window.dispatchEvent(new CustomEvent('sim:follow-soul', { detail: { soulId: id } })), follow);
  mark('reel-ready');
  writeFileSync(ready, String(Date.now()));
  while (!existsSync(stop)) await sleep(100);
  mark('reel-stop');
  writeFileSync(ticks, JSON.stringify(await page.evaluate(() => window.__reelTicks)));
}
