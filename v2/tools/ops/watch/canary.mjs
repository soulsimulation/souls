#!/usr/bin/env node
// The canary (#6532): every five minutes a marked test Soul signs in to production and acts, through the released
// client, as a user's agent uses it, and a failure is told. The watcher (watch.mjs) says a process is alive; this says
// a Soul can connect and act right now, and measures how long that takes.
//
// It runs off the machine, as the `canary` job of the watcher's scheduled workflow (.github/workflows/watch.yml),
// through the public address. One Souls folder on the runner, one client in it (`--client`, its `soul.mjs`), fetched
// each run from the world as the start page tells a new person to (`soul.mjs`, else `eden.mjs`: the same bytes), and
// checked against its `.sha256`. One run, each command with its own time limit (COMMAND_MS):
//
//   fetch    the client, from `--world`
//   start    `node soul.mjs start`: the client's background process signs in
//   status   `node soul.mjs status`, asked again each second until it says connected, synced and in the world: the
//            seconds from start to here are `signin_s`; the client's version and the world's build are read here
//   act      `node soul.mjs act wave --wait`: a gesture that changes nothing lasting; the seconds from the command to
//            its receipt's end are `receipt_s`
//   quit     `node soul.mjs quit` (the client's name for ending its background process; `stop` only ends an act),
//            always, so every run measures a fresh connection
//
// The whole run is held under RUN_MS, so it ends before the next is due and runs never stack; a run the workflow's
// own limit ends leaves no line.
//
// One JSON line a run is appended to `--out` (canary.jsonl; lines older than KEEP_DAYS are dropped): `at`, `ok`, `step`
// (the step that failed) and `refusal` (its refusal's name), `signin_s`, `receipt_s`, `client` and `served` (the
// client's version, and the one the world serves), `world` (the world's build), and `woke: true` when the look
// (`--look`, the watcher's GET /ops/watch) said the world was asleep at the start. Nothing secret is in it: the
// client's answers are read as JSON and only those fields are taken; no answer's text is kept or printed.
//
// Two failed runs in a row send one message through the watcher's sink (watch.mjs `sink`); the first good run after
// that sends one. Nothing in between. A message not delivered is tried again on the next run (the change is only
// recorded once delivered). The state (`--state`) is two numbers. It reports; it restarts nothing.
//
// The Soul's credentials come from the environment variable CANARY_SOUL (the repository secret; `--pack` makes its
// value) and are written into the Souls folder beside the client for the run, never printed, cached or uploaded.
//
//   node canary.mjs --client <souls folder>/soul.mjs --world <world url> --state <state.json> --out <canary.jsonl>
//                   --sink <sink> [--look <instances.json>]
//       one run; prints one line of counts. With CANARY_SOUL unset: `canary: not configured`, exit 0.
//   node canary.mjs --day <YYYY-MM-DD> --out <canary.jsonl>      that day's summary (daySummary), one JSON line
//   node canary.mjs --pack <paired Souls home (.souls)>          the secret's value on stdout, which must not be a
//                                                                terminal: pipe it into `gh secret set CANARY_SOUL`
import { isMain } from '../../../../tools/lib/is-main.mjs';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { lookAt, sink } from './watch.mjs';

export const COMMAND_MS = 60_000;
export const QUIT_MS = 30_000;
export const RUN_MS = 240_000;
export const POLL_MS = 1_000;
export const ALERT_AFTER = 2;
export const KEEP_DAYS = 8;
/** The files of a Souls home the secret carries: the world's address and the Soul's token. */
export const HOME_FILES = ['config.json', 'credentials.json'];

const secs = (ms) => Math.round(ms / 100) / 10;
/** A refusal's name, or `other`: only a name-shaped word is kept, never an answer's text. */
const named = (v) => (typeof v === 'string' && /^[A-Za-z][A-Za-z0-9._:-]{0,63}$/.test(v) ? v : 'other');
/** The last JSON object a command printed, or null. */
export function answerOf(stdout) {
  for (const l of String(stdout ?? '').trim().split('\n').reverse()) {
    try { const j = JSON.parse(l); if (j && typeof j === 'object') return j; } catch { /* not a JSON line */ }
  }
  return null;
}
const version = (v) => (/^\d+\.\d+\.\d+$/.test(v ?? '') ? v : null);
const refusalOf =(r, a) => (r.timedOut ? 'timeout' : a ? named(a.code ?? a.reason ?? (a.stillRunning ? 'still-running' : a.phase)) : 'no-answer');

/**
 * One run. `exec(args, ms)` runs `node soul.mjs <args>` and resolves `{ stdout, timedOut }`; `fetchClient(ms)` fetches
 * the client (resolves `{ ok, refusal }`); `asleep()` resolves true when the world was asleep, false, or null when not
 * known. Returns the run's line.
 */
