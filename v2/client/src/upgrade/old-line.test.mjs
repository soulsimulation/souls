// 4 Dec: the served client began again at 0.x while the client before it is 2.36.x, so a home on that earlier line
// never upgraded: a downloaded eden.mjs handed every command to the installed 2.36.1 bundle, `upgrade` found nothing
// newer, and one Soul's refused crossing made every `upgrade` answer ok:false. Here a home on the deployed 2.36.1
// bundle, with one Soul of that client whose crossing the directory refuses (`world-unplaced`), meets a world serving a
// 0.155.0 bundle built from this tree. The home is under the repository's ignored .local/.

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';
import { build } from '../../served/build.mjs';
import { answer } from '../../served/serve.mjs';
import { main } from './upgrade.mjs';
import { readConfig, upgradeBundle } from './served.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../../..');
const scratch = join(repo, '.local', `old-line-${randomBytes(4).toString('hex')}`);
const sha = (b) => createHash('sha256').update(b).digest('hex');
const OLD = gunzipSync(readFileSync(join(here, '../../test/compat/released/2.36.1/eden.mjs.gz')));
const NEW = '0.155.0';
let server, site, requests = 0, pairAnswer = null;
const served = join(scratch, 'served');

before(async () => {
  const pkg = join(scratch, 'pkg');
  mkdirSync(pkg, { recursive: true });
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  build({ out: served, version: NEW, pkg });
  server = createServer((req, res) => {
    const path = req.url.split('?')[0];
    const json = (body) => { res.writeHead(200, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
    if (path === '/w/eden/v1/bootstrap') return json({ world: 'eden', directory: '/', gateway: '/w/eden/v2/ws' });
    // The directory has not placed this Soul's world: every crossing is refused at once (or as `pairAnswer` says).
    if (path === '/v1/pair/request') {
      requests++;
      if (pairAnswer) { res.writeHead(pairAnswer.status, { 'content-type': 'application/json' }); return res.end(pairAnswer.body); }
      return json({ refused: 'world-unplaced' });
    }
    // An owner who has not answered yet.
    if (path === '/v1/pair/poll') return json({ pending: 'authorization_pending' });
    const a = path.startsWith('/w/eden/') ? answer(served, path) : null;
    if (!a) { res.writeHead(404); return res.end(); }
    res.writeHead(a.status, { 'content-type': a.type }); res.end(a.body);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  site = `http://127.0.0.1:${server.address().port}/w/eden`;
});
after(() => { server?.close(); rmSync(scratch, { recursive: true, force: true }); });

/** A home as the 2.36.1 client keeps it: its bundle, its config, one active Soul with memory, journal and runtime. */
function oldHome(name, client = '2.36.1') {
  const folder = join(scratch, name), home = join(folder, '.souls');
  mkdirSync(join(home, 'bin'), { recursive: true });
  writeFileSync(join(home, 'bin', 'eden.mjs'), OLD);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ version: 1, client, currentWorld: 'eden', trustedOrigins: [new URL(site).origin],
    worlds: { eden: { url: site, name: 'Eden', worldId: 'eden' } }, souls: { s_ada: { name: 'Ada', world: 'eden', state: 'active' } } }, null, 2));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ version: 1, souls: { s_ada: { eden: { token: 'sim_ada' } } } }), { mode: 0o600 });
  const soul = join(home, 'souls', 's_ada');
  for (const [f, text] of [['MEMORY.md', '# Ada\n'], ['memory/journal/2026-12-01.md', 'met Bo at the cafe\n'], ['memory/log.jsonl', '{"kind":"saw"}\n'], ['runtime/state.json', '{"world":"x"}\n']]) {
    mkdirSync(dirname(join(soul, f)), { recursive: true });
    writeFileSync(join(soul, f), text);
  }
  return { folder, home };
}
/** Every file under `souls/` and credentials.json, by its hash. */
function kept(home) {
  const out = { 'credentials.json': sha(readFileSync(join(home, 'credentials.json'))) };
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else out[p.slice(home.length + 1)] = sha(readFileSync(p)); } };
  walk(join(home, 'souls'));
  return out;
}
/** `node eden.mjs <args>` in the folder, as an agent runs it after downloading the new client; its last line. */
function eden(folder, home, ...args) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, ['eden.mjs', ...args], { cwd: folder, env: { PATH: process.env.PATH, SOULS_HOME: home }, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    p.stdout.on('data', (d) => { out += d; }); p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { try { ok(JSON.parse(out.trim().split('\n').at(-1))); } catch { ok({ unparsed: out + err, code }); } });
  });
}

