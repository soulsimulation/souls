// Clip kit (#5880, A6 of PR #5974): who hears a lecture is its audience, not a say's 5 m. In Eden 2026's classroom
// (eden-classroom-1, its hall lecture `classroom-hall-lecture`), admin's Souls walk in before the take. On camera Sol
// takes the lectern, Ash joins the audience at the nearest free seat, Bay sits in the back row's far chair
// (classroom-chair-2-3, about 11 m from the lectern) and Elm stands by the podium about 2 m from the lecture and never
// joins. Sol says one line; each one's own `look` then says whether it heard it: Ash and Bay do, Elm does not.
import { cast, find, soul, walk } from '../_shared/cast.mjs';

const LINE = 'Can the back row hear me';
const ROOM = 'Classroom in eden-classroom-1', BACK = 'classroom-chair-2-3', BY = 'classroom-conference-podium';
const souls = [['Sol', 'kweku'], ['Ash', 'pip'], ['Bay', 'ghost'], ['Elm', 'nyx']];
await cast({ souls: souls.map(([name]) => ({ name, owner: 'admin' })) });
// each a different body where the clip world has the preset; a refusal is logged and the default body stays
for (const [name, preset] of souls) {
  const r = await soul(name).cli('wear', preset).catch((e) => ({ ok: false, note: String(e.message ?? e) }));
  console.error(`kit: ${name} wear ${preset}: ${JSON.stringify(r).slice(0, 200)}`);
}
for (const [name] of souls) await walk(name, ROOM);        // off camera: into the classroom, one after another
const lecture = await find('Sol', 'classroom-hall-lecture'), chair = await find('Bay', BACK);
if (!lecture || !chair) throw Error(`kit: lecture ${lecture?.id ?? 'not found'}, back chair ${chair?.id ?? 'not found'}`);

const said = (name, cmd, r) => console.error(`kit: ${name} ${cmd}: ${JSON.stringify(r).slice(0, 400)}`);
const metres = (look) => (look?.here ?? []).map((h) => String(h).match(new RegExp(`\\(${lecture.id}, ([0-9.]+) m\\)`))?.[1]).find(Boolean) ?? null;

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Bay', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  mark('follow Bay, in the classroom');
  await page.waitForTimeout(3000);
  mark('Sol takes the lectern');
  said('Sol', `join ${lecture.id} speaker`, await soul('Sol').cli('join', lecture.id, 'speaker'));
  mark('Ash joins the audience');
  said('Ash', `join ${lecture.id}`, await soul('Ash').cli('join', lecture.id));
  mark('Bay sits in the back row');
  said('Bay', `act attend:${lecture.id} seat=${chair.id}/seat`, await soul('Bay').cli('act', `attend:${lecture.id}`, `seat=${chair.id}/seat`, '--wait'));
  mark('Elm stands by the podium, not joined');
  await walk('Elm', BY);
  await page.waitForTimeout(2000);
  mark(`Sol says "${LINE}"`);
  said('Sol', 'say', await soul('Sol').cli('say', LINE));
  await page.waitForTimeout(3000);
  for (const name of ['Ash', 'Bay', 'Elm']) {
    const look = await soul(name).cli('look');
    console.error(`kit: ${name} (${metres(look) ?? '?'} m from the lecture): ${JSON.stringify(look).includes(LINE) ? 'heard' : 'did not hear'} "${LINE}"`);
  }
  mark('Ash and Bay heard; Elm did not');
  await page.waitForTimeout(3000);
}