export async function runOnce({ exec, fetchClient = null, asleep = null, now = Date.now, sleep = (ms) => new Promise((r) => setTimeout(r, ms)) }) {
  const t0 = now(), left = () => Math.max(0, RUN_MS - (now() - t0)), limit = () => Math.min(COMMAND_MS, left());
  const line = { at: new Date(t0).toISOString(), ok: false, step: null, refusal: null, signin_s: null, receipt_s: null, client: null, served: null, world: null };
  const woke = asleep ? await asleep().catch(() => null) : null;
  if (woke === true) line.woke = true;
  const fail = (step, refusal) => Object.assign(line, { step, refusal });
  if (fetchClient) {
    const f = await fetchClient(limit()).catch((e) => ({ ok: false, refusal: e?.name === 'TimeoutError' ? 'timeout' : 'unreachable' }));
    if (!f.ok) return fail('fetch', named(f.refusal));
  }
  try {
    const started = now(), s = await exec(['start'], limit()), sa = answerOf(s.stdout);
    if (s.timedOut || sa?.ok !== true) return fail('start', refusalOf(s, sa));
    // status, again each second, until the client is connected, synced and its Soul stands in the world
    const until = now() + limit();
    let st = null;
    for (;;) {
      const r = await exec(['status'], Math.max(1, until - now()));
      st = answerOf(r.stdout);
      if (st?.ok === true && st.connected === true && st.syncing !== true && st.in_world !== false && st.body) break;
      if (r.timedOut || now() + POLL_MS >= until) {
        return fail('status', r.timedOut ? 'timeout' : st?.ok !== true ? refusalOf(r, st) : st.connected !== true ? 'not-connected' : st.syncing === true ? 'syncing' : 'not-in-world');
      }
      await sleep(POLL_MS);
    }
    line.signin_s = secs(now() - started);
    line.client = version(st.daemonClient?.version ?? st.client?.local);
    line.served = version(st.client?.served);
    line.world = /^[0-9a-f]{8,128}$/.test(st.build ?? '') ? st.build : null;
    const acted = now(), a = await exec(['act', 'wave', '--wait'], limit()), aa = answerOf(a.stdout);
    if (a.timedOut || aa?.ok !== true || aa.stillRunning === true || !['done', 'resolved'].includes(aa.phase)) return fail('act', refusalOf(a, aa));
    line.receipt_s = secs(now() - acted);
    line.ok = true;
    return line;
  } finally {
    const q = await exec(['quit'], QUIT_MS).catch(() => ({ stdout: '', timedOut: true })), qa = answerOf(q.stdout);
    if (line.ok && (q.timedOut || qa?.ok !== true)) { line.ok = false; fail('quit', refusalOf(q, qa)); }
  }
}

/**
 * The two-in-a-row rule. `state` is `{ failed, told }`: failed runs in a row, and whether the owner was told so.
 * Returns the message to send, if any; `state` to keep when it is delivered (or there is none), `kept` when it is not
 * (the change is recorded only once delivered, so it is sent again on the next run).
 */
export function decide(state, line) {
  const failed = line.ok ? 0 : (state?.failed ?? 0) + 1, told = state?.told === true;
  let message = null, next = told;
  if (!line.ok && failed >= ALERT_AFTER && !told) {
    message = `Souls alert: the canary Soul cannot act on production (${failed} runs in a row; the last failed at ${line.step}: ${line.refusal}). A reason to look, not to restart: v2/docs/runbook/alerts.md, "The canary".`;
    next = true;
  } else if (line.ok && told) {
    message = `Souls recovered: the canary Soul acts on production again (signed in in ${line.signin_s} s, receipt in ${line.receipt_s} s).`;
    next = false;
  }
  return { message, state: { failed, told: next }, kept: { failed, told } };
}

const median = (xs) => { const s = [...xs].sort((a, b) => a - b), m = s.length >> 1; return s.length ? (s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2) : null; };

/** One UTC day's runs (`day` is YYYY-MM-DD): runs, failures, the median and worst seconds to the receipt, the share of
 *  runs that woke the world. The daily health line (#6527) calls it. */
export function daySummary(lines, day) {
  const of = lines.filter((l) => typeof l?.at === 'string' && l.at.startsWith(day));
  const r = of.map((l) => l.receipt_s).filter((x) => typeof x === 'number');
  return {
    day, runs: of.length, failures: of.filter((l) => !l.ok).length,
    receipt_median_s: median(r), receipt_worst_s: r.length ? Math.max(...r) : null,
    woke_share: of.length ? Math.round((of.filter((l) => l.woke === true).length / of.length) * 100) / 100 : null,
  };
}

/** The lines of `file`, those of the last KEEP_DAYS days. */
export function readLines(file, nowMs = Date.now()) {
  let text = '';
  try { text = readFileSync(file, 'utf8'); } catch { return []; }
  const since = nowMs - KEEP_DAYS * 86_400_000;
  return text.split('\n').flatMap((l) => { try { const j = JSON.parse(l); return Date.parse(j.at) >= since ? [j] : []; } catch { return []; } });
}

