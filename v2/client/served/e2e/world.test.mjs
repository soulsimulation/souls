// The served-world end-to-end gate (#1960, CI v2-client leg): one real served world, two real Souls through the real
// pairing path, real acts through the thin command, and what a viewer and a client actually get. The defects it is
// built to catch all escaped tests that wrote the stream or the copy by hand (#3799, #3765, #3760, #2791, #3667).
//
// The world: N2's test world (`testworld`, generated, no 11 MB production facts) with an Eden slice added to it: an
// Eden bench and an Eden chair on the square (`eden:bench`, `eden:chair`), its twelve doors as Eden doors
// (`eden:door`), its named places (the square, the yard, the hall's aisles), and Eden's own entries for them and for
// the body's family (`content/kinds`). `worldd seed`, `worldd serve`, `gatewayd --entries`, `directoryd` as the C3
// pairing test starts them; two Souls paired by `pair.mjs` and approved once, each joined with `life:join`.
//
// The acts (the thin command, `souls.mjs`): A walks to the bench and sits on it, waves, says a sentence, whispers to
// B, and sends one malformed act word. The public stream is read by the page's own worker (`web/src/source/worker.ts`
// with the WASM replica), from the world's `views/world.json` as the page resolves a placed world.
//
//   (a) the public stream carries both bodies, the said sentence and not the whisper's words (in no part and in no
//       public file), a private conversation's turn as who spoke, when and among whom, never its words (#3775), the seated wave's run on A's body (#4143), and body motion: changing positions on the walk and a slot
//       hand-off on the sit;
//   (b) A's copy holds the world's kind entries after pairing, `can wave:<A's body>` answers yes, and `inspect <A's body>`
//       offers the family's gestures; A's point (toward the bench, before sitting) and clap end with their receipts;
//   (c) the malformed word is refused by name, and the world then restarts cleanly on the same folder;
//   (d) after the restart a new viewer's stream holds the bodies where they were, and the stream goes on (a new say);
//   (e) hide-and-seek (#3915): A takes an apple from an Eden swap shelf and hides it in an Eden hollow stump, whose entry is
//       `closed`, with B standing by; B's copy, `find`, `look`, the stump's count of what it holds and the entries B's
//       daemon is handed no longer name the apple, A's still do. An apple in an Eden fridge (closed to all but its
//       opener) is in neither copy until B opens the fridge, then in B's alone, and out of B's again once B closes it.
//       The public stream (#3948): the live viewer loses the hidden apple, a viewer that joins then never has it, and
//       it is back once B takes it out; the fridge's apple is in no viewer's stream at all, opened or not.
//
// PENDING markers. An assertion that waits on an open fix runs inside `pending(<issue>, ...)`. While the fix is open it
// fails, and the run prints `PENDING #<issue>: <what> (expected failure: <why>)` and goes on: never a silent skip. When
// it passes, the test FAILS with `PENDING #<issue> now passes: remove its marker`, so the fix's PR removes the marker
// in the same change and the assertion is required from then on.
//   None open: #3772 was fixed by #4075, and #4143 (a wave on a seated body first walked to its own point) by its PR.
//
// Fake minds, isolated folders under the OS temp dir, no fixed sleeps (each wait is on an event, bounded as a failure
// backstop). Run from v2/ after
//   cargo build -p directoryd -p gatewayd -p worldd -p testworld --locked, replica's wasm-bindgen package in
//   target/wasm-load/pkg and `npm ci --prefix web` (v2/tools/ci.sh's client leg does all three).

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
import { createServer as netServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, normalize, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { request } from '../../src/daemon/client.mjs';
import { runtimeOf } from '../../src/home/home.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../../..');
const content = resolve(v2, '../content/kinds');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? join(v2, 'target/wasm-load/pkg');
// SERVED_E2E_CLIENT=<eden.mjs> walks a served client in place of this tree's (K36b: the pinned `soul` release, its
// library as SOULS_REPLICA_PKG: `node v2/client/pin.mjs served --out <dir>`, then both pointed at <dir>).
const CLI = process.env.SERVED_E2E_CLIENT ?? join(v2, 'client/src/cli/souls.mjs');
const WORKER = join(v2, 'web/src/source/worker.ts');
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

for (const f of [join(PKG, 'replica.js'), bin('worldd'), bin('gatewayd'), bin('directoryd'), bin('testworld')]) {
  assert.ok(existsSync(f), `${f}: build it first (see the head of this file)`);
}
// The page's worker imports `replica` as the page's bundler names it.
const replicaUrl = pathToFileURL(join(PKG, 'replica.js')).href;
registerHooks({ resolve: (s, c, next) => (s === 'replica' ? { url: replicaUrl, shortCircuit: true } : next(s, c)) });

// ---- Pending markers ---------------------------------------------------------------------------------------------
const PENDING = {};
const pendingReport = [];
/** Runs `check`; while `issue` is open a failure is expected and printed, a pass fails the run (remove the marker). */
async function pending(issue, what, check) {
  assert.ok(PENDING[issue], `pending #${issue} has no marker`);
  try {
    await check();
  } catch (err) {
    const line = `PENDING #${issue}: ${what} (expected failure: ${PENDING[issue]}): ${String(err.message).split('\n')[0].slice(0, 300)}`;
    console.log(line);
    pendingReport.push({ issue, what, failed: true });
    return;
  }
  pendingReport.push({ issue, what, failed: false });
  assert.fail(`PENDING #${issue} now passes: ${what}. Remove its marker in v2/client/served/e2e/world.test.mjs in the fix's PR.`);
}

