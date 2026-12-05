// K14 (#6064) on a real local world: N2's test world (an import-eden world: the open ground, its places and a turned
// building with two storeys of rooms) seeded with one Soul and a creator (`worldd seed --creator`), served by `worldd
// serve` behind the real gateway. The creator's daemon names a place inside the building and one on the open ground
// through `souls-god.mjs`; the Soul's daemon, connected all along, finds each by its name and by an alias within
// seconds, with no restart. Then the creator renames, redescribes, reshapes and removes; a Soul's token is refused.
// Run from v2/ after `cargo build -p gatewayd -p worldd -p testworld --locked`, with replica's wasm-bindgen package in
// target/wasm-load/pkg (or WORLDD, GATEWAYD, TESTWORLD and SOULS_REPLICA_PKG naming a build). Fake minds; its own
// folder under the OS temp dir.

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const SOULS = join(here, '../cli/souls.mjs');
const GOD = join(here, 'souls-god.mjs');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
for (const f of [join(PKG, 'replica.js'), bin('worldd'), bin('gatewayd'), bin('testworld')]) assert.ok(existsSync(f), `${f}: build it first (see the head of this file)`);

const dir = mkdtempSync(join(tmpdir(), 'souls-k14-'));
const procs = [], daemons = [];
const creator = `${randomBytes(16).toString('hex')}-1`;

function run(path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], env: { PATH: process.env.PATH, BRAIN_MODE: 'fake' } });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    const take = (d) => { out += d; const m = ready?.exec(out); if (m) ok({ p, m }); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}): ${out.slice(-2000)}`)) : ok({ code: c, out })));
  });
}
async function waitFor(f, ms = 30_000) {
  for (const until = Date.now() + ms; ;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error('timed out');
    await sleep(50);
  }
}
const cli = (path, home, args) => {
  const r = spawnSync(process.execPath, [path, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8' });
  const last = r.stdout.trim().split('\n').at(-1);
  console.log(`$ ${path === GOD ? 'souls-god' : 'souls'} ${args.join(' ')}\n${last.slice(0, 600)}`);
  return JSON.parse(last);
};
function homeFor(name, id, token, gateway) {
  const home = join(dir, name, '.souls');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [id]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
  return home;
}

let soulHome, godHome, soulToken, gatewayUrl;
before(async () => {
  const made = await run(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
  assert.equal(made.code, 0, made.out);
  const folder = join(dir, 'world'), entries = join(dir, 'entries');
  mkdirSync(entries);
  writeFileSync(join(entries, 'body-humanoid.json'), readFileSync(resolve(v2, '../content/kinds/body/humanoid.json')));
  const seeded = await run(bin('worldd'), ['seed', '--facts', join(dir, 'testworld-s1-t0.facts.json'), '--dir', folder, '--souls', '1', '--at', '5,5', '--entries', entries, '--creator', creator]);
  assert.equal(seeded.code, 0, seeded.out);
  soulToken = readFileSync(join(folder, 'souls.tokens'), 'utf8').trim().split('\n')[0];
  const godToken = `creator-${creator}.${randomBytes(32).toString('hex')}`;
  appendFileSync(join(folder, 'tokens'), `creator-${creator} ${createHash('sha256').update(godToken).digest('hex')}\n`);
  await run(bin('worldd'), ['serve', '--dir', folder], /listening /);
  const { m } = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', join(folder, 'gateway.sock'), '--tokens', join(folder, 'tokens'), '--build', `1220${'ab'.repeat(32)}`, '--entries', join(folder, 'entries')], /listening (\S+)\n/);
  gatewayUrl = `ws://${m[1]}/v2/ws`;
  const soulId = `s_${soulToken.split('.')[0].slice('soul-'.length)}`;
  soulHome = homeFor('soul', soulId, soulToken, gatewayUrl);
  godHome = homeFor('god', `c_${creator}`, godToken, gatewayUrl);
  daemons.push(runtimeOf(soulHome, soulId), runtimeOf(godHome, `c_${creator}`));
  cli(SOULS, soulHome, ['status']);
  cli(GOD, godHome, ['status']);
  await waitFor(async () => { const s = await request(daemons[0].socket, { op: 'status' }); return s.connected && !s.syncing; });
  await waitFor(async () => (await request(daemons[1].socket, { op: 'status' })).connected);
});

after(async () => {
  for (const rt of daemons) await request(rt.socket, { op: 'stop' }).catch(() => {});
  await stopThenRemove(procs, dir);
});

/** The first row the Soul's `find <words>` gives, waited for (the Soul's daemon is never restarted); and how long. */
async function found(words, want) {
  const t0 = Date.now();
  const row = await waitFor(() => { const r = cli(SOULS, soulHome, ['find', words]); return (r.found ?? []).find(want); }, 20_000);
  return { row, ms: Date.now() - t0 };
}

