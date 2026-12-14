#!/usr/bin/env node
// The hourly check (#8113): the first thing a new person does is sign in and pair a Soul, and the canary (canary.mjs)
// never does either: it reuses a paired Soul. Once an hour, from the watcher's workflow (.github/workflows/watch.yml):
//
//   sign-in     the marked test person signs in to a world's page by a one-time ticket (tools/release/test-person.mjs,
//               as first-day.yml does), and the directory gives that sign-in its view token (`/v1/account/view-token`)
//   pairing     a new Soul's pairing request is made at the directory (`/v1/pair/request`), its poll says it waits, and
//               it is withdrawn (`/v1/pair/decline`, signed in), every time, also when a step after the request failed.
//               No Soul is made: nothing is approved. An answer lost on the way is asked again with `replaces` (the
//               first, if it landed, is refused `superseded`), so no request is left waiting unknown
//   each world  of the public world list (`/__sim/worlds.json`, listed worlds only): its bootstrap names its public
//               stream, the stream's pointer is served, and its gateway's socket answers the hello and the view token
//               (`view.started`, or `token.refused` when the test person owns no Soul there). A view socket watches and
//               never acts, and none wakes a world
//
// When is the watcher's: each scheduled watch run keeps `door.asked_at` in the watcher's state (watch.mjs carries it)
// and, when DUE_MS has passed since, asks GitHub for a run in mode `door` (`node door.mjs due|asked`). So it holds
// with runs every five minutes and with runs GitHub drops: never the minute, always the time since the last one. The
// check runs in its own run (concurrency `watch-door`): a hang or a failure there leaves the watch's runs untouched.
//
// The test person is shared with the release's look and the first-day walk (concurrency group `test-person`): while
// a run of release.yml or first-day.yml is in progress the sign-in and pairing are skipped for that hour, and the line
// says so; a skip is not a failure. This check never signs the test person out, and changes no Soul or world of its.
// The worlds are checked either way, without the view token when there is none.
//
// Two failed checks in a row send one message through the watcher's sink, the first good one after them one more, as
// the canary's rule (canary.mjs decide). A subject is the sign-in and pairing, each listed world, and the list itself.
// A message not delivered is sent again on the next run. Every message and line is public: a world is named only by a
// slug the public list has, and scrubAddresses (watch.mjs) takes out any address.
//
//   node door.mjs due --state <watch state.json>        prints `due` or `not due`
//   node door.mjs asked --state <watch state.json>      records that a check was asked for now
//   node door.mjs run --site <origin> --state <state.json> --out <door.jsonl> --sink <sink> [--repo <owner/name>]
//       one check; prints one line of counts. CLERK_SECRET_KEY and SIM_FIRST_DAY_USER (the production environment's),
//       GH_TOKEN to read the runs in progress. Without the two: `door: not configured`, exit 0.
//   node door.mjs --day <YYYY-MM-DD> --out <door.jsonl>  that day's checks, markdown (the job summary)
import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { isMain } from '../is-main.mjs';
import { scrubAddresses, sink as watchSink, worldList } from './watch.mjs';

/** A check is asked for once this long has passed since the last ask: just under an hour, so a run that comes a
 *  little early in the five-minute rhythm is not put off to the next. */
export const DUE_MS = 58 * 60_000;
export const ALERT_AFTER = 2;
export const KEEP_DAYS = 8;
/** Each request's own limit. */
export const REQUEST_MS = 15_000;
/** The world a new person's Soul is asked for, and whose page the test person signs in on. */
export const PAIR_WORLD = 'eden';
/** What the request says it is: shown on no card but one opened from this runner's address (the directory lists a
 *  world's waiting requests only to the address that asked, for ten minutes). */
