// The world keeps answering the client it serves (K36b #6094; docs/design/soul-repository.md, section 6): the pinned
// `soul` release and each one the pin lists as `supported`, fetched by hash (pin.mjs; gh's sign-in or GH_TOKEN while
// soulsimulation/soul is not public), answered at every frozen address of a world, run from an empty folder,
// and not taken by a home of the released 2.36.2 client: the pin is a lower number on another line, so the home keeps
// its client. Run by the pick-up check (ci.yml `pickup`).
//   node --test v2/client/test/compat/pinned/pinned.test.mjs

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';
import { readPin, served } from '../../../pin.mjs';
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
    for (const name of ['creator.md', 'instructions.md', 'safety.md', 'replica.js', 'replica_bg.wasm']) assert.equal(answer(set, `/w/eden/${name}`)?.status, 200, name);
    // #8156: a world's llms.txt is the launcher's page about the world, no longer a client file the set answers
    assert.equal(answer(set, '/w/eden/llms.txt'), null);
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

test(`a home of the released 2.36.2 client is not moved to the pinned ${pin.version}, a lower number on another line`, async (t) => {
  const w = await frozenWorld({ client: readFileSync(join(dir, `served-${pin.version}`, 'eden.mjs')) }); t.after(() => w.close());
  const old = gunzipSync(readFileSync(fileURLToPath(new URL('../released/2.36.2/eden.mjs.gz', import.meta.url))));
  const { d, env } = await homeOn('home-2.36.2', old, w);
  const up = await run(d, 'eden.mjs', ['upgrade', 'eden'], env);
  assert.equal(up.code, 0, up.err + up.out);
  assert.deepEqual([up.d?.upgraded, up.d?.version, up.d?.served], [false, '2.36.2', pin.version], up.out);
  assert.equal(sha(readFileSync(join(d, 'eden.mjs'))), sha(old), 'the home keeps its client');
});
