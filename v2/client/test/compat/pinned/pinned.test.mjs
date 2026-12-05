// The world keeps answering the client it serves (K36b #6094; docs/design/soul-repository.md, section 6): the pinned
// `soul` release and each one the pin lists as `supported`, fetched by hash (pin.mjs; gh's sign-in or GH_TOKEN while
// soulsimulation/soul is not public), answered at every frozen address of a world, run from an empty folder, taken by
// a home of the client worlds serve today (0.155.0) once its world serves it, and rolled back. A home of the released
// 2.36.2 client keeps its client: 1.0.0 is a lower number on another line. Run by the pick-up check (ci.yml `pickup`).
//   node --test v2/client/test/compat/pinned/pinned.test.mjs

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';
import { readPin, served } from '../../../pin.mjs';
import { build } from '../../../served/build.mjs';
import { answer } from '../../../served/serve.mjs';
import { frozenWorld } from '../frozen-world.mjs';

const sha = (b) => createHash('sha256').update(b).digest('hex');
const scratch = fileURLToPath(new URL('../../../../../.local/compat-pinned/', import.meta.url));
mkdirSync(scratch, { recursive: true });
const dir = realpathSync(mkdtempSync(join(scratch, 'pinned-')));
after(() => rmSync(dir, { recursive: true, force: true }));
const pin = readPin();
const releases = [pin, ...pin.supported];
const sets = new Map();
before(async () => {
  for (const r of releases) sets.set(r.version, await served({ out: join(dir, `served-${r.version}`), pin: { ...pin, ...r } }));
});

