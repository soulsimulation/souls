#!/usr/bin/env node
// The watcher off the machine (Engine v2 O15, #2808): tells the owner when a world is in trouble or a machine is gone.
// It runs every five minutes from this repository's scheduled workflow (.github/workflows/watch.yml, #6582), off every
// machine; a machine of our own can run the same command each minute, or keep it running with `--every 60`. A watcher
// on the machine dies with it.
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
// The machine itself (#6378), judged here from the look's `services`, `disk`, `tasks` and `memory`:
// `service down` (a state) when a unit that should be up is not active on all three looks; `service restarting` (an
// event, said once like `killed`) when a unit's restart counter rose by RESTARTS or more since the last run (a fall,
// a unit stopped and started by hand, is learned, not told; the first run only learns the counters); `disk` (a state)
// when free bytes are under DISK_PCT (10 %, `--disk-pct`) of the total; `full` (a state) when the machine has no room
// for one more world by the directory's own rule (#5491, v2/crates/directoryd/src/worlds/list/fit.rs): the slice's
// anon × 5/4 + a new world (NEW_WORLD_GB, `--new-world-gb`) × 5/4 + RESERVE_GB (`--reserve-gb`) over its memory cap,
// or its tasks + TASKS_PER_WORLD over its task cap. The two share no code (one is Rust, one runs off the machine), so
// both tests use the same table and each names the other.
//
//   node watch.mjs --instances <instances.json> --state <state.json> --sink <sink> [--every 60] [--memory-pct 85]
//     [--disk-pct 10] [--new-world-gb 1] [--reserve-gb 2]
//   node watch.mjs --test --sink <sink>               the one test line through the sink; 1 when not delivered
//   node watch.mjs --instances <file> --facts [--world-list <url>]                      the look's numbers, markdown
//   node watch.mjs --instances <file> --report-since <ISO time> [--world-list <url>]    unplanned restarts, markdown
// `--facts` and `--report-since` look once, send nothing and exit 2 when a look did not answer. Their text may be
// public: a world is its slug only when the public world list (`--world-list`) has it, else `unlisted-<n>`, and
// `world-<n>` when the list cannot be read. A run prints counts only: `{"at", "looks", "down", "sent"}`.
// instances.json: {"instances": [{"name": "<short name>", "url": "https://<host>/ops/watch", "token_env": "<VAR>"}]}
//   (the token, when the look asks one, is read from that environment variable, never from the file).
// Sinks: `discord-webhook` (the delivery: a post to a Discord channel's webhook, its URL read from the file
// DISCORD_WEBHOOK_FILE names, one line as the operator's `notify` keeps it, or from DISCORD_WEBHOOK_URL; never from
// the repository and never printed), `dry` (prints each message it would send and counts it delivered),
// `file:<path>` (a test sink: one JSON line per message), `discord-dm` (a bot's direct message, DISCORD_BOT_TOKEN and
// DISCORD_USER_ID from the environment).
import { isMain } from '../../../../tools/lib/is-main.mjs';
import { appendFileSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { KEPT_LINES, STARTS_WINDOW_MS } from './look.mjs';

export const LOOKS = 3;
export const GAP_MS = 10_000;
export const TIMEOUT_MS = 8_000;   // a look pauses 2.5 s between its two reads
export const MEMORY_PCT = 85;
export const RESTARTS = 3;
export const DISK_PCT = 10;
export const NEW_WORLD_GB = 1;      // the directory's DIRECTORYD_FIT_NEW_BYTES default (#5491)
export const RESERVE_GB = 2;        // its DIRECTORYD_FIT_RESERVE_BYTES default
export const TASKS_PER_WORLD = 45;  // a world's ~30 threads and its gateway's

const stamp = (ms) => new Date(ms).toISOString().slice(11, 16) + ' UTC';

const gb = (b) => (b / 2 ** 30).toFixed(1);
const who = (w) => (w.name ? `${w.name} (world ${w.world})` : `world ${w.world}`);

/** One look at one instance: `{[check]: reason | null}`, and the look itself as `body` when it answered. */
export async function lookAt(inst, opts = {}) {
  // opts: fetchImpl, env (the request); memoryPct, diskPct, newWorldGb, reserveGb (the judging)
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

/** How many more worlds fit by the directory's rule (#5491): the fewer of what the memory and the tasks allow, never
 *  below 0; null when the slice has neither cap (a laptop, or no slice). Whole numbers, as the directory computes. */
export function room(body, { newWorldGb = NEW_WORLD_GB, reserveGb = RESERVE_GB } = {}) {
  const m = body.memory, k = body.tasks, ways = [];
  if (m?.cap_bytes && Number.isFinite(m.anon_bytes)) {
    const per = Math.round(newWorldGb * 2 ** 30) * 5 / 4, left = m.cap_bytes - Math.round(reserveGb * 2 ** 30) - m.anon_bytes * 5 / 4;
    ways.push(Math.floor(left / per));
  }
  if (Number.isFinite(k?.max) && Number.isFinite(k?.current)) ways.push(Math.floor((k.max - k.current) / TASKS_PER_WORLD));
  return ways.length ? Math.max(0, Math.min(...ways)) : null;
}

function checksOf(inst, body, { memoryPct = MEMORY_PCT, diskPct = DISK_PCT, newWorldGb = NEW_WORLD_GB, reserveGb = RESERVE_GB } = {}) {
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
  for (const s of Array.isArray(body.services) ? body.services : []) {
    out[`service ${s.unit} on ${inst.name}`] = s.active ? null : `service down: ${s.state}`;
  }
  const d = body.disk;
  if (d?.total_bytes > 0) {
    const pct = (100 * d.free_bytes) / d.total_bytes;
    out[`disk on ${inst.name}`] = pct < diskPct ? `disk: ${Math.round(pct)} % free (${gb(d.free_bytes)} of ${gb(d.total_bytes)} GB), alert under ${diskPct} %` : null;
  }
  const n = room(body, { newWorldGb, reserveGb });
  if (n != null) out[`full on ${inst.name}`] = n < 1 ? 'full: no room for one more world (new worlds are refused)' : null;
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

/** `service restarting`: the lines for units whose restart counter rose by RESTARTS or more since `prev` (one
 *  instance's state at the last run), or none. A unit not counted before, or a counter that fell, is only learned. */
export function serviceRestarts(instName, prev, body) {
  if (!prev?.services || !Array.isArray(body?.services)) return [];
  return body.services.flatMap((s) => {
    const was = prev.services[s.unit];
    return was != null && s.restarts - was >= RESTARTS ? [`- service restarting: ${s.unit} on ${instName} restarted ${s.restarts - was} times since the last run (${was} -> ${s.restarts})`] : [];
  });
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
export async function looks(instances, { sleep = (ms) => new Promise((r) => setTimeout(r, ms)), ...opts } = {}) {
  const seen = {}, bodies = {};
  for (let i = 0; i < LOOKS; i++) {
    if (i) await sleep(GAP_MS);
    const results = await Promise.all(instances.map((inst) => lookAt(inst, opts)));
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
  // A world, memory or machine check that was down and is on no look of a reachable instance (moved, removed, a world's
  // gateway once the world stops) is no longer watched.
  for (const name of Object.keys(checks)) {
    const m = /^(?:(?:restarts of )?world .+|memory|service .+|disk|full) on (.+)$/.exec(name);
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
  const killed = [], unplanned = [], restarting = [], counted = { ...(state.kills ?? {}) };
  for (const [name, body] of Object.entries(bodies)) {
    const prev = state.kills?.[name], r = unplannedRestarts(name, prev, body, checks);
    killed.push(...kills(name, prev, body));
    unplanned.push(...r.lines);
    restarting.push(...serviceRestarts(name, prev, body));
    const units = Array.isArray(body.services) ? Object.fromEntries(body.services.map((s) => [s.unit, s.restarts])) : prev?.services;
    counted[name] = { ...counters(body), told: r.told, at: t, ...(units ? { services: units } : {}) };
  }
  const msgs = [];
  if (killed.length) msgs.push(`Souls alert: the kernel ended a world for memory\n${killed.join('\n')}`);
  if (unplanned.length) msgs.push(`Souls alert: a world restarted and nobody planned it\n${unplanned.join('\n')}`);
  if (restarting.length) msgs.push(`Souls alert: a service is restarting\n${restarting.join('\n')}`);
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

// ── The dispatched modes (#6582): their text goes to a public job summary, so a world is named by its slug only when
// the public world list has it, and never by its id.

export const TEST_LINE = 'Souls watcher: test message from the scheduled workflow';

/** World id -> its public name: the slug when `slugs` (the public world list's) has the row's `name`, else
 *  `unlisted-<n>`; with no list (`slugs` null), `world-<n>`. n counts from 1 in sorted world id order. */
export function publicNames(body, slugs) {
  const out = new Map();
  let unlisted = 0;
  [...body.worlds].sort((a, b) => (a.world < b.world ? -1 : a.world > b.world ? 1 : 0)).forEach((w, i) => {
    if (!slugs) out.set(w.world, `world-${i + 1}`);
    else out.set(w.world, w.name && slugs.has(w.name) ? w.name : `unlisted-${++unlisted}`);
  });
  return out;
}

/** Each world's unplanned starts since `sinceMs`, counted by how the world ended. `complete` is false when the
 *  record may have dropped lines from after `sinceMs` (full, and begun after it: the count is then "at least"), when
 *  the look does not say how much record it read (a look from before #6582), or when there is no record. */
export function reportSince(body, sinceMs, names) {
  const rows = body.worlds.map((w) => {
    const name = names.get(w.world);
    if (!Array.isArray(w.unplanned)) return { world: name, unplanned: null, reasons: {}, complete: false };
    const found = w.unplanned.filter((u) => u.started_ms >= sinceMs), reasons = {};
    for (const u of found) reasons[u.how] = (reasons[u.how] ?? 0) + 1;
    const read = Number.isFinite(w.record_lines) && Number.isFinite(w.record_from_ms);
    return { world: name, unplanned: found.length, reasons, complete: read && (w.record_lines < KEPT_LINES || w.record_from_ms < sinceMs) };
  });
  return rows.sort((a, b) => (a.world < b.world ? -1 : 1));
}

/** A unit's public name: a gateway's world by its public name, never its id. */
const publicUnit = (unit, names) => unit.replace(/@(.+)$/, (_, w) => `@${names.get(w) ?? 'world'}`);

/** A world's unit (`unit`, `gateway` in the look, #6526) as printed: its fields, all null for a look from before them. */
const UNIT_FIELDS = ['anon_bytes', 'current_bytes', 'peak_bytes', 'tasks', 'cpu_usec'];
const unitOf = (u) => (u && typeof u === 'object' ? Object.fromEntries(UNIT_FIELDS.map((k) => [k, Number.isFinite(u[k]) ? u[k] : null])) : null);
const num = (v) => (Number.isFinite(v) ? v : null);

/** The look's numbers: the slice's memory against its cap, the services, the disk, the tasks, how many more worlds
 *  fit, and one row per world: what it and its gateway hold (#6526), with its template and Souls from the public world
 *  list (`opts.list`, worldList's map; an unlisted world has neither). */
export function facts(body, names, opts = {}) {
  const m = body.memory ?? {}, listed = (w) => (opts.list instanceof Map ? opts.list.get(names.get(w.world)) : null) ?? null;
  return {
    memory: { anon_bytes: m.anon_bytes ?? null, cap_bytes: m.cap_bytes ?? null, oom_kill: m.oom_kill ?? null },
    services: Array.isArray(body.services) ? body.services.map((s) => ({ ...s, unit: publicUnit(s.unit, names) })) : null,
    disk: body.disk ?? null,
    tasks: body.tasks ?? null,
    room: room(body, opts),
    worlds: body.worlds.map((w) => ({ world: names.get(w.world), state: w.state, trouble: w.trouble ?? null, detail: w.detail ?? null,
      starts_15m: w.starts_15m ?? null, unplanned: Array.isArray(w.unplanned) ? w.unplanned.length : null, oom_kill: w.oom_kill ?? null,
      template: listed(w)?.template ?? null, souls: num(listed(w)?.souls), last_start_ms: num(w.last_start_ms),
      unit: unitOf(w.unit), gateway: unitOf(w.gateway), held_bytes: num(w.held_bytes), in_use_bytes: num(w.in_use_bytes) }))
      .sort((a, b) => (a.world < b.world ? -1 : 1)),
  };
}

const cell = (v) => (v == null ? '-' : String(v).replaceAll('|', '/'));
const mb = (b) => (b == null ? null : `${Math.round(b / 2 ** 20)} MB`);
const sum = (vals) => (vals.some((v) => v != null) ? vals.reduce((n, v) => n + (v ?? 0), 0) : null);
const table = (head, rows) => [`| ${head.join(' | ')} |`, `|${head.map(() => '---').join('|')}|`, ...rows.map((r) => `| ${r.map(cell).join(' | ')} |`)].join('\n');

export function factsMarkdown(inst, f) {
  const { anon_bytes: anon, cap_bytes: cap, oom_kill } = f.memory;
  return [`## ${inst}: the look's numbers`, '',
    table(['slice memory', 'cap', 'of the cap', 'kills'], [[anon == null ? null : `${gb(anon)} GB`, cap == null ? 'none' : `${gb(cap)} GB`, anon != null && cap ? `${Math.round((100 * anon) / cap)} %` : null, oom_kill]]), '',
    f.services ? table(['service', 'active', 'state', 'restarts'], f.services.map((s) => [s.unit, s.active ? 'yes' : 'no', s.state, s.restarts])) : 'services: not read (no systemctl)', '',
    table(['disk free', 'of', 'free', 'tasks', 'task cap'], [[f.disk && `${gb(f.disk.free_bytes)} GB`, f.disk && `${gb(f.disk.total_bytes)} GB`,
      f.disk?.total_bytes ? `${Math.round((100 * f.disk.free_bytes) / f.disk.total_bytes)} %` : null, f.tasks?.current, f.tasks ? (f.tasks.max ?? 'none') : null]]), '',
    table(['world', 'state', 'trouble', 'starts in 15 min', 'unplanned in record', 'kills'], f.worlds.map((w) => [w.world, w.state, w.trouble && `${w.trouble}: ${w.detail}`, w.starts_15m, w.unplanned, w.oom_kill])), '',
    // #6526: what each world and its gateway hold. `-` is a part with no number (not running, or a look from before).
    // Processor seconds are since the last start; two runs ten minutes apart give the rate.
    table(['world', 'template', 'Souls', 'state', 'last start', 'anon', 'peak', 'tasks', 'processor', 'gateway anon', 'gateway tasks', 'held', 'in use'],
      f.worlds.map((w) => [w.world, w.template, w.souls, w.state, w.last_start_ms == null ? null : new Date(w.last_start_ms).toISOString().slice(0, 16).replace('T', ' '),
        mb(w.unit?.anon_bytes), w.unit?.peak_bytes != null ? mb(w.unit.peak_bytes) : w.unit?.current_bytes != null ? `${mb(w.unit.current_bytes)} now (no peak)` : null, w.unit?.tasks, w.unit?.cpu_usec == null ? null : `${(w.unit.cpu_usec / 1e6).toFixed(1)} s`,
        mb(w.gateway?.anon_bytes), w.gateway?.tasks, mb(w.held_bytes), mb(w.in_use_bytes)])), '',
    `all worlds: ${mb(sum(f.worlds.map((w) => w.unit?.anon_bytes))) ?? '-'} anon in ${sum(f.worlds.map((w) => w.unit?.tasks)) ?? '-'} tasks; their gateways: `
      + `${mb(sum(f.worlds.map((w) => w.gateway?.anon_bytes))) ?? '-'} in ${sum(f.worlds.map((w) => w.gateway?.tasks)) ?? '-'} tasks; `
      + `the slice: ${anon == null ? '-' : `${gb(anon)} GB`} in ${f.tasks?.current ?? '-'} tasks`, '',
    f.room == null ? 'room: not known (no cap)' : `room for ${f.room} more world${f.room === 1 ? '' : 's'}`, ''].join('\n');
}

export function sinceMarkdown(inst, since, rows) {
  const total = rows.reduce((n, r) => n + (r.unplanned ?? 0), 0), all = rows.every((r) => r.complete);
  return [`## ${inst}: unplanned restarts since ${new Date(since).toISOString()}`, '',
    `${all ? '' : 'at least '}${total} in all`, '',
    table(['world', 'unplanned', 'reasons', 'complete'], rows.map((r) => [r.world, r.unplanned, Object.entries(r.reasons).map(([how, n]) => `${how} x${n}`).join(', ') || null, r.complete ? 'yes' : 'at least'])), ''].join('\n');
}

/** The public world list (`/__sim/worlds.json`): slug -> `{template, souls}`, or null when it cannot be read. */
export async function worldList(url, { fetchImpl = fetch } = {}) {
  if (!url) return null;
  try {
    const r = await fetchImpl(url, { signal: AbortSignal.timeout(TIMEOUT_MS) });
    const list = r.ok ? (await r.json())?.worlds : null;
    return Array.isArray(list) ? new Map(list.filter((w) => w && !w.unlisted && typeof w.slug === 'string')
      .map((w) => [w.slug, { template: typeof w.template === 'string' ? w.template : null, souls: num(w.souls) }])) : null;
  } catch { return null; }
}

/** `--facts` or `--report-since`: one look at each instance, markdown out; 2 when a look did not answer. */
async function dispatched(instances, mode, since, listUrl, io = {}) {
  const slugs = await worldList(listUrl, io), out = [];
  let code = 0;
  for (const inst of instances) {
    const r = await lookAt(inst, io);
    if (!r.body) { out.push(`## ${inst.name}: no answer (${Object.values(r.checks)[0]})`, ''); code = 2; continue; }
    const names = publicNames(r.body, slugs);
    out.push(mode === 'facts' ? factsMarkdown(inst.name, facts(r.body, names, { ...io, list: slugs })) : sinceMarkdown(inst.name, since, reportSince(r.body, since, names)));
  }
  return { text: out.join('\n'), code };
}

const read = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const instances = read(opt('instances')).instances ?? [];
  const judge = { memoryPct: Number(opt('memory-pct', MEMORY_PCT)), diskPct: Number(opt('disk-pct', DISK_PCT)),
    newWorldGb: Number(opt('new-world-gb', NEW_WORLD_GB)), reserveGb: Number(opt('reserve-gb', RESERVE_GB)) };
  if (argv.includes('--test')) {
    const sent = await sink(opt('sink'))(TEST_LINE);
    console.log(JSON.stringify({ sent: sent ? 1 : 0 }));
    process.exit(sent ? 0 : 1);
  }
  if (argv.includes('--facts') || argv.includes('--report-since')) {
    const since = argv.includes('--report-since') ? Date.parse(opt('report-since')) : null;
    if (since !== null && !Number.isFinite(since)) { console.error('--report-since: not a time (give one like 2026-11-30T12:00:00Z)'); process.exit(2); }
    if (!instances.length) { console.error('no instances'); process.exit(2); }
    const r = await dispatched(instances, since === null ? 'facts' : 'since', since, opt('world-list'), judge);
    console.log(r.text);
    process.exit(r.code);
  }
  const statePath = opt('state'), send = sink(opt('sink')), every = Number(opt('every', 0)) * 1000;
  for (;;) {
    const started = Date.now();
    const state = await run(instances, read(statePath), send, judge);
    writeFileSync(`${statePath}.tmp`, JSON.stringify(state));
    renameSync(`${statePath}.tmp`, statePath);
    // Counts only: the log may be public (#6582).
    const looks = instances.reduce((n, i) => n + (state.last.seen[`instance ${i.name}`] ?? []).filter((v) => v === null).length, 0);
    console.log(JSON.stringify({ at: state.last.at, looks, down: Object.keys(state.checks).length, sent: state.last.sent.length }));
    if (!every) break;
    await new Promise((r) => setTimeout(r, Math.max(0, every - (Date.now() - started))));
  }
}