export const DEVICE = 'souls-watch', LABEL = 'hourly check', SOUL_NAME = 'Doorcheck';
/** The workflows that hold the test person (concurrency group `test-person`). */
export const HOLDERS = { 'release.yml': 'a release is running', 'first-day.yml': 'a first-day run holds the test person' };
/** The gateway's protocol (v2/web/src/source/socket.ts PROTOCOL; door.test.mjs keeps the two equal). */
export const PROTOCOL = 2;
const RUNBOOK = 'v2/docs/runbook/alerts.md, "The hourly check"';

const secs = (ms) => Math.round(ms / 100) / 10;
const first = (e) => String(e?.cause?.code ?? e?.message ?? e).split('\n')[0].slice(0, 120);
const sha256 = (text) => createHash('sha256').update(text).digest('hex');

// ── When: the watcher's state carries `door: {asked_at}`.

/** Whether a check is due at `now` by the watcher's state. */
export const due = (state, now) => !Number.isFinite(state?.door?.asked_at) || now - state.door.asked_at >= DUE_MS;
/** The watcher's state with a check asked for at `now`. */
export const asked = (state, now) => ({ ...state, door: { ...(state?.door ?? {}), asked_at: now } });

// ── The check.

/** A gateway frame, as v2/web/src/source/socket.ts `frames` encodes them: the hello `{1: PROTOCOL, 2: b''}` and the
 *  sign-in `{1: token}` (CBOR). */
export const frames = {
  hello: () => Uint8Array.from([0xa2, 0x01, PROTOCOL, 0x02, 0x40]),
  signIn: (token) => {
    const t = Buffer.from(token, 'utf8'), n = t.length;
    const head = n < 24 ? [0x60 + n] : n < 256 ? [0x78, n] : [0x79, n >> 8, n & 0xff];
    return Uint8Array.from([0xa1, 0x01, ...head, ...t]);
  },
};
const isMap = (bytes) => bytes.length > 0 && bytes[0] >= 0xa0 && bytes[0] <= 0xbf;
const holds = (bytes, word) => Buffer.from(bytes).includes(Buffer.from(word));

/** The gateway's socket at `url`: the hello answered, then, with `view`, the view token answered by name. → null, or
 *  why not. Never sends anything but the hello and the token. */
export function socketCheck(url, view, { WebSocketImpl = globalThis.WebSocket, ms = REQUEST_MS } = {}) {
  return new Promise((done) => {
    let ws, step = 0, over = false;
    const end = (why) => { if (over) return; over = true; clearTimeout(t); try { ws?.close(); } catch { /* closed */ } done(why); };
    const t = setTimeout(() => end(step === 0 ? `its gateway did not answer the hello in ${ms / 1000} s` : `its gateway did not answer the view token in ${ms / 1000} s`), ms);
    try { ws = new WebSocketImpl(url); } catch (e) { return end(`its gateway's socket cannot be opened (${first(e)})`); }
    ws.binaryType = 'arraybuffer';
    ws.onopen = () => ws.send(frames.hello());
    ws.onmessage = (ev) => {
      if (typeof ev.data === 'string') return;
      const bytes = new Uint8Array(ev.data);
      if (step === 0) {
        if (!isMap(bytes) || holds(bytes, 'too-old')) return end('its gateway refused the hello');
        if (!view) return end(null);
        step = 1;
        return ws.send(frames.signIn(view));
      }
      end(holds(bytes, 'view.started') || holds(bytes, 'token.refused') ? null : 'its gateway answered the view token with something else');
    };
    ws.onerror = () => end(step === 0 ? 'its gateway\'s socket failed' : 'its gateway\'s socket failed after the hello');
    ws.onclose = () => end(step === 0 ? 'its gateway closed the socket before the hello\'s answer' : 'its gateway closed the socket before the view token\'s answer');
  });
}

/** One listed world, read only: its bootstrap names its public stream, the stream's pointer is served (a CBOR map), and
 *  its gateway answers (socketCheck). → null, or why not (public: no address). */