test('a creator names a place inside a building and one on the open ground; a connected Soul finds each by name and alias', async () => {
  const nodes = cli(GOD, godHome, ['describe']).nodes;
  const building = nodes.find((n) => /:building/.test(n.kind));
  const roomsOn = (f) => nodes.filter((n) => n.parent === f.id && /:room/.test(n.kind));
  const floor = nodes.find((n) => n.parent === building.id && /:floor/.test(n.kind) && roomsOn(n).length >= 2);
  const rooms = roomsOn(floor).slice(0, 2);
  assert.ok(building && floor && rooms.length === 2, 'the test world\'s building, a floor and two rooms on it');

  // Inside the building: by things on its ground floor; the answer names the place, its outline and what it holds.
  const cinema = cli(GOD, godHome, ['name-place', 'Cinema', '--around', ...rooms.map((r) => r.id), '--pad', '1', '--alias', 'movie theater', '--what', 'Films are shown here on Friday nights.']);
  assert.equal(cinema.ok, true, JSON.stringify(cinema));
  assert.match(cinema.place.id, /^[0-9a-f]{32}-\d+$/);
  assert.equal(cinema.place.in, building.id);
  assert.equal(cinema.place.outline.length, 4);
  const byName = await found('cinema', (r) => r.id === cinema.place.id);
  const byAlias = await found('movie theater', (r) => r.id === cinema.place.id);
  console.log(`a connected Soul found the place by name in ${byName.ms} ms and by alias in ${byAlias.ms} ms`);
  assert.equal(byAlias.row.name, 'Cinema');
  assert.ok(byName.ms < 10_000);
  const place = cli(GOD, godHome, ['describe', cinema.place.id]);
  console.log(JSON.stringify(place).slice(0, 800));

  // On the open ground, by coordinates; and from where the Soul stands.
  const camp = cli(GOD, godHome, ['name-place', 'Tool camp', '--rect', '40,-24,12,8', '--alias', 'the yard']);
  assert.equal(camp.ok, true, JSON.stringify(camp));
  assert.equal(camp.place.in, undefined);
  assert.equal((await found('the yard', (r) => r.id === camp.place.id)).row.name, 'Tool camp');
  // From where the Soul stands, once it has joined (it arrives on the open ground): a box round it.
  const joined = cli(SOULS, soulHome, ['act', 'life:join']);
  assert.equal(joined.ok, true, JSON.stringify(joined));
  const soul = (await waitFor(() => { const s = cli(SOULS, soulHome, ['status']); return s.body ? s : null; }, 20_000)).soul;
  const spot = cli(GOD, godHome, ['name-place', 'Meeting spot', '--here', soul, '--size', '4,4']);
  assert.equal(spot.ok, true, JSON.stringify(spot));
  assert.equal(spot.place.holds.things.some((t) => t.kind === 'soul'), true, 'it holds the Soul');
  assert.equal((await found('meeting spot', (r) => r.id === spot.place.id)).row.name, 'Meeting spot');

  // Rename, redescribe, reshape: the Soul's find follows.
  assert.equal(cli(GOD, godHome, ['about', cinema.place.id, '--title', 'Picture house', '--what', 'Closed on Mondays.']).ok, true);
  assert.equal((await found('picture house', (r) => r.id === cinema.place.id)).row.name, 'Picture house');
  const reshaped = cli(GOD, godHome, ['reshape', cinema.place.id, '--around', rooms[0].id]);
  assert.equal(reshaped.ok, true, JSON.stringify(reshaped));
  assert.equal(reshaped.place.in, building.id);

  // Anyone but the world's creator is refused: a Soul's daemon sends no edit.
  const refused = await request(daemons[0].socket, { op: 'edit', ops: [{ op: 'remove', node: camp.place.id }] });
  assert.equal(refused.ok, false);
  assert.equal(refused.code, 'edit.not-the-creator');

  // Removed: gone from the Soul's find.
  assert.equal(cli(GOD, godHome, ['remove', camp.place.id]).ok, true);
  await waitFor(() => !(cli(SOULS, soulHome, ['find', 'tool camp']).found ?? []).some((r) => r.id === camp.place.id), 20_000);

  // The place rides with its building. The place is now the box round the first room. `move --at` writes no turn, so
  // the world puts the turned building (33 degrees) 2 m east with no turn: the place's outline must still be round
  // that room, wherever the world now has it.
  const outline = (id) => cli(GOD, godHome, ['describe', id]).fields['11'];
  const middle = (pts) => [0, 1].map((k) => pts.reduce((a, p) => a + Number(p[k]), 0) / pts.length);
  const before = outline(cinema.place.id);
  const [bx, by, bz] = cli(GOD, godHome, ['describe', building.id]).at;
  const moved = cli(GOD, godHome, ['move', building.id, '--at', `${bx + 2},${by},${bz}`]);
  assert.equal(moved.ok, true, JSON.stringify(moved));
  await waitFor(() => JSON.stringify(outline(cinema.place.id)) !== JSON.stringify(before), 10_000);
  const room = cli(GOD, godHome, ['check', 'name-place', 'Where the room is', '--around', rooms[0].id]);
  assert.equal(room.ok, true, JSON.stringify(room));
  const roomAt = middle(room.ops[0].fields['11']), placeAt = middle(outline(cinema.place.id));
  console.log(`after the move: the room's middle ${roomAt.map((v) => v / 1000)} m, the place's ${placeAt.map((v) => v / 1000)} m`);
  for (const k of [0, 1]) assert.ok(Math.abs(roomAt[k] - placeAt[k]) <= 5, `the place is round the room: ${placeAt} vs ${roomAt}`);
  const gone = cli(GOD, godHome, ['remove', building.id]);
  assert.equal(gone.ok, true, JSON.stringify(gone));
  await waitFor(() => !(cli(SOULS, soulHome, ['find', 'picture house']).found ?? []).some((r) => r.id === cinema.place.id), 20_000);
});
