// The pinned client walks this checkout's world (#6399): a change to the gateway, the replica, the world, the
// directory or the kinds cannot merge while the client people have can no longer pair, look and act against it.
//
// For the release v2/client/release.json pins, and each one it lists as `supported`: its served set (`pin.mjs`'s
// `served`, fetched by hash from soulsimulation/soul), answered over http beside a local world (`worldd seed`, `worldd
// serve`, `gatewayd`, `directoryd`, fake minds). From an empty folder that is the client's home, the client is fetched
// from the served set and checked against its check line, then, in the command shape the served `skill.md` and the
// client's own `help start` give (never written here): pair (the test approves as the owner), look, find, one act,
// and one message from the owner answered. Then words for an away Soul (#6535): the gateway runs with its kept inbox,
// as every placed world's does, and a whisper to a Soul whose client is stopped reaches that client when it starts
// again. Never an older copy of the client source.
//
// Run from v2/ after `cargo build -p directoryd -p gatewayd -p worldd -p testworld --locked` (v2/tools/ci.sh's client
// leg does it; WORLDD, GATEWAYD, DIRECTORYD and TESTWORLD name other builds). Fetching the release needs gh's sign-in
// or GH_TOKEN; with neither, an unreachable release skips the walk with a line that says so.
//   node --test client/test/compat/pinned/walk.test.mjs

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { readPin, served } from '../../../pin.mjs';
import { answer } from '../../../served/serve.mjs';
import { stopThenRemove } from '../../../../tools/teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
for (const n of ['worldd', 'gatewayd', 'directoryd', 'testworld']) assert.ok(existsSync(bin(n)), `${bin(n)}: build it first (see the head of this file)`);

const sha = (b) => createHash('sha256').update(b).digest('hex');
const dir = mkdtempSync(join(tmpdir(), 'souls-pinned-walk-'));
const procs = [], quits = [];
after(async () => {
  for (const q of quits) await q().catch(() => {});
  await stopThenRemove(procs, dir, { signal: 'SIGKILL' });
});

/** A program of this checkout; with `ready`, resolves once its output matches. */
function start(path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], env: { PATH: process.env.PATH, BRAIN_MODE: 'fake' } });
  procs.push(p);
  let out = '';
  return new Promise((ok, fail) => {
    const take = (d) => { out += d; const m = ready?.exec(out); if (m) ok(m); };
    p.stdout.on('data', take); p.stderr.on('data', take);
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}) before it was ready: ${out.slice(-2000)}`)) : ok({ code: c, out })));
  });
}

async function waitFor(what, f, ms = 30_000) {
  for (const until = Date.now() + ms; ;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error(`timed out waiting for ${what}`);
    await new Promise((r) => setTimeout(r, 100));
  }
}

/** The local world, once for every release walked: N2's test world, its doors as Eden's, Eden's body and door entries. */
let world;
async function theWorld() {
  if (world) return world;
  const made = await start(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
  assert.equal(made.code, 0, made.out);
  const facts = JSON.parse(readFileSync(join(dir, 'testworld-s1-t0.facts.json'), 'utf8'));
  facts.kinds.find((k) => k.ref === 'testworld-door@1').name = 'eden:door';
  writeFileSync(join(dir, 'walk.facts.json'), JSON.stringify(facts));
  const entries = join(dir, 'entries'), folder = join(dir, 'world');
  mkdirSync(entries);
  for (const f of ['doors/door.json', 'body/humanoid.json']) copyFileSync(join(v2, '../content/kinds', f), join(entries, f.replace('/', '-')));
  const seeded = await start(bin('worldd'), ['seed', '--facts', join(dir, 'walk.facts.json'), '--dir', folder, '--souls', '0', '--at', '0,0', '--entries', entries]);
  assert.equal(seeded.code, 0, seeded.out);
  await start(bin('worldd'), ['serve', '--dir', folder], /listening /);
  const key = join(dir, 'mailbox.key');
  writeFileSync(key, sha(dir), { mode: 0o600 });
  const [, directory] = await start(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.sqlite'), '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'),
    '--gateway-tokens', join(folder, 'tokens'), '--mailbox-key', key], /listening on (\S+)\n/);
  const [, gateway] = await start(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', join(folder, 'gateway.sock'),
    '--tokens', join(folder, 'tokens'), '--build', `1220${'ab'.repeat(32)}`, '--entries', join(folder, 'entries'),
    '--mailbox', directory, '--mailbox-key', key, '--inbox-dir', join(folder, 'inbox')], /listening (\S+)\n/);
  world = { directory: `http://${directory}`, gateway: `ws://${gateway}/v2/ws`, inbox: join(folder, 'inbox') };
  return world;
}

