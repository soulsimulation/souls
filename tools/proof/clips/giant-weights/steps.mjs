// Clip kit (#6521): in Eden 2026, admin's Soul Tor puts on the giant `monster` body and lifts the exercise yard's
// weights (the dumbbell rack `gym-dumbbells`, its entry's `lift_weights`: a walk to its front, a press at the weights, a
// 30 s wait), the camera following it; it walks across Eden to the yard first, off camera. Before #6521 a giant's walk found no place within reach (`souls:no-way`).
import { cast, find, soul } from '../_shared/cast.mjs';

const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 400)}`);
/** The world's answer to `name`'s act of sequence `sequence`, waited for in short waits; null if none came. */
async function answer(name, sequence, waits = 10) {
  for (let i = 0; i < waits; i++) {
    const w = await soul(name).cli('wait', '5');
    const a = (w.events ?? []).find((e) => e.kind === 'answer' && e.sequence === sequence && e.answer !== 3);
    if (a) return a;
  }
  return null;
}

await cast({ souls: [{ name: 'Tor', owner: 'admin' }] });
const worn = await soul('Tor').cli('wear', 'monster').catch((e) => ({ ok: false, note: String(e.message ?? e) }));
log('Tor wear monster', worn);
if (worn.ok) log('Tor wear monster, answered', await answer('Tor', worn.sequence, 4));
const weights = await find('Tor', 'gym-dumbbells');
log('weights', weights);
// off camera: the long way across Eden to the yard, so the take holds the lift itself
if (weights) log('Tor walk to the yard', await soul('Tor').cli('act', weights.id, '--wait'));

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
  for (let i = 0; i < 2; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(120); }
  mark('lift the weights');
  // sent without --wait, then watched: the lift holds 30 s once at the rack
  const r = weights ? await soul('Tor').cli('act', `lift_weights:${weights.id}`) : { ok: false };
  log('lift_weights', r);
  const ended = r.ok ? await answer('Tor', r.sequence, 12) : null;
  log('lift_weights ended', ended);
  mark(ended?.answer === 1 ? 'lifted: done' : `not done: ${ended?.reason ?? 'no answer'}`);
  await page.waitForTimeout(3000);
}
