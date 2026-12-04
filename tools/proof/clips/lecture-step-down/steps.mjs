// Clip kit (#5669, PRs #5694 and #5716): two speakers in turn take the lectern of Eden 2026's classroom lecture
// (eden-classroom-1, `classroom-hall-lecture`) and step down from it, the camera following each. Their feet should
// stay on the lectern's floor, then on the ground, with no drop and no jump. Each speaker's parent is read from its own
// copy (`inspect`) before and after each step, so the log says where the world has the body.
import { cast, find, soul, walk } from '../_shared/cast.mjs';

const ROOM = 'Classroom in eden-classroom-1';
const souls = [['Sol', 'kweku'], ['Ash', 'pip'], ['Bay', 'ghost']];
await cast({ souls: souls.map(([name]) => ({ name, owner: 'admin' })) });
for (const [name, preset] of souls) {
  const r = await soul(name).cli('wear', preset).catch((e) => ({ ok: false, note: String(e.message ?? e) }));
  console.error(`kit: ${name} wear ${preset}: ${JSON.stringify(r).slice(0, 200)}`);
}
for (const [name] of souls) await walk(name, ROOM);        // off camera: into the classroom
const lecture = await find('Sol', 'classroom-hall-lecture');
if (!lecture) throw Error('kit: lecture not found');
await soul('Bay').cli('join', lecture.id);                 // one listener in the audience

const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 400)}`);
const where = async (name) => { const s = soul(name), i = await s.cli('inspect', s.info().body); return { parent: i.parent ?? null, pos: i.pos ?? i.at ?? null }; };

async function follow(page, name) {
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type(name, { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(1500);
  // pull the camera back so the whole body, feet included, is in frame (the follow shot opens on the chest)
  const view = await page.locator('#view').boundingBox().catch(() => null);
  if (view) await page.mouse.move(view.x + view.width / 2, view.y + view.height / 2);
  for (let i = 0; i < 10; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(120); }
}

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  // one follow and one pull-back (each wheel step takes about 3 s on the runner, so a second one would pass the take's
  // 90 s): Sol stands beside the lectern after stepping down, so the lectern, and Ash on it, stay in frame
  await follow(page, 'Sol');
  mark('follow Sol');
  for (const name of ['Sol', 'Ash']) {
    await page.waitForTimeout(3000);
    mark(`${name} takes the lectern`);
    log(`${name} join ${lecture.id} speaker`, await soul(name).cli('join', lecture.id, 'speaker'));
    log(`${name} at the lectern`, await where(name));
    await page.waitForTimeout(2500);
    log(`${name} say`, await soul(name).cli('say', 'Thank you all'));
    await page.waitForTimeout(2000);
    mark(`${name} steps down`);
    log(`${name} step_down`, await soul(name).cli('act', `step_down:${lecture.id}`, '--wait'));
    log(`${name} after stepping down`, await where(name));
    mark(`${name} stepped down`);
    await page.waitForTimeout(4000);
  }
}
