// K16 (#6066) on a real local world, as K14's `../creator/places.world.test.mjs` sets one up: N2's test world (the
// open ground, its places and a turned building with two storeys of rooms) seeded with one Soul and a creator, served
// by `worldd serve` behind the real gateway. The creator names a cinema round two rooms of the building and a meeting
// spot round the Soul once it has joined; the Soul's connected daemon finds a room "in the cinema", sees the cinema
// in its building (not on the open ground), and its `look` says which named place it is in and lists the ones around.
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
const GOD = join(here, '../creator/souls-god.mjs');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
for (const f of [join(PKG, 'replica.js'), bin('worldd'), bin('gatewayd'), bin('testworld')]) assert.ok(existsSync(f), `${f}: build it first (see the head of this file)`);

const dir = mkdtempSync(join(tmpdir(), 'souls-k16-'));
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
  console.log(`$ ${path === GOD ? 'souls-god' : 'souls'} ${args.join(' ')}\n${last.slice(0, 900)}`);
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

let soulHome, godHome;
before(async () => {
  const made = await run(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
  assert.equal(made.code, 0, made.out);
  const folder = join(dir, 'world'), entries = join(dir, 'entries');
  mkdirSync(entries);
  writeFileSync(join(entries, 'body-humanoid.json'), readFileSync(resolve(v2, '../content/kinds/body/humanoid.json')));
  const seeded = await run(bin('worldd'), ['seed', '--facts', join(dir, 'testworld-s1-t0.facts.json'), '--dir', folder, '--souls', '1', '--at', '5,5', '--entries', entries, '--creator', creator]);
  assert.equal(seeded.code, 0, seeded.out);
  const soulToken = readFileSync(join(folder, 'souls.tokens'), 'utf8').trim().split('\n')[0];
  const godToken = `creator-${creator}.${randomBytes(32).toString('hex')}`;
  appendFileSync(join(folder, 'tokens'), `creator-${creator} ${createHash('sha256').update(godToken).digest('hex')}\n`);
  await run(bin('worldd'), ['serve', '--dir', folder], /listening /);
  const { m } = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', join(folder, 'gateway.sock'), '--tokens', join(folder, 'tokens'), '--build', `1220${'ab'.repeat(32)}`, '--entries', join(folder, 'entries')], /listening (\S+)\n/);
  const gatewayUrl = `ws://${m[1]}/v2/ws`;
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

test('a room in a named cinema is found "in the cinema"; the cinema is in its building; look names the place the Soul is in', async () => {
  const nodes = cli(GOD, godHome, ['describe']).nodes;
  const building = nodes.find((n) => /:building/.test(n.kind));
  const roomsOn = (f) => nodes.filter((n) => n.parent === f.id && /:room/.test(n.kind));
  const floor = nodes.find((n) => n.parent === building.id && /:floor/.test(n.kind) && roomsOn(n).length >= 3);
  const [a, b, c] = roomsOn(floor);
  assert.ok(building && floor && c, 'the test world\'s building, a floor and three rooms on it');

  // The cinema round two of the rooms, on their storey: the third room stays outside it.
  const cinema = cli(GOD, godHome, ['name-place', 'Cinema', '--around', a.id, b.id, '--pad', '0.5', '--alias', 'movie theater']);
  assert.equal(cinema.ok, true, JSON.stringify(cinema));
  assert.equal(cinema.place.in, building.id);
  const kind = a.kind.replace(/^.*:|@.*$/g, '');
  const inCinema = await waitFor(() => { const f = cli(SOULS, soulHome, ['find', `${kind} in the cinema`, '--limit', '20']).found ?? []; return f.length ? f : null; }, 20_000);
  const ids = inCinema.map((r) => r.id);
  assert.ok(ids.includes(a.id) && ids.includes(b.id), `both rooms in the cinema: ${ids}`);
  assert.ok(!ids.includes(c.id), 'the third room is not');
  assert.match(inCinema.find((r) => r.id === a.id).in, /^Cinema\b/);
  assert.ok(cli(SOULS, soulHome, ['find', `${kind} in the movie theater`, '--limit', '20']).found.some((r) => r.id === a.id), 'by the place\'s alias');
  // K14's report: the cinema showed as on the open ground; it is in its building now.
  const place = cli(SOULS, soulHome, ['find', 'cinema']).found.find((r) => r.id === cinema.place.id);
  const buildingName = cli(SOULS, soulHome, ['find', building.id]).found.find((r) => r.id === building.id)?.name;
  assert.ok(buildingName && place.in.startsWith(buildingName), `the cinema is in ${buildingName}: ${place.in}`);

  // The Soul joins (it arrives on the open ground); a meeting spot is named round it, a yard 30 m off.
  const joined = cli(SOULS, soulHome, ['act', 'life:join']);
  assert.equal(joined.ok, true, JSON.stringify(joined));
  const soul = (await waitFor(() => { const s = cli(SOULS, soulHome, ['status']); return s.body ? s : null; }, 20_000)).soul;
  const spot = cli(GOD, godHome, ['name-place', 'Meeting spot', '--here', soul, '--size', '4,4']);
  assert.equal(spot.ok, true, JSON.stringify(spot));
  const [x, z] = spot.place.middle;
  assert.equal(cli(GOD, godHome, ['name-place', 'Yard', '--rect', `${x + 30},${z},6,6`]).ok, true);
  const look = await waitFor(() => { const l = cli(SOULS, soulHome, ['look']); return l.place && l.outward?.some((o) => o.name === 'Yard') ? l : null; }, 20_000);
  console.log(`look: ${JSON.stringify({ room: look.room, place: look.place, outward: look.outward })}`);
  assert.equal(look.place.name, 'Meeting spot');
  assert.equal(look.place.id, spot.place.id);
  assert.match(look.outward.find((o) => o.name === 'Yard').away, /^2[78] m$/, 'the yard\'s near edge is 27 m from the spot\'s middle');
});
