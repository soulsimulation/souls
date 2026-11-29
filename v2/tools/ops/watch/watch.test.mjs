// The watcher (Engine v2 O15, #2808): node --test v2/tools/ops/watch/watch.test.mjs
// Real look servers on temporary worlds roots, real requests, the waits between looks skipped.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { readWorlds } from '../health/read.mjs';
import { look, serve } from './look.mjs';
import { run, sink } from './watch.mjs';

const W = (n) => `00aa${n}-01-0`;

/** A worlds root with fake worlds: `set(world, {state, ticks, written, ageMs, oldestUs})` writes its files as O1 and O4 would. */
function machine() {
  const root = mkdtempSync(join(tmpdir(), 'o15-'));
  for (const d of ['health', 'worlds', 'cache', 'directory/alarms', 'cgroup']) mkdirSync(join(root, d), { recursive: true });
  const worlds = {};
  const write = (w) => {
    const s = worlds[w];
    writeFileSync(join(root, 'health', `${w}.json`), JSON.stringify({ state: s.state, count: s.starts ?? 1, failures: 0, last_exit: s.lastExit ?? null }));
    if (s.health === false) return;
    mkdirSync(join(root, 'worlds', w), { recursive: true });
    writeFileSync(join(root, 'worlds', w, 'health.json'), JSON.stringify({
      at_unix_ms: Date.now() - (s.ageMs ?? 0), written: s.written, budget_us: 50_000, ticks: { count: s.ticks },
      queues: { arrivals: { items: s.oldestUs ? 1 : 0, oldest_us: s.oldestUs ?? 0 } },
    }));
  };
  return {
    root,
    alarms: join(root, 'directory', 'alarms', 'local'),
    cgroup: join(root, 'cgroup'),
    routes: join(root, 'routes.json'),
    /** The slice's files as the kernel writes them (M10). */
    slice({ anon, max = 'max', kills = 0 }) {
      writeFileSync(join(root, 'cgroup', 'memory.stat'), `anon ${Math.round(anon)}\nfile 4096\n`);
      writeFileSync(join(root, 'cgroup', 'memory.max'), `${max}\n`);
      writeFileSync(join(root, 'cgroup', 'memory.events'), `low 0\nhigh 0\nmax 9\noom 3\noom_kill ${kills}\noom_group_kill 0\n`);
    },
    /** One world's own cgroup kill counter. */
    worldKills(w, n) {
      mkdirSync(join(root, 'cgroup', `worldd@${w}.service`), { recursive: true });
      writeFileSync(join(root, 'cgroup', `worldd@${w}.service`, 'memory.events'), `oom 0\noom_kill ${n}\n`);
    },
    /** A line of the supervisor's restart record, as O1 writes it. */
    log(w, line) { writeFileSync(join(root, 'health', `${w}.log`), `${line}\n`, { flag: 'a' }); },
    set(w, s) { worlds[w] = { written: 1, ticks: 1, ...worlds[w], ...s }; write(w); },
    /** One health write, as O4's thread does every 2 s; a ticking world counts 40 ticks meanwhile. */
    beat() {
      for (const [w, s] of Object.entries(worlds)) {
        if (s.health === false || s.frozen) continue;
        s.written += 1;
        if (!s.stalled) s.ticks += 40;
        write(w);
      }
    },
    sleep(w) { writeFileSync(this.alarms, `${w} 1900000000000000\n`); },
  };
}

async function instance(name, m) {
  const server = serve({ root: m.root, alarms: m.alarms, cgroup: m.cgroup, routes: m.routes, token: 'look-token', pause: async () => m.beat() });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  const port = server.address().port;
  return { server, port, inst: { name, url: `http://127.0.0.1:${port}/ops/watch`, token_env: 'LOOK_TOKEN' } };
}

const env = { LOOK_TOKEN: 'look-token' };

test('a look: down, stalled, lag, restart-loop; asleep and stopped are healthy; the last look reaches the page (A4)', async () => {
  const m = machine();
  m.set(W(1), { state: 'running' });
  m.set(W(2), { state: 'running', frozen: true, ageMs: 30_000 });          // killed and held down: no health written
  m.set(W(3), { state: 'running', stalled: true });                       // its clock stuck, its health thread alive
  m.set(W(4), { state: 'running', oldestUs: 9_000_000 });                  // an act waiting 9 s
  m.set(W(5), { state: 'restart-loop', starts: 5, lastExit: 'oom-kill', health: false });
  m.set(W(6), { state: 'stopped', frozen: true, ageMs: 600_000 });         // a planned stop
  m.set(W(7), { state: 'running', frozen: true, ageMs: 600_000 });         // gone to sleep: the directory says so
  m.sleep(W(7));
  const t = Date.now();
  const r = await look(m.root, { alarms: m.alarms, now: () => t, pause: async () => m.beat() });
  const trouble = Object.fromEntries(r.worlds.map((w) => [w.world, w.trouble]));
  assert.deepEqual(trouble, { [W(1)]: null, [W(2)]: 'down', [W(3)]: 'stalled', [W(4)]: 'lag', [W(5)]: 'restart-loop', [W(6)]: null, [W(7)]: null });
  assert.equal(r.worlds.find((w) => w.world === W(7)).state, 'asleep');
  assert.ok(readWorlds(m.root, t).every((row) => row.watcher === t), 'every row shows the last look');
});

