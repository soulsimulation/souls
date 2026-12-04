// Clip kit (#5670, PR #5672): a message reaches a Soul's agent while an act is still running. In Eden 2026, admin
// (the test owner) tells Runa to walk somewhere far; the kit, standing in for Runa's agent, serves it with
// `act <far id> --for <id> --wait`. While Runa walks, admin tells it to run. The waited act comes back early with the
// new message and the walk still running; the agent answers it and sends the same walk again with `gait=run`, still
// serving the first request.
// At the end each message's state is read from the mailbox: neither may close failed.
import { cast, soul } from '../_shared/cast.mjs';

const world = JSON.parse(process.env.CLIP_V2 ?? '{}');
const OWNER = 'admin';
await cast({ souls: [{ name: 'Runa', owner: OWNER }] });
const runa = soul('Runa');
const log = (what, r) => console.error(`kit: ${new Date().toISOString()} ${what}: ${JSON.stringify(r).slice(0, 500)}`);
const post = async (path, body) => {
  const r = await fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ ...body, test_person: OWNER }) });
  return { status: r.status, ...(await r.json().catch(() => ({}))) };
};
const box = runa.soul.replace(/^s_/, 'soul-');   // the directory's key for the Soul (director.mjs mailboxSoul)
const tell = async (text) => { const r = await post('/v1/mailbox/put', { soul: box, text }); log(`owner says "${text}"`, r); if (!r.id) throw Error(`kit: mailbox put ${r.status}`); return r.id; };
const read = (id) => post('/v1/mailbox/read', { id });
// as an agent does, act on a message only once its own client has it (`pending`): the gateway pushes it about a second
// after it is sent, and `--for` an id the daemon was not given is refused (mail-not-found)
const given = async (id, ms = 15_000) => {
  for (const until = Date.now() + ms; Date.now() < until; await new Promise((ok) => setTimeout(ok, 250))) {
    const p = await runa.cli('pending');
    if ((p.open ?? []).some((m) => m.id === id)) { log(`pending has ${id}`, (p.open ?? []).map((m) => m.id)); return; }
  }
  throw Error(`kit: ${id} never reached Runa's client`);
};

// somewhere far: a thing 70 to 130 m from Runa, by its own copy's distances
let far = null;
for (const words of ['bench', 'tree', 'lamp', 'door']) {
  const r = await runa.cli('query', JSON.stringify([{ find: words, near: 'me', within: 200, limit: 50 }]));
  far = (r.answers?.[0]?.found ?? []).filter((x) => !x.kind?.startsWith('souls:body') && x.metres >= 70 && x.metres <= 130).at(-1) ?? null;
  if (far) break;
}
if (!far) throw Error('kit: nothing 70 to 130 m from Runa');
log('far target', far);

export default async function steps(page, { mark }) {
  await page.waitForTimeout(2000);
  await page.keyboard.press('Control+k');
  await page.waitForTimeout(600);
  await page.keyboard.type('Runa', { delay: 120 });
  await page.waitForTimeout(500);
  await page.keyboard.press('Enter');
  mark('follow Runa');
  await page.waitForTimeout(3000);
  const first = await tell(`Walk to ${far.name ?? far.id}`);
  mark(`owner: walk to ${far.name ?? far.id} (${far.metres} m)`);
  await given(first);
  const walking = runa.cli('act', far.id, '--for', first, '--wait');
  await page.waitForTimeout(6000);
  const second = await tell('Run, please');
  mark('owner: run');
  const back = await walking;
  log('the walk\'s wait', back);
  mark(back.stillRunning ? `walk wait came back early, still running, message ${back.message?.id === second ? 'is the run' : 'other'}` : `walk wait ended ${back.phase}`);
  if (!back.stillRunning) await given(second);
  // "run" changes how the first request is done, so the run carries that request on (`--for` the first: #5920 closes
  // it with the run's own end), and the second is answered and closed at once
  log('ack the run message', await runa.cli('ack', second, 'Running there now', '--close', 'done'));
  const ran = await runa.cli('act', far.id, 'gait=run', '--for', first, '--wait');
  log('the run', ran);
  mark(`run ${ran.phase ?? (ran.ok ? 'done' : 'not done')}`);
  await page.waitForTimeout(3000);
  for (const [n, id] of [['walk', first], ['run', second]]) log(`message ${n} at the end`, await read(id));
  mark('end');
}