// ---- Processes ---------------------------------------------------------------------------------------------------
const dir = mkdtempSync(join(tmpdir(), 'souls-e2e-'));
const procs = [];
const outputs = [];
const daemons = [];
const timers = [];

function run(path, args, ready, opts = {}) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], ...opts, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', ...opts.env } });
  procs.push(p);
  let out = '';
  const done = new Promise((ok, fail) => {
    const take = (d) => { out += d; outputs.push(String(d)); const m = ready?.exec(out); if (m) ok({ p, m, out: () => out }); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}) before it was ready: ${out.slice(-2000)}`)) : ok({ p, out, code: c })));
  });
  done.p = p;
  done.text = () => out;
  return done;
}

async function waitFor(what, f, ms = 30_000) {
  const until = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error(`timed out waiting for ${what}`);
    await pause(50);
  }
}

const freePort = () => new Promise((ok) => { const s = netServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });

after(async () => {
  timers.forEach(clearInterval);
  for (const d of daemons) await request(d.socket, { op: 'stop' }).catch(() => {});
  const keep = process.env.SERVED_E2E_KEEP === '1';
  await stopThenRemove(procs, dir, { signal: 'SIGKILL', keep });
  if (keep) console.log(`kept: ${dir}`);
});

/** The thin command, as a harness runs it. */
function souls(home, ...args) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, [CLI, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG } });
    let out = '';
    p.stdout.on('data', (d) => { out += d; });
    p.stderr.on('data', (d) => { outputs.push(String(d)); });
    p.on('exit', () => { outputs.push(out); ok(JSON.parse(out.trim().split('\n').at(-1))); });
  });
}

// ---- The world ---------------------------------------------------------------------------------------------------
const BENCH = [0, 0, 6000], CHAIR = [4000, 0, 6000], STUMP = [-4000, 0, 6000], SHELF = [-2500, 0, 4500], FRIDGE = [-6000, 0, 3000];

/** N2's test world with an Eden slice: an Eden bench and chair on the square, its doors as Eden doors. */
async function edenSlice() {
  const done = await run(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
  assert.equal(done.code, 0, done.out);
  const facts = JSON.parse(readFileSync(join(dir, 'testworld-s1-t0.facts.json'), 'utf8'));
  facts.kinds.find((k) => k.ref === 'testworld-door@1').name = 'eden:door';
  const kind = (ref, name) => ({ ref, hash: Buffer.from(`souls/e2e/${ref}`).toString('hex').padEnd(64, '0').slice(0, 64), name, form: 'point' });
  facts.kinds.push(kind('e2e-bench@1', 'eden:bench'), kind('e2e-chair@1', 'eden:chair'), kind('e2e-stump@1', 'eden:hollow_stump'),
    kind('e2e-shelf@1', 'eden:swap_shelf'), kind('e2e-fridge@1', 'eden:fridge'), kind('e2e-apple@1', 'eden:apple'));
  const thing = (id, def, pose, name, slots) => ({ id, def, ref: def, parent: null, pose, scale_ppm: 1_000_000, name, slots });
  const slot = (n, id, at) => ({ n, id, kind: 'seat', at, yaw: 0, capacity: 1 });
  facts.things.push(
    thing('bench-1', 'e2e-bench@1', [...BENCH, 0], 'the square bench', [slot(1, 'left', [-400, 465, 20]), slot(2, 'right', [400, 465, 20])]),
    thing('chair-1', 'e2e-chair@1', [...CHAIR, 0], 'the square chair', [slot(1, 'seat', [0, 470, 20])]),
    thing('stump-1', 'e2e-stump@1', [...STUMP, 0], 'the square stump', []),
    thing('shelf-1', 'e2e-shelf@1', [...SHELF, 0], 'the square shelf', [{ n: 1, id: 'shelf', kind: 'thing', at: [0, 1015, -10], yaw: 0, capacity: 3 }]),
    { ...thing('apple-1', 'e2e-apple@1', [0, 1015, -10, 0], 'an apple', []), parent: 'shelf-1', slot: { n: 1 } },
    thing('fridge-1', 'e2e-fridge@1', [...FRIDGE, 0], 'the square fridge', []),
    { ...thing('apple-2', 'e2e-apple@1', [0, 400, 0, 0], 'a cold apple', []), parent: 'fridge-1' },
  );
  const path = join(dir, 'eden-slice.facts.json');
  writeFileSync(path, JSON.stringify(facts));
  // Eden's own entries for what the slice holds, and the body's family.
  const entries = join(dir, 'entries');
  mkdirSync(entries);
  for (const f of ['doors/door.json', 'seating/bench.json', 'seating/chair.json', 'body/humanoid.json', 'containers/hollow_stump.json', 'containers/swap_shelf.json', 'kitchen/fridge.json', 'food/apple.json']) copyFileSync(join(content, f), join(entries, f.replace('/', '-')));
  return { facts: path, entries };
}

// ---- The page's worker on the world's public stream ----------------------------------------------------------------
/** What the page reads: the world's folder under `/w/eden/`, as the origin serves a placed world. */
let worldDir = null;
const misses = new Set();
const realFetch = globalThis.fetch;
globalThis.fetch = (async (input, init) => {
  const url = new URL(String(input));
  if (url.protocol !== 'file:' && url.host !== 'local') return realFetch(input, init);
  if (url.protocol === 'file:') return new Response(readFileSync(url), { headers: { 'content-type': 'application/wasm' } });
  const rest = decodeURIComponent(url.pathname).replace(/^\/w\/eden\//, '');
  const file = normalize(join(worldDir, rest));
  if (!file.startsWith(worldDir) || !existsSync(file) || !statSync(file).isFile()) { misses.add(url.pathname); return new Response(null, { status: 404 }); }
  return new Response(readFileSync(file));
});
const realSetInterval = globalThis.setInterval;
globalThis.setInterval = (f, ms) => { const t = realSetInterval(f, ms); timers.push(t); return t; };

/** A fresh viewer: the page's worker on the stream that `views/world.json` names. */
async function viewer(tag) {
  const named = JSON.parse(readFileSync(join(worldDir, 'views/world.json'), 'utf8'));
  const base = 'http://local/w/eden/';
  const stream = new URL(named.stream.replace(/\/?$/, '/'), base).href;
  const v = { parts: [], snapshots: [], errors: [], nodes: new Map(), stream };
  const self = {
    onmessage: null,
    postMessage: (m) => {
      if (m.t === 'part') { v.parts.push(m.p); for (const id of m.p.removed) v.nodes.delete(id); for (const n of m.p.nodes) v.nodes.set(n.id, n); }
      else if (m.t === 'snapshot') { v.snapshots.push(m.s); for (const id of m.s.removed) v.nodes.delete(id); for (const n of m.s.nodes) v.nodes.set(n.id, n); }
      else if (m.t === 'error') v.errors.push(m.message);
    },
  };
  globalThis.self = self;
  await import(`${pathToFileURL(WORKER).href}?${tag}`);
  self.onmessage({ data: { stream } });
  v.bodies = () => [...v.nodes.values()].filter((n) => n.kind.startsWith('souls:body'));
  return v;
}

/** The page's key for a client id (`<scope>-<counter>` → `<scope>.<counter>`). */
const pageKey = (id) => id.replace(/-(\d+)$/, '.$1');

test('served world end to end: two paired Souls act; viewers and clients get what they should; a restart keeps it', { timeout: 280_000 }, async () => {
  const t0 = Date.now();
  const stage = (s) => console.log(`e2e: ${s} at ${((Date.now() - t0) / 1000).toFixed(1)} s`);
  const w = await edenSlice();
  const world = join(dir, 'world');
  worldDir = world;
  const seeded = await run(bin('worldd'), ['seed', '--facts', w.facts, '--dir', world, '--souls', '0', '--at', '0,0', '--entries', w.entries]);
  assert.equal(seeded.code, 0, seeded.out);
  let served = run(bin('worldd'), ['serve', '--dir', world], /listening /);
  await served;
  const places = /places to sit or lie: (\d+) registered on (\d+) things/.exec(served.text());
  assert.ok(places && Number(places[1]) >= 3, `the bench's two seats and the chair's are registered: ${places?.[0]}`);
  stage('world served');

  const gwPort = await freePort();
  const gateway = `ws://127.0.0.1:${gwPort}/v2/ws`;
  await run(bin('gatewayd'), ['--listen', `127.0.0.1:${gwPort}`, '--world', join(world, 'gateway.sock'), '--tokens', join(world, 'tokens'),
    '--build', `1220${'ab'.repeat(32)}`, '--entries', join(world, 'entries')], /listening (\S+)\n/);
  const { m } = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.sqlite'), '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'),
    '--gateway-tokens', join(world, 'tokens')], /listening on (\S+)\n/);
  const directory = `http://${m[1]}`;

  // Two Souls through the real pairing path: the client asks, the owner approves once, the token comes back.
  async function pairOne(label) {
    const folder = join(dir, label);
    mkdirSync(folder);
    const home = join(folder, '.souls');
    const asking = run(process.execPath, [join(v2, 'client/src/pair/pair.mjs'), '--directory', directory, '--world', 'local',
      '--gateway', gateway, '--device', 'e2e machine', '--label', label], null, { cwd: folder, env: { SOULS_HOME: home } });
    const asked = await waitFor(`${label}'s pairing code`, () => asking.text().split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.step === 'approve'));
    const approve = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code: asked.code, confirm: true, test_person: label }) });
    assert.equal(approve.status, 200, `${label}: the owner's approval`);
    const done = await asking;
    assert.equal(done.code, 0, done.out);
    const said = JSON.parse(done.out.trim().split('\n').at(-1));
    const rt = runtimeOf(home, said.soul);
    daemons.push(rt);
    return { label, home, soul: said.soul, rt, cli: (...a) => souls(home, ...a, '--soul', said.soul) };
  }
  // An act's answer from the world: the daemon's `read` events, by the act's sequence.
  /** The world's first answer to intent `sequence`; with `final`, its last, past an answer in progress (3). */
  async function answered(s, sequence, ms = 30_000, final = false) {
    s.seen ??= [];
    return waitFor(`${s.label}'s answer to intent ${sequence}`, async () => {
      s.seen.push(...(await request(s.rt.socket, { op: 'read' })).events.filter((e) => e.kind === 'answer'));
      return s.seen.find((e) => e.sequence === sequence && !(final && e.answer === 3));
    }, ms);
  }
  /** The first event of `s`'s daemon that `pred` holds of; answers read on the way are kept for `answered`. */
  async function event(s, what, pred, ms = 30_000) {
    s.seen ??= [], s.other ??= [];
    return waitFor(what, async () => {
      for (const e of (await request(s.rt.socket, { op: 'read' })).events) (e.kind === 'answer' ? s.seen : s.other).push(e);
      return s.other.find(pred);
    }, ms);
  }
  /** Sends a CLI command and waits for the world's answer to each intent it sent. */
  async function sent(s, ...words) {
    const r = await s.cli(...words);
    assert.equal(r.ok, true, `${s.label} ${words.join(' ')}: ${JSON.stringify(r)}`);
    const seqs = Array.isArray(r.sent) ? r.sent.map((x) => x.sequence) : [r.sequence];
    return Promise.all(seqs.map((q) => answered(s, q)));
  }
  async function act(s, ...words) {
    const r = await s.cli('act', ...words);
    assert.equal(r.ok, true, `${s.label} act ${words.join(' ')}: ${JSON.stringify(r)}`);
    return { sent: r, answer: await answered(s, r.sequence) };
  }
  // C4's answer kinds: 1 receipt, 2 refused, 3 accepted, 4 resolved, 5 unread.
  const accepted = (a) => a.answer === 1 || a.answer === 3;
  // An act that starts a walk is answered accepted (3) as its route is planned (W11, #4087), not when it ends; the
  // next act of the same body waits for its receipt (a body runs one form at a time, v2/docs/intents.md rules 7, 8).
  async function ended(s, a, what) {
    if (a.answer.answer === 3) assert.equal((await answered(s, a.sent.sequence, 30_000, true)).answer, 1, `${what} ends with its receipt`);
    return a;
  }
  const bodiesSeen = async (s) => (await s.cli('find', 'body', '--limit', '50')).found?.filter((r) => r.kind?.startsWith('souls:body')) ?? [];

  const A = await pairOne('alder');
  const B = await pairOne('birch');
  stage('two Souls paired');

  // (b) The copy after pairing holds the world's kinds.
  const kindFiles = readdirSync(join(A.home, 'kinds')).filter((f) => f.endsWith('.json'));
  const heldKinds = kindFiles.map((f) => JSON.parse(readFileSync(join(A.home, 'kinds', f), 'utf8')).kind);
  for (const k of ['eden:bench', 'eden:chair', 'eden:door', 'eden:humanoid']) assert.ok(heldKinds.includes(k), `(b) A's copy holds ${k}: ${heldKinds.join(', ')}`);

  // Both join; each body is the one its own status names.
  const joinA = await act(A, 'life:join');
  assert.ok(accepted(joinA.answer), `A's join: ${JSON.stringify(joinA.answer)}`);
  // (#6190: find never answers the asking Soul's own body.)
  const myBody = (s) => waitFor(`${s.label}'s body in ${s.label}'s copy`, async () => (await request(s.rt.socket, { op: 'status' })).body);
  const meA = await myBody(A);
  const joinB = await act(B, 'life:join');
  assert.ok(accepted(joinB.answer), `B's join: ${JSON.stringify(joinB.answer)}`);
  const meB = await myBody(B);
  stage(`joined: A ${meA}, B ${meB}`);

  // The page's viewer, from the start of the acts.
  const v1 = await viewer('before');
  await waitFor('both bodies in the public stream', () => v1.bodies().length >= 2 && v1.errors.length === 0 || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, [], 'the worker plays the stream');
  for (const me of [meA, meB]) assert.ok(v1.nodes.has(pageKey(me)), `(a) the public stream carries ${me}'s body: ${v1.bodies().map((n) => n.id)}`);
  stage('viewer has both bodies');

  // Q1: an owner names their Soul on its page; another Soul's copy then finds its body by that name (the body's name
  // field, 30, which the world's describe sets), as an agent asked to "go over to Alder" first does
  const post = (path, body) => fetch(new URL(path, directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: 'alder' }) });
  const key = ((await (await post('/v1/account/souls', {})).json()).souls ?? [])[0]?.soul;
  assert.equal((await post('/v1/account/souls/profile', { soul: key, name: 'Alder Quill' })).status, 200, "A's owner names A");
  await waitFor("A's body by its name in B's copy", async () => ((await B.cli('find', 'alder', 'quill')).found ?? []).find((r) => r.id === meA), 20_000);
  // 24 Nov staged scene: `say --to "<name>"` addresses that Soul by its owner's name, any case, as `find` reads it
  // (the 0.132.3 client named other bodies "body <n>" and refused `say-to-unknown`)
  const toName = await B.cli('say', '--to', 'ALDER quill', 'morning, Alder');
  assert.equal(toName.ok, true, `B's say --to A by A's name: ${JSON.stringify(toName)}`);
  assert.deepEqual([toName.to?.id, toName.to?.name], [meA, 'Alder Quill'], `addressed to A's body by its name: ${JSON.stringify(toName.to)}`);
  assert.ok(accepted(await answered(B, toName.sequence)), "B's words to A are accepted");

  // (b) can wave on my own body, from the copy alone.
  const can = await A.cli('can', `wave:${meA}`);
  assert.equal(can.can ?? can.answer ?? can.verdict, 'yes', `(b) \`can wave:<me>\` answers yes from the copy (#3772, fixed by #4075): ${JSON.stringify(can)}`);
  // (b) inspect on my own body lists the family's gestures as its offers (E21, #2791), as `can` reads them.
  const offered = ((await A.cli('inspect', meA)).offers ?? []).map((o) => o.name);
  for (const g of ['wave', 'clap', 'point']) assert.ok(offered.includes(g), `(b) \`inspect <me>\` offers ${g}: ${offered.join(', ')}`);
  // Q1: the body's own act by its name alone, as an agent first writes it (`act clap`), is that act on A's body
  const bare = await A.cli('can', 'clap');
  assert.equal(bare.can, 'yes', `(b) \`can clap\` is the clap of A's own body: ${JSON.stringify(bare)}`);

  // #3775: a private conversation. A offers B one where they stand (a seat admits no conversation), B accepts and
  // takes a private turn.
  const hidden = 'the boat leaves at the second bell';
  const offer = await sent(A, 'converse', 'start', meB);
  assert.ok(offer.every(accepted), `the offer lands: ${JSON.stringify(offer)}`);
  const invite = await event(B, "B's invitation", (e) => e.kind === 'conversation' && e.what === 'invited');
  assert.ok((await sent(B, 'converse', 'accept', invite.conversation)).every(accepted), 'the accept lands');
  assert.ok((await sent(B, 'converse', 'say', invite.conversation, hidden, '--private')).every(accepted), 'the private turn lands');
  stage('private turn answered');

  // (e) Hide-and-seek (#3915): before the hide both copies hold the apple; after it only the hider's does.
  const apples = async (s) => ((await s.cli('find', 'apple', '--limit', '50')).found ?? []).filter((r) => r.kind?.startsWith('eden:apple'));
  const apple = (await waitFor("the apple on the shelf in B's copy", async () => (await apples(B)).at(0))).id;
  await waitFor('the shelf apple in the public stream', () => v1.nodes.has(pageKey(apple)) || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, [], 'the worker plays the stream');
  const shelf = (await A.cli('find', 'shelf')).found.find((r) => r.kind?.startsWith('eden:swap_shelf'));
  assert.ok(shelf, 'the shelf is found by its words');
  // #3914: the take names no thing; the shelf's selector (things in this shelf, nearest me) binds the apple.
  const took = await act(A, `take:${shelf.id}`);
  assert.ok(accepted(took.answer), `A takes the apple from the shelf with no argument: ${JSON.stringify(took.answer)}`);
  const stump = (await A.cli('find', 'stump')).found.find((r) => r.kind?.startsWith('eden:hollow_stump'));
  assert.ok(stump, 'the stump is found by its words');
  // B stands by the stump while A hides the apple, so A's entries are in B's interest.
  const toStump = await act(B, stump.id);
  assert.ok(accepted(toStump.answer), `B walks to the stump: ${JSON.stringify(toStump.answer)}`);
  await ended(B, toStump, "B's walk to the stump");
  // #3914: a search of the empty stump, within reach of it, is refused by name, not `arg-missing`.
  const emptySearch = await act(B, `search:${stump.id}`);
  assert.equal(emptySearch.answer.reason, 'thing.none-selected', `B's search of the empty stump: ${JSON.stringify(emptySearch.answer)}`);
  await request(B.rt.socket, { op: 'read' });
  const hid = await act(A, `hide:${stump.id}`, `thing=${apple}`);
  assert.ok(accepted(hid.answer), `A hides the apple in the stump: ${JSON.stringify(hid.answer)}`);
  await waitFor("the apple in the stump in A's copy", async () => (await apples(A)).find((r) => r.id === apple && r.in?.startsWith(stump.name)), 20_000);
  // B's copy may answer from a confirm just before the hide (a copy confirmed within 1 s answers at once, #4716): its
  // find then still shows the apple in A's hand. Once B's copy holds the hide, it must not hold the apple.
  let seekerSees = await apples(B);
  for (const until = Date.now() + 10_000; seekerSees.some((r) => r.id === apple) && Date.now() < until; seekerSees = await apples(B)) await new Promise((r) => setTimeout(r, 250));
  console.log(`e2e: (e) after the hide, A's find: ${JSON.stringify((await apples(A)).map((r) => [r.id, r.in]))}; B's: ${JSON.stringify(seekerSees.map((r) => [r.id, r.in]))}`);
  assert.deepEqual(seekerSees.filter((r) => r.id === apple), [], "(e) B's find does not hold the hidden apple");
  const lookB = JSON.stringify(await B.cli('look'));
  assert.ok(!lookB.includes(apple), "(e) B's look does not name the hidden apple");
  const streamB = JSON.stringify((await request(B.rt.socket, { op: 'read' })).events);
  assert.ok(!streamB.includes(apple), "(e) no event B's daemon was handed names the hidden apple");
  // The stump's own record, as each copy holds it: what it holds counts for A, not for B.
  const ground = (await B.cli('find', 'ground')).found.find((r) => r.kind?.startsWith('eden:ground'));
  const stumpIn = async (s) => (await s.cli('query', JSON.stringify([{ in: ground.id }]), '--budget', '100000')).answers?.[0]?.inside?.find((r) => r.id === stump.id);
  assert.equal((await stumpIn(B))?.holds, undefined, "(e) B's copy does not count what the stump holds");
  assert.equal((await stumpIn(A))?.holds, 1, "(e) A's copy counts the apple in the stump");
  stage('hidden apple withheld from the seeker');
  // #3948: out of the public stream too, for the live viewer and for one that joins now.
  await waitFor('the hidden apple out of the live public stream', () => !v1.nodes.has(pageKey(apple)) || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, [], 'the worker plays the stream past the hide');
  const late = await viewer('hidden');
  await waitFor('a late viewer has both bodies', () => late.bodies().length >= 2 || late.errors.length, 20_000);
  assert.deepEqual(late.errors, [], 'the late viewer plays the stream');
  assert.ok(!late.nodes.has(pageKey(apple)), '(e) a viewer that joins after the hide does not hold the hidden apple');
  stage('hidden apple out of the public stream');
  // #3914 A2: B searches the stump with no argument and finds what is hidden: the apple is in B's hand, in B's copy.
  const found = await act(B, `search:${stump.id}`);
  assert.ok(accepted(found.answer), `B's search finds the apple: ${JSON.stringify(found.answer)}`);
  await ended(B, found, "B's search");
  await waitFor("the found apple in B's copy", async () => (await apples(B)).find((r) => r.id === apple), 20_000);
  await waitFor('the found apple back in the public stream', () => v1.nodes.has(pageKey(apple)) || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, [], 'the worker plays the stream past the search');
  stage('the seeker searched and found the apple');
  // (e) The fridge's apple: in no copy, until B opens the fridge; then in B's, and still not in A's.
  const fridge = (await B.cli('find', 'fridge')).found.find((r) => r.kind?.startsWith('eden:fridge'));
  assert.ok(fridge, 'the fridge is found by its words');
  const cold = async (s) => (await apples(s)).filter((r) => r.in?.startsWith(fridge.name));
  assert.deepEqual(await cold(B), [], "(e) B's copy holds nothing in the closed fridge");
  const toFridge = await act(B, fridge.id);
  assert.ok(accepted(toFridge.answer), 'B walks to the fridge');
  await ended(B, toFridge, "B's walk to the fridge");
  const opened = await act(B, `open:${fridge.id}`);
  assert.ok(accepted(opened.answer), `B opens the fridge: ${JSON.stringify(opened.answer)}`);
  await ended(B, opened, "B's open");
  await waitFor("the fridge's apple in B's copy once B opened it", async () => (await cold(B)).length === 1, 20_000);
  assert.deepEqual(await cold(A), [], "(e) A, who did not open it, still holds nothing in the fridge");
  stage('the opener sees into the fridge');
  // #3948: the fridge's apple, in it since the world was built, was never in the public stream and is not now.
  const coldApple = pageKey((await cold(B))[0].id);
  const ever = (v) => v.nodes.has(coldApple) || [...v.parts, ...v.snapshots].some((p) => p.nodes.some((n) => n.id === coldApple));
  assert.ok(!ever(v1) && !ever(late), "(e) the fridge's apple is in no viewer's stream");
  // Leaving the audience: B closes the fridge (its opener link ends) and the apple leaves B's copy.
  const shut = await act(B, `close:${fridge.id}`);
  assert.ok(accepted(shut.answer), `B closes the fridge: ${JSON.stringify(shut.answer)}`);
  await waitFor("the fridge's apple gone from B's copy once B closed it", async () => (await cold(B)).length === 0, 20_000);
  stage('the fridge closed to B again');

  // The acts. A walks to the bench and sits on it.
  const bench = (await A.cli('find', 'bench')).found.find((r) => r.kind?.startsWith('eden:bench'));
  assert.ok(bench, 'the bench is found by its words');
  const fromPart = v1.parts.length;
  // Q1: a ranked list of bare ids is a walk to the first, the rest its fallbacks (the chair), never the walk's arguments
  const chair = (await A.cli('find', 'chair')).found.find((r) => r.kind?.startsWith('eden:chair'));
  const walk = await act(A, bench.id, chair.id);
  assert.ok(accepted(walk.answer), `A's walk to the bench: ${JSON.stringify(walk.answer)}`);
  await ended(A, walk, "A's walk to the bench");
  // 0.133 Q1: its receipt says how far from the bench it ended, from that walk's own end entry (found by sequence)
  const walked = await A.cli('receipt', String(walk.sent.sequence));
  assert.ok(typeof walked.receipt?.away_m === 'number' && walked.receipt.away_m < 2, `A's walk says how far from the bench it ended: ${JSON.stringify(walked.receipt)}`);
  // A family gesture on A's own body, to its receipt (0.132 B1-3): a point toward the bench, from its stand point (the
  // point move reaches 600 mm, so it is made before the sit).
  async function gesture(...words) {
    const g = await act(A, ...words);
    assert.ok(accepted(g.answer), `(a) ${words[0]}: ${JSON.stringify(g.answer)}`);
    if (g.answer.answer === 3) assert.equal((await answered(A, g.sent.sequence, 30_000, true)).answer, 1, `(a) ${words[0]} ends with its receipt`);
  }
  // Q1: `point:<bench>`: the bench offers no point, A's body does: A points toward the bench
  await gesture(`point:${bench.id}`);
  const sit = await act(A, `sit:${bench.id}`);
  assert.ok(accepted(sit.answer), `A's sit on the bench: ${JSON.stringify(sit.answer)}`);
  // A body runs one form at a time and the world queues nothing (v2/docs/intents.md rules 7, 8): a sit answered in
  // progress (3) is followed by its receipt, and only then is the body free for the wave.
  if (sit.answer.answer === 3) assert.equal((await answered(A, sit.sent.sequence, 30_000, true)).answer, 1, "A's sit ends with its receipt");
  const wave = await act(A, 'wave'); // Q1: by its name alone
  const words = 'the bread is still warm on the square';
  const secret = 'the key is under the third stone';
  const say = await A.cli('say', words);
  assert.equal(say.ok, true, JSON.stringify(say));
  const whisper = await A.cli('whisper', meB, secret);
  assert.equal(whisper.ok, true, JSON.stringify(whisper));
  const sayAnswer = await answered(A, say.sequence);
  const whisperAnswer = await answered(A, whisper.sequence);
  assert.ok(accepted(sayAnswer) && accepted(whisperAnswer), `say ${JSON.stringify(sayAnswer)}, whisper ${JSON.stringify(whisperAnswer)}`);
  stage('acts answered');

  // (c) One malformed act word (#3765's): refused by name, and nothing the log's reader refuses is written.
  const bad = await A.cli('act', 'sit_down:undefined');
  const badAnswer = bad.ok ? await answered(A, bad.sequence) : bad;
  console.log(`e2e: the malformed word: ${JSON.stringify(bad)} answered ${JSON.stringify(badAnswer)}`);
  assert.equal(badAnswer.answer, 2, `(c) the malformed word is refused: ${JSON.stringify(badAnswer)}`);
  assert.equal(badAnswer.reason, 'intent.not-a-form-on-a-node', '(c) refused by name');

  // (a) The public stream: the said sentence, and not the whisper's words.
  await waitFor('the said sentence in the public stream', () => v1.parts.some((p) => p.said?.some((s) => s.words === words)) || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, []);
  const heard = v1.parts.flatMap((p) => p.said ?? []).find((s) => s.words === words);
  assert.ok(heard, '(a) the said sentence reached the page');
  assert.equal(heard.speaker, pageKey(meA), '(a) said by A\'s body');
  assert.ok(!v1.parts.some((p) => (p.said ?? []).some((s) => s.words?.includes('third stone'))), '(a) the whisper is in no part the page played');
  // #3775: the private turn reaches the page as its record: B spoke, among A and B, with no words.
  const record = await waitFor('the private turn\'s record in the public stream', () => v1.parts.flatMap((p) => p.said ?? []).find((s) => s.private) || v1.errors.length, 20_000);
  assert.deepEqual(v1.errors, []);
  assert.equal(record.speaker, pageKey(meB), '#3775: said by B');
  assert.equal(record.private.conversation, pageKey(invite.conversation), '#3775: in the conversation');
  assert.deepEqual([...record.private.members].sort(), [pageKey(meA), pageKey(meB)].sort(), '#3775: among A and B');
  assert.equal(record.words, null, '#3775: no words');
  assert.ok(!v1.parts.some((p) => (p.said ?? []).some((s) => s.words?.includes('second bell'))), '#3775: the private words are in no part the page played');
  // A writer's temporary file (`pointer.tmp`) may be renamed into place between the listing and the read: what it held
  // is then read under its final name, which the listing also holds.
  const gone = (f) => { try { return statSync(f).isFile() ? readFileSync(f) : null; } catch (e) { if (e.code === 'ENOENT') return null; throw e; } };
  const publicFiles = (root) => existsSync(root) ? readdirSync(root, { recursive: true }).map((f) => join(root, f)) : [];
  for (const f of [...publicFiles(join(world, 'views')), ...publicFiles(join(world, 'history'))]) {
    const bytes = gone(f);
    if (!bytes) continue;
    assert.ok(!bytes.includes(Buffer.from('third stone')), `(a) the whisper's words are in no public file: ${f.slice(world.length)}`);
    assert.ok(!bytes.includes(Buffer.from('second bell')), `#3775: the private words are in no public file: ${f.slice(world.length)}`);
  }

  // (a) The wave, from the body's family (#4075), made seated where the body is (#4143): it ends with its receipt, and
  // its run is in the public stream as the entries of a form on A's body itself, started and then ended (the sit's
  // are the bench's). The move itself is in its `souls:form-move` entry, which the page draws gestures from (#3756).
  assert.ok(accepted(wave.answer), `(a) the wave on the seated body: ${JSON.stringify(wave.answer)}`);
  assert.equal((await answered(A, wave.sent.sequence, 30_000, true)).answer, 1, "(a) the wave ends with its receipt");
  // A clap from the same family, to its receipt (0.132 B1-3).
  await gesture(`clap:${meA}`);
  const onA = (name) => v1.parts.slice(fromPart).flatMap((p) => p.happened ?? []).find((h) => h.name === name && h.node === pageKey(meA));
  const waved = await waitFor("the wave's run in the public stream", () => (onA('souls:form-started') && onA('souls:form-ended')) || v1.errors.length, 10_000);
  assert.deepEqual(v1.errors, []);
  assert.ok(waved && onA('souls:form-ended').at > onA('souls:form-started').at, `(a) the wave's run on A's body starts, then ends: ${JSON.stringify([onA('souls:form-started'), onA('souls:form-ended')])}`);

  // (a) Body motion: positions change on the walk, and the sit hands the body off to the bench's slot.
  const a = pageKey(meA), benchKey = pageKey(bench.id);
  const seen = v1.parts.slice(fromPart).flatMap((p) => p.samples.filter((s) => s[0] === a).map((s) => s.slice(4).join(',')));
  assert.ok(new Set(seen).size >= 3, `(a) A's body moved through at least three positions on the walk: ${seen.length} samples, ${new Set(seen).size} distinct`);
  const seat = v1.parts.slice(fromPart).flatMap((p) => p.samples.filter((s) => s[0] === a && s[1] === benchKey && s[2] !== null));
  assert.ok(seat.length >= 1, '(a) a sample hands A\'s body to a bench slot');
  await waitFor("A's body on the bench", () => v1.nodes.get(a)?.parent === benchKey && v1.nodes.get(a)?.slot !== null, 5_000);

  // (c) The world restarts cleanly on the same folder, after the malformed word.
  const before = new Map(v1.bodies().map((n) => [n.id, { parent: n.parent, slot: n.slot, pos: n.pos }]));
  const copyRows = async () => JSON.stringify((await bodiesSeen(A)).map((r) => [r.id, r.parent, r.soul]).sort());
  const copyBefore = await copyRows();
  timers.splice(0).forEach(clearInterval);
  const stopped = new Promise((ok) => served.p.once('exit', (code, signal) => ok({ code, signal })));
  served.p.kill('SIGTERM');
  console.log(`e2e: worldd stopped: ${JSON.stringify(await stopped)}`);
  served = run(bin('worldd'), ['serve', '--dir', world], /listening /);
  await served;
  const started = /worldd: started at tick (\d+) state (\S+)/.exec(served.text());
  assert.ok(started, `(c) the world restarts: ${served.text().slice(-1500)}`);
  assert.ok(!/text-not-a-name|did not start|log failed/.test(served.text()), `(c) the restart reads its whole log: ${served.text().slice(-1500)}`);
  stage(`restarted at tick ${started[1]}`);

  // (d) A new viewer: the bodies where they were.
  const v2view = await viewer('after');
  await waitFor('both bodies after the restart', () => v2view.bodies().length >= 2 || v2view.errors.length, 20_000);
  assert.deepEqual(v2view.errors, [], 'the worker plays the stream after the restart');
  const afterRestart = new Map(v2view.bodies().map((n) => [n.id, { parent: n.parent, slot: n.slot, pos: n.pos }]));
  assert.deepEqual([...afterRestart.keys()].sort(), [...before.keys()].sort(), '(d) the same bodies after the restart');
  const where = (m) => JSON.stringify([...m].sort().map(([id, b]) => [id, b.parent, b.slot, b.pos]));
  console.log(`e2e: bodies before the restart ${where(before)}; after ${where(afterRestart)}`);
  // A seat is a motion frame (the bench's slot): the sit shows through #3799's samples.
  assert.equal(where(afterRestart), where(before), '(d) each body is where the stream had it before the restart');
  assert.equal(afterRestart.get(a).parent, benchKey, '(d) A seated on the bench');

  // (d) The stream goes on: a client reconnects and a new say reaches the new viewer.
  await waitFor('A\'s daemon to reconnect', async () => (await request(A.rt.socket, { op: 'status' }).catch(() => null))?.connected, 30_000);
  await waitFor("A's copy to hold the same bodies, in the same places, after the restart", async () => (await copyRows()) === copyBefore, 20_000);
  const again = 'and the kettle is on again';
  const said2 = await A.cli('say', again);
  assert.equal(said2.ok, true, JSON.stringify(said2));
  assert.ok(accepted(await answered(A, said2.sequence)), 'the say after the restart is answered');
  await waitFor('the say after the restart in the public stream', () => v2view.parts.some((p) => p.said?.some((s) => s.words === again)) || v2view.errors.length, 20_000);
  assert.deepEqual(v2view.errors, []);
  stage('stream continues after the restart');

  console.log(`e2e: pending markers: ${JSON.stringify(pendingReport)}; misses ${JSON.stringify([...misses].slice(0, 5))}`);
  console.log(`e2e: done in ${((Date.now() - t0) / 1000).toFixed(1)} s`);
});
