// An owner's words, already resolved (#7175): the owner writes "sit on the bench by the pond", and the first `meant`
// act the pinned client hands with the message, sent exactly as it is, is done.
//
// The world is Eden's district (`worlds/templates/eden-district.json`, exported as run.sh's `--facts` takes it), seeded
// with every entry under content/kinds and served beside a directory and a gateway, fake minds; the client is the
// release v2/client/release.json pins, fetched from its served set into an empty folder and paired as the owner, as
// walk.test.mjs does. A release whose messages carry no `meant` (before soulsimulation/soul#162) skips with a line
// that says so. SOULS_SERVED_SET=<folder> runs a served set built from a client checkout (`served/build.mjs --out`)
// instead, to prove a client before it is released.
//
// Run from v2/ after `cargo build -p directoryd -p gatewayd -p worldd --locked` and `pnpm install` (the export reads
// the world compiler); WORLDD, GATEWAYD and DIRECTORYD name other builds.
//   node --test client/test/compat/pinned/meant.test.mjs

import { strict as assert } from 'node:assert';
import { execFileSync, spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { readPin, served } from '../../../pin.mjs';
import { answer } from '../../../served/serve.mjs';
import { stopThenRemove } from '../../../../tools/teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const repo = resolve(v2, '..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
for (const n of ['worldd', 'gatewayd', 'directoryd']) assert.ok(existsSync(bin(n)), `${bin(n)}: build it first (see the head of this file)`);

const WORDS = 'sit on the bench by the pond';
const sha = (b) => createHash('sha256').update(b).digest('hex');
const dir = mkdtempSync(join(tmpdir(), 'souls-meant-'));
const procs = [], quits = [];
after(async () => {
  for (const q of quits) await q().catch(() => {});
  await stopThenRemove(procs, dir, { signal: 'SIGKILL' });
});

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
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** Eden's district, as run.sh --facts seeds a world: the template exported, every entry under content/kinds. */
async function theWorld() {
  const facts = join(dir, 'district.facts.json');
  execFileSync(process.execPath, [join(v2, 'tools/import-eden/export/export.ts'), '--template', join(repo, 'worlds/templates/eden-district.json'), '--out', facts], { cwd: repo, stdio: 'pipe' });
  const entries = join(dir, 'entries'), folder = join(dir, 'world');
  cpSync(join(repo, 'content/kinds'), entries, { recursive: true });
  const seeded = await start(bin('worldd'), ['seed', '--facts', facts, '--dir', folder, '--souls', '0', '--at', '0,0', '--entries', entries]);
  assert.equal(seeded.code, 0, seeded.out);
  await start(bin('worldd'), ['serve', '--dir', folder], /listening /);
  const key = join(dir, 'mailbox.key');
  writeFileSync(key, sha(dir), { mode: 0o600 });
  const [, directory] = await start(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.sqlite'), '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'),
    '--gateway-tokens', join(folder, 'tokens'), '--mailbox-key', key], /listening on (\S+)\n/);
  const [, gateway] = await start(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', join(folder, 'gateway.sock'),
    '--tokens', join(folder, 'tokens'), '--build', `1220${'ab'.repeat(32)}`, '--entries', join(folder, 'entries'),
    '--mailbox', directory, '--mailbox-key', key], /listening (\S+)\n/);
  return { directory: `http://${directory}`, gateway: `ws://${gateway}/v2/ws` };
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

const fill = (template, values) => template.match(/"[^"]*"|<[^>]+>|\S+/g).map((w) => {
  const k = /^"?<([^>]+)>"?$/.exec(w)?.[1];
  if (k !== undefined) { assert.ok(k in values, `no value for <${k}> in \`${template}\``); return values[k]; }
  return w.replace(/^"(.*)"$/, '$1');
});

