#!/usr/bin/env node
// The search runner (Soul client tranche, K06, #6056): every query of the test set (`queries.json`, K02) asked of a
// Soul's own background process in a local world, scored as the README here defines it.
//
//   node tools/client-eval/search/run.mjs [--world eden|mars|hamlet[,...]] [--write <results.json>] [--show-held] [--keep] [--add <addition.json>] [--by-name]
//
// `--add`: the world's creator first adds those kinds and things (../library-growth/addition.mjs, #8645; with --world eden).
// `--by-name`: for two runs to be compared with each other on a world that has changed since the set was frozen (its facts
// hash and its ids are then others): each accepted thing is found again by its name, and a query with one that cannot be
// is left out and named. Its scores are not the set's: never compare them with baseline.json, or `--write` one there.
// Each world is built from its template the way the README says (the exporter, `worldd seed`), checked to be the
// world the set was written for (the facts file's hash, and every accepted id naming the row the set says), served
// with a gateway and a directory as the client's served-world test starts them (`v2/client/served/e2e/world.test.mjs`),
// and one test Soul is paired through the directory's test sign-in. Its daemon is started by the thin command
// (`souls.mjs status`), and each query is the thin command's own request (`{op: 'find', words}`, as `souls.mjs find
// <words>` sends it) on that daemon's socket, which answers it with `find` (the client's `src/find/find.mjs`) over its
// copy's rows (`rowsOf`). Nothing here imports from v2/ (the scrub guard's rule): its programs are run, and the
// daemon's socket is spoken to as the thin command speaks to it, one JSON line each way.
//
// Time is the round trip of that request to the daemon: the time an agent waits for `find`, which holds the time
// `find` takes inside the daemon and the copy's freshness check against the local world beside it, so it is at most
// that much above the README's measure. The median of five asks after the scored one; the first ask of the run is cold.
//
// The engine's programs come from V2_BIN and V2_REPLICA_PKG when set, else the engine-build tool's `--env` answer
// (the machine's shared build of this checkout's engine; built once if the machine has none). Fake minds, a new
// folder under the OS temp folder that is removed at the end (`--keep` keeps it), nothing on the network but the local world.
// Failures print for the tuning set; the held-out third prints its measures only (`--show-held` prints its failures).
import { createHash, randomBytes } from 'node:crypto';
import { spawn } from 'node:child_process';
import { appendFileSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createConnection, createServer as netServer } from 'node:net';
import { cpus, loadavg, tmpdir } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';
import { seatClient } from '../../playtest/arena/new-engine/seat.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, '../../..');
const v2 = join(repo, 'v2');
export const SET = JSON.parse(readFileSync(join(here, 'queries.json'), 'utf8'));

// ---- Scoring (pure) ------------------------------------------------------------------------------------------------

/** A row's scale (README, "Wrong scale"): its own field once rows carry one, else `region` for the world's regions and
 *  root, else what `scaleOfKind` says for its kind without the namespace, else `thing`. */
export function scaleOf(row, world, scaleOfKind = SET.scaleOfKind) {
  if (!row) return null;
  if (row.scale) return row.scale;
  if (row.root || (world.regions ?? []).includes(row.id)) return 'region';
  const k = String(row.kind ?? '').replace(/@.*$/, '').replace(/^.*:/, '');
  for (const [scale, kinds] of Object.entries(scaleOfKind)) if (kinds.includes(k)) return scale;
  return 'thing';
}

/** One query's outcome from the ids `found` gave, in order (`rowOf(id)` → the row, for its scale). */
export function judge(q, found, world, rowOf = () => null) {
  const ok = new Set(q.accept.filter((a) => a.id).map((a) => a.id)), first = found[0];
  if (q.expect === 'none') return { top1: found.length === 0, top3: found.length === 0, falseHit: found.length > 0 };
  const top1 = first !== undefined && ok.has(first);
  const inThree = new Set(found.slice(0, 3).filter((id) => ok.has(id)));
  const top3 = q.expect === 'several' ? inThree.size >= (q.want ?? 1) : inThree.size > 0;
  const wrongScale = first !== undefined && !top1 && scaleOf(rowOf(first), world) !== q.scale;
  return { top1, top3, wrongScale, falseNone: found.length === 0 };
}

const median = (xs) => { const s = [...xs].sort((a, b) => a - b); return s.length ? (s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2) : null; };
/** The nearest-rank percentile. */
const pct = (xs, p) => { const s = [...xs].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.ceil((p / 100) * s.length) - 1)] : null; };
const share = (n, of) => ({ n, of, share: of ? Math.round((1000 * n) / of) / 10 : null });