const run = (cwd, file, args, env = {}) => new Promise((resolve) => {
  const c = spawn(process.execPath, [file, ...args], { cwd, env: { PATH: process.env.PATH, HOME: cwd, SOULS_PRINCIPAL: '', ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '', err = '';
  c.stdout.on('data', (x) => { out += x; }); c.stderr.on('data', (x) => { err += x; });
  c.on('exit', (code) => {
    let d = null; try { d = JSON.parse(out); } catch { try { d = JSON.parse(out.trim().split('\n').pop()); } catch { /* words */ } }
    resolve({ code, d, out, err });
  });
});

for (const r of releases) {
  test(`${r.version}: every frozen address of a world answers the release the pin names`, () => {
    const set = join(dir, `served-${r.version}`), c = sets.get(r.version);
    const client = answer(set, '/w/eden/eden.mjs');
    assert.equal(client.status, 200);
    assert.equal(sha(client.body), c.sha256);
    assert.match(client.body.toString('utf8'), new RegExp(`^const VERSION = "${r.version.replaceAll('.', '\\.')}";$`, 'm'));
    assert.equal(answer(set, '/w/eden/eden.mjs.sha256').body.toString(), `${c.sha256}  eden.mjs\n`);
    assert.match(answer(set, '/w/eden/skill.md').body.toString(), /^name: souls$/m);
    for (const name of ['creator.md', 'instructions.md', 'llms.txt', 'safety.md', 'replica.js', 'replica_bg.wasm']) assert.equal(answer(set, `/w/eden/${name}`)?.status, 200, name);
    const config = JSON.parse(answer(set, '/w/eden/v1/config').body).soulClient;
    assert.deepEqual([config.version, config.sha256, config.minVersion], [r.version, c.sha256, pin.minVersion]);
  });

  test(`${r.version}: from an empty folder, the served client runs and says its version`, async () => {
    const folder = join(dir, `empty-${r.version}`);
    mkdirSync(folder);
    writeFileSync(join(folder, 'eden.mjs'), readFileSync(join(dir, `served-${r.version}`, 'eden.mjs')));
    const v = await run(folder, 'eden.mjs', ['version'], { SOULS_HOME: join(folder, '.souls') });
    assert.equal(v.code, 0, v.err);
    assert.equal(v.d?.version, r.version, v.out);
  });
}

/** A home of `old` (a client's bytes, the one in the folder) whose one world is `w`. */
async function homeOn(name, old, w) {
  const d = join(dir, name), home = join(d, '.souls'), env = { SOULS_HOME: home };
  mkdirSync(d);
  writeFileSync(join(d, 'eden.mjs'), old);
  const init = await run(d, 'eden.mjs', ['init'], env);
  assert.equal(init.code, 0, init.err + init.out);
  const config = JSON.parse(readFileSync(join(home, 'config.json'), 'utf8'));
  delete config.awaitingFirstWorld;
  Object.assign(config, { currentWorld: 'eden', trustedOrigins: [w.origin], worlds: { ...config.worlds, eden: { ...config.worlds?.eden, url: w.url, name: 'Eden' } } });
  writeFileSync(join(home, 'config.json'), JSON.stringify(config, null, 2));
  return { d, env };
}

test(`a home of the client the worlds serve today (0.155.0, built from this tree) upgrades to the pinned ${pin.version} once the world serves it, and rolls back`, async (t) => {
  const pinned = join(dir, `served-${pin.version}`), today = join(dir, 'today');
  build({ out: today, version: '0.155.0', pkg: pinned });
  let current = today;   // the machine's one served folder; the pick-up replaces it
  const server = createServer((req, res) => {
    const a = answer(current, req.url.split('?')[0]);
    if (!a) { res.writeHead(404); return res.end(); }
    res.writeHead(a.status, { 'content-type': a.type }); res.end(a.body);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  t.after(() => { server.closeAllConnections(); server.close(); });
  const site = `http://127.0.0.1:${server.address().port}/w/eden`;
  // the home as pair leaves it on today's client (K43's switch.test.mjs)
  const folder = join(dir, 'home-0.155.0'), h = join(folder, '.souls'), old = readFileSync(join(today, 'eden.mjs'));
  mkdirSync(join(h, 'bin'), { recursive: true });
  writeFileSync(join(h, 'config.json'), JSON.stringify({ worlds: { eden: { url: site, name: 'Eden' } }, souls: {}, client: '0.155.0', clientSite: site }));
  writeFileSync(join(h, 'bin', 'eden.mjs'), old);
  writeFileSync(join(h, 'bin', 'skill.md'), readFileSync(join(today, 'skill.md')));
  writeFileSync(join(folder, 'eden.mjs'), old);
  const env = { SOULS_HOME: h };
  const same = await run(folder, 'eden.mjs', ['upgrade'], env);
  assert.deepEqual([same.d?.current, same.d?.served], [true, '0.155.0'], `nothing newer while the world serves today's: ${same.out}${same.err}`);

  current = pinned;
  const up = await run(folder, 'eden.mjs', ['upgrade'], env);
  assert.deepEqual([up.d?.ok, up.d?.upgraded], [true, { from: '0.155.0', to: pin.version }], up.out + up.err);
  assert.equal(sha(readFileSync(join(h, 'bin', 'eden.mjs'))), sets.get(pin.version).sha256, 'the home runs the pinned release');
  const v = await run(folder, 'eden.mjs', ['version'], env);
  assert.equal(v.d?.version, pin.version, v.out + v.err);
  const back = await run(folder, 'eden.mjs', ['upgrade', '--rollback'], env);
  assert.equal(back.d?.ok, true, back.out + back.err);
  assert.equal(sha(readFileSync(join(h, 'bin', 'eden.mjs'))), sha(old), 'the rollback brings the earlier client back');
});

test(`a home of the released 2.36.2 client is not moved to the pinned ${pin.version}, a lower number on another line`, async (t) => {
  const w = await frozenWorld({ client: readFileSync(join(dir, `served-${pin.version}`, 'eden.mjs')) }); t.after(() => w.close());
  const old = gunzipSync(readFileSync(fileURLToPath(new URL('../released/2.36.2/eden.mjs.gz', import.meta.url))));
  const { d, env } = await homeOn('home-2.36.2', old, w);
  const up = await run(d, 'eden.mjs', ['upgrade', 'eden'], env);
  assert.equal(up.code, 0, up.err + up.out);
  assert.deepEqual([up.d?.upgraded, up.d?.version, up.d?.served], [false, '2.36.2', pin.version], up.out);
  assert.equal(sha(readFileSync(join(d, 'eden.mjs'))), sha(old), 'the home keeps its client');
});
