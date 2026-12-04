// The away bell on a real world (#5864): worldd serving N2's test world, gatewayd keeping words for offline Souls
// (`--inbox-dir`, with `--bell-loopback` so a loopback agent can stand for the owner's own agent elsewhere), and
// directoryd's test sign-in. Two Souls are paired through the real path and join. A registers its owner's agent with
// `away bell`; A's client stops (the owner's computer is away); B whispers to A. The gateway rings A's agent with a
// signed notice and no words; the agent checks the signature and reads the words with A's own client, which
// acknowledges them, so the gateway's kept inbox empties. Fake minds only: no model runs anywhere.
//
// Not in ci.sh: run by hand after building, as client/served/e2e/world.test.mjs is:
//   cargo build -p directoryd -p gatewayd -p worldd -p testworld && node --test client/served/e2e/away-bell.test.mjs
import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHmac } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { createServer as netServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { request } from '../../src/daemon/client.mjs';
import { runtimeOf } from '../../src/home/home.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? join(v2, 'target/wasm-load/pkg');
const CLI = join(v2, 'client/src/cli/souls.mjs');
for (const f of [bin('worldd'), bin('gatewayd'), bin('directoryd'), bin('testworld')]) assert.ok(existsSync(f), `${f}: build it first`);

mkdirSync(join(v2, '../.local'), { recursive: true });
const dir = mkdtempSync(join(v2, '../.local/e2e-bell-'));
const procs = [], daemons = [], t0 = Date.now();
const stage = (s) => console.log(`bell-e2e ${((Date.now() - t0) / 1000).toFixed(1).padStart(6)} s  ${s}`);
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitFor(what, f, ms = 30_000) {
  for (const until = Date.now() + ms; ;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error(`timed out waiting for ${what}`);
    await pause(100);
  }
}
const freePort = () => new Promise((ok) => { const s = netServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });
function run(path, args, ready, opts = {}) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], ...opts, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', ...opts.env } });
  procs.push(p);
  let out = '';
  const done = new Promise((ok, fail) => {
    const take = (d) => { out += d; const m = ready?.exec(out); if (m) ok({ p, m, out: () => out }); };
    p.stdout.on('data', take); p.stderr.on('data', take);
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}) before it was ready: ${out.slice(-2000)}`)) : ok({ p, out, code: c })));
  });
  done.text = () => out;
  return done;
}
/** The thin command, as an owner's agent runs it. */
const souls = (home, ...args) => new Promise((ok) => {
  const p = spawn(process.execPath, [CLI, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG } });
  let out = '';
  p.stdout.on('data', (d) => { out += d; });
  p.on('exit', () => ok(JSON.parse(out.trim().split('\n').at(-1))));
});
after(async () => {
  for (const d of daemons) await request(d.socket, { op: 'stop' }).catch(() => {});
  await stopThenRemove(procs, dir, { signal: 'SIGKILL', keep: process.env.SERVED_E2E_KEEP === '1' });
});

test('away bell: an offline owner\'s registered agent is notified and reads the kept words', { timeout: 240_000 }, async () => {
  // The world: N2's test world, seeded and served.
  const seeded = await run(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
  assert.equal(seeded.code, 0, seeded.out);
  const entries = join(dir, 'entries'); mkdirSync(entries);
  copyFileSync(join(v2, '../content/kinds/body/humanoid.json'), join(entries, 'body-humanoid.json'));
  const world = join(dir, 'world');
  const s = await run(bin('worldd'), ['seed', '--facts', join(dir, 'testworld-s1-t0.facts.json'), '--dir', world, '--souls', '0', '--at', '0,0', '--entries', entries]);
  assert.equal(s.code, 0, s.out);
  await run(bin('worldd'), ['serve', '--dir', world], /listening /);
  const kept = join(dir, 'kept'), gwPort = await freePort(), gateway = `ws://127.0.0.1:${gwPort}/v2/ws`;
  const gw = run(bin('gatewayd'), ['--listen', `127.0.0.1:${gwPort}`, '--world', join(world, 'gateway.sock'), '--tokens', join(world, 'tokens'),
    '--build', `1220${'ab'.repeat(32)}`, '--entries', join(world, 'entries'), '--inbox-dir', kept, '--bell-loopback', '--bell-grace-ms', '2000'], /listening (\S+)\n/);
  await gw;
  const { m } = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1', '--store', join(dir, 'accounts.sqlite'),
    '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'), '--gateway-tokens', join(world, 'tokens')], /listening on (\S+)\n/);
  const directory = `http://${m[1]}`;
  stage('world, gateway (kept inbox and bell) and directory up');

  // Two Souls through the real pairing path, each approved once by its test owner.
  async function pairOne(label) {
    const folder = join(dir, label); mkdirSync(folder);
    const home = join(folder, '.souls');
    const asking = run(process.execPath, [join(v2, 'client/src/pair/pair.mjs'), '--directory', directory, '--world', 'local', '--gateway', gateway,
      '--device', 'e2e machine', '--label', label], null, { cwd: folder, env: { SOULS_HOME: home } });
    const asked = await waitFor(`${label}'s pairing code`, () => asking.text().split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.step === 'approve'));
    const approve = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code: asked.code, confirm: true, test_person: label }) });
    assert.equal(approve.status, 200, `${label}: the owner's approval`);
    const done = await asking; assert.equal(done.code, 0, done.out);
    const soul = JSON.parse(done.out.trim().split('\n').at(-1)).soul, rt = runtimeOf(home, soul);
    daemons.push(rt);
    return { label, home, soul, rt, cli: (...a) => souls(home, ...a, '--soul', soul) };
  }
  const answered = (x, sequence) => waitFor(`${x.label}'s answer to ${sequence}`, async () =>
    (await request(x.rt.socket, { op: 'read' })).events.find((e) => e.kind === 'answer' && e.sequence === sequence && e.answer !== 3), 30_000);
  const bodies = async (x) => ((await x.cli('find', 'body', '--limit', '50')).found ?? []).filter((r) => r.kind?.endsWith('humanoid') || r.kind?.startsWith('souls:body'));
  const A = await pairOne('alder'), B = await pairOne('birch');
  const joinA = await A.cli('act', 'life:join'); assert.equal(joinA.ok, true, JSON.stringify(joinA)); await answered(A, joinA.sequence);
  const meA = (await waitFor("A's body", async () => (await bodies(A)).at(0))).id;
  const joinB = await B.cli('act', 'life:join'); assert.equal(joinB.ok, true, JSON.stringify(joinB)); await answered(B, joinB.sequence);
  await waitFor("B's body", async () => (await bodies(B)).find((r) => r.id !== meA));
  stage(`paired and joined: A ${A.soul}, B ${B.soul}`);

  // A's owner's agent: a loopback endpoint standing for an always-on machine. It checks each notice's signature, then
  // reads the kept words with A's own client (which acknowledges them to the gateway).
  let key = null, notices = [], read = null;
  const agent = createServer((req, res) => {
    let body = '';
    req.on('data', (d) => { body += d; });
    req.on('end', async () => {
      const want = `sha256=${createHmac('sha256', Buffer.from(key, 'hex')).update(body).digest('hex')}`;
      const signed = req.headers['x-souls-bell'] === want;
      notices.push({ at: Date.now(), signed, body: JSON.parse(body) });
      res.writeHead(signed ? 204 : 401).end();
      stage(`agent: notice ${signed ? 'signed by the gateway' : 'NOT SIGNED'}: ${body}`);
      if (!signed) return;
      read = await waitFor('the kept words through A\'s client', async () => {
        const items = (await A.cli('away', 'snapshot')).inbox?.items ?? [];
        return items.some((i) => i.words === words) ? items.filter((i) => i.words === words) : null;
      });
      stage(`agent: read ${read.length} kept word(s) with A's client: ${JSON.stringify(read.map((i) => ({ kind: i.kind, words: i.words, untrusted: i.untrusted })))}`);
    });
  }).listen(0, '127.0.0.1');
  procs.push({ kill: () => agent.close() });
  await new Promise((r) => agent.once('listening', r));
  const endpoint = `http://127.0.0.1:${agent.address().port}/bell`;

  // Nothing is registered by default; one command registers the agent and shows it in away status.
  assert.equal((await souls(A.home, 'away', 'status')).souls.find((x) => x.soul === A.soul).bell, null, 'no bell by default');
  const refused = await souls(A.home, 'away', 'bell', 'https://10.0.0.1/bell', '--soul', A.soul);
  assert.deepEqual([refused.ok, refused.code], [false, 'bell-url-private'], `the gateway's reason, at once: ${JSON.stringify(refused)}`);
  stage(`a private address is refused with the gateway's reason: ${refused.code}`);
  const on = await souls(A.home, 'away', 'bell', endpoint, '--soul', A.soul);
  assert.equal(on.ok, true, JSON.stringify(on));
  key = on.key;
  assert.match(key, /^[0-9a-f]{64}$/);
  const shown = (await souls(A.home, 'away', 'status')).souls.find((x) => x.soul === A.soul).bell;
  assert.deepEqual([shown.url, shown.state, shown.reason], [endpoint, 'registered', null]);
  assert.ok(!JSON.stringify(shown).includes(key), 'status never shows the key');
  stage(`A's owner registered the bell: away status says "${shown.say}"`);

  // The gateway's capture for A starts once A's body is in the world (it looks every 2 s). It is live when a word B
  // whispers while A is still connected comes to A's client through the kept inbox.
  const warm = 'warm-up whisper while A is here';
  await waitFor('capture live for A', async () => {
    const v = await B.cli('whisper', meA, warm);
    if (v.ok) await answered(B, v.sequence);
    for (const until = Date.now() + 3000; Date.now() < until; await pause(200)) {
      if (((await A.cli('away', 'snapshot')).inbox?.items ?? []).some((i) => i.words === warm)) return true;
    }
    return false;
  }, 40_000);
  stage("the gateway's capture for A is live (a word reached A's client through the kept inbox)");

  // The owner's computer goes away: A's client stops. B whispers to A.
  await request(A.rt.socket, { op: 'stop' });
  await waitFor("A's client stopped", async () => { try { await request(A.rt.socket, { op: 'status' }, 500); return false; } catch { return true; } });
  stage("A's client stopped (the owner's computer is away)");
  const words = 'the bell rang: meet me by the well at noon';
  const w = await B.cli('whisper', meA, words);
  assert.equal(w.ok, true, JSON.stringify(w));
  const heard = await answered(B, w.sequence);
  stage(`B whispered to A: answer ${JSON.stringify(heard)}`);
  const keptFiles = () => readdirSync(kept).filter((f) => f.endsWith('.json')).map((f) => readFileSync(join(kept, f), 'utf8'));
  try { await waitFor('the word kept by the gateway', () => keptFiles().some((t) => t.includes(words)), 20_000); }
  catch (e) {
    console.log(`profiles: ${existsSync(join(world, 'tokens.souls'))}; kept: ${JSON.stringify(keptFiles().map((t) => t.slice(0, 400)))}`);
    console.log(`gateway output:\n${gw.text().slice(-3000)}`);
    throw e;
  }
  stage('the gateway kept the word for offline A');

  // The bell rings A's agent: one signed notice, no words in it; the agent reads them; the gateway's copy empties.
  await waitFor('the notice and the read', () => read, 60_000);
  assert.equal(notices.length, 1, 'one notice');
  assert.equal(notices[0].signed, true);
  assert.deepEqual([typeof notices[0].body.soul, notices[0].body.kept, notices[0].body.version], ['string', 1, 1]);
  assert.ok(!JSON.stringify(notices[0].body).includes('well'), 'the notice carries no words');
  assert.ok(read.some((i) => i.words === words && i.untrusted === true), 'the agent read the words, marked untrusted');
  await waitFor('the gateway\'s kept inbox emptied by the acknowledgment', () => !keptFiles().some((t) => t.includes(words)), 20_000);
  stage('the gateway\'s kept inbox no longer holds the word (read and acknowledged)');
  const after = (await souls(A.home, 'away', 'status')).souls.find((x) => x.soul === A.soul).bell;
  assert.deepEqual([after.state, after.reason, after.sent.hour], ['ok', null, 1]);
  stage(`away status after: "${after.say}" (sent this hour: ${after.sent.hour})`);

  // One command removes it.
  const off = await souls(A.home, 'away', 'bell', 'off', '--soul', A.soul);
  assert.equal(off.ok, true, JSON.stringify(off));
  assert.equal((await souls(A.home, 'away', 'status')).souls.find((x) => x.soul === A.soul).bell, null);
  stage('away bell off: removed; away status shows no bell');
});
