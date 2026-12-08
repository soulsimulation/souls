// Clip kit (#7048): a visitor arrives in Eden 2026 while one Soul is awake far from the opening view. Before the take,
// admin's Soul Wren walks to the bicycle by the dome, about 100 m from the Commons (Broadcast's opening view), and stands
// there. A signed-out visitor then opens the world and watches Broadcast, touching nothing. Before #7048 the first views
// were the town with nobody in them; now Broadcast's first choice is Wren.
import { cast, walk } from '../_shared/cast.mjs';

await cast({ souls: [{ name: 'Wren', owner: 'admin' }] });
await walk('Wren', 'street-bicycle-bike-9');                            // off camera: by the dome, ~100 m from the Commons

export default async function steps(page, { mark }) {
  mark('arrived: Broadcast, nothing touched');
  await page.waitForTimeout(5000);
  mark('5 s');
  await page.waitForTimeout(15000);
  mark('20 s');
}