/** The measures over `results` (each `{q, outcome, ms}`): README, "The score". */
export function measures(results) {
  const all = results.length, ask = results.filter((r) => r.q.expect !== 'none'), none = results.filter((r) => r.q.expect === 'none');
  const ms = results.map((r) => r.ms).filter((x) => typeof x === 'number');
  return {
    queries: all,
    top1: share(results.filter((r) => r.outcome.top1).length, all),
    top3: share(results.filter((r) => r.outcome.top3).length, all),
    wrongScale: share(ask.filter((r) => r.outcome.wrongScale).length, ask.length),
    falseNone: share(ask.filter((r) => r.outcome.falseNone).length, ask.length),
    falseHit: share(none.filter((r) => r.outcome.falseHit).length, none.length),
    ms: { median: round(median(ms)), p95: round(pct(ms, 95)) },
  };
}
const round = (x) => (x === null ? null : Math.round(x * 100) / 100);

/** Whether query `q` still waits for a creator's label: it names a task its world's labels script does not give. */
export const waits = (q, world) => Boolean(q.needs) && !q.needs.tasks.every((t) => (world?.labels?.gives ?? []).includes(t));

/** Per set (`tune`, `held`): the measures, beneath them per world, class and scale, and the waiting queries apart. */
export function report(results) {
  const out = {}, isWaiting = (r) => r.waiting ?? Boolean(r.q.needs);
  for (const set of ['tune', 'held']) {
    const inSet = results.filter((r) => r.q.set === set), counted = inSet.filter((r) => !isWaiting(r)), waiting = inSet.filter(isWaiting);
    const by = (key) => Object.fromEntries([...new Set(counted.map((r) => r.q[key]))].sort().map((k) => [k, measures(counted.filter((r) => r.q[key] === k))]));
    out[set] = { ...measures(counted), world: by('world'), class: by('class'), scale: by('scale'), waiting: { queries: waiting.length, passing: waiting.filter((r) => r.outcome.top1).length } };
  }
  return out;
}

// ---- Printing ------------------------------------------------------------------------------------------------------

const pc = (s) => (s.of ? `${s.share}% (${s.n} of ${s.of})` : '-');
function lineOf(name, m) {
  return `${name.padEnd(13)} top-1 ${pc(m.top1).padEnd(18)} top-3 ${pc(m.top3).padEnd(18)} wrong scale ${pc(m.wrongScale).padEnd(16)} false none ${pc(m.falseNone).padEnd(16)} false hit ${pc(m.falseHit).padEnd(14)} ms p50 ${m.ms.median} p95 ${m.ms.p95}`;
}
export function printed(rep) {
  const lines = [];
  for (const [set, r] of Object.entries(rep)) {
    lines.push('', `${set === 'tune' ? 'Tuning set' : 'Held-out third'} (${r.queries} scored, ${r.waiting.queries} waiting for a creator's label, ${r.waiting.passing} of them pass)`);
    lines.push(lineOf('all', r));
    for (const key of ['world', 'class', 'scale']) { lines.push(`  by ${key}`); for (const [k, m] of Object.entries(r[key])) lines.push('  ' + lineOf(k, m)); }
  }
  return lines.join('\n');
}
/** What was asked, what came back and what was expected. */
export function failure(r) {
  const want = r.q.expect === 'none' ? 'nothing' : r.q.accept.map((a) => a.name ?? `label ${JSON.stringify(a.label)}`).join(' | ') + (r.q.expect === 'several' ? ` (${r.q.want} of them in the first three)` : '');
  const got = r.found.length ? r.found.slice(0, 3).map((f) => `${f.name} [${f.kind}${f.scale ? ', ' + f.scale : ''}]`).join(' | ') : 'nothing';
  return `${r.q.id} ${r.q.world} ${r.q.class}/${r.q.scale}: asked "${r.q.q}"\n    got      ${got}\n    expected ${want}`;
}

// ---- The world -----------------------------------------------------------------------------------------------------