/** The world's origin as a site answers it: the served set at its addresses, everything else from the directory. */
async function site(set, directory) {
  const server = createServer(async (req, res) => {
    const a = req.method === 'GET' ? answer(set, new URL(req.url, 'http://x').pathname) : null;
    if (a) { res.writeHead(a.status, { 'content-type': a.type }); return res.end(a.body); }
    const chunks = [];
    for await (const c of req) chunks.push(c);
    const r = await fetch(new URL(req.url, directory), { method: req.method, headers: { 'content-type': req.headers['content-type'] ?? 'application/json' },
      body: chunks.length ? Buffer.concat(chunks) : undefined, redirect: 'manual' });
    res.writeHead(r.status, { 'content-type': r.headers.get('content-type') ?? 'text/plain' });
    res.end(Buffer.from(await r.arrayBuffer()));
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  procs.push({ kill: () => { server.closeAllConnections(); server.close(); } });
  return `http://127.0.0.1:${server.address().port}`;
}

/** The release's served set, or null (with the line that says why) when it cannot be fetched and no token was given. */
async function servedSet(r, pin, t) {
  try {
    const out = join(dir, `served-${r.version}`);
    return { out, client: await served({ out, pin: { ...pin, ...r } }) };
  } catch (e) {
    if (e.code !== 'pin.unreachable' || process.env.GH_TOKEN) throw e;
    const line = `the pinned walk of ${r.version} did not run: no read token for soulsimulation/soul here (a fork's pull request?): ${e.message}`;
    console.log(line);
    t.skip(line);
    return null;
  }
}

/** A command the client's own words give, its `<placeholders>` filled, as the shell would split it. */
const fill = (template, values) => template.match(/"[^"]*"|<[^>]+>|\S+/g).map((w) => {
  const k = /^"?<([^>]+)>"?$/.exec(w)?.[1];
  if (k !== undefined) { assert.ok(k in values, `no value for <${k}> in \`${template}\``); return values[k]; }
  return w.replace(/^"(.*)"$/, '$1');
});

/** A release's client in its own empty home, fetched from the world's served set as the served skill.md says, and
 *  paired as Soul `name` the way its own `help start` gives (the test approves as owner `owner`). */