export async function worldCheck(site, slug, view, { fetchImpl = fetch, WebSocketImpl = globalThis.WebSocket } = {}) {
  const page = `${site}/w/${slug}/`, get = (url) => fetchImpl(url, { signal: AbortSignal.timeout(REQUEST_MS), cache: 'no-store' });
  try {
    const b = await get(`${page}v1/bootstrap`);
    if (b.status !== 200) return `its bootstrap answered ${b.status}`;
    const stream = (await b.json().catch(() => null))?.stream;
    if (typeof stream !== 'string') return 'its bootstrap names no stream';
    const p = await get(new URL(`${stream.replace(/\/?$/, '/')}pointer`, page).href);
    if (p.status !== 200) return `its stream's pointer answered ${p.status}`;
    if (!isMap(new Uint8Array(await p.arrayBuffer()))) return 'its stream\'s pointer is not one';
  } catch (e) { return e?.name === 'TimeoutError' ? `no answer in ${REQUEST_MS / 1000} s` : `unreachable (${first(e)})`; }
  return socketCheck(`${page.replace(/^http/, 'ws')}v2/ws`, view, { WebSocketImpl });
}

/** A new Soul's pairing request, then its withdrawal. `directory(path, body)` posts to the site, not signed in;
 *  `decline(code)` posts `/v1/pair/decline` signed in as the test person. Both → {status, body}. The withdrawal is
 *  tried up to three times, whatever happened after the request. → {ok, step, why, withdrawn} */
export async function pairOnce(directory, decline) {
  const ask = (secret, more = {}) => directory('/v1/pair/request', { secret_hash: sha256(secret), device: DEVICE, label: LABEL, new: true, world: PAIR_WORLD, scope: 'soul', name: SOUL_NAME, ...more })
    .catch((e) => ({ status: 0, why: first(e) }));
  const said = (r) => (r.status ? `HTTP ${r.status}${r.body?.refused ? ` ${r.body.refused}` : ''}` : r.why ?? 'no answer');
  let secret = randomBytes(32).toString('hex'), r = await ask(secret);
  if (r.status !== 200 || typeof r.body?.code !== 'string') {
    // the answer lost, or refused: ask once more replacing the first, so one that landed is refused `superseded`
    const again = randomBytes(32).toString('hex'), r2 = await ask(again, { replaces: secret });
    if (r2.status !== 200 || typeof r2.body?.code !== 'string') return { ok: false, step: 'pairing request', why: `the directory answered ${said(r)}, then ${said(r2)}`, withdrawn: null };
    secret = again; r = r2;
  }
  const code = r.body.code;
  let out = { ok: true, step: null, why: null };
  try {
    const p = await directory('/v1/pair/poll', { secret }).catch((e) => ({ status: 0, why: first(e) }));
    const pending = ['authorization_pending', 'slow_down'].includes(p.body?.pending);
    if (!pending) out = { ok: false, step: 'pairing request', why: `its poll answered ${p.body?.refused ? `refused ${p.body.refused}` : said(p)}, not pending` };
  } finally {
    let d = null;
    for (let i = 0; i < 3; i++) {
      d = await Promise.resolve().then(() => decline(code)).catch((e) => ({ status: 0, why: first(e) }));
      if (d.status === 200 && (d.body?.declined === true || d.body?.refused)) break;
    }
    const withdrawn = d.status === 200;
    out.withdrawn = withdrawn;
    if (!withdrawn && out.ok) out = { ok: false, step: 'withdraw', why: `the decline answered ${said(d)} three times`, withdrawn };
  }
  return out;
}

/** Whether a run that holds the test person is in progress: → the reason to skip, or null. Throws when the runs
 *  cannot be read. */
export async function holder({ repo, token, api = 'https://api.github.com', fetchImpl = fetch }) {
  for (const [workflow, why] of Object.entries(HOLDERS)) {
    const r = await fetchImpl(`${api}/repos/${repo}/actions/workflows/${workflow}/runs?status=in_progress&per_page=1`, { signal: AbortSignal.timeout(REQUEST_MS),
      headers: { authorization: `Bearer ${token}`, accept: 'application/vnd.github+json', 'user-agent': 'souls-watch-door' } });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    if ((await r.json())?.total_count > 0) return why;
  }
  return null;
}