const procs = [];
function run(path, args, ready, opts = {}) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], ...opts, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', ...opts.env } });
  procs.push(p);
  let out = '';
  const done = new Promise((ok, fail) => {
    const take = (d) => { out += d; const m = ready?.exec(out); if (m) ok({ p, m }); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    p.on('exit', (c) => (ready ? fail(new Error(`${path} ended (${c}) before it was ready: ${out.slice(-2000)}`)) : ok({ p, out, code: c })));
  });
  done.text = () => out;
  return done;
}
const freePort = () => new Promise((ok) => { const s = netServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
async function waitFor(what, f, ms) {
  for (const until = Date.now() + ms; ;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error(`timed out waiting for ${what}`);
    await pause(100);
  }
}

/** Stops each process (TERM, KILL after 15 s, as the repository's teardown does: a stopped worldd backs up its
 *  stream for up to 8 s) and resolves once each has ended. */
const stopAll = (ps) => Promise.all(ps.map((p) => new Promise((done) => {
  if (p.exitCode !== null || p.signalCode !== null) return done();
  const hard = setTimeout(() => p.kill('SIGKILL'), 15_000), last = setTimeout(done, 20_000);
  p.once('exit', () => { clearTimeout(hard); clearTimeout(last); done(); });
  p.kill('SIGTERM');
})));

/** The engine's programs and replica's package: V2_BIN / V2_REPLICA_PKG, else the machine's shared build, as the
 *  engine-build tool's `--env` answer names them. */
async function engine() {
  if (process.env.V2_BIN && process.env.V2_REPLICA_PKG) return { bin: process.env.V2_BIN, pkg: process.env.V2_REPLICA_PKG };
  const built = await run(process.execPath, [join(v2, 'tools/dev/engine-build.mjs'), '--env'], null, { cwd: repo, env: { ...process.env } });
  const env = Object.fromEntries(built.out.split('\n').map((l) => /^(V2_BIN|V2_REPLICA_PKG)=(.+)$/.exec(l)).filter(Boolean).map((m) => [m[1], m[2]]));
  if (built.code !== 0 || !env.V2_BIN) throw new Error(`the engine build failed: ${built.out.slice(-1000)}`);
  return { bin: env.V2_BIN, pkg: env.V2_REPLICA_PKG };
}

/** One request to a Soul's daemon on its socket and its one-line answer, as the thin command sends it. A socket path
 *  past about 100 bytes is reached from its folder by its bare name (the client does the same). */
function request(socket, req, ms) {
  return new Promise((ok, fail) => {
    const was = process.cwd();
    let c;
    if (Buffer.byteLength(socket) <= 100) c = createConnection(socket);
    else { process.chdir(dirname(socket)); try { c = createConnection(`./${basename(socket)}`); } finally { process.chdir(was); } }
    let buf = '';
    const timer = setTimeout(() => { c.destroy(); fail(new Error(`the daemon did not answer ${req.op} in ${ms} ms`)); }, ms);
    c.on('connect', () => c.write(JSON.stringify(req) + '\n'));
    c.on('data', (d) => { buf += d; const k = buf.indexOf('\n'); if (k >= 0) { clearTimeout(timer); c.end(); ok(JSON.parse(buf.slice(0, k))); } });
    c.on('error', (e) => { clearTimeout(timer); fail(e); });
  });
}

/** #8645: the addition of `file` made by the creator of `godHome`, through the creator's own command. */
async function added(file, { dir, w, godHome, pkg }) {
  const { addTo } = await import('../library-growth/addition.mjs'), { god } = await seatClient();
  mkdirSync(join(godHome, 'kinds'), { recursive: true });
  copyFileSync(join(w, 'world.kinds'), join(godHome, 'kinds', 'local.kinds'));
  await addTo(async (...words) => {
    const r = await run(process.execPath, [god, ...words], null, { env: { SOULS_HOME: godHome, SOULS_REPLICA_PKG: pkg, HOME: dir } });
    return JSON.parse(r.out.trim().split('\n').at(-1) || '{}');
  }, file, { dir });
}

/** Builds, checks, serves and pairs one world; → `{ask(req), rows: Map id → {id, name, kind, root}, stop()}`. */
async function served(name, world, dir, { bin, pkg }, { add = null, byName = false } = {}) {
  mkdirSync(dir, { recursive: true });
  const facts = join(dir, 'facts.json');
  const exported = await run(process.execPath, [join(v2, 'tools/import-eden/export/export.ts'), '--template', world.template, '--map', world.map, '--out', facts], null, { cwd: repo });
  if (exported.code !== 0) throw new Error(`${name}: the export failed: ${exported.out.slice(-1000)}`);
  const sha = createHash('sha256').update(readFileSync(facts)).digest('hex');
  if (sha !== world.factsSha256 && !byName) throw new Error(`${name}: not the world the set was written for (facts ${sha.slice(0, 12)}, the set's ${world.factsSha256.slice(0, 12)}): update the set in its own change`);
  const w = join(dir, 'world');
  // A world with a labels script (`labels.script`) gets a creator, who runs it before the Soul is paired.
  const creator = world.labels || add ? `${randomBytes(16).toString('hex')}-1` : null, godToken = creator && `creator-${creator}.${randomBytes(32).toString('hex')}`;
  const seeded = await run(join(bin, 'worldd'), ['seed', '--facts', facts, '--dir', w, '--souls', '0', '--at', '0,0', '--entries', join(repo, 'content/kinds'), ...(creator ? ['--creator', creator] : [])]);
  if (seeded.code !== 0) throw new Error(`${name}: worldd seed failed: ${seeded.out.slice(-1000)}`);
  if (creator) appendFileSync(join(w, 'tokens'), `creator-${creator} ${createHash('sha256').update(godToken).digest('hex')}\n`);
  await run(join(bin, 'worldd'), ['serve', '--dir', w], /listening /);
  const gw = await freePort();
  await run(join(bin, 'gatewayd'), ['--listen', `127.0.0.1:${gw}`, '--world', join(w, 'gateway.sock'), '--tokens', join(w, 'tokens'),
    '--build', `1220${'ab'.repeat(32)}`, '--entries', join(w, 'entries')], /listening (\S+)\n/);
  const godHome = creator && join(dir, 'creator', '.souls');
  if (creator) {
    mkdirSync(godHome, { recursive: true });
    writeFileSync(join(godHome, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://127.0.0.1:${gw}/v2/ws` } } }));
    writeFileSync(join(godHome, 'credentials.json'), JSON.stringify({ souls: { [`c_${creator}`]: { local: { token: godToken } } } }), { mode: 0o600 });
    if (add) await added(add, { dir, w, godHome, pkg });
    const labelled = !world.labels ? { code: 0 } : await run(process.execPath, [join(repo, world.labels.script)], null, { cwd: repo, env: { SOULS_HOME: godHome, SOULS_REPLICA_PKG: pkg } });
    await request(join(godHome, 'souls', `c_${creator}`, 'runtime', 'daemon.sock'), { op: 'stop' }, 5000).catch(() => {});
    if (labelled.code !== 0) throw new Error(`${name}: the labels script failed: ${labelled.out.slice(-1500)}`);
  }
  const { m } = await run(join(bin, 'directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.sqlite'), '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'), '--gateway-tokens', join(w, 'tokens')], /listening on (\S+)\n/);
  const directory = `http://${m[1]}`;
  // One test Soul through the real pairing path: the client asks, the test owner approves, the token comes back.
  const folder = join(dir, 'searcher'), home = join(folder, '.souls');
  mkdirSync(folder);
  const client = await seatClient();   // the release the worlds serve, or SOUL_CLIENT_SRC (#7363)
  const asking = run(process.execPath, [client.pair, '--directory', directory, '--world', 'local', '--gateway', `ws://127.0.0.1:${gw}/v2/ws`,
    '--device', 'search runner', '--label', 'searcher'], null, { cwd: folder, env: { SOULS_HOME: home } });
  const lines = () => asking.text().split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } });
  const asked = await waitFor('the pairing code', () => lines().find((j) => j?.step === 'approve'), 30_000);
  const approved = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: 'searcher' }) });
  if (approved.status !== 200) throw new Error(`${name}: the test owner's approval answered ${approved.status}`);
  const paired = await asking;
  if (paired.code !== 0) throw new Error(`${name}: pairing failed: ${paired.out.slice(-1000)}`);
  const soul = JSON.parse(paired.out.trim().split('\n').at(-1)).soul;
  // The Soul's background process, started by the thin command; asked on its socket once its copy has synced.
  const started = await run(process.execPath, [client.cli, 'status', '--soul', soul], null, { cwd: folder, env: { SOULS_HOME: home, SOULS_REPLICA_PKG: pkg } });
  if (started.code !== 0) throw new Error(`${name}: the daemon did not start: ${started.out.slice(-1000)}`);
  const socket = join(home, 'souls', soul, 'runtime', 'daemon.sock');
  const ask = (req, ms = 30_000) => request(socket, req, ms);
  const rows = new Map();
  await waitFor(`${name}'s copy (${world.rows} rows)`, async () => {
    const s = await ask({ op: 'status' });
    if (!s.connected || s.syncing || !s.syncs?.length) return false;
    const c = await ask({ op: 'context', words: '', kinds: true });
    return c.total >= world.rows;
  }, 90_000);
  // Every row the copy names, as the client's own `context` read gives them (the read the set's answers were taken by).
  for (let cursor = 0; cursor !== undefined;) {
    const c = await ask({ op: 'context', words: '', kinds: true, cursor });
    for (const t of c.targets) rows.set(t.ref, { id: t.ref, name: t.name, kind: t.kind, root: t.in === undefined });
    cursor = c.nextCursor;
  }
  // A world scored is stopped before the next is built, so no world's clock runs beside another's timings.
  const stop = async () => {
    await ask({ op: 'stop' }, 5000).catch(() => {});
    await stopAll(procs.splice(0));
  };
  // #6190: the Soul is scored with no body; then it is named, so it joins the world, and its body's id is given.
  const born = async () => {
    await run(process.execPath, [client.cli, 'profile', 'name', 'Searcher', '--soul', soul], null, { cwd: folder, env: { SOULS_HOME: home, SOULS_REPLICA_PKG: pkg } });
    return waitFor(`${name}'s Soul's body`, async () => (await ask({ op: 'status' })).body, 30_000);
  };
  return { ask, rows, stop, born, sha };
}

