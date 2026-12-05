// K28 (#6079), on a real local world with no mind: a five-step plan with a wake point runs across a restart of the
// Soul's client with no model turn between its steps, each act sent once; a plan step and a wake rule whose condition is
// a catalog filter each fire when the filter's answer changes (the world's creator places a lamp); the hand-backs come
// through the wake queue, charged to the one budget, and `automation` shows the plan. The world is `worldd
// gateway-link --creator` (G1b) behind the real gateway (`gatewayd`, I1). Run from v2/ after
// `cargo build -p gatewayd -p worldd --locked`, with replica's wasm-bindgen package in target/wasm-load/pkg (or WORLDD,
// GATEWAYD and SOULS_REPLICA_PKG naming a build).

import { strict as assert } from 'node:assert';
import { execFile, spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../../..');
const GATEWAYD = process.env.GATEWAYD ?? join(v2, 'target/debug/gatewayd');
const WORLDD = process.env.WORLDD ?? join(v2, 'target/debug/worldd');
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const GOD = join(here, '../creator/souls-god.mjs');
const SOULS = join(here, '../cli/souls.mjs');
// The creator's kinds text the `--creator` world pins (as creator.test.mjs has it).
const KINDS = `{1: "souls:place", 2: "place", 11: ["souls:room"]}
{1: "souls:room", 2: "place", 11: ["body", "thing"]}
{1: "souls:body", 2: "family", 6: {1: ["thing"], 2: ["thing"]}}
{1: "souls:item", 2: "thing"}
{1: "r2:lamp", 2: "thing"}
`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const dir = mkdtempSync(join(tmpdir(), 'souls-k28-'));
const creatorScope = randomBytes(16).toString('hex');
const godHome = join(dir, 'god', '.souls'), godToken = `creator-${creatorScope}-1.${randomBytes(32).toString('hex')}`;
// The Soul: the world's first body, beside its own lamp (the toggles world mints from scope 2b: place, room, body, lamp).
const SCOPE = '2b'.repeat(16), LAMP = `${SCOPE}-3`, ROOM = `${SCOPE}-1`, SOUL = 's_k28';
const home = join(dir, 'soul', '.souls'), soulToken = `soul-${SCOPE}-2.${randomBytes(32).toString('hex')}`;
const procs = [];
let rt;

const cmd = (path, h, args) => new Promise((ok) => {
  execFile(process.execPath, [path, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: h, SOULS_REPLICA_PKG: PKG } }, (_, stdout) => ok(JSON.parse(stdout.trim().split('\n').at(-1))));
});
const god = (...args) => cmd(GOD, godHome, args);
const soul = (...args) => cmd(SOULS, home, args);
const ask = (req, ms = 10_000) => request(rt.socket, req, ms);

async function waitFor(f, ms = 30_000, what = 'a condition') {
  const until = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) {
      let log = '';
      try { log = readFileSync(rt.log, 'utf8').split('\n').slice(-30).join('\n'); } catch { /* none yet */ }
      throw new Error(`timed out waiting for ${what}\n${log}`);
    }
    await sleep(100);
  }
}
const current = () => waitFor(async () => { try { const s = await ask({ op: 'status' }); return s.connected && !s.syncing && s; } catch { return false; } }, 30_000, 'the client to be current');

