#!/usr/bin/env node
// Eden holds a crowd (#7205): n Souls arrive in a local Eden with every showcase plan applied, each finds a free seat
// and sits, then finds an open activity and joins it, through the client the worlds serve (the pinned release,
// `v2/client/pin.mjs served`), scripted (no model), fake minds. Arrivals all at once (`--arrive burst`, the uneven arm)
// or one every (over / n) (`--arrive spread`, the even arm), as docs/architecture/scaling.md asks.
//
//   node tools/client-eval/crowd.mjs run --out .local/crowd/<name> --souls 50 --arrive burst|spread [--over 10m]
//        [--served <a served set>] [--plans showcase|none] [--port <p>]
//   node tools/client-eval/crowd.mjs table <run folder> [<run folder> ...]   # the Markdown table for the issue
//
// Counted (the issue's list): refusals by code (`spot-none-free` and the like), seats taken by area against the Souls
// who wanted one, how long the last Soul waited (from its arrival to seated or joined), and each Soul's bytes a minute
// (its process's TCP bytes in and out, from `ss`: Linux only; null elsewhere). Never a cap, a queue or a redirect: a
// Soul that is refused looks again, as an agent does, until its own deadline (`DEADLINE_MS`).
//
// Everything is written to <out>/events.jsonl as it happens and summed into <out>/card.json at the end. The run
// folder holds local addresses and stays local; `table` prints only counts.
import { execFileSync, spawn } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync, cpSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';

export const TEMPLATE = 'worlds/templates/eden-2026.json';
/** A Soul looks again after a refusal until this long after its arrival (the issue's bar is 2 minutes; the rest shows
 *  how far past it a Soul still gets somewhere). */
export const DEADLINE_MS = 5 * 60_000;
export const BAR_MS = 2 * 60_000;
/** How a Soul looks for a seat: by use and state, so the nearest comes first (`help find`). `find a free seat` ranks
 *  things NAMED seat first, wherever they are: in Eden 2026 that is the big top's theatre rows, 280 m from the entry. */
export const SEAT_WORDS = ['somewhere to sit', '--state', 'free'];
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

/** `90s`, `5m` → ms */
export function duration(s) {
  const m = /^(\d+(?:\.\d+)?)(ms|s|m)$/.exec(String(s ?? ''));
  if (!m) throw new Error(`a duration: 90s, 10m (got ${s})`);
  return Number(m[1]) * { ms: 1, s: 1000, m: 60_000 }[m[2]];
}

/** When each of n Souls arrives (ms after the first): all at once, or evenly over `overMs`. */
export function arrivals(n, mode, overMs = 600_000) {
  if (mode === 'burst') return Array.from({ length: n }, () => 0);
  if (mode === 'spread') return Array.from({ length: n }, (_, k) => Math.round((k * overMs) / n));
  throw new Error('--arrive burst|spread');
}

/** A `--wait` act's answer: did the act take place (or is it going on)? */
export const took = (a) => !!a && a.ok !== false && !['refused', 'failed', 'expired', 'stopped'].includes(a.phase) && !a.refused;
/** The refusal's code, as the world or the client named it. */
export const codeOf = (a) => a?.code ?? a?.refused?.code ?? a?.reason ?? a?.phase ?? (a?.ok === false ? 'refused-unnamed' : 'unknown');
/** The area a found thing is in: the outermost named place of its `in` (`Hall, floor 1909, region-x` → `region-x`). */
export const areaOf = (row) => String(row?.in ?? '?').split(', ').at(-1) || '?';