/** The accepted ids that do not name the row the set says, in this world's copy. */
export function mismatched(queries, rows) {
  const bad = [];
  for (const q of queries) for (const a of q.accept) if (a.id && rows.get(a.id)?.name !== a.name) bad.push(`${q.id}: ${a.id} is ${rows.get(a.id)?.name ?? 'not in the copy'}, the set says ${a.name}`);
  return bad;
}

/** `--by-name`: the queries with their accepted things' ids as this world has them. A name the set accepts n times must
 *  stand on exactly n rows; else its query is left out. → {queries, left: ['<id>: <name> ...']} */
export function reboundByName(queries, rows) {
  const ids = new Map(), kept = [], left = [];
  for (const [id, r] of rows) ids.set(r.name, [...(ids.get(r.name) ?? []), id]);
  for (const q of queries) {
    const taken = new Map(), want = (name) => q.accept.filter((a) => a.id && a.name === name).length;
    const wrong = q.accept.find((a) => a.id && (ids.get(a.name) ?? []).length !== want(a.name));
    if (wrong) { left.push(`${q.id}: ${(ids.get(wrong.name) ?? []).length} rows are named ${wrong.name}, the set accepts ${want(wrong.name)}`); continue; }
    kept.push({ ...q, accept: q.accept.map((a) => {
      if (!a.id) return a;
      const n = taken.get(a.name) ?? 0; taken.set(a.name, n + 1);
      return { ...a, id: ids.get(a.name)[n] };
    }) });
  }
  return { queries: kept, left };
}

