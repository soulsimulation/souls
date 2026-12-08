// The Eden showcase plans apply in full to current Eden (#7058): Eden exported from its template with Eden's map, as
// the showcase and the activity playtests export it (`tools/playtest/eden-showcase/showcase.mjs`), seeded with every
// entry in content/kinds and a creator (`worldd seed --creator`), served by `worldd serve` behind the real gateway; the
// creator's daemon applies each plan, `worlds/patches/eden-2026-showcase-<area>-<yyyymmdd>/batch.json`, in folder
// order, with `souls-god.mjs apply-batch`, as the showcase does. Every op must be applied (or already there): a refused
// op means Eden or the engine changed under the plan, and the plan is brought up to date, never forced (BUILDSAFE).
// Run after `cargo build --release -p gatewayd -p worldd --locked` in v2/ (a debug world checks an edit on Eden slower
// than the edit's 8 s, and the plans end `act.timed-out`), with replica's wasm-bindgen package in v2/target/wasm-load/pkg (or WORLDD, GATEWAYD and SOULS_REPLICA_PKG naming a build) and the packages the
// export reads (`pnpm install`, or v2/tools/ci.sh's showcase-plans step). EDEN_FACTS names an export to use instead.
// Fake minds; its own folder under the OS temp dir.

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { appendFileSync, chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, request } from '../../../client/src/daemon/client.mjs';
import { runtimeOf } from '../../../client/src/home/home.mjs';
import { stopThenRemove } from '../../teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const root = resolve(v2, '..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/release', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const GOD = join(v2, 'client/src/creator/souls-god.mjs');
const PATCHES = join(root, 'worlds/patches');
/** A showcase plan's folder, as showcase.mjs `plansIn` reads them. */
const PLAN = /^eden-2026-showcase-([a-z0-9-]+)-(\d{8})$/;
/** The body classes of the world's catalogue, besides the standard class every world has. */
const CLASSES = ['medium', 'large', 'giant'];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
for (const f of [join(PKG, 'replica.js'), bin('worldd'), bin('gatewayd')]) assert.ok(existsSync(f), `${f}: build it first (see the head of this file)`);

const plans = readdirSync(PATCHES).sort().filter((f) => PLAN.test(f) && existsSync(join(PATCHES, f, 'batch.json')));
const dir = mkdtempSync(join(tmpdir(), 'souls-showcase-'));
const procs = [];
let godHome, daemon;

function run(path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], env: { PATH: process.env.PATH, BRAIN_MODE: 'fake' } });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    const take = (d) => { out += d; const m = ready?.exec(out); if (m) ok({ p, m }); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    if (process.env.EDIT_PROF) p.stderr.on('data', (d) => { for (const l of `${d}`.split('\n')) if (l.includes('edit-prof')) console.log(l); });
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}): ${out.slice(-2000)}`)) : ok({ code: c, out })));
  });
}
async function waitFor(f, ms) {
  for (const until = Date.now() + ms; ;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error('timed out');
    await sleep(200);
  }
}
/** One `souls-god` command: every line it printed, as JSON. */
const god = (...args) => {
  const r = spawnSync(process.execPath, [GOD, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: godHome, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8', maxBuffer: 256_000_000 });
  return r.stdout.trim().split('\n').filter(Boolean).map((l) => JSON.parse(l));
};

before(async () => {
  let facts = process.env.EDEN_FACTS;
  if (!facts) {
    facts = join(dir, 'eden.facts.json');
    const x = spawnSync(process.execPath, [join(v2, 'tools/import-eden/export/export.ts'), '--template', join(root, 'worlds/templates/eden-2026.json'),
      '--map', join(root, 'content/worlds/eden/map.json'), '--out', facts], { cwd: root, encoding: 'utf8' });
    assert.equal(x.status, 0, `the Eden export: ${x.stderr.slice(-2000)}`);
  }
  const creator = `${randomBytes(16).toString('hex')}-1`, folder = join(dir, 'world');
  // A body catalogue with each class a body may be admitted in besides the standard one, as live Eden's has (#7076):
  // the world then checks each edit for every class.
  const bodies = join(dir, 'bodies.json');
  writeFileSync(bodies, JSON.stringify({ format: 'souls/bodies/1', bodies: CLASSES.map((size, i) => ({ preset: size, hash: `${i + 1}`.repeat(64), size, height: 1700, hover: 0 })) }));
  const seeded = await run(bin('worldd'), ['seed', '--facts', facts, '--dir', folder, '--souls', '0', '--at', '0,0', '--entries', join(root, 'content/kinds'), '--creator', creator, '--bodies', bodies]);
  assert.equal(seeded.code, 0, seeded.out);
  const token = `creator-${creator}.${randomBytes(32).toString('hex')}`;
  appendFileSync(join(folder, 'tokens'), `creator-${creator} ${createHash('sha256').update(token).digest('hex')}\n`);
  await run(bin('worldd'), ['serve', '--dir', folder], /listening /);
  const { m } = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', join(folder, 'gateway.sock'), '--tokens', join(folder, 'tokens'),
    '--build', `1220${'ab'.repeat(32)}`, '--entries', join(folder, 'entries'), '--creator', creator], /listening (\S+)\n/);
  godHome = join(dir, 'god', '.souls');
  mkdirSync(godHome, { recursive: true });
  writeFileSync(join(godHome, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://${m[1]}/v2/ws` } } }));
  writeFileSync(join(godHome, 'credentials.json'), JSON.stringify({ souls: { [`c_${creator}`]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(godHome, 'credentials.json'), 0o600);
  daemon = runtimeOf(godHome, `c_${creator}`);
  god('status');
  await waitFor(async () => (await request(daemon.socket, { op: 'status' })).connected, 60_000);
  // a creator's daemon just connected has no copy of the world yet: its describe is empty until it has one
  await waitFor(() => (god('describe').at(-1)?.nodes ?? []).length > 0, 120_000);
});

after(async () => {
  if (daemon) await request(daemon.socket, { op: 'stop' }).catch(() => {});
  await stopThenRemove(procs, dir);
});

test('there are showcase plans to apply', () => assert.ok(plans.length >= 10, plans.join(', ')));

test('every showcase plan applies in full to current Eden, in folder order, every op applied or already there', () => {
  const refused = [];
  for (const folder of plans) {
    const lines = god('apply-batch', join(PATCHES, folder, 'batch.json'));
    if (process.env.EDIT_PROF) for (let i = 0; i < 400; i++) { const h = JSON.parse(readFileSync(join(dir, 'world', 'health.json'), 'utf8')).edit_check; if (!h.waiting) break; spawnSync('sleep', ['0.5']); }
    const summary = lines.at(-1) ?? {};
    console.log(`${folder}: ${JSON.stringify(summary.counts ?? summary)}`);
    for (const l of lines.slice(0, -1)) if (!['applied', 'already'].includes(l.status)) refused.push(`${folder} op ${l.i} ${l.op} ${l.node ?? ''}: ${l.status} ${l.code ?? ''} ${l.detail ?? ''}`);
    if (summary.ok !== true && !lines.slice(0, -1).length) refused.push(`${folder}: ${JSON.stringify(summary)}`);
  }
  // the world's edit checker as it ended (`edit_check` in health.json): how long its longest check took, and how many
  // read the whole ground; an op whose check outlasts the edit's 8 s ends `act.timed-out`
  const health = join(dir, 'world', 'health.json');
  if (existsSync(health)) console.log(`edit_check ${JSON.stringify(JSON.parse(readFileSync(health, 'utf8')).edit_check)}`);
  assert.deepEqual(refused, []);
});
