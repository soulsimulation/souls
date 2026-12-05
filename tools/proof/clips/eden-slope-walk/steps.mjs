// Clip kit (#6005): on Eden 2026 the page rests a Soul's feet only on the world's published ground. Admin's Soul Tova
// walks the east hillside's slope (the hill at (226, -22), about 22 m): from hillside-home-2 low on the hill (before the
// page opens, not filmed) up to hillside-home-8 near the top, then back down. The camera follows her (Ctrl+K, Enter).
import { cast, find, soul, walk } from '../_shared/cast.mjs';

await cast({ souls: [{ name: 'Tova', owner: 'admin' }] });
const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 600)}`);
// before the page opens: Tova walks to the low end (not filmed)
log('walk to the low end', await walk('Tova', 'hillside-home-2'));
const low = await find('Tova', 'hillside-home-2'), high = await find('Tova', 'hillside-home-8');
log('ends', { low, high });
const go = async (to) => (to ? soul('Tova').cli('act', `walk:${to.id}`, '--wait') : { ok: false });

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Tova', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  mark('follow Tova, low on the east hillside');
  await page.waitForTimeout(3000);
  mark(`Tova walks uphill to ${high?.name ?? 'nothing found'}`);
  const up = await go(high);
  log('uphill', up);
  mark(`uphill ${up.ok !== false ? 'arrived' : 'ended'}`);
  await page.waitForTimeout(3000);
  mark(`Tova walks downhill to ${low?.name ?? 'nothing found'}`);
  const down = await go(low);
  log('downhill', down);
  mark(`downhill ${down.ok !== false ? 'arrived' : 'ended'}`);
  await page.waitForTimeout(4000);
}