async function aClient(r, set, w, origin, name, owner) {
  const at = `${origin}/w/local/`;

  // The skill as the world serves it: where the client goes and how a command is run.
  const skill = await (await fetch(new URL('skill.md', at))).text();
  const shape = /Run `node (\S+) <command>`/.exec(skill);
  assert.ok(shape, `the served skill.md names how a command is run:\n${skill}`);
  const home = mkdtempSync(join(dir, `home-${r.version}-`));
  const program = shape[1].replace(/^~(?=\/)/, home);
  const file = program.split('/').at(-1);

  // The client, fetched from the served set into the empty folder, checked against its check line and the pin.
  const bytes = Buffer.from(await (await fetch(new URL(file, at))).arrayBuffer());
  const line = await (await fetch(new URL(`${file}.sha256`, at))).text();
  assert.equal(line, `${sha(bytes)}  ${file}\n`, `${file} is the file its check line names`);
  assert.equal(sha(bytes), set.client.sha256, `${file} is the release's client`);
  mkdirSync(dirname(program), { recursive: true });
  writeFileSync(program, bytes);

  const env = { PATH: process.env.PATH, HOME: home };
  const run = (words, { ready } = {}) => new Promise((ok) => {
    const c = spawn(process.execPath, [program, ...words], { cwd: home, env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    c.stdout.on('data', (d) => { out += d; }); c.stderr.on('data', (d) => { err += d; ready?.(err); });
    c.on('exit', (code) => {
      let d = null;
      try { d = JSON.parse(out.trim().split('\n').at(-1)); } catch { /* words */ }
      ok({ code, d, out, err, said: `${words.join(' ')} → ${code}: ${out.slice(-1500)}${err.slice(-1500)}` });
    });
  });
  quits.push(() => run(['quit']));

  // Pair, as the client's own first page says: the owner approves its code while it waits.
  const help = await run(['help', 'start']);
  const pairing = /`(pair <world url>[^`]*)`/.exec(help.out)?.[1];
  assert.ok(pairing, `\`help start\` gives the pairing command: ${help.said}`);
  const world = `${origin}/local?gateway=${w.gateway}`;
  const words = fill(pairing, { 'world url': world, Name: name });
  let approved = null;
  const paired = await run(words, {
    ready: (err) => {
      const code = /\b([B-DF-HJ-NP-TV-XZ]{4}-[B-DF-HJ-NP-TV-XZ]{4})\b/.exec(err)?.[1];
      if (code && !approved) approved = fetch(new URL('/v1/pair/approve', w.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code, confirm: true, test_person: owner }) });
    },
  });
  assert.ok(approved, `the pairing showed its code: ${paired.said}`);
  assert.equal((await approved).status, 200, 'the owner approves');
  assert.equal(paired.code, 0, paired.said);
  assert.equal(paired.d?.ok, true, paired.said);
  return { run, skill, home, soul: paired.d.soul };
}

/** A look that sees the world: the client says when its copy is not the world yet (`stale`, a `gap`). */
async function looked(run) {
  let look;
  await waitFor('a look that sees the world', async () => { look = await run(['look']); return look.code === 0 && look.d?.ok && look.d.doing && !look.d.stale && !look.d.gap && look; })
    .catch((e) => assert.fail(`${e.message}: the last ${look?.said}`));
  return look;
}

/** A Soul's name for one release's walk: every release walks the same world, and a whisper by name is refused when two
 *  Souls share it (`whisper-names-a-body`), so each release's Souls carry its version (letters, digits and dashes). */
const named = (name, r) => `${name}-${r.version.replaceAll('.', '-')}`;