/** `node <client> <args>` in the client's folder, killed at `ms`. Only stdout is read; stderr is never kept. */
export function clientExec(client) {
  return (args, ms) => new Promise((done) => {
    const p = spawn(process.execPath, [client, ...args], { cwd: dirname(client), stdio: ['ignore', 'pipe', 'ignore'] });
    let stdout = '', timedOut = false;
    const t = setTimeout(() => { timedOut = true; p.kill('SIGKILL'); }, ms);
    p.stdout.on('data', (b) => { stdout += b; });
    p.on('error', () => { clearTimeout(t); done({ stdout: '', timedOut }); });
    p.on('close', () => { clearTimeout(t); done({ stdout, timedOut }); });
  });
}

/** Fetches `<world>/soul.mjs` (else `eden.mjs`, the same bytes until #6341) and its `.sha256`, and writes it to `client`
 *  when they agree. */
export function clientFetch(world, client, { fetchImpl = fetch } = {}) {
  const base = world.replace(/\/+$/, '');
  return async (ms) => {
    const signal = AbortSignal.timeout(Math.max(1, ms));
    for (const name of ['soul.mjs', 'eden.mjs']) {
      const r = await fetchImpl(`${base}/${name}`, { signal });
      if (r.status === 404 && name === 'soul.mjs') continue;
      if (!r.ok) return { ok: false, refusal: `http-${r.status}` };
      const bytes = Buffer.from(await r.arrayBuffer());
      const s = await fetchImpl(`${base}/${name}.sha256`, { signal });
      if (!s.ok) return { ok: false, refusal: `sha256-http-${s.status}` };
      const want = (await s.text()).trim().split(/\s+/)[0];
      if (createHash('sha256').update(bytes).digest('hex') !== want) return { ok: false, refusal: 'checksum' };
      mkdirSync(dirname(client), { recursive: true });
      writeFileSync(client, bytes);
      return { ok: true };
    }
    return { ok: false, refusal: 'http-404' };
  };
}

/** Writes the secret's files into the Souls home beside `client` (`.souls`, mode 0700; the files 0600). */
export function writeHome(client, secret) {
  let files;
  try { files = JSON.parse(secret); } catch { throw new Error('CANARY_SOUL is not JSON (make it with --pack)'); }
  const home = join(dirname(client), '.souls');
  mkdirSync(home, { recursive: true, mode: 0o700 });
  chmodSync(home, 0o700);
  for (const f of HOME_FILES) {
    if (!files?.[f] || typeof files[f] !== 'object') throw new Error(`CANARY_SOUL has no ${f} (make it with --pack)`);
    writeFileSync(join(home, f), JSON.stringify(files[f]), { mode: 0o600 });
  }
  return home;
}

/** The secret's value from a paired home: its HOME_FILES, as one JSON object. */
export function pack(home) {
  return JSON.stringify(Object.fromEntries(HOME_FILES.map((f) => [f, JSON.parse(readFileSync(join(home, f), 'utf8'))])));
}

/** Whether the look calls world `name` asleep: true, false, or null when no look answered or it does not list it. */
export function lookAsleep(instances, name, io = {}) {
  return async () => {
    for (const inst of instances) {
      const { body } = await lookAt(inst, io);
      const row = body?.worlds?.find((w) => w.name === name);
      if (row) return row.state === 'asleep';
    }
    return null;
  };
}

const readJson = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  if (argv.includes('--pack')) {
    if (process.stdout.isTTY) { console.error('--pack prints the Soul\'s token: pipe it into `gh secret set CANARY_SOUL`, never to a terminal'); process.exit(2); }
    process.stdout.write(pack(opt('pack')));
    process.exit(0);
  }
  if (argv.includes('--day')) {
    console.log(JSON.stringify(daySummary(readLines(opt('out'), Date.parse(`${opt('day')}T23:59:59Z`) || Date.now()), opt('day'))));
    process.exit(0);
  }
  const secret = process.env.CANARY_SOUL;
  delete process.env.CANARY_SOUL; // the client never sees it
  if (!secret) { console.log('canary: not configured'); process.exit(0); }
  const client = opt('client') && resolve(opt('client')), world = opt('world'), statePath = opt('state'), out = opt('out');
  if (!client || !world || !statePath || !out || !opt('sink')) { console.error('--client, --world, --state, --out and --sink'); process.exit(2); }
  writeHome(client, secret);
  const instances = opt('look') ? readJson(opt('look')).instances ?? [] : [];
  const line = await runOnce({
    exec: clientExec(client), fetchClient: clientFetch(world, client),
    asleep: instances.length ? lookAsleep(instances, basename(new URL(world).pathname)) : null,
  });
  const lines = [...readLines(out), line];
  writeFileSync(`${out}.tmp`, lines.map((l) => JSON.stringify(l)).join('\n') + '\n');
  renameSync(`${out}.tmp`, out);
  const d = decide(readJson(statePath), line);
  const delivered = d.message ? await sink(opt('sink'))(d.message) : true;
  writeFileSync(`${statePath}.tmp`, JSON.stringify(delivered ? d.state : d.kept));
  renameSync(`${statePath}.tmp`, statePath);
  // Counts only: the log is public.
  console.log(JSON.stringify({ at: line.at, ok: line.ok, step: line.step, signin_s: line.signin_s, receipt_s: line.receipt_s, sent: d.message && delivered ? 1 : 0 }));
}