/**
 * One check. `io`: `busy()` → a reason to skip the test person, or null; `slugs()` → the listed worlds, or null when
 * the list cannot be read; `signIn()` → `{why}` or `{view, decline(code), close()}` (`view` the view token or null);
 * `directory(path, body)`; `world(slug, view)` → null or why. → the check's line.
 */
export async function check(io, { now = Date.now } = {}) {
  const t0 = now();
  const line = { at: new Date(t0).toISOString(), ok: true, skipped: null, step: null, why: null, signin_s: null, pair_s: null, list: true, worlds: {} };
  const fail = (step, why) => Object.assign(line, { ok: false, step, why: scrubAddresses(String(why)).slice(0, 160) });
  const slugs = await Promise.resolve().then(() => io.slugs()).catch(() => null);
  line.skipped = await Promise.resolve().then(() => io.busy()).catch((e) => `the runs in progress could not be read (${first(e)})`);
  let person = null;
  try {
    if (!line.skipped) {
      const s0 = now();
      person = await Promise.resolve().then(() => io.signIn()).catch((e) => ({ why: first(e) }));
      if (person.why) { fail('sign-in', person.why); person = null; } else {
        line.signin_s = secs(now() - s0);
        const p0 = now(), p = await pairOnce(io.directory, person.decline);
        line.pair_s = secs(now() - p0);
        line.withdrawn = p.withdrawn;
        if (!p.ok) fail(p.step, p.why);
      }
    }
    if (!slugs) line.list = false;
    else {
      const checked = await Promise.all(slugs.map(async (s) => [s, await Promise.resolve().then(() => io.world(s, person?.view ?? null)).catch((e) => `the check failed (${first(e)})`)]));
      for (const [s, why] of checked) line.worlds[s] = why === null ? null : scrubAddresses(String(why)).slice(0, 160);
    }
  } finally { await Promise.resolve().then(() => person?.close?.()).catch(() => {}); }
  return line;
}

// ── The messages: the canary's two-in-a-row rule, for each subject.

/** One subject's turn: `prev` `{failed, told}`, `ok` this check's verdict. → the next `{failed, told}` and `say`:
 *  `down`, `up` or null. */
export function turn(prev, ok) {
  const failed = ok ? 0 : (prev?.failed ?? 0) + 1, told = prev?.told === true;
  const say = !ok && failed >= ALERT_AFTER && !told ? 'down' : ok && told ? 'up' : null;
  return { failed, told, say };
}

/** The subjects of a line: `door` (null when skipped: it stays as it was), `list`, and `world <slug>` for each world
 *  checked → {[subject]: why | null | undefined}. */
export function verdicts(line) {
  const out = { door: line.skipped ? undefined : line.ok ? null : `${line.step}: ${line.why}`, list: line.list ? null : 'the public world list could not be read' };
  for (const [s, why] of Object.entries(line.worlds)) out[`world ${s}`] = why;
  return out;
}

const downLine = (subject, why) => (subject === 'door' ? `- a new person cannot get in: ${why}` : subject === 'list' ? `- ${why}` : `- ${subject.slice(6)}: ${why}`);
const upLine = (subject) => (subject === 'door' ? '- a new person can sign in and pair again' : subject === 'list' ? '- the public world list is read again' : `- ${subject.slice(6)} answers again`);

/** The messages for one line against `state.subjects`. A world the line's list no longer has (unlisted, or gone) is
 *  forgotten without a word. → {down: text | null, up: text | null, subjects (both delivered), apply(deliveredDown,
 *  deliveredUp) → subjects} */
