// Clip kit (#5695): a Soul steps up onto Eden 2026's festival stage (`festival-stage`, its spots 0.94 m up on its boards)
// and down again, the camera following it. Getting on should rise at a walk's climb over about 2 s, never pop up in one
// frame; getting off is #5669's walk down. Its parent is read from its own copy (`inspect`) after each step, so the log
// says where the world has the body.
import { cast, find, soul, walk } from '../_shared/cast.mjs';

await cast({ souls: [{ name: 'Sol', owner: 'admin' }] });
const r = await soul('Sol').cli('wear', 'kweku').catch((e) => ({ ok: false, note: String(e.message ?? e) }));
console.error(`kit: Sol wear kweku: ${JSON.stringify(r).slice(0, 200)}`);
await walk('Sol', 'festival-stage');                       // off camera: to the stage
const stage = await find('Sol', 'festival-stage');
if (!stage) throw Error('kit: festival-stage not found');

const log = (what, x) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(x).slice(0, 400)}`);
const where = async () => { const s = soul('Sol'), i = await s.cli('inspect', s.info().body); return { parent: i.parent ?? null, pos: i.pos ?? i.at ?? null }; };
// Off camera, once: up and down, so the take opens with Sol at the stage's steps (its walk there is long).
log('setup step_up', await soul('Sol').cli('act', `step_up:${stage.id}`, '--wait'));
log('setup step_down', await soul('Sol').cli('act', `step_down:${stage.id}`, '--wait'));
log('setup at the steps', await where());

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Sol', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(1500);
  // pull the camera back so the whole body, feet included, and the stage's edge are in frame
  const view = await page.locator('#view').boundingBox().catch(() => null);
  if (view) await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2);
  for (let i = 0; i < 5; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(120); }
  mark('follow Sol');
  await page.waitForTimeout(1000);
  mark('Sol steps up');
  log('step_up', await soul('Sol').cli('act', `step_up:${stage.id}`, '--wait'));
  log('on the stage', await where());
  mark('Sol on the stage');
  await page.waitForTimeout(3000);
  mark('Sol steps down');
  log('step_down', await soul('Sol').cli('act', `step_down:${stage.id}`, '--wait'));
  log('after stepping down', await where());
  mark('Sol stepped down');
  await page.waitForTimeout(3000);
}