test('no look wakes a world: no request is made and a sleeping world\'s files are left as they are (A3)', async () => {
  const m = machine();
  m.set(W(1), { state: 'stopped', frozen: true, ageMs: 600_000 });
  m.sleep(W(1));
  const dir = join(m.root, 'worlds', W(1));
  const before = readdirSync(dir).map((f) => [f, statSync(join(dir, f)).mtimeMs, readFileSync(join(dir, f), 'utf8')]);
  const realFetch = globalThis.fetch;
  globalThis.fetch = () => { throw new Error('a look made a request'); };
  try {
    for (let i = 0; i < 3; i++) await look(m.root, { alarms: m.alarms, pause: async () => {} });
  } finally { globalThis.fetch = realFetch; }
  assert.deepEqual(readdirSync(dir).map((f) => [f, statSync(join(dir, f)).mtimeMs, readFileSync(join(dir, f), 'utf8')]), before);
  assert.equal(JSON.parse(readFileSync(join(m.root, 'health', `${W(1)}.json`), 'utf8')).state, 'stopped');
});

test('one message when a world is killed, its clock stalls or a machine is gone, one on recovery, none while down (A1)', async () => {
  const a = machine(), b = machine();
  a.set(W(1), { state: 'running' }); a.set(W(2), { state: 'running' }); b.set(W(3), { state: 'running' });
  const A = await instance('a', a), B = await instance('b', b);
  const sent = [], send = async (text) => (sent.push(text), true);
  const io = { sleep: async () => {}, env };
  let state = await run([A.inst, B.inst], {}, send, io);
  assert.deepEqual(sent, []);
  a.set(W(1), { frozen: true, ageMs: 30_000 });                 // killed and held down
  a.set(W(2), { stalled: true });                               // stalled clock
  B.server.close(); B.server.closeAllConnections();             // the whole instance unreachable
  state = await run([A.inst, B.inst], state, send, io);
  assert.equal(sent.length, 1);
  assert.match(sent[0], /world 00aa1-01-0 on a: down: no health written for 3\d s/);   // 30 s and the looks' own time
  assert.match(sent[0], /world 00aa2-01-0 on a: stalled/);
  assert.match(sent[0], /instance b: unreachable/);
  state = await run([A.inst, B.inst], state, send, io);
  assert.equal(sent.length, 1, 'nothing while it stays down');
  a.set(W(1), { frozen: false, ageMs: 0 }); a.set(W(2), { stalled: false });
  const B2 = serve({ root: b.root, alarms: b.alarms, cgroup: b.cgroup, routes: b.routes, token: 'look-token', pause: async () => b.beat() });
  await new Promise((r) => B2.listen(B.port, '127.0.0.1', r));
  state = await run([A.inst, B.inst], state, send, io);
  assert.equal(sent.length, 2);
  assert.match(sent[1], /^Souls recovered:/);
  for (const c of ['world 00aa1-01-0 on a', 'world 00aa2-01-0 on a', 'instance b']) assert.ok(sent[1].includes(`- ${c} (down since`), c);
  assert.deepEqual(state.checks, {});
  A.server.close(); B2.close();
});

test('a deploy\'s restart, a planned stop and a sleeping world send nothing (A2)', async () => {
  const a = machine();
  a.set(W(1), { state: 'running' }); a.set(W(2), { state: 'running' }); a.set(W(3), { state: 'running' });
  const A = await instance('a', a);
  const sent = [], send = async (text) => (sent.push(text), true);
  let state = await run([A.inst], {}, send, { sleep: async () => {}, env });
  // A deploy restarts the world: its old health file is stale and the supervisor says restarting for the first look,
  // then the new process writes with its count from zero.
  a.set(W(1), { state: 'restarting', frozen: true, ageMs: 15_000 });
  let gap = 0;
  const restartAfterFirstLook = async () => { if (gap++ === 0) a.set(W(1), { state: 'running', frozen: false, ageMs: 0, ticks: 0, written: 1 }); };
  a.set(W(2), { state: 'stopped', frozen: true, ageMs: 120_000 });                  // a planned stop
  a.set(W(3), { state: 'stopped', frozen: true, ageMs: 120_000 }); a.sleep(W(3));   // gone to sleep
  state = await run([A.inst], state, send, { sleep: restartAfterFirstLook, env });
  assert.deepEqual(state.last.seen[`world ${W(1)} on a`].map((v) => v && v.split(':')[0]), ['down', null, null]);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.deepEqual(sent, []);
  assert.deepEqual(state.checks, {});
  A.server.close();
});