// ---- The run -------------------------------------------------------------------------------------------------------

async function main(argv) {
  const opt = (k) => { const i = argv.indexOf(k); return i >= 0 ? argv[i + 1] : undefined; };
  const names = (opt('--world') ?? Object.keys(SET.worlds).join(',')).split(',').filter(Boolean);
  for (const n of names) if (!SET.worlds[n]) throw new Error(`no world ${n} in the set: ${Object.keys(SET.worlds).join(', ')}`);
  // Times are read against how busy the machine was: its load average (1 min) at the start and the end, and its cores.
  const load = { start: round(loadavg()[0]), end: null, cores: cpus().length };
  const t0 = performance.now(), eng = await engine();
  for (const [k, f] of [['bin', 'worldd'], ['pkg', 'replica.js']]) if (!existsSync(join(eng[k], f))) throw new Error(`${join(eng[k], f)}: not built`);
  // Under the OS temp folder, as the client's own tests put their worlds: a world's sockets need a short path.
  const dir = mkdtempSync(join(tmpdir(), 'souls-search-'));
  const results = [], worlds = {};
  let cold = null;
  try {
    for (const name of names) {
      const world = SET.worlds[name], byName = argv.includes('--by-name'), t = performance.now();
      let queries = SET.queries.filter((q) => q.world === name), left = [];
      const w = await served(name, world, join(dir, name), eng, { add: opt('--add') ? resolve(opt('--add')) : null, byName });
      try {
        if (byName) {
          ({ queries, left } = reboundByName(queries, w.rows));
          console.log(`${name}: things found again by name, ${left.length} queries left out; not comparable with the baseline${left.map((l) => `\n  ${l}`).join('')}`);
        }
        const bad = mismatched(queries, w.rows);
        if (bad.length) throw new Error(`${name}: not the world the set was written for:\n  ${bad.slice(0, 10).join('\n  ')}`);
        const ready = performance.now() - t;
        for (const q of queries) {
          const req = { op: 'find', words: q.q.split(/\s+/).join(' ') }; // `souls.mjs find <words>`'s request
          const a0 = performance.now(), answer = await w.ask(req), first = performance.now() - a0;
          if (!answer.ok) throw new Error(`${q.id}: find answered ${JSON.stringify(answer).slice(0, 300)}`);
          cold ??= { query: q.id, ms: round(first) };
          const times = [];
          for (let k = 0; k < 5; k++) { const a = performance.now(); await w.ask(req); times.push(performance.now() - a); }
          const found = answer.found.map((f) => ({ ...f, scale: scaleOf(w.rows.get(f.id) ?? f, world) }));
          results.push({ q, found, bytes: Buffer.byteLength(JSON.stringify(answer)), ms: median(times), waiting: waits(q, world), outcome: judge(q, found.map((f) => f.id), world, (id) => w.rows.get(id)) });
        }
        worlds[name] = { rows: w.rows.size, factsSha256: w.sha, ...(byName ? { byName: true, left } : {}), readyS: round(ready / 1000) };
        // #6190: born, the Soul asks every query again and "somewhere to sit" (not scored): no answer may hold its body.
        const body = await w.born();
        for (const words of ['somewhere to sit', ...queries.map((q) => q.q)]) {
          const a = await w.ask({ op: 'find', words });
          if ([...(a.found ?? []), ...(a.near ?? [])].some((f) => f.id === body)) throw new Error(`"${words}": find answered the asking Soul's own body (${body})`);
        }
        console.log(`${name}: the Soul's body ${body} was in none of ${queries.length + 1} answers`);
      } finally { await w.stop(); }
    }
  } finally {
    await stopAll(procs.splice(0));
    if (!argv.includes('--keep')) rmSync(dir, { recursive: true, force: true }); // this run's own new folder
    if (argv.includes('--keep')) console.log(`kept: ${dir}`);
  }
  const rep = report(results);
  load.end = round(loadavg()[0]);
  console.log(`search test set ${SET.schema}, frozen ${SET.frozen}: ${results.length} queries over ${names.join(', ')} in ${round((performance.now() - t0) / 1000)} s; cold first find ${cold?.ms} ms; load ${load.start} to ${load.end} on ${load.cores} cores`);
  console.log(printed(rep));
  const failing = results.filter((r) => !r.outcome.top1 && !r.waiting && (r.q.set === 'tune' || argv.includes('--show-held')));
  if (failing.length) console.log(`\nNot right at 1 (${failing.length}${argv.includes('--show-held') ? '' : ', tuning set only'}):\n` + failing.map(failure).join('\n'));
  const out = opt('--write');
  if (out) {
    const git = (...a) => new Promise((ok) => { const p = spawn('git', ['-C', repo, ...a]); let s = ''; p.stdout.on('data', (d) => { s += d; }); p.on('exit', () => ok(s.trim())); });
    // The client scored, by its tree (the same on any branch or merge that carries that client) and the commit run.
    const client = { tree: await git('rev-parse', 'HEAD:v2/client'), commit: await git('rev-parse', 'HEAD'), clean: (await git('status', '--porcelain', '--', 'v2/client')) === '' };
    // The held-out third's per-query answers are not kept: it is read by its measures alone.
    const perQuery = results.filter((r) => r.q.set === 'tune').map((r) => ({ id: r.q.id, top1: r.outcome.top1, top3: r.outcome.top3, first: r.found[0]?.id ?? null, firstKind: r.found[0]?.kind ?? null, shown: r.found.length, bytes: r.bytes, ms: round(r.ms) }));
    writeFileSync(resolve(out), JSON.stringify({ schema: 'souls-search-results/1', testset: SET.schema, frozen: SET.frozen, client, at: new Date().toISOString().slice(0, 10),
      time: 'round trip of the find request to the Soul\'s daemon, median of five after the scored ask', load, cold, worlds, score: rep, tune: perQuery }, null, 1) + '\n');
    console.log(`\nwrote ${out}`);
  }
}

if (isMain(import.meta.url)) main(process.argv.slice(2)).catch((e) => { console.error(String(e?.stack ?? e)); process.exit(1); });
