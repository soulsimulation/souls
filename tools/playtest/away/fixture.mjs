// Eight public Souls by default, with explicit larger fixture casts. Pairing and
// every Soul action use black-box clients; no client implementation is imported.
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { pinnedFixture } from './smoke.mjs';
import { prepareInboxBin } from './inbox-bin.mjs';
import { fixtureCast } from './capacity.mjs';

async function pair({ world, folder, label, name, owner, pkg, checkout, shared }) {
  const { pairArgs, seatEnv, lastJson, seatOf } = await shared('tools/playtest/arena/new-engine/seat.mjs');
  const home = join(folder, '.souls'), env = seatEnv(home, pkg);
  mkdirSync(folder, { recursive: true });
  let text = '', asked = null, child;
  const done = new Promise((ok, no) => {
    child = spawn(process.execPath, [join(checkout, 'v2/client/src/pair/pair.mjs'), ...pairArgs(world, label)], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'] });
    child.stdout.on('data', b => { text += b; asked ??= text.split('\n').map(lastJson).find(x => x?.step === 'approve'); });
    child.stderr.resume(); child.once('error', no); child.once('close', code => code === 0 ? ok(lastJson(text)) : no(Error('Fixture pairing failed.')));
  });
  done.catch(() => {});
  const timer = setTimeout(() => child.kill('SIGKILL'), 90_000);
  try {
    const until = Date.now() + 60_000;
    while (!asked && Date.now() < until && child.exitCode === null) await new Promise(ok => setTimeout(ok, 50));
    if (!asked) throw Error('Fixture pairing code unavailable.');
    const post = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: owner }), signal: AbortSignal.timeout(15_000) });
    if (!(await post('/v1/pair/approve', { code: asked.code, confirm: true })).ok) throw Error('Fixture pairing approval failed.');
    const paired = await done;
    if (!paired?.ok || !paired.soul) throw Error('Fixture pairing did not finish.');
    const mine = (await (await post('/v1/account/souls', {})).json()).souls ?? [];
    const key = mine.find(s => s.soul.replace(/^soul-/, '') === paired.soul.replace(/^s_/, ''))?.soul;
    if (!key || !(await post('/v1/account/souls/profile', { soul: key, name })).ok) throw Error('Fixture naming failed.');
    return seatOf({ label, folder, home, soul: paired.soul, env, log: join(folder, 'commands.jsonl') });
  } finally { clearTimeout(timer); if (child.exitCode === null) child.kill('SIGKILL'); }
}

export async function openFixture({ manifest, out, signal, calendar = false, keptInbox = false, souls = 8 }) {
  const cast = fixtureCast(souls);
  const f = pinnedFixture(manifest), shared = p => import(pathToFileURL(join(f.checkout, p)).href);
  const runtime = prepareInboxBin({ fixture: f, out, enabled: keptInbox });
  const [{ startOldPage, genesisFor }, { streamViewer, closeViewers }] = await Promise.all([shared('tools/playtest/arena/new-engine/old-page.mjs'), shared('tools/playtest/observer/new-engine/stream.mjs')]);
  const seats = []; let old, viewer;
  const close = async () => { for (const home of new Set(seats.map(s => s.home))) { const s = seats.find(s => s.home === home); await s.cli('away', 'off'); } closeViewers(); for (const s of seats) await s.stop(); await old?.stop(); };
  try {
    const add = JSON.parse(readFileSync(new URL('./furniture.json', import.meta.url)));
    let facts = null;
    if (calendar) {
      const [{ exportFacts }, { placeBoard }] = await Promise.all([shared('tools/playtest/arena/new-engine/world.mjs'), shared('tools/playtest/arena/new-engine/battery.mjs')]);
      const genesis = genesisFor({ checkout: f.checkout, template: f.template, add, dir: join(out, 'calendar-genesis') });
      facts = join(out, 'calendar.facts.json');
      exportFacts(genesis.template, facts, null, { checkout: f.checkout, signal });
      writeFileSync(facts, JSON.stringify(placeBoard(JSON.parse(readFileSync(facts)), { name: 'away notice board', at: [0, -3] })));
    }
    old = await startOldPage({ checkout: f.checkout, bin: runtime.bin, pkg: f.pkg, marsWeb: f.marsWeb, template: f.template, add, facts, dir: join(out, 'page'), pinnedArtifacts: true, timeoutMs: 240_000, signal });
    viewer = await streamViewer({ world: old.world, pkg: f.pkg });
    for (const member of cast) {
      signal?.throwIfAborted();
      const s = await pair({ world: old.world, folder: join(out, member.homeFolder), label: member.label, name: member.name, owner: member.owner, pkg: f.pkg, checkout: f.checkout, shared });
      seats.push(s); if (!(await s.join()).body) throw Error('Fixture Soul did not join.');
    }
    if (!await viewer.until(v => seats.every(s => v.node(s.info().body)), 30_000)) throw Error('Requested public Soul bodies missing.');
    const capacity = { requestedSouls: souls, pairedSouls: seats.length,
      publicSouls: seats.filter(s => viewer.node(s.info().body)).length,
      ownerHomes: new Set(seats.map(s => s.home)).size,
      homeSoulCounts: [...Map.groupBy(cast, s => s.homeFolder)].map(([home, members]) => ({ home, souls: members.length })),
      evidence: 'Each paired Soul body was present in the public viewer before readiness; counts describe this fixture cast, not throughput or director coverage.' };
    if (capacity.publicSouls !== souls) throw Error('Public fixture capacity changed before readiness.');
    const table = (await seats[0].cli('find', 'dinner-table')).found?.find(x => !x.kind?.startsWith('souls:body'));
    const hall = (await seats[0].cli('find', 'lab-presentation-hall')).found?.find(x => !x.kind?.startsWith('souls:body'));
    if (!table?.id || !hall?.id || !viewer.node(table.id) || !viewer.node(hall.id)) throw Error('Public dinner/hall binding unavailable.');
    return { f, old, viewer, seats, shared, capacity, keptInbox: runtime.keptInbox, bindings: { dinner: table.id, hall: hall.id }, close };
  } catch (e) { await close(); throw e; }
}