test('a message that is not delivered is sent again next run', async () => {
  const a = machine();
  a.set(W(1), { state: 'running', frozen: true, ageMs: 30_000 });
  const A = await instance('a', a);
  const tries = [];
  let state = await run([A.inst], {}, async (t) => (tries.push(t), false), { sleep: async () => {}, env });
  assert.deepEqual(state.checks, {});
  state = await run([A.inst], state, async (t) => (tries.push(t), true), { sleep: async () => {}, env });
  const age = (t) => t.replace(/for \d+ s/, 'for N s');   // the second run sees the world down a little longer
  assert.equal(tries.length, 2); assert.equal(age(tries[0]), age(tries[1]));
  assert.ok(state.checks[`world ${W(1)} on a`]);
  A.server.close();
});

test('a look without the watcher\'s token is refused', async () => {
  const A = await instance('a', machine());
  assert.equal((await fetch(A.inst.url)).status, 401);
  A.server.close();
});

const GiB = 2 ** 30;

test('M10.1 a look reports the slice\'s anonymous memory against its cap and every kill counter, from files only', async () => {
  const m = machine();
  m.set(W(1), { state: 'running' }); m.set(W(2), { state: 'running' });
  m.slice({ anon: 20 * GiB, max: 24 * GiB, kills: 1403 });
  m.worldKills(W(1), 0); m.worldKills(W(2), 2);
  const t = Date.now();
  m.log(W(1), `${t - 20 * 60_000} start`);                         // outside the 15 minutes
  m.log(W(1), `${t - 10 * 60_000} start`); m.log(W(1), `${t - 9 * 60_000} exit oom-kill (killed KILL)`);
  m.log(W(1), `${t - 9 * 60_000} start`); m.log(W(1), `${t - 8 * 60_000} ready`);
  writeFileSync(m.routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: `/s/w/${W(1)}/views/x/` } } }));
  const before = readdirSync(m.cgroup, { recursive: true }).map((f) => [f, statSync(join(m.cgroup, f)).mtimeMs]);
  const r = await look(m.root, { alarms: m.alarms, cgroup: m.cgroup, routes: m.routes, now: () => t, pause: async () => m.beat() });
  assert.deepEqual(r.memory, { anon_bytes: 20 * GiB, cap_bytes: 24 * GiB, oom_kill: 1403 });
  const [a, b] = r.worlds;
  assert.deepEqual([a.name, a.oom_kill, a.starts_15m, a.last_oom_ms], ['eden', 0, 2, t - 9 * 60_000]);
  assert.deepEqual([b.name, b.oom_kill, b.starts_15m, b.last_oom_ms], [null, 2, 0, null]);
  assert.deepEqual(readdirSync(m.cgroup, { recursive: true }).map((f) => [f, statSync(join(m.cgroup, f)).mtimeMs]), before, 'nothing written under the cgroup');
  m.slice({ anon: 1, max: 'max' });
  assert.equal((await look(m.root, { alarms: m.alarms, cgroup: m.cgroup, routes: m.routes, mark: false, pause: async () => {} })).memory.cap_bytes, null, 'no cap: nothing to judge');
});

test('M10.2 memory: one message at 85 % of the cap on all three looks, none below or on fewer looks, one recovery', async () => {
  const m = machine();
  m.set(W(1), { state: 'running' });
  m.slice({ anon: 0.84 * 24 * GiB, max: 24 * GiB });
  const A = await instance('a', m);
  const sent = [], send = async (text) => (sent.push(text), true);
  let state = await run([A.inst], {}, send, { sleep: async () => {}, env });
  assert.deepEqual(sent, [], '84 %: nothing');
  let k = 0;
  state = await run([A.inst], state, send, { sleep: async () => { if (k++ === 0) m.slice({ anon: 0.9 * 24 * GiB, max: 24 * GiB }); }, env });
  assert.deepEqual(sent, [], 'over on two looks of three: nothing');
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 1);
  assert.match(sent[0], /^Souls alert: a world or machine is in trouble\n- memory on a: memory: 90 % of the cap \(21\.6 of 24\.0 GB\), alert at 85 %/);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 1, 'nothing while it stays over');
  m.slice({ anon: 12 * GiB, max: 24 * GiB });
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 2);
  assert.match(sent[1], /^Souls recovered:\n- memory on a \(down since/);
  assert.equal((await run([A.inst], {}, async () => true, { sleep: async () => {}, env, memoryPct: 40 })).checks['memory on a'].reason.split(':')[0], 'memory', 'the threshold is the watcher\'s, lowered for a drill');
  A.server.close();
});

