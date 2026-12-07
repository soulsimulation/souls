#!/usr/bin/env node
// What a world made from a template (a fork) does with a kind the library gains after it was made (#6522): one local
// trial, printed command by command. Fake minds, its own folder under .local/, never a production world.
//
// The world is forked from the `empty` template published on a library without `eden:part`; the "release" is the
// repository's library (with `eden:part`) plus one new thing kind, `eden:trial_railing` (a copy of `eden:railing`).
// From the creator's seat: place and label with the new kinds; define each under the library's name and under the
// creator's own; place and label again. Then the release's move by hand: `entries plan`, and the new entries put in
// the fork's `entries/` before a start.
//
//   WORLDD=<worldd> GATEWAYD=<gatewayd> TEMPLATES=<templates> SOULS_REPLICA_PKG=<pkg> node tools/fork-kinds/trial.mjs
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { appendFileSync, chmodSync, cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { request } from '../../v2/client/src/daemon/client.mjs';
import { runtimeOf } from '../../v2/client/src/home/home.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const need = (n) => process.env[n] ?? (() => { throw new Error(`${n} is not set (see the head of this file)`); })();
const [WORLDD, GATEWAYD, TEMPLATES, PKG] = ['WORLDD', 'GATEWAYD', 'TEMPLATES', 'SOULS_REPLICA_PKG'].map(need);
const GOD = join(repo, 'v2/client/src/creator/souls-god.mjs');
const dir = join(repo, '.local', `fork-kinds-${process.pid}`);
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });
const short = (s) => String(s).split(dir).join('<trial>').split(repo).join('<repo>');
const say = (cmd, answer) => console.log(`$ ${short(cmd)}\n  ${short(answer).trim().split('\n').join('\n  ')}\n`);

