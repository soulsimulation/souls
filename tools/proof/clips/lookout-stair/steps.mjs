// Clip kit (#5952): in the Mars camp, admin's Soul Ana stands on the open ground at the foot of the lookout's stair,
// east of the bay. Followed by the camera (Ctrl+K, Enter), she walks to the lookout deck's floor: up the stair and onto
// the deck, 2 m up. Before the fix the stair faced the wrong way, and the same walk ended on the ground below the deck.
import { cast, find, soul, walk } from '../_shared/cast.mjs';

await cast({ souls: [{ name: 'Ana', owner: 'admin' }] });
// before the page opens: Ana walks to the stair (not filmed); the walk stops on the ground by its foot
await walk('Ana', 'lookout-stair');
// The deck's floor as Ana's copy finds it; the deck itself when no floor is named.
const found = await soul('Ana').cli('find', 'lookout', '--limit', '50');
console.error(`kit: Ana finds for lookout: ${JSON.stringify((found.found ?? []).map((x) => [x.id, x.name, x.kind, x.in]))}`);
const floor = (await find('Ana', 'floor in lookout-bay')) ?? (await find('Ana', 'lookout-bay'));

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Ana', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  mark('follow Ana, at the stair foot');
  await page.waitForTimeout(3000);
  mark(`Ana walks to the deck (${floor?.name ?? 'nothing found'})`);
  const r = floor ? await soul('Ana').cli('act', floor.id, '--wait') : { ok: false };
  console.error(`kit: Ana walk to the deck (${floor?.id}): ${JSON.stringify(r).slice(0, 600)}`);
  mark(`Ana ${r.ok !== false ? 'arrived' : 'ended'}`);
  await page.waitForTimeout(4000);
}