test('A1: the install step brings a 2.36.1 home onto the served line and writes nothing under souls/ or credentials', async () => {
  const { home } = oldHome('install');
  const before = kept(home);
  const up = await upgradeBundle({ home, version: NEW });
  assert.deepEqual(up.upgraded, { from: '2.36.1', to: NEW }, JSON.stringify(up));
  assert.equal(up.kept, '2.36.1');
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden-2.36.1.mjs')), OLD, 'the old bundle is kept back');
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden.mjs')), readFileSync(join(served, 'eden.mjs')));
  assert.deepEqual([readConfig(home).client, readConfig(home).previousClient], [NEW, '2.36.1']);
  assert.deepEqual(kept(home), before, 'memory, journal, runtime and credentials byte for byte');
  assert.deepEqual((await upgradeBundle({ home, version: NEW })).current, true, 'once on the served line, numbers decide again');
});

test('A1-A3: a downloaded new eden.mjs never hands off to 2.36.1; version says behind; upgrade installs, reports the refused Soul, rolls back', async () => {
  const { folder, home } = oldHome('loader');
  writeFileSync(join(folder, 'eden.mjs'), readFileSync(join(served, 'eden.mjs')));
  const before = kept(home);

  const v = await eden(folder, home, 'version');
  assert.deepEqual(v, { ok: true, version: NEW, local: '2.36.1', served: NEW, skill: null, copies: [], latest: NEW, behind: true }, 'answered by the new copy, not handed to 2.36.1');

  requests = 0;
  const up = await eden(folder, home, 'upgrade');
  assert.equal(up.ok, true, JSON.stringify(up));
  assert.deepEqual(up.upgraded, { from: '2.36.1', to: NEW });
  assert.equal(up.kept, '2.36.1');
  const [ada] = up.home.souls;
  assert.deepEqual([up.home.ok, ada.formerly, ada.refused], [false, 's_ada', 'world-unplaced'], JSON.stringify(up.home));
  assert.match(ada.say, /memory and files in this home are untouched/);
  assert.equal(requests, 1);
  assert.deepEqual(kept(home), before, 'the refused Soul\'s files and token are as they were');
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden-2.36.1.mjs')), OLD);

  // A2: within a day a bare `upgrade` does not ask the directory again; the client step is still ok.
  const again = await eden(folder, home, 'upgrade');
  assert.equal(again.ok, true, JSON.stringify(again));
  assert.equal(again.current, true);
  assert.deepEqual(again.home.souls.map((s) => [s.formerly, s.refused]), [['s_ada', 'world-unplaced']]);
  assert.equal(requests, 1, 'not asked again within a day');
  const now = await eden(folder, home, 'version');
  assert.deepEqual([now.local, now.behind], [NEW, false]);

  // A1: `upgrade --rollback` puts 2.36.1 back, byte for byte.
  const back = await eden(folder, home, 'upgrade', '--rollback');
  assert.deepEqual([back.ok, back.from, back.to], [true, NEW, '2.36.1'], JSON.stringify(back));
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden.mjs')), OLD);
  assert.equal(readConfig(home).client, '2.36.1');
  // rollbackHome writes credentials.json again (same content, its own layout); the Souls' files byte for byte.
  const { 'credentials.json': _c, ...files } = before, { 'credentials.json': _d, ...now2 } = kept(home);
  assert.deepEqual(now2, files);
  assert.deepEqual(JSON.parse(readFileSync(join(home, 'credentials.json'), 'utf8')), { version: 1, souls: { s_ada: { eden: { token: 'sim_ada' } } } });
});