export function decide(state, line) {
  const prev = state?.subjects ?? {}, v = verdicts(line), next = {}, downs = [], ups = [];
  for (const [subject, was] of Object.entries(prev)) {
    if (subject.startsWith('world ') && line.list && !(subject in v)) continue;   // no longer listed: never named
    if (v[subject] === undefined) next[subject] = was;
  }
  for (const [subject, why] of Object.entries(v)) {
    if (why === undefined) continue;
    const t = turn(prev[subject], why === null);
    next[subject] = { failed: t.failed, told: t.told };
    if (t.say === 'down') downs.push([subject, why]);
    if (t.say === 'up') ups.push(subject);
  }
  const down = downs.length ? scrubAddresses(`Souls alert: the hourly check failed twice in a row\n${downs.map(([s, w]) => downLine(s, w)).join('\n')}\nWhat to do: ${RUNBOOK}`) : null;
  const up = ups.length ? `Souls recovered:\n${ups.map(upLine).join('\n')}` : null;
  const apply = (sentDown, sentUp) => {
    const out = structuredClone(next);
    if (sentDown) for (const [s] of downs) out[s].told = true;
    if (sentUp) for (const s of ups) out[s].told = false;
    return out;
  };
  return { down, up, apply };
}

// ── The day, for the job summary and the issue's day of results.

/** The lines of `file` from the last KEEP_DAYS days. */
export function readLines(file, nowMs = Date.now()) {
  let text = '';
  try { text = readFileSync(file, 'utf8'); } catch { return []; }
  const since = nowMs - KEEP_DAYS * 86_400_000;
  return text.split('\n').flatMap((l) => { try { const j = JSON.parse(l); return Date.parse(j.at) >= since ? [j] : []; } catch { return []; } });
}

/** One UTC day's checks as markdown: the counts, then one row a check. */
export function dayMarkdown(lines, day) {
  const of = lines.filter((l) => typeof l?.at === 'string' && l.at.startsWith(day));
  const skipped = of.filter((l) => l.skipped).length, failed = of.filter((l) => !l.ok).length;
  const worldsDown = (l) => Object.entries(l.worlds ?? {}).filter(([, w]) => w).map(([s]) => s);
  const rows = of.map((l) => `| ${l.at.slice(11, 16)} | ${l.skipped ? `skipped: ${l.skipped}` : l.ok ? 'ok' : `failed at ${l.step}: ${l.why}`} | ${l.signin_s ?? '-'} | ${l.pair_s ?? '-'} | ${l.withdrawn === false ? 'no' : l.withdrawn ? 'yes' : '-'} | `
    + `${l.list === false ? 'list not read' : `${Object.keys(l.worlds ?? {}).length - worldsDown(l).length} of ${Object.keys(l.worlds ?? {}).length}${worldsDown(l).length ? ` (down: ${worldsDown(l).join(', ')})` : ''}`} |`);
  return [`### The hourly check, ${day} (UTC)`, '', `${of.length} checks: ${of.length - skipped - failed} good, ${failed} failed, ${skipped} skipped`, '',
    '| at | sign-in and pairing | sign-in s | pairing s | withdrawn | listed worlds answering |', '|---|---|---|---|---|---|', ...rows, ''].join('\n');
}

// ── The command line.

const readJson = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };
const writeJson = (file, value) => { writeFileSync(`${file}.tmp`, JSON.stringify(value)); renameSync(`${file}.tmp`, file); };