/** The served client in its own empty home, paired as `name` the way its own `help start` gives. */
async function aClient(w, origin, name, owner) {
  const at = `${origin}/w/local/`;
  const skill = await (await fetch(new URL('skill.md', at))).text();
  const shape = /Run `node (\S+) <command>`/.exec(skill);
  assert.ok(shape, `the served skill.md names how a command is run:\n${skill}`);
  const home = mkdtempSync(join(dir, 'home-'));
  const program = shape[1].replace(/^~(?=\/)/, home);
  const bytes = Buffer.from(await (await fetch(new URL(program.split('/').at(-1), at))).arrayBuffer());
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
      ok({ code, d, out, said: `${words.join(' ')} → ${code}: ${out.slice(-1500)}${err.slice(-1500)}` });
    });
  });
  quits.push(() => run(['quit']));
  const pairing = /`(pair <world url>[^`]*)`/.exec((await run(['help', 'start'])).out)?.[1];
  assert.ok(pairing, '`help start` gives the pairing command');
  let approved = null;
  const paired = await run(fill(pairing, { 'world url': `${origin}/local?gateway=${w.gateway}`, Name: name }), {
    ready: (err) => {
      const code = /\b([B-DF-HJ-NP-TV-XZ]{4}-[B-DF-HJ-NP-TV-XZ]{4})\b/.exec(err)?.[1];
      if (code && !approved) approved = fetch(new URL('/v1/pair/approve', w.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ code, confirm: true, test_person: owner }) });
    },
  });
  assert.ok(approved, `the pairing showed its code: ${paired.said}`);
  assert.equal(paired.d?.ok, true, paired.said);
  return { run };
}

test(`the owner writes "${WORDS}": the first meant act, sent as it is, is done`, { timeout: 240_000 }, async (t) => {
  const pin = readPin();
  let set = process.env.SOULS_SERVED_SET;
  if (!set) {
    set = join(dir, `served-${pin.version}`);
    try { await served({ out: set, pin }); } catch (e) {
      if (e.code !== 'pin.unreachable' || process.env.GH_TOKEN) throw e;
      return t.skip(`not run: no read token for soulsimulation/soul here: ${e.message}`);
    }
  }
  const version = JSON.parse(readFileSync(join(set, 'soul-client.json'), 'utf8')).version;
  const w = await theWorld();
  const origin = await site(set, w.directory);
  const { run } = await aClient(w, origin, 'Wren', 'owner-meant');
  await waitFor('a look that sees the world', async () => { const l = await run(['look']); return l.d?.ok && !l.d.stale && !l.d.gap && l; });

  const souls = await (await fetch(new URL('/v1/account/souls', w.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ test_person: 'owner-meant' }) })).json();
  const put = await (await fetch(new URL('/v1/mailbox/put', w.directory), { method: 'POST', body: JSON.stringify({ soul: souls.souls?.[0]?.soul, text: WORDS }) })).json();
  assert.match(put.id ?? '', /^m_/, JSON.stringify(put));
  // A client with `meant` reads `find --ready` (the same search, soulsimulation/soul#162); an older one refuses the flag.
  const ready = await run(['find', 'bench', '--ready']);
  if (ready.d?.code === 'unknown-flag') return t.skip(`client ${version} predates meant (soulsimulation/soul#162): this runs once the pin carries it`);
  const message = await waitFor('the message in pending', async () => (await run(['pending'])).d?.open?.find((m) => m.id === put.id));

  const first = message.meant?.[0];
  assert.ok(first?.act, `the message's first meant row has an act: ${JSON.stringify(message)}`);
  assert.match(first.act, new RegExp(`--for ${put.id}\\b`), 'the act serves the message');
  assert.match(`${first.kind} ${first.name}`, /bench/, `the first thing meant is a bench: ${JSON.stringify(first)}`);
  const words = first.act.match(/"[^"]*"|\S+/g).map((x) => x.replace(/^"(.*)"$/, '$1'));
  const acted = await run(words[0] === 'act' ? words : ['act', ...words]);
  assert.equal(acted.d?.phase, 'done', `${version}: ${first.act}\nmeant: ${JSON.stringify(message.meant)}\n${acted.said}`);
  console.log(`#7175, client ${version}: "${WORDS}" -> ${first.name} (${[first.kind, first.in && `in ${first.in}`].filter(Boolean).join(', ')}): ${first.act.replace(/[0-9a-f]{32}-\d+|m_[0-9a-f]+/g, '<id>')}: ${acted.d.phase}`);
});