const pin = readPin();
for (const r of [pin, ...pin.supported]) {
  test(`${r.version}: from an empty folder, the served client pairs, looks, finds, acts and answers its owner`, { timeout: 180_000 }, async (t) => {
    const set = await servedSet(r, pin, t);
    if (!set) return;
    const w = await theWorld();
    const origin = await site(set.out, w.directory);
    const { run, skill } = await aClient(r, set, w, origin, named('Walker', r), `owner-${r.version}`);
    const verb = (v) => assert.match(skill, new RegExp(`\`${v}\\b`), `the served skill.md names \`${v}\``);

    // Look, then find.
    verb('look');
    await looked(run);
    verb('find');
    const found = await run(['find', 'door']);
    assert.equal(found.code, 0, found.said);
    assert.ok((found.d?.found ?? []).length > 0, `find door finds the world's doors: ${found.said}`);

    // One act, the body's own, as the skill writes it.
    verb('act');
    // 0.5 wrote `act wave`; 0.6 says a word alone is the body's act (`wave`); 0.6.20 gives only the form, `act <act>`
    // (#7956: its pin broke this line). The act below is what proves a body's act still runs.
    assert.match(skill, /`act wave`|body's act \(`wave`\)|`act <act>/, 'the served skill.md gives the act command');
    const act = await run(['act', 'wave', '--wait']);
    assert.equal(act.d?.phase, 'done', act.said);

    // One message from the owner, answered.
    verb('pending'); verb('ack');
    const ack = /`(ack <its id> "<reply>"[^`]*)`/.exec(skill)?.[1];
    assert.ok(ack, 'the served skill.md says how to answer a message');
    const souls = await (await fetch(new URL('/v1/account/souls', w.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ test_person: `owner-${r.version}` }) })).json();
    const grant = souls.souls?.[0]?.soul;
    const put = await (await fetch(new URL('/v1/mailbox/put', w.directory), { method: 'POST', body: JSON.stringify({ soul: grant, text: 'are you there?' }) })).json();
    assert.match(put.id ?? '', /^m_/, `the owner's message is put: ${JSON.stringify(put)}`);
    const pending = await waitFor('the message in pending', async () => { const p = await run(['pending']); return JSON.stringify(p.d ?? {}).includes(put.id) && p; });
    const reply = fill(ack, { 'its id': put.id, reply: 'here, by the door' });
    const acked = await run(reply);
    assert.equal(acked.d?.ok, true, `${acked.said}\npending: ${pending.out}`);
    const closed = await waitFor('the message closed', async () => { const m = await (await fetch(new URL('/v1/mailbox/read', w.directory), { method: 'POST', body: JSON.stringify({ id: put.id }) })).json(); return m.state !== 'open' && m; });
    assert.equal(closed.state, 'done', JSON.stringify(closed));
  });

  // Words for an away Soul (#6535): the gateway keeps what is said to a Soul whose client is stopped, and the client
  // gets it when it starts again, marked as another person's untrusted old words. The bell that rings an owner's agent
  // for them is soul's own end-to-end test (`served/e2e/away-bell.test.mjs`).
  test(`${r.version}: words said to a Soul whose client is stopped are kept, and its client gets them when it starts again`, { timeout: 180_000 }, async (t) => {
    const set = await servedSet(r, pin, t);
    if (!set) return;
    const w = await theWorld();
    const origin = await site(set.out, w.directory);
    const alder = named('Alder', r);
    const A = await aClient(r, set, w, origin, alder, `alder-${r.version}`);
    const B = await aClient(r, set, w, origin, named('Birch', r), `birch-${r.version}`);
    await looked(A.run); await looked(B.run);
    const inbox = async (x) => (await x.run(['pending'])).d?.inbox?.items ?? [];

    // The gateway keeps words for A once A's body is in the world (it looks every 2 s): it does when a word B
    // whispers while A is here reaches A's client through the kept inbox.
    const warm = `warm-up whisper while Alder is here (${r.version})`;
    await waitFor("the gateway keeping words for Alder", async () => {
      const said = await B.run(['whisper', alder, warm]);
      assert.equal(said.d?.ok, true, said.said);
      for (const until = Date.now() + 3000; Date.now() < until; await new Promise((ok) => setTimeout(ok, 200))) {
        if ((await inbox(A)).some((i) => i.words === warm)) return true;
      }
      return false;
    }, 40_000);

    // A's owner's computer goes away: its client stops. B whispers to A; the gateway keeps it.
    const quit = await A.run(['quit']);
    assert.equal(quit.d?.ok, true, quit.said);
    const words = `the lantern is by the north gate; come before dusk (${r.version})`;
    const said = await B.run(['whisper', alder, words]);
    assert.equal(said.d?.ok, true, said.said);
    const kept = () => readdirSync(w.inbox).filter((f) => f.endsWith('.json')).some((f) => readFileSync(join(w.inbox, f), 'utf8').includes(words));
    await waitFor('the word kept by the gateway for stopped Alder', kept, 20_000);

    // A's client starts again: `pending` gives the kept word, who said it, when, its age, and the untrusted mark.
    const item = await waitFor("the kept word in Alder's pending", async () => (await inbox(A)).find((i) => i.words === words));
    assert.equal(item.kind, 'whisper', JSON.stringify(item));
    assert.equal(item.untrusted, true, JSON.stringify(item));
    assert.ok(Number.isFinite(item.saidAt) && Number.isFinite(item.ageMs) && item.ageMs >= 0, `said at a time, with an age: ${JSON.stringify(item)}`);
    await waitFor("the gateway's copy acknowledged by Alder's client", () => !kept(), 20_000);
  });
}