/** A program run to its end: its exit code and the last lines it said. */
function sh(label, path, args) {
  const r = spawnSync(path, args, { encoding: 'utf8', env: { PATH: process.env.PATH, BRAIN_MODE: 'fake' } });
  const out = `${r.stdout}${r.stderr}`.trim().split('\n').slice(-4).join('\n');
  say(`${label} ${args.join(' ')}`, `exit ${r.status}: ${out.slice(-1200)}`);
  return r;
}
/** A server started: resolves when it says `ready`, or with what it said when it ends first. */
function start(label, path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], env: { PATH: process.env.PATH, BRAIN_MODE: 'fake' } });
  return new Promise((ok) => {
    let out = '';
    const take = (d) => { out += d; const m = ready.exec(out); if (m) ok({ p, m, up: true }); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    p.on('exit', (code) => ok({ p, up: false, code, out }));
  }).then((s) => { say(`${label} ${args.join(' ')}`, s.up ? `started: ${s.m[0].trim()}` : `exit ${s.code}: ${s.out.trim().split('\n').slice(-3).join('\n')}`); return s; });
}
const stop = (s) => new Promise((ok) => { if (!s?.up || s.p.exitCode !== null || s.p.signalCode !== null) return ok(); s.p.on('exit', ok); s.p.kill('SIGTERM'); });
let home;
function god(args) {
  const r = spawnSync(process.execPath, [GOD, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8' });
  const last = r.stdout.trim().split('\n').at(-1) ?? '';
  let v = {};
  try { v = JSON.parse(last); } catch { /* said as it is */ }
  const brief = v.ok === false ? JSON.stringify({ ok: false, code: v.code, detail: String(v.detail ?? '').slice(0, 220) }) : last.slice(0, 420);
  say(`souls-god ${args.join(' ')}`, brief || r.stderr.slice(-400));
  return v;
}

// The library as it was when the world was made, and as the release has it.
const [was, now] = [join(dir, 'kinds-before'), join(dir, 'kinds-release')];
cpSync(join(repo, 'content/kinds'), was, { recursive: true });
rmSync(join(was, 'places/part.json'));
cpSync(join(repo, 'content/kinds'), now, { recursive: true });
const part = readFileSync(join(repo, 'content/kinds/places/part.json'), 'utf8');
const railing = readFileSync(join(repo, 'content/kinds/street/railing.json'), 'utf8').replace('"eden:railing"', '"eden:trial_railing"');
writeFileSync(join(now, 'street/trial_railing.json'), railing);
const records = join(dir, 'records');
mkdirSync(records);
for (const [name, text] of [['part.eden.json', part], ['part.mine.json', part.replace('"eden:part"', '"mine:part"')],
  ['railing.eden.json', railing], ['railing.mine.json', railing.replace('"eden:trial_railing"', '"mine:trial_railing"')]]) writeFileSync(join(records, name), text);

// New world, as the placement makes one: the template seeded and published on the earlier library, then forked.
const tpl = join(repo, 'worlds/templates/empty'), world = join(dir, 'world'), through = randomBytes(16).toString('hex');
let procs = [], daemon;
try {
  if (sh('worldd', WORLDD, ['seed', '--facts', join(tpl, 'facts.json'), '--souls', '0', '--at', '0,0', '--dir', join(dir, 'support'), '--entries', was]).status !== 0) throw new Error('seed');
  if (sh('publish-template', TEMPLATES, [join(tpl, 'facts.json'), join(dir, 'out'), '--name', 'empty', '--support', join(dir, 'support')]).status !== 0) throw new Error('publish');
  if (sh('worldd', WORLDD, ['fork', '--from', join(dir, 'out/empty/ckpt'), '--template', join(dir, 'out/empty'), '--to', world, '--through', `${through}:1`]).status !== 0) throw new Error('fork');
  const creator = `${through}-1`, token = `creator-${creator}.${randomBytes(32).toString('hex')}`;
  appendFileSync(join(world, 'tokens'), `creator-${creator} ${createHash('sha256').update(token).digest('hex')}\n`);

  const up = async (folder) => {
    const w = await start('worldd', WORLDD, ['serve', '--dir', folder], /listening /);
    procs.push(w);
    return w;
  };
  console.log('== 1. the world as it was made, served by the same build\n');
  if (!(await up(world)).up) throw new Error('the fork did not start');
  const gw = await start('gatewayd', GATEWAYD, ['--listen', '127.0.0.1:0', '--world', join(world, 'gateway.sock'), '--tokens', join(world, 'tokens'), '--build', `1220${'ab'.repeat(32)}`, '--entries', join(world, 'entries')], /listening (\S+)\n/);
  procs.push(gw);
  if (!gw.up) throw new Error('no gateway');
  home = join(dir, 'god', '.souls');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://${gw.m[1]}/v2/ws` } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [`c_${creator}`]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
  daemon = runtimeOf(home, `c_${creator}`);
  god(['status']);
  for (const until = Date.now() + 30_000; !(await request(daemon.socket, { op: 'status' }).catch(() => ({}))).connected;) {
    if (Date.now() > until) throw new Error('the creator did not connect');
    await new Promise((r) => setTimeout(r, 100));
  }
  const ground = (god(['describe']).nodes ?? []).find((n) => /:ground$/.test(n.kind));
  if (!ground) throw new Error('no ground');

  console.log('== 2. the release\'s new kinds, from the creator\'s seat\n');
  god(['place', 'eden:trial_railing', '--in', ground.id, '--at', '3000,0,3000']);
  god(['label', 'Notice board', '--at', '5,0,5', '--in', ground.id]);

  console.log('== 3. define each under the library\'s name, then under the creator\'s own\n');
  god(['define', join(records, 'railing.eden.json')]);
  god(['define', join(records, 'part.eden.json')]);
  god(['define', join(records, 'railing.mine.json')]);
  god(['define', join(records, 'part.mine.json')]);
  god(['place', 'eden:trial_railing', '--in', ground.id, '--at', '3000,0,3000']);
  god(['place', 'mine:trial_railing', '--in', ground.id, '--at', '3000,0,3000']);
  god(['place', 'trial_railing', '--in', ground.id, '--at', '6000,0,3000']);
  god(['label', 'Notice board', '--at', '5,0,5', '--in', ground.id]);

  await request(daemon.socket, { op: 'stop' }).catch(() => {});
  daemon = null;
  for (const s of procs.reverse()) await stop(s);
  procs = [];

  console.log('== 4. the release\'s move on this world\n');
  sh('worldd', WORLDD, ['entries', 'plan', '--dir', world, '--kinds', now]);
  const again = await up(world);
  await stop(again);

  console.log('== 5. (a) by hand: the release\'s new entries in the fork\'s entries/, then a start\n');
  const byHand = join(dir, 'world-a');
  cpSync(world, byHand, { recursive: true });
  for (const f of ['gateway.sock']) rmSync(join(byHand, f), { force: true });
  writeFileSync(join(byHand, 'entries/eden.part.json'), part);
  await stop(await up(byHand));
  const two = join(dir, 'world-b');
  cpSync(world, two, { recursive: true });
  rmSync(join(two, 'gateway.sock'), { force: true });
  writeFileSync(join(two, 'entries/eden.trial_railing.json'), railing);
  await stop(await up(two));
} finally {
  if (daemon) await request(daemon.socket, { op: 'stop' }).catch(() => {});
  for (const s of procs) await stop(s);
  if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true });
}
