#!/usr/bin/env node
// The watcher off the machine (Engine v2 O15, #2808): tells the owner when a world is in trouble or a machine is gone.
// Run it each minute on another machine (any scheduler that runs each minute: a timer, cron, a hosted function), or
// keep it running with `--every 60`. A watcher on the machine dies with it.
//
// One run is three looks 10 s apart (LOOKS, GAP_MS) at each instance's GET /ops/watch (look.mjs, files only, so no
// look wakes a world). A check is the instance itself (reachable, answering) and each awake world on it (look.mjs's
// `down`, `stalled`, `lag`, `restart-loop`). A check failing on all three looks is down; passing on all three, up;
// anything else keeps what it was. A deploy's restart heals inside 20 s, so it sends nothing; a planned stop and a
// sleeping world are healthy in the look itself. One message per change of state: the run's new troubles in one, its
// recoveries in another, nothing while a check stays down. A message that fails to send is sent again next run (the
// change is only recorded once delivered). It reports; it restarts nothing.
//
// Memory (M10, #5490), judged here from the look's numbers so a drill can lower a threshold without touching the
// machine: `memory` when the slice's anonymous bytes are MEMORY_PCT (85 %, `--memory-pct`) of its cap or more on all
// three looks; `restarting` when a world started RESTARTS (3) times or more in the last 15 minutes. Both are states
// like the others: one message when they start, one when they end. `killed` is an event: when the slice's kill
// counter or a world's rose since the last run, or a world's restart record has a newer `exit oom-kill`, it is said
// once, with the world's name, and never "recovers". The first run only learns the counters.
//
// `unplanned restart` (#5640) is an event too: each start in the look's `unplanned` (look.mjs, from the supervisor's
// own restart record) that is newer than the last one told of its world is said once, with how the world ended and
// when. Two kinds add nothing to what is already sent: a memory kill (`killed` says it), and a loop (`restarting` says
// it). A loop is RESTARTS starts or more in 15 minutes, at least RESTARTS - 1 of them unplanned; its restarts wait for
// the `restarting` message, and are said one by one if it never comes. The first run only learns them.
//
//   node watch.mjs --instances <instances.json> --state <state.json> --sink <sink> [--every 60] [--memory-pct 85]
// instances.json: {"instances": [{"name": "<short name>", "url": "https://<host>/ops/watch", "token_env": "<VAR>"}]}
//   (the token, when the look asks one, is read from that environment variable, never from the file).
// Sinks: `discord-webhook` (the delivery: a post to a Discord channel's webhook, its URL read from the file
// DISCORD_WEBHOOK_FILE names, one line as the operator's `notify` keeps it, or from DISCORD_WEBHOOK_URL; never from
// the repository and never printed), `dry` (prints each message it would send and counts it delivered),
// `file:<path>` (a test sink: one JSON line per message), `discord-dm` (a bot's direct message, DISCORD_BOT_TOKEN and
// DISCORD_USER_ID from the environment).
import { isMain } from '../../../../tools/lib/is-main.mjs';
import { appendFileSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { STARTS_WINDOW_MS } from './look.mjs';

export const LOOKS = 3;
export const GAP_MS = 10_000;
export const TIMEOUT_MS = 8_000;   // a look pauses 2.5 s between its two reads
export const MEMORY_PCT = 85;
export const RESTARTS = 3;

const stamp = (ms) => new Date(ms).toISOString().slice(11, 16) + ' UTC';

const gb = (b) => (b / 2 ** 30).toFixed(1);
const who = (w) => (w.name ? `${w.name} (world ${w.world})` : `world ${w.world}`);

/** One look at one instance: `{[check]: reason | null}`, and the look itself as `body` when it answered. */
export async function lookAt(inst, opts = {}) {
  const r = await answer(inst, opts);
  return r.body ? { checks: checksOf(inst, r.body, opts), body: r.body } : { checks: r.checks, body: null };
}

async function answer(inst, { fetchImpl = fetch, env = process.env } = {}) {
  const name = `instance ${inst.name}`;
  let body;
  try {
    const headers = inst.token_env && env[inst.token_env] ? { authorization: `Bearer ${env[inst.token_env]}` } : {};
    const r = await fetchImpl(inst.url, { headers, signal: AbortSignal.timeout(TIMEOUT_MS) });
    if (!r.ok) return { checks: { [name]: `HTTP ${r.status}` } };
    body = await r.json();
  } catch (e) {
    return { checks: { [name]: e?.name === 'TimeoutError' ? `no answer in ${TIMEOUT_MS / 1000} s` : `unreachable (${e?.cause?.code ?? e?.name ?? 'error'})` } };
  }
  if (!Array.isArray(body?.worlds)) return { checks: { [name]: 'the look is not JSON with worlds' } };
  return { body };
}

function checksOf(inst, body, { memoryPct = MEMORY_PCT } = {}) {
  const out = { [`instance ${inst.name}`]: null };
  for (const w of body.worlds) {
    out[`world ${w.world} on ${inst.name}`] = w.trouble ? `${w.trouble}: ${w.detail}` : null;
    if (Number.isFinite(w.starts_15m)) {
      out[`restarts of world ${w.world} on ${inst.name}`] = w.starts_15m >= RESTARTS ? `restarting: ${who(w)} started ${w.starts_15m} times in 15 min` : null;
    }
  }
  const m = body.memory;
  if (m?.cap_bytes) {
    const pct = (100 * m.anon_bytes) / m.cap_bytes;
    out[`memory on ${inst.name}`] = pct >= memoryPct ? `memory: ${Math.round(pct)} % of the cap (${gb(m.anon_bytes)} of ${gb(m.cap_bytes)} GB), alert at ${memoryPct} %` : null;
  }
  return out;
}

/** The kill counters of one look: `{slice, worlds: {[world]: {oom_kill, last_oom_ms}}}`. */
const counters = (body) => ({
  slice: body.memory?.oom_kill ?? null,
  worlds: Object.fromEntries(body.worlds.map((w) => [w.world, { oom_kill: w.oom_kill ?? null, last_oom_ms: w.last_oom_ms ?? null }])),
});

/** `killed`: the lines for kills since `prev` (one instance's counters at the last run), or none. */
export function kills(instName, prev, body) {
  if (!prev || !body) return [];
  const now = counters(body), lines = [], named = new Set();
  for (const w of body.worlds) {
    const was = prev.worlds?.[w.world], is = now.worlds[w.world];
    const rose = was && ((is.oom_kill ?? 0) > (was.oom_kill ?? 0) || (is.last_oom_ms ?? 0) > (was.last_oom_ms ?? 0));
    const fresh = !was && is.last_oom_ms != null && is.last_oom_ms > (prev.at ?? Infinity);
    if (rose || fresh) { named.add(w.world); lines.push(`- killed: ${who(w)} on ${instName}, ended by the kernel for memory${is.last_oom_ms ? ` at ${stamp(is.last_oom_ms)}` : ''}`); }
  }
  const d = now.slice != null && prev.slice != null ? now.slice - prev.slice : 0;
  if (d > 0) lines.push(`- killed: ${d} kill${d === 1 ? '' : 's'} on ${instName} since the last run (slice counter ${prev.slice} -> ${now.slice})${named.size ? '' : ', world not known'}`);
  return lines;
}

/** `unplanned restart` (#5640): its lines since `prev` (one instance's state at the last run), and `told`
 *  `{[world]: ms}`, the start each world is told up to. `checks` are the run's, so a loop is known to have been said. */
export function unplannedRestarts(instName, prev, body, checks) {
  const lines = [], told = {};
  for (const w of body.worlds) {
    const upTo = prev && (prev.told?.[w.world] ?? prev.at);
    // No record, or a look from before #5640: keep what is known, so its answer never tells old restarts.
    if (!Array.isArray(w.unplanned)) { if (prev?.told?.[w.world] != null) told[w.world] = upTo; continue; }
    const fresh = upTo == null ? [] : w.unplanned.filter((u) => u.started_ms > upTo);
    const recent = w.unplanned.filter((u) => body.at_unix_ms - u.started_ms < STARTS_WINDOW_MS).length;
    if (w.starts_15m >= RESTARTS && recent >= RESTARTS - 1) {
      if (fresh.length && !checks[`restarts of world ${w.world} on ${instName}`]) { told[w.world] = upTo; continue; }
    } else {
      for (const u of fresh.filter((u) => !u.how.startsWith('oom-kill'))) {
        lines.push(`- unplanned restart: ${who(w)} on ${instName}, ${u.how}${u.ended_ms ? `, ended at ${stamp(u.ended_ms)}` : ''}, started again at ${stamp(u.started_ms)}`);
      }
    }
    told[w.world] = Math.max(upTo ?? 0, ...w.unplanned.map((u) => u.started_ms));
  }
  return { lines, told };
}

/** Three looks: `seen` `{[check]: [reason | null | undefined, ...]}` (undefined: not seen on that look), and each
 *  instance's last answered look. */
export async function looks(instances, { sleep = (ms) => new Promise((r) => setTimeout(r, ms)), fetchImpl, env, memoryPct } = {}) {
  const seen = {}, bodies = {};
  for (let i = 0; i < LOOKS; i++) {
    if (i) await sleep(GAP_MS);
    const results = await Promise.all(instances.map((inst) => lookAt(inst, { fetchImpl, env, memoryPct })));
    results.forEach((r, k) => {
      if (r.body) bodies[instances[k].name] = r.body;
      for (const [c, v] of Object.entries(r.checks)) (seen[c] ??= Array(LOOKS).fill(undefined))[i] = v;
    });
  }
  return { seen, bodies };
}

/** Edge-trigger: `{down, up, checks}`, `checks` the new {name: {since, reason}} of what is down. */
export function transitions(prev, seen, instances, now) {
  const checks = { ...prev }, down = [], up = [];
  const reachable = (inst) => seen[`instance ${inst}`]?.every((v) => v === null);
  for (const [name, vals] of Object.entries(seen)) {
    if (vals.every((v) => typeof v === 'string') && !checks[name]) {
      checks[name] = { since: now, reason: vals[LOOKS - 1] };
      down.push(`- ${name}: ${vals[LOOKS - 1]} (${LOOKS} looks over ${(GAP_MS * (LOOKS - 1)) / 1000} s)`);
    } else if (vals.every((v) => v === null) && checks[name]) {
      up.push(`- ${name} (down since ${stamp(checks[name].since)}, ${Math.round((now - checks[name].since) / 60_000)} min)`);
      delete checks[name];
    }
  }
  // A world or memory check that was down and is on no look of a reachable instance (moved, removed) is no longer watched.
  for (const name of Object.keys(checks)) {
    const m = /^(?:(?:restarts of )?world .+|memory) on (.+)$/.exec(name);
    if (m && !seen[name] && instances.includes(m[1]) && reachable(m[1])) {
      up.push(`- ${name} (no longer on the machine)`);
      delete checks[name];
    }
  }
  return { down, up, checks };
}

/** One run: three looks, then the messages. `send(text)` is true when delivered. Returns the new state. */
export async function run(instances, state, send, { now = Date.now, ...io } = {}) {
  const { seen, bodies } = await looks(instances, io);
  const t = now();
  const { down, up, checks } = transitions(state.checks ?? {}, seen, instances.map((i) => i.name), t);
  const killed = [], unplanned = [], counted = { ...(state.kills ?? {}) };
  for (const [name, body] of Object.entries(bodies)) {
    const prev = state.kills?.[name], r = unplannedRestarts(name, prev, body, checks);
    killed.push(...kills(name, prev, body));
    unplanned.push(...r.lines);
    counted[name] = { ...counters(body), told: r.told, at: t };
  }
  const msgs = [];
  if (killed.length) msgs.push(`Souls alert: the kernel ended a world for memory\n${killed.join('\n')}`);
  if (unplanned.length) msgs.push(`Souls alert: a world restarted and nobody planned it\n${unplanned.join('\n')}`);
  if (down.length) msgs.push(`Souls alert: a world or machine is in trouble\n${down.join('\n')}`);
  if (up.length) msgs.push(`Souls recovered:\n${up.join('\n')}`);
  let delivered = true;
  for (const m of msgs) delivered = (await send(m)) && delivered;
  return delivered
    ? { checks, kills: counted, last: { at: t, seen, sent: msgs, delivered } }
    : { checks: state.checks ?? {}, kills: state.kills ?? counted, last: { at: t, seen, sent: msgs, delivered } };
}

/** `discord-webhook`, `dry`, `file:<path>` or `discord-dm`. */
export function sink(spec, { env = process.env, fetchImpl = fetch, now = Date.now, log = console.log } = {}) {
  if (spec === 'dry') return async (text) => { log(`dry run, would send:\n${text}`); return true; };
  if (spec === 'discord-webhook') {
    const url = () => (env.DISCORD_WEBHOOK_FILE ? readFileSync(env.DISCORD_WEBHOOK_FILE, 'utf8') : (env.DISCORD_WEBHOOK_URL ?? '')).trim();
    return async (text) => {
      try {
        const to = url();
        if (!/^https:\/\/(?:[a-z]+\.)?discord(?:app)?\.com\/api\/webhooks\//.test(to)) throw new Error('no Discord webhook (DISCORD_WEBHOOK_FILE or DISCORD_WEBHOOK_URL)');
        const r = await fetchImpl(to, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ username: 'Souls watcher', content: text.slice(0, 1900), allowed_mentions: { parse: [] } }), signal: AbortSignal.timeout(20_000) });
        if (!r.ok) throw new Error(`HTTP ${r.status}`);
        return true;
      } catch (e) { console.error(`message not delivered: ${e.message}`); return false; }
    };
  }
  if (spec.startsWith('file:')) {
    const path = spec.slice(5);
    return async (text) => { appendFileSync(path, JSON.stringify({ at_unix_ms: now(), text }) + '\n'); return true; };
  }
  if (spec === 'discord-dm') {
    const headers = { authorization: `Bot ${env.DISCORD_BOT_TOKEN}`, 'content-type': 'application/json' };
    const call = async (path, payload) => {
      const r = await fetchImpl(`https://discord.com/api/v10${path}`, { method: 'POST', headers, body: JSON.stringify(payload), signal: AbortSignal.timeout(20_000) });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return r.json();
    };
    return async (text) => {
      try {
        const { id } = await call('/users/@me/channels', { recipient_id: env.DISCORD_USER_ID });
        await call(`/channels/${id}/messages`, { content: text.slice(0, 1900), allowed_mentions: { parse: [] } });
        return true;
      } catch (e) { console.error(`message not delivered: ${e.message}`); return false; }
    };
  }
  throw new Error(`unknown sink ${spec}`);
}

const read = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const instances = read(opt('instances')).instances ?? [];
  const statePath = opt('state'), send = sink(opt('sink')), every = Number(opt('every', 0)) * 1000;
  const memoryPct = Number(opt('memory-pct', MEMORY_PCT));
  for (;;) {
    const started = Date.now();
    const state = await run(instances, read(statePath), send, { memoryPct });
    writeFileSync(`${statePath}.tmp`, JSON.stringify(state));
    renameSync(`${statePath}.tmp`, statePath);
    console.log(JSON.stringify({ at: state.last.at, down: Object.keys(state.checks), sent: state.last.sent.length }));
    if (!every) break;
    await new Promise((r) => setTimeout(r, Math.max(0, every - (Date.now() - started))));
  }
}
