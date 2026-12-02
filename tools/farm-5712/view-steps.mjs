// #5712 (work in progress, removed before the pull request is ready): the Broadcast and Follow journeys on the old page,
// as steps for .claude/skills/proof/record.mjs, after the release's first-day takes (tools/release/first-day/steps.mjs)
// have made a Soul. One line per step in $FIRST_DAY_OUT/steps.jsonl; screenshots in $FIRST_DAY_OUT/shots/.
//   TAKE=broadcast: the page opened with ?broadcast=new. b1 the camera button names Broadcast; b2 the world's picture
//     changes over 20 s (the camera or the world moves); b3 no page error.
//   TAKE=follow SOUL=<id>: the page opened at #soul/<id>. f1 the camera follows the Soul (Follow on its card if shown);
//     f2 still following 10 s later; f3 no page error.
import { appendFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
const OUT = resolve(process.env.FIRST_DAY_OUT ?? '.local/farm-5712');
const { TAKE = 'broadcast', SOUL } = process.env;
mkdirSync(join(OUT, 'shots'), { recursive: true });
const t0 = Date.now();
const row = (step, pass, what, shot) => appendFileSync(join(OUT, 'steps.jsonl'), JSON.stringify({ take: TAKE, step, pass, seconds: +((Date.now() - t0) / 1000).toFixed(1), what, shot }) + '\n');

export default async function steps(page, { mark }) {
  const shot = async (n) => { const f = join(OUT, 'shots', `${TAKE}-${n}.png`); await page.screenshot({ path: f }); return f; };
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e?.message ?? e).slice(0, 200)));
  const camera = () => page.locator('button.camera-main').first().getAttribute('aria-label', { timeout: 5000 }).catch(() => null);
  const cameraShot = () => page.locator('canvas').first().getAttribute('data-camera-shot', { timeout: 5000 }).catch(() => null);
  await page.locator('canvas').first().waitFor({ state: 'visible', timeout: 60_000 });
  mark('world');
  await page.waitForTimeout(8000);
  if (TAKE === 'broadcast') {
    const label = await camera();
    row('b1', /^Broadcast\b/.test(label ?? ''), `camera button "${label}", shot "${await cameraShot()}"`, await shot('b1'));
    const before = await page.locator('canvas').first().screenshot();
    await page.waitForTimeout(20000);
    const after = await page.locator('canvas').first().screenshot();
    row('b2', !before.equals(after), `picture ${before.equals(after) ? 'unchanged' : 'changed'} over 20 s; camera button "${await camera()}", shot "${await cameraShot()}"`, await shot('b2'));
  } else {
    const follow = page.getByRole('button', { name: /^Follow$/ }).first();
    const shown = await follow.isVisible().catch(() => false);
    if (shown) await follow.click({ timeout: 5000 });
    mark('follow');
    await page.waitForTimeout(3000);
    // a #soul link may already follow (the camera button "Following <name>: …", the card's button "Following")
    const label = await camera();
    row('f1', /^Following /.test(label ?? ''), `Follow button ${shown ? 'clicked' : 'not shown (already following)'} for ${SOUL}; camera button "${label}"`, await shot('f1'));
    await page.waitForTimeout(10000);
    const still = await camera();
    row('f2', /^Following /.test(still ?? ''), `10 s later: camera button "${still}"`, await shot('f2'));
  }
  row(TAKE === 'broadcast' ? 'b3' : 'f3', errors.length === 0, errors.length ? `page errors: ${errors.slice(0, 3).join(' | ')}` : 'no page errors', null);
}