test('A2: a refused crossing is asked for again once a day has passed', async () => {
  const { home } = oldHome('daily');
  const env = { PATH: process.env.PATH, SOULS_HOME: home };
  requests = 0;
  const first = await main([], { env, cwd: home });
  assert.deepEqual(first.souls.map((s) => s.refused), ['world-unplaced'], JSON.stringify(first));
  assert.equal(requests, 1);
  const waiting = await main([], { env, cwd: home });
  assert.equal(waiting.ok, true);
  assert.equal(waiting.souls[0].refused, 'world-unplaced');
  assert.equal(requests, 1);
  const file = join(home, 'upgrade', 'refused.json'), r = JSON.parse(readFileSync(file, 'utf8'));
  r.s_ada.at -= 25 * 3600_000;
  writeFileSync(file, JSON.stringify(r));
  await main([], { env, cwd: home });
  assert.equal(requests, 2, 'asked again after a day');
  assert.ok(existsSync(file));
});

test('A2: a passing failure (no answer, a 5xx, store, account-rate) is not kept: the next upgrade asks again', async () => {
  const answers = [
    { status: 502, body: 'bad gateway' },
    { status: 500, body: JSON.stringify({ refused: 'store' }) },
    { status: 429, body: JSON.stringify({ refused: 'account-rate' }) },
  ];
  try {
    for (const [i, a] of answers.entries()) {
      const { home } = oldHome(`passing-${i}`), env = { PATH: process.env.PATH, SOULS_HOME: home };
      pairAnswer = a; requests = 0;
      const first = await main([], { env, cwd: home });
      const [ada] = first.souls;
      assert.equal(ada.formerly, 's_ada', JSON.stringify(first));
      assert.notEqual(ada.refused, 'world-unplaced');
      assert.match(ada.say, /not running now/);
      assert.match(ada.say, /asks again\. /);
      assert.match(ada.say, /`upgrade --rollback` brings that client back for every Soul in this home/);
      assert.ok(!existsSync(join(home, 'upgrade', 'refused.json')), `${a.status}: nothing kept`);
      await main([], { env, cwd: home });
      assert.equal(requests, 2, `${a.status}: asked again at once`);
    }
  } finally { pairAnswer = null; }
});

test('A1: a home whose config names no client still keeps the one it replaces, for a rollback', async () => {
  const { home } = oldHome('no-config-client', null);
  const up = await upgradeBundle({ home, version: NEW });
  assert.equal(up.kept, '2.36.1', JSON.stringify(up));
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden-2.36.1.mjs')), OLD);
  assert.equal(readConfig(home).previousClient, '2.36.1');
});

test('#6045: while an earlier upgrade waits on its owner, another upgrade asks for no new link', async () => {
  const { home } = oldHome('pending'), env = { PATH: process.env.PATH, SOULS_HOME: home };
  const record = join(home, 'upgrade', 'finishing.json'), stop = () => { try { process.kill(JSON.parse(readFileSync(record, 'utf8')).pid); } catch { /* gone */ } };
  pairAnswer = { status: 200, body: JSON.stringify({ code: 'ABCD-EFGH', link: `${site}/pair?code=ABCD-EFGH`, interval: 1 }) };
  requests = 0;
  try {
    const first = await main([], { env, cwd: home });
    assert.deepEqual(first.asks?.map((a) => a.code), ['ABCD-EFGH'], JSON.stringify(first));
    const again = await main([], { env, cwd: home });
    assert.deepEqual(again.asks.map((a) => a.code), ['ABCD-EFGH'], JSON.stringify(again));
    assert.match(again.then, /no new link is asked for/);
    assert.equal(requests, 1, 'one pair request while the first waits');
    // Once the waiting half is gone, the next upgrade asks again.
    stop();
    await new Promise((ok) => setTimeout(ok, 200));
    await main([], { env, cwd: home });
    assert.equal(requests, 2);
  } finally { stop(); pairAnswer = null; }
});

test('#6045: upgrade asks a site that never answers for its client within a few seconds, not 30', async () => {
  const silent = createServer(() => { /* never answers */ });
  await new Promise((ok) => silent.listen(0, '127.0.0.1', ok));
  const home = join(scratch, 'silent', '.souls');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ version: 1, client: '1.0.0', clientSite: `http://127.0.0.1:${silent.address().port}/w/eden` }));
  const t0 = Date.now();
  try {
    await assert.rejects(upgradeBundle({ home, version: '1.0.0', within: 300 }), (e) => e.code === 'upgrade.unreachable');
    assert.ok(Date.now() - t0 < 3000, `${Date.now() - t0} ms`);
  } finally { silent.closeAllConnections(); silent.close(); }
});
