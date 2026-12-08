// Clip kit (#6951): on Eden 2026, Ana rides the harbour's first rowing boat (`harbour-rowing-boat-1`, boarded from its
// quay, about 4 m from its oars) before the take, then rises on camera. The world steps her off at walking pace
// (`sim::slots::step_off_time`, #6823), about 3 s; the page's rise clip should last as long as that step, read from the
// landing the world writes on the rise's record. Before #6951 the clip lasted a fixed 0.6 s and the rest of the step was
// drawn as a walk. Recorded on the old page and the new, side by side.
import { cast, find, soul } from '../_shared/cast.mjs';

const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 400)}`);
await cast({ souls: [{ name: 'Ana', owner: 'admin' }] });
const boat = await find('Ana', 'harbour-rowing-boat-1');
if (!boat) throw Error('kit: harbour-rowing-boat-1 not found');
log(`Ana ride ${boat.id}`, await soul('Ana').cli('act', `ride:${boat.id}`, '--wait'));
// The ride is answered once it is under way: wait (off camera) until her own copy has her in the boat, at most 5 min.
const ana = soul('Ana'), t0 = Date.now();
for (let i = 0; ; i++) {
  const at = await ana.cli('inspect', ana.info().body);
  if ([boat.id, boat.name].includes(at.parent?.id ?? at.parent)) { log('Ana in the boat', { parent: at.parent, slot: at.slot ?? null }); break; }
  if (i % 10 === 0) log('Ana not in the boat yet', at);
  if (Date.now() - t0 > 300_000) throw Error('kit: Ana never sat in the rowing boat');
  await new Promise((r) => setTimeout(r, 2000));
}

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Ana', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(1500);
  // pull the camera back so the boat, the quay and her feet are in frame (the follow shot opens on the chest)
  const view = await page.locator('#view').boundingBox().catch(() => null);
  if (view) await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2);
  for (let i = 0; i < 8; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(120); }
  mark('follow Ana, in the rowing boat');
  await page.waitForTimeout(3000);
  mark('Ana rises');
  log('Ana rise', await soul('Ana').cli('act', 'rise', '--wait'));
  mark('the rise answered');
  await page.waitForTimeout(6000);
  mark('on the quay');
}