test('M10.2 killed: said once, with the world\'s name, when a kill counter rose or a new oom exit is recorded', async () => {
  const m = machine();
  m.set(W(1), { state: 'running' }); m.set(W(2), { state: 'running' });
  m.slice({ anon: GiB, max: 24 * GiB, kills: 1390 });
  m.log(W(1), `${Date.now() - 3_600_000} exit oom-kill (killed KILL)`);   // an old kill: the first run only learns it
  writeFileSync(m.routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: `/s/w/${W(1)}/views/x/` } } }));
  const A = await instance('a', m);
  const sent = [], send = async (text) => (sent.push(text), true);
  let state = await run([A.inst], {}, send, { sleep: async () => {}, env });
  assert.deepEqual(sent, [], 'the first run learns the counters');
  m.slice({ anon: GiB, max: 24 * GiB, kills: 1391 });
  m.log(W(1), `${Date.now()} exit oom-kill (killed KILL)`); m.log(W(1), `${Date.now()} start`);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 1);
  assert.match(sent[0], /^Souls alert: the kernel ended a world for memory\n- killed: eden \(world 00aa1-01-0\) on a, ended by the kernel for memory at \d\d:\d\d UTC\n- killed: 1 kill on a since the last run \(slice counter 1390 -> 1391\)$/);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 1, 'said once');
  m.worldKills(W(2), 1); m.slice({ anon: GiB, max: 24 * GiB, kills: 1392 });         // a world's own counter, not yet restarted
  state = await run([A.inst], state, async () => false, { sleep: async () => {}, env });
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 2, 'not delivered: sent again on the next run');
  assert.match(sent[1], /- killed: world 00aa2-01-0 on a, ended by the kernel for memory\n- killed: 1 kill on a since the last run \(slice counter 1391 -> 1392\)$/);
  A.server.close();
});

test('M10.2 restarting: one message when a world started three times in 15 minutes, one when it settles', async () => {
  const m = machine();
  m.set(W(1), { state: 'running' });
  const A = await instance('a', m);
  const sent = [], send = async (text) => (sent.push(text), true);
  const t = Date.now();
  m.log(W(1), `${t - 6 * 60_000} start`); m.log(W(1), `${t - 3 * 60_000} start`);
  let state = await run([A.inst], {}, send, { sleep: async () => {}, env });
  assert.deepEqual(sent, [], 'two starts: nothing (the supervisor\'s restart-loop needs five in five minutes)');
  m.log(W(1), `${t} start`);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 1);
  assert.match(sent[0], /- restarts of world 00aa1-01-0 on a: restarting: world 00aa1-01-0 started 3 times in 15 min/);
  writeFileSync(join(m.root, 'health', `${W(1)}.log`), `${t - 16 * 60_000} start\n`);
  state = await run([A.inst], state, send, { sleep: async () => {}, env });
  assert.equal(sent.length, 2);
  assert.match(sent[1], /^Souls recovered:\n- restarts of world 00aa1-01-0 on a \(down since/);
  A.server.close();
});

test('the Discord webhook sink posts to the URL in its file and never says it; the dry sink only prints', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'o15-sink-')), file = join(dir, 'souls.url');
  const url = 'https://discord.com/api/webhooks/123/not-a-real-token';
  writeFileSync(file, `${url}\n`);
  const calls = [], errors = [], realError = console.error;
  console.error = (...a) => errors.push(a.join(' '));
  try {
    const ok = sink('discord-webhook', { env: { DISCORD_WEBHOOK_FILE: file }, fetchImpl: async (to, init) => (calls.push([to, JSON.parse(init.body)]), { ok: true }) });
    assert.equal(await ok('Souls alert: test'), true);
    assert.deepEqual(calls, [[url, { username: 'Souls watcher', content: 'Souls alert: test', allowed_mentions: { parse: [] } }]]);
    const refused = sink('discord-webhook', { env: { DISCORD_WEBHOOK_FILE: file }, fetchImpl: async () => ({ ok: false, status: 404 }) });
    assert.equal(await refused('x'), false);
    assert.equal(await sink('discord-webhook', { env: {} })('x'), false, 'no webhook: not delivered');
    assert.ok(errors.length === 2 && errors.every((e) => !e.includes('not-a-real-token')), 'the URL is never printed');
  } finally { console.error = realError; }
  const printed = [];
  assert.equal(await sink('dry', { log: (t) => printed.push(t) })('Souls alert: test'), true);
  assert.deepEqual(printed, ['dry run, would send:\nSouls alert: test']);
});