/** Per-process TCP bytes so far, from one `ss -tinpH` (Linux): Map(pid → bytes in + out over its open sockets). */
export function parseSs(text) {
  const per = new Map();
  let pid = null;
  for (const line of String(text).split('\n')) {
    const p = /pid=(\d+)/.exec(line);
    if (p) pid = Number(p[1]);
    const r = /bytes_received:(\d+)/.exec(line), s = /bytes_(?:acked|sent):(\d+)/.exec(line);
    if (pid != null && (r || s)) { per.set(pid, (per.get(pid) ?? 0) + Number(r?.[1] ?? 0) + Number(s?.[1] ?? 0)); pid = null; }
  }
  return per;
}
const ssBytes = () => { try { return parseSs(execFileSync('ss', ['-tinpH', 'state', 'established'], { encoding: 'utf8', maxBuffer: 64e6, stdio: ['ignore', 'pipe', 'ignore'] })); } catch { return null; } };
/** pid → the Soul's home: its daemon's `--home <dir>` (Linux). */
const homeOfPid = (pid) => { try { const a = readFileSync(`/proc/${pid}/cmdline`, 'latin1').split('\0'); const i = a.indexOf('--home'); return i >= 0 ? a[i + 1] : null; } catch { return null; } };
const loadavg = () => { try { return Number(readFileSync('/proc/loadavg', 'utf8').split(' ')[0]); } catch { return null; } };

/** One run's card from its Souls' records. */
export function card(souls, meta = {}) {
  const placedMs = (s) => Math.min(s.seatedMs ?? Infinity, s.joinedMs ?? Infinity);
  const refusals = {}, seatsByArea = {}, wantedByArea = {};
  for (const s of souls) {
    for (const r of s.refusals ?? []) refusals[`${r.step}:${r.code}`] = (refusals[`${r.step}:${r.code}`] ?? 0) + 1;
    for (const a of s.wanted ?? []) wantedByArea[a] = (wantedByArea[a] ?? 0) + 1;
    if (s.seatArea) seatsByArea[s.seatArea] = (seatsByArea[s.seatArea] ?? 0) + 1;
  }
  const waits = souls.map(placedMs).filter(Number.isFinite).sort((a, b) => a - b);
  const pct = (q) => (waits.length ? waits[Math.min(waits.length - 1, Math.floor(q * waits.length))] : null);
  const bpm = souls.map((s) => s.bytesPerMin).filter(Number.isFinite).sort((a, b) => a - b);
  const settled = souls.map((s) => s.settledBytesPerMin).filter(Number.isFinite).sort((a, b) => a - b);
  const mid = (xs) => (xs.length ? xs[Math.floor(xs.length / 2)] : null);
  return {
    ...meta,
    souls: souls.length,
    arrived: souls.filter((s) => s.arrivedMs != null).length,
    seated: souls.filter((s) => s.seatedMs != null).length,
    joined: souls.filter((s) => s.joinedMs != null).length,
    placedInBar: souls.filter((s) => placedMs(s) <= BAR_MS).length,
    bothInBar: souls.filter((s) => (s.seatedMs ?? Infinity) <= BAR_MS && (s.joinedMs ?? Infinity) <= BAR_MS).length,
    unplaced: souls.filter((s) => !Number.isFinite(placedMs(s))).length,
    lastWaitMs: souls.some((s) => !Number.isFinite(placedMs(s))) ? null : waits.at(-1) ?? null,
    waitMs: { p50: pct(0.5), p90: pct(0.9), max: waits.at(-1) ?? null },
    lastArriveMs: Math.max(...souls.map((s) => s.arrivedMs ?? 0)),
    refusals,
    seatsByArea,
    wantedByArea,
    bytesPerMin: { median: mid(bpm), max: bpm.at(-1) ?? null },
    settledBytesPerMin: { median: mid(settled), max: settled.at(-1) ?? null },
    load: meta.load ?? null,
  };
}

/** The issue's table from several runs' cards (each row one run). */
export function table(cards) {
  const kb = (b) => (b == null ? '?' : `${Math.round(b / 102.4) / 10} KB`);
  const s = (ms) => (ms == null ? '—' : `${Math.round(ms / 100) / 10} s`);
  const rows = cards.map((c) => `| ${c.souls} | ${c.arrive} | ${c.repeat ?? 1} | ${c.arrived} | ${c.seated} | ${c.joined} | ${c.placedInBar} of ${c.souls} | ${c.lastWaitMs == null ? `${c.unplaced} never` : s(c.lastWaitMs)} | ${s(c.waitMs.p50)} / ${s(c.waitMs.p90)} | ${Object.entries(c.refusals).map(([k, v]) => `${k} ${v}`).join(', ') || 'none'} | ${kb(c.bytesPerMin.median)} (max ${kb(c.bytesPerMin.max)}) | ${kb(c.settledBytesPerMin.median)} | ${c.load ? `${c.load.before} → max ${c.load.max}` : '?'} |`);
  return ['| Souls | arrive | repeat | arrived | seated | joined | seated or joined in 2 min | last Soul\'s wait | wait p50 / p90 | refusals by step:code | bytes a minute each, median (max) | settled minute, median | host load (1-min) |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|---|', ...rows].join('\n');
}