/** The site's real io: a browser for the sign-in, plain requests for the rest. */
async function siteIo(site, env, repo) {
  const post = async (path, body) => {
    const r = await fetch(`${site}${path}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.timeout(REQUEST_MS) });
    return { status: r.status, body: await r.json().catch(() => null) };
  };
  return {
    busy: () => holder({ repo, token: env.GH_TOKEN }),
    slugs: async () => { const m = await worldList(`${site}/__sim/worlds.json`); return m ? [...m.keys()].sort() : null; },
    directory: post,
    world: (slug, view) => worldCheck(site, slug, view),
    signIn: async () => {
      const { chromium, launchOptions } = await import('../../../../tools/world-launcher/deploy/ship/browser.mjs');
      const { signInByTicket, accountPost } = await import('../../../../tools/release/test-person.mjs');
      const browser = await chromium().launch(launchOptions(['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'], env));
      const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
      const open = async () => {
        const page = await context.newPage();
        const why = await signInByTicket(page, `${site}/w/${PAIR_WORLD}/`, { env });
        if (why) return { why };
        const who = await page.waitForFunction(() => window.Clerk?.user?.id, null, { timeout: 30_000 }).then((h) => h.jsonValue(), () => null);
        return who === env.SIM_FIRST_DAY_USER ? { page } : { why: 'the page is not signed in as the test person' };
      };
      const close = () => browser.close().catch(() => {});
      try {
        let at = await open();
        if (at.why) { await close(); return { why: at.why }; }
        const v = await accountPost(at.page, '/v1/account/view-token', {});
        if (v.status !== 200 || !Array.isArray(v.body?.owned)) { await close(); return { why: `the directory's view token answered ${v.status || 'nothing (no session)'}` }; }
        // a decline that finds the page broken signs in again on a new page, once
        let again = false;
        const decline = async (code) => {
          const r = await accountPost(at.page, '/v1/pair/decline', { code }).catch(() => ({ status: 0 }));
          if (r.status === 0 && !again) { again = true; const b = await open(); if (!b.why) at = b; }
          return r;
        };
        return { view: typeof v.body.token === 'string' ? v.body.token : null, decline, close };
      } catch (e) { await close(); throw e; }
    },
  };
}

if (isMain(import.meta.url)) {
  const [cmd, ...argv] = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  if (cmd === 'due') console.log(due(readJson(opt('state')), Date.now()) ? 'due' : 'not due');
  else if (cmd === 'asked') { writeJson(opt('state'), asked(readJson(opt('state')), Date.now())); console.log('the hourly check was asked for'); }
  else if (cmd === '--day') console.log(dayMarkdown(readLines(opt('out'), Date.parse(`${opt('day')}T23:59:59Z`) || Date.now()), opt('day')));
  else if (cmd === 'run') {
    const env = { ...process.env };
    if (!env.CLERK_SECRET_KEY || !env.SIM_FIRST_DAY_USER) { console.log('door: not configured'); process.exit(0); }
    const site = (opt('site') ?? 'https://soul.game').replace(/\/$/, ''), statePath = opt('state'), out = opt('out');
    if (!statePath || !out || !opt('sink')) { console.error('run --site <origin> --state <file> --out <file> --sink <sink> [--repo <owner/name>]'); process.exit(2); }
    const line = await check(await siteIo(site, env, opt('repo') ?? env.GITHUB_REPOSITORY));
    writeFileSync(`${out}.tmp`, [...readLines(out), line].map((l) => JSON.stringify(l)).join('\n') + '\n');
    renameSync(`${out}.tmp`, out);
    const state = readJson(statePath), d = decide(state, line), send = watchSink(opt('sink'));
    const sentDown = d.down ? await send(d.down) : false, sentUp = d.up ? await send(d.up) : false;
    writeJson(statePath, { subjects: d.apply(sentDown, sentUp) });
    // Counts only: the log is public.
    const worlds = Object.values(line.worlds);
    console.log(JSON.stringify({ at: line.at, ok: line.ok, skipped: line.skipped ? 1 : 0, step: line.step, signin_s: line.signin_s, pair_s: line.pair_s,
      withdrawn: line.withdrawn ?? null, worlds: worlds.length, worlds_down: worlds.filter(Boolean).length, sent: (sentDown ? 1 : 0) + (sentUp ? 1 : 0) }));
    process.exit(0);
  } else { console.error('due | asked | run | --day (see the top of door.mjs)'); process.exit(2); }
}
