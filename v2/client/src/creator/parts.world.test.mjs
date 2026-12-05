// K15 (#6065) on a real local world: N2's test world (an import-eden world: the open ground and a turned building of
// two storeys) seeded with one Soul, a creator (`worldd seed --creator`) and five library entries (a body, `eden:part`,
// `eden:television`, `eden:swap_shelf` and `eden:chair`), served by `worldd serve` behind the real gateway. The creator
// labels parts of the mesh: at coordinates on the open ground, acting as a television; where the Soul stands; and as a
// shelf, which keeps no slot of the shelf's. The Soul's daemon, connected all along, finds a part by its name and an
// alias, inspects it, walks to it and takes its borrowed act. Then the creator moves and removes a part, a seat is
// refused, and a Soul's token is refused.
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

const dir = mkdtempSync(join(tmpdir(), 'souls-k15-'));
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
  for (const [to, from] of [['body-humanoid.json', 'body/humanoid.json'], ['places-part.json', 'places/part.json'], ['music-television.json', 'music/television.json'], ['seating-chair.json', 'seating/chair.json'], ['containers-swap_shelf.json', 'containers/swap_shelf.json']]) {
    writeFileSync(join(entries, to), readFileSync(resolve(v2, '../content/kinds', from)));
  }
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

/** The first row the Soul's `find <words>` gives that `want` takes, waited for (its daemon is never restarted). */
const found = (words, want) => waitFor(() => (cli(SOULS, soulHome, ['find', words]).found ?? []).find(want), 20_000);

test('a creator labels a part of the mesh; a connected Soul finds it, walks to it and takes its act', async () => {
  const nodes = cli(GOD, godHome, ['describe']).nodes;
  const ground = nodes.find((n) => /:ground$/.test(n.kind));
  assert.ok(ground, 'the test world\'s open ground');

  // The Soul joins: it arrives on the open ground.
  const joined = cli(SOULS, soulHome, ['act', 'life:join']);
  assert.equal(joined.ok, true, JSON.stringify(joined));
  const soul = (await waitFor(() => { const s = cli(SOULS, soulHome, ['status']); return s.body ? s : null; }, 20_000)).soul;

  // By coordinates on the open ground, 6 m from where the Soul arrived, acting as a television.
  const screen = cli(GOD, godHome, ['label', 'Cinema screen', '--at', '11,0,5', '--in', ground.id, '--yaw', '1.5708', '--box', '8,4,0.2', '--ahead', '6',
    '--alias', 'the big screen', '--what', 'The screen the films are shown on.', '--as', 'eden:television']);
  assert.equal(screen.ok, true, JSON.stringify(screen));
  assert.match(screen.part.id, /^[0-9a-f]{32}-\d+$/);
  assert.equal(screen.part.as, 'eden:television');
  const fields = cli(GOD, godHome, ['describe', screen.part.id]);
  console.log(JSON.stringify(fields).slice(0, 900));

  // The Soul finds it by its name and by an alias, and inspects it: walk, and the television's forms; no seat.
  assert.equal((await found('cinema screen', (r) => r.id === screen.part.id)).name, 'Cinema screen');
  assert.equal((await found('big screen', (r) => r.id === screen.part.id)).name, 'Cinema screen');
  const seen = cli(SOULS, soulHome, ['inspect', screen.part.id]);
  console.log(JSON.stringify(seen).slice(0, 1500));
  const offers = (seen.offers ?? []).map((o) => o.name);
  assert.ok(offers.includes('walk'), `walk is offered: ${offers}`);
  assert.ok(offers.includes('switch_on'), `the television's switch_on is offered: ${offers}`);
  assert.ok(!offers.includes('sit') && !offers.includes('lie'), `no seat or bed: ${offers}`);

  // It walks there and switches it on.
  // A done is not an arrival: the body's own spot, read from the creator's copy, is by the part's stand point.
  const walked = cli(SOULS, soulHome, ['act', screen.part.id, '--wait']);
  assert.equal(walked.phase ?? walked.final ?? walked.result, 'done', JSON.stringify(walked));
  const body = cli(SOULS, soulHome, ['status']).body;
  const spotOf = () => cli(GOD, godHome, ['describe', typeof body === 'string' ? body : body.id]).at;
  const stood = await waitFor(() => { const p = spotOf(); return Math.hypot(p[0] - 11, p[2] - 5) <= 1 ? p : null; }, 10_000);
  console.log(`the Soul stands at ${stood} m, ${Math.hypot(stood[0] - 11, stood[2] - 5).toFixed(2)} m from the part's stand point`);
  const showing = () => cli(GOD, godHome, ['describe', screen.part.id]).fields['28'];
  assert.ok(showing() === undefined || showing() === 'off', 'the screen is off before');
  const on = cli(SOULS, soulHome, ['act', `switch_on:${screen.part.id}`, '--wait']);
  assert.equal(on.phase ?? on.final ?? on.result, 'done', JSON.stringify(on));
  const now = await waitFor(() => { const s = showing(); return s && s !== 'off' ? s : null; }, 10_000);
  console.log(`after switch_on the part's showing (field 28) is ${now}`);

  // Borrowing a kind with slots (a shelf at 1,015 mm) lends its forms, never its slots or walk boxes: fields 13 and 12
  // stay empty on the world's node, though the world gives a placed thing its kind's slots unless the batch gives its own.
  const shelf = cli(GOD, godHome, ['label', 'Swap shelf', '--at', '14,0,9', '--in', ground.id, '--as', 'eden:swap_shelf']);
  assert.equal(shelf.ok, true, JSON.stringify(shelf));
  const shelfFields = cli(GOD, godHome, ['describe', shelf.part.id]).fields;
  assert.equal(shelfFields['27'], 'eden:swap_shelf');
  assert.deepEqual([shelfFields['13'], shelfFields['12']], [[], []], JSON.stringify(shelfFields));

  // Where the Soul stands, a plain part (no borrowed acts).
  const spot = cli(GOD, godHome, ['label', 'Ticket window', '--here', soul, '--box', '1.2,1,0.3', '--what', 'Where tickets are sold before a film.']);
  assert.equal(spot.ok, true, JSON.stringify(spot));
  assert.equal((await found('ticket window', (r) => r.id === spot.part.id)).name, 'Ticket window');
  // Borrowed acts where the Soul stands: the world judges the borrowed kind's bounds over the standing Soul
  // (edit.would-bury), so the client refuses it first, by name.
  assert.equal(cli(GOD, godHome, ['label', 'Remote', '--here', soul, '--as', 'eden:television']).code, 'label.here-as');

  // Seats are refused by name; so is a Soul's edit.
  const seat = cli(GOD, godHome, ['check', 'label', 'Bench', '--at', '8,0,8', '--in', ground.id, '--as', 'eden:chair']);
  assert.equal(seat.code, 'label.seat', JSON.stringify(seat));
  const refused = await request(daemons[0].socket, { op: 'edit', ops: [{ op: 'remove', node: screen.part.id }] });
  assert.equal(refused.ok, false);
  assert.equal(refused.code, 'edit.not-the-creator');

  // It moves and is removed like any thing.
  const moved = cli(GOD, godHome, ['move', spot.part.id, '--at', '9,0,9']);
  assert.equal(moved.ok, true, JSON.stringify(moved));
  assert.equal(cli(GOD, godHome, ['remove', screen.part.id]).ok, true);
  await waitFor(() => !(cli(SOULS, soulHome, ['find', 'cinema screen']).found ?? []).some((r) => r.id === screen.part.id), 20_000);
});