/** One client command in a Soul's own home; → its last JSON line, or {ok:false, code}. */
function command(client, soul, words, limitMs = 180_000) {
  return new Promise((ok) => {
    const t0 = Date.now();
    const child = spawn(process.execPath, [client, ...words.map(String)], { cwd: soul.folder, env: soul.env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '', hung = false;
    const t = setTimeout(() => { hung = true; child.kill('SIGKILL'); }, limitMs);
    child.stdout.on('data', (d) => { out += d; });
    child.stderr.on('data', (d) => { err += d; });
    child.on('close', () => {
      clearTimeout(t);
      let a = null;
      for (const l of out.trim().split('\n').reverse()) { try { a = JSON.parse(l); break; } catch { /* not JSON */ } }
      a ??= { ok: false, code: hung ? 'hung' : 'no-json', raw: (out + err).slice(-300) };
      soul.ev({ ev: 'cmd', k: soul.k, words: words.map(String), ms: Date.now() - t0, ok: a.ok ?? null, code: a.ok === false ? codeOf(a) : null, phase: a.phase ?? null, ...(a.found ? { found: a.found.length, first: a.found[0] ? { name: a.found[0].name, kind: a.found[0].kind, m: a.found[0].metres, in: a.found[0].in } : null } : {}) });
      ok(a);
    });
  });
}

/** One Soul's visit: arrive, sit, join. Every step is the client's own command, as an agent would send it. */
async function visit(soul, client, t0) {
  const cli = (words, ms) => command(client, soul, words, ms);
  const rec = soul.rec;
  const since = () => Date.now() - t0;
  const deadline = t0 + DEADLINE_MS;
  await cli(['start']);
  for (; Date.now() < deadline; await sleep(500)) {
    const st = await cli(['status'], 30_000);
    if (st.connected && !st.syncing && st.body) { rec.arrivedMs = since(); rec.body = st.body; break; }
  }
  if (rec.arrivedMs == null) { rec.refusals.push({ step: 'arrive', code: 'never-arrived' }); return; }
  // an act's end: its receipt (the newest) until it is no longer going; → {ok, code, held}
  const settle = async (a) => {
    if (!took(a)) return { ok: false, code: codeOf(a) };
    for (; Date.now() < deadline; await sleep(1000)) {
      const r = (await cli(['receipt'], 30_000)).receipt;
      if (!r) continue;
      const last = r.answers?.at(-1) ?? {};
      if (r.going) continue;
      return last.answer === 'receipt' || r.held ? { ok: true, held: r.held ?? null } : { ok: false, code: last.code ?? last.reason ?? last.answer ?? 'ended' };
    }
    return { ok: false, code: 'past-deadline' };
  };
  // a seat: the nearest free ones, three as fallbacks, looked for again after each refusal, without those refused
  // (an agent does not ask again for the seat it was just refused); found none, it forgets them and looks again
  const refused = new Set();
  while (rec.seatedMs == null && Date.now() < deadline) {
    const found = ((await cli(['find', ...SEAT_WORDS])).found ?? []).filter((r) => r.id && !String(r.kind ?? '').includes('body') && !refused.has(r.id));
    if (!found.length) { rec.refusals.push({ step: 'seat', code: 'none-found' }); refused.clear(); await sleep(2000); continue; }
    const pick = found.slice(0, 3);
    rec.wanted.push(areaOf(pick[0]));
    const end = await settle(await cli(['act', ...pick.map((r) => `sit:${r.id}`), '--wait'], 240_000));
    if (end.ok) { rec.seatedMs = since(); rec.seatArea = areaOf(pick.find((r) => r.id === end.held?.id) ?? pick[0]); rec.seat = end.held?.name ?? null; }
    else { rec.refusals.push({ step: 'seat', code: end.code }); for (const r of pick) refused.add(r.id); }
  }
  refused.clear();
  // an open activity: the nearest with a free place, by its own `join` command; nothing open, the Soul opens one
  // (`find something to host`, its leading act), as the client's `help together` teaches
  while (rec.joinedMs == null && Date.now() < deadline) {
    const open = ((await cli(['find', 'something to join'])).found ?? []).filter((r) => r.join && (r.free ?? 1) > 0);
    let words, row;
    if (open.length) {
      row = open[0];
      words = String(row.join).replace(/^(node \S+|soul(\.mjs)?|souls)\s+/, '').split(/\s+/).filter(Boolean);
    } else {
      rec.refusals.push({ step: 'join', code: 'none-open' });
      row = ((await cli(['find', 'something to host'])).found ?? []).find((r) => r.id && /^does: /.test(r.why?.[0] ?? '') && !refused.has(r.id));
      if (!row) { await sleep(3000); continue; }
      words = ['act', `${row.why[0].slice(6)}:${row.id}`];
    }
    const end = await settle(await cli([...words, ...(words.includes('--wait') ? [] : ['--wait'])], 240_000));
    if (end.ok) { rec.joinedMs = since(); rec.joinArea = areaOf(row); rec.joined = row.name ?? row.kind ?? null; rec.opened = !open.length; }
    else { rec.refusals.push({ step: 'join', code: end.code }); if (row?.id) refused.add(row.id); await sleep(1000); }
  }
}

/** The world's creator applies every showcase plan (tools/playtest/eden-showcase/showcase.mjs `plansIn`, `applyPlan`). */
async function applyPlans(world, dir, log) {
  const { pairCreator } = await import('../playtest/rack-bay/rack-bay.mjs');
  const { plansIn, applyPlan } = await import('../playtest/eden-showcase/showcase.mjs');
  const worldDir = [join(world.dir, 'world'), world.dir].find((d) => existsSync(join(d, 'creator')));
  if (!worldDir) throw new Error('no creator file in the world folder');
  const god = await pairCreator({ world, worldDir, dir });
  try {
    for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
    const applied = [];
    for (const p of plansIn()) {
      const a = await applyPlan(god, p.file);
      applied.push({ folder: p.folder, ok: !!a.ok, counts: a.counts });
      log(`plan ${p.folder}: ${a.ok ? 'applied' : `NOT ALL APPLIED ${a.code ?? ''}`} ${JSON.stringify(a.counts ?? '')}`);
    }
    return applied;
  } finally { await god.quit(); }
}

export async function run(o) {
  const out = resolve(o.out), n = Number(o.souls), mode = o.arrive, overMs = duration(o.over ?? '10m');
  if (!Number.isInteger(n) || n < 1) throw new Error('--souls <n>');
  const offsets = arrivals(n, mode, overMs);
  mkdirSync(out, { recursive: true });
  if (existsSync(join(out, 'events.jsonl'))) throw new Error(`${out} already holds a run`);
  const ev = (e) => appendFileSync(join(out, 'events.jsonl'), JSON.stringify({ at: Date.now(), ...e }) + '\n');
  const log = (s) => console.log(`${new Date().toISOString()} ${s}`);
  const served = join(out, 'served');
  if (o.served) cpSync(resolve(o.served), served, { recursive: true });
  else execFileSync(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', served], { cwd: REPO_ROOT, stdio: 'ignore' });
  const client = join(served, 'soul.mjs');
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const { frontFor } = await import('./day-soak.mjs');
  const world = await startWorld({ template: TEMPLATE, dir: join(out, 'world'), port: o.port ? Number(o.port) : null });
  const front = await frontFor(served, world.base);
  const page = `${front.url}/w/${world.world}/`;
  log(`world up in ${Math.round(world.bootMs / 1000)} s`);
  const souls = [];
  const loads = [];
  let loadTimer = null;
  try {
    const plans = o.plans === 'none' ? [] : await applyPlans(world, out, log);
    ev({ ev: 'plans', plans });
    // pair every Soul first (the directory and its owner's approval, not the world); arriving is `start`
    for (let k = 1; k <= n; k++) {
      const folder = join(out, 'souls', `c${k}`), home = join(folder, '.souls');
      mkdirSync(folder, { recursive: true });
      souls.push({ k, folder, home, env: { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, BRAIN_MODE: 'fake' }, ev,
        rec: { k, refusals: [], wanted: [] } });
    }
    const approve = (code, owner) => fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code, confirm: true, test_person: owner }), signal: AbortSignal.timeout(30_000) }).then((r) => r.json());
    for (let i = 0; i < n; i += 10) {
      await Promise.all(souls.slice(i, i + 10).map(async (s) => {
        const asked = await command(client, s, ['pair', page, '--name', `Crowd${s.k}`]);
        if (asked.step !== 'approve') throw new Error(`c${s.k}: pair answered ${JSON.stringify(asked).slice(0, 300)}`);
        const ok = await approve(asked.code, `crowd-owner-${s.k}`);
        if (ok?.ok === false) throw new Error(`c${s.k}: approval refused ${JSON.stringify(ok).slice(0, 200)}`);
      }));
    }
    log(`${n} Souls paired; arriving ${mode}${mode === 'spread' ? ` over ${overMs / 60_000} min` : ''}`);
    const before = loadavg();
    loadTimer = setInterval(() => loads.push(loadavg()), 10_000);
    const t0 = Date.now();
    ev({ ev: 'arrive', n, mode, overMs, load: before });
    await Promise.all(souls.map(async (s, i) => {
      await sleep(Math.max(0, t0 + offsets[i] - Date.now()));
      s.rec.startAt = Date.now();
      try { await visit(s, client, s.rec.startAt); } catch (e) { s.rec.refusals.push({ step: 'driver', code: String(e?.message ?? e).slice(0, 80) }); }
      ev({ ev: 'soul', ...s.rec });
      log(`c${s.k}: arrived ${s.rec.arrivedMs} ms, seated ${s.rec.seatedMs ?? '-'} (${s.rec.seatArea ?? ''}), joined ${s.rec.joinedMs ?? '-'} (${s.rec.joined ?? ''}), ${s.rec.refusals.length} refusals`);
    }));
    // bytes: each Soul's process over its stay, and over one settled minute with everyone in place
    const pidsOf = () => { const m = new Map(); for (const [pid, b] of ssBytes() ?? []) { const h = homeOfPid(pid); const s = souls.find((x) => x.home === h); if (s) m.set(s.k, (m.get(s.k) ?? 0) + b); } return m; };
    const a = pidsOf(), ta = Date.now();
    await sleep(60_000);
    const b = pidsOf(), tb = Date.now();
    for (const s of souls) {
      if (b.has(s.k)) {
        s.rec.bytesPerMin = Math.round((b.get(s.k) * 60_000) / (tb - s.rec.startAt));
        if (a.has(s.k)) s.rec.settledBytesPerMin = Math.round(((b.get(s.k) - a.get(s.k)) * 60_000) / (tb - ta));
      }
    }
    clearInterval(loadTimer);
    const result = card(souls.map((s) => s.rec), { arrive: mode, overMs, repeat: Number(o.repeat ?? 1), template: TEMPLATE, plans: plans.length,
      load: { before, max: loads.length ? Math.max(...loads.filter(Number.isFinite)) : null } });
    writeFileSync(join(out, 'card.json'), JSON.stringify({ ...result, list: souls.map((s) => s.rec) }, null, 1) + '\n');
    console.log(table([result]));
    return result;
  } finally {
    clearInterval(loadTimer);
    await Promise.all(souls.map((s) => command(client, s, ['quit'], 30_000).catch(() => null)));
    front.close();
    await stopWorld(world);
  }
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] === 'table') {
    const cards = argv.slice(1).map((d) => JSON.parse(readFileSync(join(d, 'card.json'), 'utf8')));
    console.log(table(cards));
  } else if (argv[0] === 'run' && opt('out') && opt('souls') && opt('arrive')) {
    await run({ out: opt('out'), souls: opt('souls'), arrive: opt('arrive'), over: opt('over'), served: opt('served'), plans: opt('plans'), port: opt('port'), repeat: opt('repeat') });
    process.exit(0);
  } else {
    console.error('usage: crowd.mjs run --out <dir> --souls <n> --arrive burst|spread [--over 10m] [--served <dir>] [--plans showcase|none] [--repeat <k>]\n       crowd.mjs table <run> [<run> ...]');
    process.exit(2);
  }
}