before(async () => {
  const world = join(dir, 'w.sock'), tokens = join(dir, 'tokens.txt');
  writeFileSync(tokens, [godToken, soulToken].map((t) => `${t.split('.')[0]} ${createHash('sha256').update(t).digest('hex')}\n`).join(''));
  procs.push(spawn(WORLDD, ['gateway-link', '--socket', world, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1', '--rooms', '1', '--bodies', '1', '--creator', `${creatorScope}-1`, '--no-measures'], { stdio: 'ignore' }));
  await waitFor(() => { try { return statSync(world).isSocket(); } catch { return false; } }, 10_000, 'the world socket');
  const g = spawn(GATEWAYD, ['--listen', '127.0.0.1:0', '--world', world, '--tokens', tokens, '--build', `1220${'ab'.repeat(32)}`], { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(g);
  const addr = await new Promise((ok, fail) => {
    let out = '';
    g.stdout.on('data', (d) => { out += d; const m = /listening (\S+)\n/.exec(out); if (m) ok(m[1]); });
    g.on('exit', (c) => fail(new Error(`gatewayd ended (${c}): ${out}`)));
  });
  const config = JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://${addr}/v2/ws` } } });
  for (const [h, id, token] of [[godHome, `c_${creatorScope}-1`, godToken], [home, SOUL, soulToken]]) {
    mkdirSync(join(h, 'kinds'), { recursive: true });
    writeFileSync(join(h, 'config.json'), config);
    writeFileSync(join(h, 'credentials.json'), JSON.stringify({ souls: { [id]: { local: { token } } } }), { mode: 0o600 });
    chmodSync(join(h, 'credentials.json'), 0o600);
  }
  writeFileSync(join(godHome, 'kinds', 'local.kinds'), KINDS);
  rt = runtimeOf(home, SOUL);
});

after(async () => {
  await god('stop').catch(() => {});
  await soul('quit').catch(() => {});
  await stopThenRemove(procs, dir);
});

test('a five-step plan with a wake point runs across a client restart with no model turn between steps; filters fire on a change', async () => {
  await soul('status');
  const first = await current();
  const sentBefore = first.sequence; // the Soul's intents are numbered once, across restarts
  // The wake rule on a catalog filter: every lamp the Soul's copy holds. Its first look only records the answer.
  const rule = await soul('wake', 'add', JSON.stringify({ filter: { kind: 'r2:lamp' }, why: 'a lamp came or went' }));
  assert.equal(rule.ok, true, JSON.stringify(rule));
  await sleep(1500);
  assert.equal((await ask({ op: 'wait', seconds: 0 })).wakes?.length ?? 0, 0, 'the first look fires nothing');

  const set = await soul('plan', `act r2:switch_on:${LAMP}`, 'wait 4s', `act r2:switch_off:${LAMP}`,
    'wait until {"find":"reading lamp"} within 2m', 'wake "the reading lamp is here: decide"');
  assert.equal(set.ok, true, JSON.stringify(set));
  assert.deepEqual([set.plan.status, set.plan.of], ['running', 5]);
  // Step 1 goes and is answered; the plan is on its wait. Then the client stops, mid-wait, and starts again.
  await waitFor(async () => (await soul('plan')).plan.step === 2, 15_000, 'the wait');
  await ask({ op: 'stop' }).catch(() => {});
  await waitFor(async () => { try { await ask({ op: 'status' }, 500); return false; } catch { return true; } }, 10_000, 'the client to stop');
  await sleep(1000);
  await soul('status'); // a new client, as the next command of any harness starts it
  const again = await current();
  assert.notEqual(again.pid, first.pid, 'a new process');
  // It goes on by itself: the wait ends, step 3 goes, and the plan waits on the condition, which finds nothing yet.
  const onCondition = await waitFor(async () => { const p = (await soul('plan')).plan; return p.step === 4 && p; }, 20_000, 'the condition step');
  assert.equal(onCondition.status, 'running');
  assert.deepEqual(onCondition.done.map((d) => d.step), [1, 2, 3]);

  // The world's creator places a reading lamp in the Soul's room: the filter's answer changes.
  await god('status');
  await waitFor(async () => (await god('status')).connected, 15_000, 'the creator');
  const placed = await god('place', 'lamp', '--in', ROOM, '--at', '0.5,0,0.5', '--title', 'reading lamp');
  assert.equal(placed.ok, true, JSON.stringify(placed));

  // The wake point is handed through the wake queue, with the plan's state; so is the filter rule's wake.
  const handed = await waitFor(async () => {
    const w = await ask({ op: 'wait', seconds: 2 });
    return (w.wakes ?? []).some((x) => x.plan?.what === 'wake') && w.wakes;
  }, 30_000, 'the wake point');
  const item = handed.find((x) => x.plan);
  assert.equal(item.plan.note, 'the reading lamp is here: decide');
  assert.deepEqual(item.plan.done.map((d) => d.step), [1, 2, 3, 4]);
  assert.ok(item.plan.done[3].found.some((n) => /reading lamp/.test(n)), JSON.stringify(item.plan.done[3]));
  const lampWake = handed.find((x) => x.filter) ?? await waitFor(async () => (await ask({ op: 'wait', seconds: 2 })).wakes?.find((x) => x.filter), 15_000, 'the filter wake');
  assert.equal(lampWake.why, 'a lamp came or went');
  assert.equal(lampWake.filter.count, 2, JSON.stringify(lampWake));

  // Two acts, each sent once, and nothing else in between: no model turn.
  const s = await ask({ op: 'status' });
  assert.equal(s.sequence - sentBefore, 2, `two intents numbered: ${s.sequence - sentBefore}`);
  assert.deepEqual(s.unanswered, [], 'each answered');

  // `automation` shows the plan at its wake point; the hand-back is on the one budget's list, charged.
  const view = await soul('automation');
  const mine = view.souls.find((x) => x.soul === SOUL);
  assert.deepEqual([mine.plan.id, mine.plan.status, mine.plan.what], [set.plan.id, 'paused', 'wake'], JSON.stringify(mine.plan));
  assert.ok(view.spent.turns.some((t) => t.charged && /plan .*: wake/.test(t.cause)), JSON.stringify(view.spent.turns));
  assert.match(view.lines.join('\n'), /plan p\w+ paused at step 5 of 5/);

  // The turn answers `plan go`: the plan finishes and hands one item.
  assert.equal((await soul('plan', 'go')).ok, true);
  const done = await waitFor(async () => (await ask({ op: 'wait', seconds: 2 })).wakes?.find((x) => x.plan?.what === 'finished'), 30_000, 'the finish');
  assert.equal(done.plan.status, 'done');
  const shown = await soul('plan');
  assert.deepEqual([shown.plan.status, shown.plan.done.length], ['done', 5]);
  console.log(JSON.stringify({ k28: { plan: set.plan.id, restartedPid: [first.pid, again.pid], sent: s.sequence - sentBefore, wakePoint: item.plan, filterWake: lampWake } }));
});
