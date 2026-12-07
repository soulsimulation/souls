// Clip kit (#6521): in Eden 2026, admin's Soul Tor puts on the giant `monster` body and lifts the exercise yard's
// weights (the dumbbell rack `gym-dumbbells`, its entry's `lift_weights`: a walk to its front, a press at the weights, a
// 30 s wait), the camera following it. Before #6521 a giant's walk found no place within reach (`souls:no-way`).
import { cast, find, soul } from '../_shared/cast.mjs';

const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 400)}`);
await cast({ souls: [{ name: 'Tor', owner: 'admin' }] });
log('Tor wear monster', await soul('Tor').cli('wear', 'monster').catch((e) => ({ ok: false, note: String(e.message ?? e) })));
const weights = await find('Tor', 'gym-dumbbells');
log('weights', weights);

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Tor', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  mark('follow Tor');
  await page.waitForTimeout(3000);
  // pull the camera back so the whole giant is in frame
  const view = await page.locator('#view').boundingBox().catch(() => null);
  if (view) await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2);
  for (let i = 0; i < 8; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(120); }
  mark('lift the weights');
  // sent without --wait, then watched: the lift holds 30 s once at the rack
  const r = weights ? await soul('Tor').cli('act', `lift_weights:${weights.id}`) : { ok: false };
  log('lift_weights', r);
  let ended = null;
  for (let i = 0; i < 20 && r.ok && !ended; i++) {
    const w = await soul('Tor').cli('wait', '5');
    ended = (w.events ?? []).find((e) => e.kind === 'answer' && e.sequence === r.sequence && e.answer !== 3) ?? null;
    if (i === 3) mark('at the rack');
  }
  log('lift_weights ended', ended);
  mark(ended?.answer === 1 ? 'lifted: done' : `not done: ${ended?.reason ?? 'no answer'}`);
  await page.waitForTimeout(3000);
}
