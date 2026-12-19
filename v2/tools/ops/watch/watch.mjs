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
// recoveries in another, nothing while a check stays down, but for a world in trouble that is then held: that is told
// once too, with its reason (#8105), since no restart follows. A message that fails to send is sent again next run (the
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
// The day (#6527): `late ticks` (a state) when a world's ticks on time (tickShare(), from the look's `ticks` counters,
// the difference between two runs) are under ON_TIME (99 %) on two runs in a row; a run whose counters fell (a
// restart) is skipped and keeps the last verdict. And one daily message, the watcher's heartbeat: at the first run on
// or after `--daily-hour` (7) UTC each day, once (the day posted is kept in the state; a message not delivered is
// tried again on the next run). For each world the look's `day` (look.mjs daily(), the 24 hours before the look), its
// ticks on time and its public stream's parts on time (#8091, lateParts()) since the last daily message, its memory
// against its cap, and yesterday's dollars (the look's `cost_usd_day`: "not metered" with no meter, "example price" while prices.json holds no invoice, #6588); for each
// machine the services seen down since the last daily message, the disk and the days until it is full, and the room;
// then the same sums over the last seven days posted (KEEP_DAYS). The watcher's own silence is never health: a run more
// than SILENT_MS (30 min) after the last one tells the gap first (silence()), and the daily line says how many runs
// there were since the last one and how long the watcher was silent.
//
//   node watch.mjs --instances <instances.json> --state <state.json> --sink <sink> [--every 60] [--memory-pct 85]
//     [--disk-pct 10] [--new-world-gb 1] [--reserve-gb 2] [--daily-hour 7] [--world-list <url>]
//   node watch.mjs --instances <file> --daily [--world-list <url>]           the day's table, markdown; sends nothing
//   node watch.mjs --test --sink <sink>               the one test line through the sink; 1 when not delivered
//   node watch.mjs --instances <file> --facts [--world-list <url>]                      the look's numbers, markdown
//   node watch.mjs --instances <file> --report-since <ISO time> [--world-list <url>]    unplanned restarts, markdown
// `--facts`, `--report-since` and `--daily` look once, send nothing and exit 2 when a look did not answer. Their text may be
// public: a world is its slug only when the public world list (`--world-list`) has it, else `unlisted-<n>`, and
// `world-<n>` when the list cannot be read. A run prints counts only: `{"at", "looks", "down", "sent", "daily", "silent_min"}`.
// instances.json: {"instances": [{"name": "<short name>", "url": "https://<host>/ops/watch", "token_env": "<VAR>"}]}
//   (the token, when the look asks one, is read from that environment variable, never from the file).
// Sinks: `discord-webhook` (the delivery: a post to a Discord channel's webhook, its URL read from the file
// DISCORD_WEBHOOK_FILE names, one line as the operator's `notify` keeps it, or from DISCORD_WEBHOOK_URL; never from
// the repository and never printed), `dry` (prints each message it would send and counts it delivered),
// `file:<path>` (a test sink: one JSON line per message), `discord-dm` (a bot's direct message, DISCORD_BOT_TOKEN and
// DISCORD_USER_ID from the environment), `github-issue` (a comment on this repository's open issue titled ISSUE_TITLE,
// the issue opened by the first message; GH_TOKEN and GITHUB_REPOSITORY from the environment). An issue is public, so
// that sink is `public`: a run names each world as publicNames() does (`--world-list`), and every message it sends
// loses world ids, addresses and absolute paths (publicText(), scrubAddresses()).
import { isMain } from '../is-main.mjs';   // the ops folder's copy: the release installs this file too, for beat.mjs's sinks
import { appendFileSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { KEPT_LINES, STARTS_WINDOW_MS } from './look.mjs';
import { money } from '../cost/cost.mjs';

export const LOOKS = 3;
export const GAP_MS = 10_000;
export const TIMEOUT_MS = 8_000;   // a look pauses 2.5 s between its two reads
export const MEMORY_PCT = 85;
export const RESTARTS = 3;
export const DISK_PCT = 10;
/** #8431: how long a world's public stream may stay `degraded` (its recovery refused and tried again) before it is trouble. */
export const DEGRADED_MS = 15 * 60_000;
export const NEW_WORLD_GB = 1;      // the directory's DIRECTORYD_FIT_NEW_BYTES default (#5491)
export const RESERVE_GB = 2;        // its DIRECTORYD_FIT_RESERVE_BYTES default
export const TASKS_PER_WORLD = 45;  // a world's ~30 threads and its gateway's
export const ON_TIME = 0.99;        // `late ticks` under this share of ticks on time, two runs in a row
export const DAILY_HOUR = 7;        // UTC
export const KEEP_DAYS = 7;
export const SILENT_MS = 30 * 60_000;   // the schedule runs every 5 min, and GitHub starts a run up to 15 min late
const DAY_MS = 24 * 3600_000;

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
    if (!r.ok) return { checks: { [name]: `HTTP ${r.status}${r.status === 401 && inst.token_env && !env[inst.token_env] ? ` (no token: ${inst.token_env} is not set)` : ''}` } };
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

/** Ticks on time since the last run, per world: `{share, ticks, over}` (`ticks` counted, `over` over budget), from
 *  the look's `ticks` counters against `prev` (`{[world]: {count, over_budget}}`, the last run's); null with no last
 *  run, no counters (a world not awake), no tick since, or counters that fell (a restart: that run is skipped). */
export function tickShare(prev, body) {
  return Object.fromEntries(body.worlds.map((w) => {
    const was = prev?.[w.world], is = w.ticks;
    if (!was || !Number.isFinite(is?.count) || !Number.isFinite(was.count)) return [w.world, null];
    const ticks = is.count - was.count, over = (is.over_budget ?? 0) - (was.over_budget ?? 0);
    return [w.world, ticks > 0 && over >= 0 && over <= ticks ? { share: 1 - over / ticks, ticks, over } : null];
  }));
}

/** Public-stream parts named since the last daily message, per world (#8091), from the look's `parts` counters against
 *  `prev` (the last run's) added to `day`: `{[world]: {count, over, worst_us}}`. Counters that fell are a restarted
 *  world's, whose parts are all new. `worst_us` is the latest part of these when the world's worst since its start rose
 *  with them, else null: it is no later than that worst. No entry: not awake, a world that does not count its parts, or
 *  its first run seen. A still world's count does not move: an entry of 0, never on time. */
export function lateParts(prev, body, day = {}) {
  const out = structuredClone(day);
  for (const w of body.worlds) {
    const is = w.parts;
    let was = prev?.[w.world];
    if (!was || !Number.isFinite(is?.count)) continue;
    if (is.count < was.count || is.over_250 < was.over_250 || is.max_us < was.max_us) was = { count: 0, over_250: 0, max_us: 0 };
    const d = (out[w.world] ??= { count: 0, over: 0, worst_us: null });
    d.count += is.count - was.count; d.over += is.over_250 - was.over_250;
    if (is.max_us > was.max_us) d.worst_us = Math.max(d.worst_us ?? 0, is.max_us);
  }
  return out;
}

const pct = (x, places = 0) => `${(100 * x).toFixed(places)} %`;

/** `late ticks` for one instance's look: the checks as three looks (`seen`), the verdicts to keep (`late`), and the
 *  ticks counted per world since the last daily message (`day`, added to `prev.day_ticks`). */
function lateTicks(instName, prev, body) {
  const shares = tickShare(prev?.ticks, body), seen = {}, late = {}, day = structuredClone(prev?.day_ticks ?? {});
  for (const w of body.worlds) {
    const s = shares[w.world], key = `late ticks of world ${w.world} on ${instName}`, was = prev?.late?.[w.world] === true;
    if (!s) {   // not awake: not late; counters that fell: skipped, the verdict kept
      if (w.ticks && was) late[w.world] = true;
      seen[key] = Array(LOOKS).fill(w.ticks ? undefined : null);
      continue;
    }
    const d = (day[w.world] ??= { ticks: 0, over: 0 });
    d.ticks += s.ticks; d.over += s.over;
    late[w.world] = s.share < ON_TIME;
    const reason = `late ticks: ${who(w)} on time ${pct(s.share, 1)} of ${s.ticks} ticks since the last run, late on the run before too, alert under ${pct(ON_TIME)}`;
    seen[key] = Array(LOOKS).fill(!late[w.world] ? null : was ? reason : undefined);
  }
  return { seen, late, day };
}

/** The `full` reasons of one look over every machine (#6540): the directory places a new world on the next machine
 *  with room, so a full machine is told as such while another that answered has room (or no cap: not known, not
 *  refused), and every machine full is told as the cause of refused creates, with what to do: add a machine. */
export const FULL_NEXT = 'full: no room for one more world (new worlds go to the next machine with room)';
export const FULL_EVERY = 'full: no room for one more world on any machine (new worlds are refused): add a machine';
export function nextMachine(instances, results) {
  const full = (k) => `full on ${instances[k].name}`;
  const room = results.some((r, k) => r.body && typeof r.checks[full(k)] !== 'string');
  for (const [k, r] of results.entries()) if (typeof r.checks[full(k)] === 'string') r.checks[full(k)] = room ? FULL_NEXT : FULL_EVERY;
  return results;
}

/** Three looks: `seen` `{[check]: [reason | null | undefined, ...]}` (undefined: not seen on that look), and each
 *  instance's last answered look. */
export async function looks(instances, { sleep = (ms) => new Promise((r) => setTimeout(r, ms)), ...opts } = {}) {
  const seen = {}, bodies = {};
  for (let i = 0; i < LOOKS; i++) {
    if (i) await sleep(GAP_MS);
    const results = nextMachine(instances, await Promise.all(instances.map((inst) => lookAt(inst, opts))));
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
  const held = (v) => typeof v === 'string' && v.startsWith('held: ');
  for (const [name, vals] of Object.entries(seen)) {
    if (vals.every((v) => typeof v === 'string') && (!checks[name] || (vals.every(held) && !held(checks[name].reason)))) {
      checks[name] = { since: now, reason: vals[LOOKS - 1] };
      down.push(`- ${name}: ${vals[LOOKS - 1]}${name.startsWith('late ticks') ? '' : ` (${LOOKS} looks over ${(GAP_MS * (LOOKS - 1)) / 1000} s)`}`);
    } else if (vals.every((v) => v === null) && checks[name]) {
      up.push(`- ${name} (down since ${stamp(checks[name].since)}, ${Math.round((now - checks[name].since) / 60_000)} min)`);
      delete checks[name];
    }
  }
  // A world, memory or machine check that was down and is on no look of a reachable instance (moved, removed, a world's
  // gateway once the world stops) is no longer watched.
  for (const name of Object.keys(checks)) {
    const m = /^(?:(?:restarts of |late ticks of |stream of )?world .+|memory|service .+|disk|full) on (.+)$/.exec(name);
    if (m && !seen[name] && instances.includes(m[1]) && reachable(m[1])) {
      up.push(`- ${name} (no longer on the machine)`);
      delete checks[name];
    }
  }
  return { down, up, checks };
}

export const span = (ms) => { const m = Math.round(ms / 60_000); return m >= 60 ? `${Math.floor(m / 60)} h ${m % 60} min` : `${m} min`; };
export const when = (ms) => `${new Date(ms).toISOString().slice(0, 16).replace('T', ' ')} UTC`;

/** The watcher's own silence (#6527): silence is never health. A gap over SILENT_MS since the last run is told by the
 *  next run (`gaps`, kept until delivered), and the daily line says how the watcher ran since the last one (`runs`:
 *  `{since, count, silent_ms, longest_ms, longest_from}`, the silent time the sum of those gaps). */
export function silence(state, t) {
  const last = state.last?.at, gap = Number.isFinite(last) && t - last > SILENT_MS ? { from: last, to: t } : null;
  const runs = { ...(state.runs ?? { since: last ?? t, count: 0, silent_ms: 0, longest_ms: 0, longest_from: null }) };
  runs.count += 1;
  if (gap) {
    runs.silent_ms += gap.to - gap.from;
    if (gap.to - gap.from > runs.longest_ms) Object.assign(runs, { longest_ms: gap.to - gap.from, longest_from: gap.from });
  }
  return { gaps: [...(state.silent ?? []), ...(gap ? [gap] : [])], runs };
}
export const silentLine = (g) => `- no run from ${when(g.from)} to ${when(g.to)} (${span(g.to - g.from)}; it runs every 5 min)`;
const runsLine = (r) => `watcher: ${r.count} run${r.count === 1 ? '' : 's'} since ${when(r.since)}; silent ${r.silent_ms ? span(r.silent_ms) : 'never'} over ${span(SILENT_MS)}`
  + `${r.longest_from == null ? '' : `, the longest ${span(r.longest_ms)} from ${when(r.longest_from)}`}`;

/** One run: three looks, then the messages, then the daily message when it is due (`dailyHour`, UTC; null: none,
 *  the command line gives DAILY_HOUR). `send(text)` is true when delivered. Returns the new state. */
export async function run(instances, state, send, { now = Date.now, dailyHour = null, slugs = null, ...io } = {}) {
  const { seen, bodies } = await looks(instances, io);
  // A public sink (`github-issue`) is sent each message by public names only (#5640).
  const shown = send.public ? (m) => publicText(m, bodies, slugs) : (m) => m;
  const t = now(), ticked = {}, quiet = silence(state, t);
  for (const [name, body] of Object.entries(bodies)) Object.assign(seen, (ticked[name] = lateTicks(name, state.kills?.[name], body)).seen);
  // #8431: a stream `degraded` past DEGRADED_MS. Its health says no start time, so the first run that saw it degraded
  // is kept (`degraded`), as agreeing looks are, and forgotten once it is not.
  const degraded = {};
  for (const [name, body] of Object.entries(bodies)) {
    for (const w of body.worlds) {
      if (!w.stream) continue;
      const key = `stream of world ${w.world} on ${name}`;
      let v = null;
      if (w.stream.state === 'degraded') {
        const first = degraded[key] = state.degraded?.[key] ?? t;
        if (t - first > DEGRADED_MS) v = `stream: its public stream has been degraded for ${span(t - first)}${w.stream.tries == null ? '' : `, ${w.stream.tries} tries refused`}: ${String(w.stream.fault ?? 'no fault recorded').slice(0, 200)}`;
      }
      seen[key] = Array(LOOKS).fill(v);
    }
  }
  const { down, up, checks } = transitions(state.checks ?? {}, seen, instances.map((i) => i.name), t);
  const killed = [], unplanned = [], restarting = [], counted = { ...(state.kills ?? {}) };
  for (const [name, body] of Object.entries(bodies)) {
    const prev = state.kills?.[name], r = unplannedRestarts(name, prev, body, checks);
    killed.push(...kills(name, prev, body));
    unplanned.push(...r.lines);
    restarting.push(...serviceRestarts(name, prev, body));
    const units = Array.isArray(body.services) ? Object.fromEntries(body.services.map((s) => [s.unit, s.restarts])) : prev?.services;
    const downNow = Object.keys(checks).flatMap((c) => { const m = /^service (.+) on (.+)$/.exec(c); return m && m[2] === name ? [m[1]] : []; });
    counted[name] = { ...counters(body), told: r.told, at: t, ...(units ? { services: units } : {}),
      ticks: Object.fromEntries(body.worlds.map((w) => [w.world, w.ticks ?? null])), late: ticked[name].late, day_ticks: ticked[name].day,
      // A world not awake on this run keeps its last counters: what it counts next is still new.
      parts: Object.fromEntries(body.worlds.map((w) => [w.world, w.parts ?? prev?.parts?.[w.world] ?? null])), day_parts: lateParts(prev?.parts, body, prev?.day_parts),
      day_down: [...new Set([...(prev?.day_down ?? []), ...downNow])] };
  }
  let msgs = [];
  if (quiet.gaps.length) msgs.push(`Souls watcher: it was silent, so trouble in that time was not told as it came\n${quiet.gaps.map(silentLine).join('\n')}`);
  if (killed.length) msgs.push(`Souls alert: the kernel ended a world for memory\n${killed.join('\n')}`);
  if (unplanned.length) msgs.push(`Souls alert: a world restarted and nobody planned it\n${unplanned.join('\n')}`);
  if (restarting.length) msgs.push(`Souls alert: a service is restarting\n${restarting.join('\n')}`);
  if (down.length) msgs.push(`Souls alert: a world or machine is in trouble\n${down.join('\n')}`);
  if (up.length) msgs.push(`Souls recovered:\n${up.join('\n')}`);
  msgs = msgs.map(shown);
  let delivered = true;
  for (const m of msgs) delivered = (await send(m)) && delivered;
  const kept = delivered ? counted : (state.kills ?? counted), day = new Date(t).toISOString().slice(0, 10);
  let daily = state.daily ?? null, posted = false, runs = quiet.runs;
  if (dailyHour != null && new Date(t).getUTCHours() >= dailyHour && daily?.posted_day !== day) {
    const d = dailyMessage(instances, bodies, kept, daily, t, { ...io, runs });
    if (await send(shown(d.text))) {
      posted = true;
      runs = { since: t, count: 0, silent_ms: 0, longest_ms: 0, longest_from: null };
      daily = { posted_day: day, posted_at: t, days: [...(daily?.days ?? []), d.record].slice(-KEEP_DAYS), free_bytes: d.free_bytes };
      for (const name of Object.keys(bodies)) if (kept[name]) kept[name] = { ...kept[name], day_ticks: {}, day_parts: {}, day_down: [] };
    }
  }
  const last = { at: t, seen, sent: msgs, delivered, daily: posted, silent_ms: quiet.gaps.reduce((n, g) => n + g.to - g.from, 0) };
  // `door`: when the hourly check (door.mjs, #8113) was last asked for, carried for door.mjs `due`
  return { checks: delivered ? checks : (state.checks ?? {}), kills: kept, ...(daily ? { daily } : {}), runs, ...(delivered ? {} : { silent: quiet.gaps }), last,
    ...(state.door ? { door: state.door } : {}), ...(Object.keys(degraded).length ? { degraded } : {}) };
}

/** One world's day: its share of time up (null when it was stopped or asleep all day), restarts, ticks on time
 *  (`ticks` `{ticks, over}`, or null), its stream's parts (`parts` `{count, over, worst_us}`, or null; `parts_max_us` the
 *  latest since it started), memory against its cap, share of the day asleep. */
function dayRow(w, label, ticks, example, parts) {
  const d = w.day, base = d ? DAY_MS - d.asleep_ms - d.stopped_ms : 0;
  return { world: label, key: w.world, up: d && base > 0 ? d.up_ms / base : null, up_ms: d?.up_ms ?? null, base_ms: d ? base : null,
    asleep: d ? d.asleep_ms / DAY_MS : null, unplanned: d?.unplanned ?? null, reasons: d?.reasons ?? {}, planned: d?.planned ?? null,
    planned_s: d?.planned_s ?? null, complete: d?.complete ?? false, ticks: ticks?.ticks ?? 0, over: ticks?.over ?? 0,
    on_time: ticks?.ticks > 0 ? 1 - ticks.over / ticks.ticks : null, parts: parts ?? null, parts_max_us: num(w.parts?.max_us),
    held_bytes: num(w.held_bytes) ?? num(w.unit?.anon_bytes), cap_bytes: num(w.unit?.max_bytes),
    held: w.trouble === 'held' ? w.detail : null, cost: num(w.cost_usd_day), example_price: example === true };
}

/** One instance's day: its machine (`services` seen down, `disk`, `room`) and one row per world. */
export function dailyRows(body, names, ticksOf, partsOf, down, opts = {}) {
  return { disk: body.disk ?? null, room: room(body, opts), down,
    worlds: body.worlds.map((w) => dayRow(w, names.get(w.world) ?? w.world, ticksOf(w), body.cost?.example_price, partsOf(w))).sort((a, b) => (a.world < b.world ? -1 : 1)) };
}

const atLeast = (r) => (r.complete ? '' : 'at least ');
const reasonsOf = (r) => Object.entries(r.reasons).map(([how, n]) => `${how} x${n}`).join(', ');
const perfect = (r) => !r.held && r.up === 1 && r.unplanned === 0 && r.complete && (r.on_time == null || r.on_time >= ON_TIME);
const upPct = (x) => pct(Math.floor(x * 1e4) / 1e4, 2);   // rounded down: a world with any time down never reads 100.00 %
const upOf = (r) => (r.up != null ? upPct(r.up) : r.unplanned == null ? 'no record' : 'stopped or asleep all day');
const late = (us) => (us < 100_000 ? `${Math.round(us / 1000)} ms` : `${(us / 1e6).toFixed(1)} s`);
/** #8091: a world's stream parts named within 250 ms of their half second's end, rounded down (a world with one late part
 *  never reads 100 %), how many were later, and the latest. A still world made no part: neither on time nor late. `-`: not
 *  counted (a world that does not say, or was not awake). No bar is judged from it. */
const partsText = (r) => (!r.parts ? '-' : r.parts.count === 0 ? '- (no parts: still)'
  : `${(Math.floor((1000 * (r.parts.count - r.parts.over)) / r.parts.count) / 10).toFixed(1)} % (${r.parts.over.toLocaleString('en-US')} of ${r.parts.count.toLocaleString('en-US')} over 250 ms; `
    + `${r.parts.worst_us != null ? `worst ${late(r.parts.worst_us)}` : r.parts_max_us != null ? `worst since start ${late(r.parts_max_us)}` : 'worst not known'})`);
/** The parts of several worlds as one row's. */
const partsSum = (rows) => {
  const all = rows.filter((r) => r.parts), worst = all.map((r) => r.parts.worst_us ?? r.parts_max_us ?? 0);
  return { parts: all.length ? { count: all.reduce((n, r) => n + r.parts.count, 0), over: all.reduce((n, r) => n + r.parts.over, 0), worst_us: null } : null,
    parts_max_us: worst.length ? Math.max(...worst) : null };
};
const memOf = (r) => (r.held_bytes == null ? '-' : `${mb(r.held_bytes)}${r.cap_bytes ? ` of ${mb(r.cap_bytes)} (${pct(r.held_bytes / r.cap_bytes)})` : ', no cap'}`);
/** Yesterday's dollars (#6588): "not metered" with no meter, and "example price" while the machine's price is not the
 *  invoice's. */
const dollarsOf = (r) => (r.cost == null ? 'not metered' : `${money(r.cost)}${r.example_price ? ' (example price)' : ''}`);
const daysToFull = (free, before, posted_at, t) => {
  if (!Number.isFinite(before) || !Number.isFinite(posted_at) || t <= posted_at) return 'days to full not known yet';
  const perDay = ((before - free) * DAY_MS) / (t - posted_at);
  return perDay > 0 ? `about ${Math.floor(free / perDay)} days to full` : 'not filling';
};

/** The daily message (#6527) and what the state keeps of it: `{text, record, free_bytes}`. Under Discord's cut it
 *  names every world; over it, the machines and the worlds not at 100 %, then how many are. */
export function dailyMessage(instances, bodies, kept, daily, t, opts = {}) {
  const head = [`Souls daily, ${new Date(t).toISOString().slice(0, 10)}: the 24 h to ${stamp(t)}`, ...(opts.runs ? [runsLine(opts.runs)] : [])].join('\n'), machines = [], rows = [], free_bytes = {};
  const record = { day: new Date(t).toISOString().slice(0, 10), worlds: {} };
  for (const inst of instances) {
    const body = bodies[inst.name], k = kept[inst.name];
    if (!body) { machines.push(`${inst.name}: no answer`); continue; }
    const names = new Map(body.worlds.map((w) => [w.world, w.name ?? w.world]));
    const r = dailyRows(body, names, (w) => k?.day_ticks?.[w.world] ?? null, (w) => k?.day_parts?.[w.world] ?? null, k?.day_down ?? [], opts);
    if (r.disk) free_bytes[inst.name] = r.disk.free_bytes;
    machines.push(`${inst.name}: services down: ${r.down.length ? r.down.join(', ') : 'none'}; `
      + `disk ${r.disk ? `${gb(r.disk.free_bytes)} GB free of ${gb(r.disk.total_bytes)} GB, ${daysToFull(r.disk.free_bytes, daily?.free_bytes?.[inst.name], daily?.posted_at, t)}` : 'not read'}; `
      + `${r.room == null ? 'room not known (no cap)' : `room for ${r.room} more world${r.room === 1 ? '' : 's'}`}`);
    for (const w of r.worlds) {
      rows.push({ ...w, world: instances.length > 1 ? `${w.world} on ${inst.name}` : w.world });
      record.worlds[`${w.key} on ${inst.name}`] = { label: rows.at(-1).world, up_ms: w.up_ms ?? 0, base_ms: w.base_ms ?? 0, unplanned: w.unplanned ?? 0,
        planned: w.planned ?? 0, planned_s: w.planned_s ?? 0, ticks: w.ticks, over: w.over, complete: w.complete };
    }
  }
  const line = (r) => `- ${r.world}: ${r.held ? `${r.held}, not restarted; ` : ''}up ${upOf(r)}; unplanned ${atLeast(r)}${r.unplanned ?? '-'}${r.unplanned ? ` (${reasonsOf(r)})` : ''}; `
    + `planned ${r.planned ?? '-'}${r.planned ? ` (${r.planned_s} s)` : ''}; ticks on time ${r.on_time == null ? '-' : pct(r.on_time, 2)}; `
    + `memory ${memOf(r)}; asleep ${r.asleep == null ? '-' : pct(r.asleep)}; dollars ${dollarsOf(r)}\n  parts on time: ${partsText(r)}`;
  const week = {};
  for (const d of [...(daily?.days ?? []), record].slice(-KEEP_DAYS)) {
    for (const [key, w] of Object.entries(d.worlds)) {
      const s = (week[key] ??= { world: w.label, up_ms: 0, base_ms: 0, unplanned: 0, planned: 0, planned_s: 0, ticks: 0, over: 0, complete: true, days: 0 });
      for (const f of ['up_ms', 'base_ms', 'unplanned', 'planned', 'planned_s', 'ticks', 'over']) s[f] += w[f] ?? 0;
      s.complete &&= w.complete !== false; s.world = w.label; s.days += 1;
    }
  }
  const days = Math.min(KEEP_DAYS, (daily?.days?.length ?? 0) + 1);
  const weekRows = Object.values(week).map((s) => ({ ...s, up: s.base_ms > 0 ? s.up_ms / s.base_ms : null, on_time: s.ticks > 0 ? 1 - s.over / s.ticks : null }))
    .sort((a, b) => (a.world < b.world ? -1 : 1));
  const weekLine = (s) => `- ${s.world}: up ${s.up == null ? '-' : upPct(s.up)}; unplanned ${atLeast(s)}${s.unplanned}; planned ${s.planned}${s.planned ? ` (${s.planned_s} s)` : ''}; ticks on time ${s.on_time == null ? '-' : pct(s.on_time, 2)}`;
  const text = (all) => {
    const shown = all ? rows : rows.filter((r) => !perfect(r)), hidden = rows.length - shown.length;
    return [head, ...machines, ...shown.map(line), ...(hidden ? [`and ${hidden} world${hidden === 1 ? '' : 's'} at 100 %`, `  parts on time: ${partsText(partsSum(rows.filter(perfect)))}`] : []),
      `The last ${days} day${days === 1 ? '' : 's'} posted:`, ...(all ? weekRows : weekRows.filter((s) => !perfect(s))).map(weekLine)].join('\n');
  };
  const full = text(true);
  return { text: full.length <= 1900 ? full : text(false), record, free_bytes };
}

/** `--daily`: one instance's day as markdown, for a public job summary (names from publicNames). Ticks and parts on time are
 *  since each world's process started (one look has no last run to take a difference from). */
export function dailyMarkdown(inst, body, names, opts = {}) {
  const down = Array.isArray(body.services) ? body.services.filter((s) => !s.active).map((s) => publicUnit(s.unit, names)) : null;
  // A hold's reason can name a world (`record-missing: …`): the table is public, so it names none by its id.
  const held = (w) => w.held && scrubAddresses([...names].reduce((s, [id, name]) => s.replaceAll(id, name), w.held));
  const r = dailyRows(body, names, (w) => (Number.isFinite(w.ticks?.count) ? { ticks: w.ticks.count, over: w.ticks.over_budget ?? 0 } : null),
    (w) => (w.parts ? { count: w.parts.count, over: w.parts.over_250 ?? 0, worst_us: w.parts.max_us } : null), down, opts);
  return [`## ${inst}: the 24 h to ${new Date(body.at_unix_ms).toISOString().slice(0, 16).replace('T', ' ')} UTC`, '',
    `services down now: ${down == null ? 'not read (no systemctl)' : down.length ? down.join(', ') : 'none'}; `
      + `disk ${r.disk ? `${gb(r.disk.free_bytes)} GB free of ${gb(r.disk.total_bytes)} GB` : 'not read'}; `
      + `${r.room == null ? 'room not known (no cap)' : `room for ${r.room} more world${r.room === 1 ? '' : 's'}`}`, '',
    table(['world', 'up', 'unplanned', 'reasons', 'planned', 'planned s', 'ticks on time (since start)', 'memory', 'asleep', 'dollars', 'record', 'held', 'parts on time (since start)'],
      r.worlds.map((w) => [w.world, upOf(w), w.unplanned == null ? null : `${atLeast(w)}${w.unplanned}`, reasonsOf(w) || null, w.planned, w.planned_s,
        w.on_time == null ? null : pct(w.on_time, 2), memOf(w), w.asleep == null ? null : pct(w.asleep), dollarsOf(w), w.complete ? 'complete' : 'cut: at least', held(w), w.parts && partsText(w)])), ''].join('\n');
}

export const ISSUE_TITLE = 'Souls watcher';
const ISSUE_INTRO = 'The watcher (.github/workflows/watch.yml, v2/docs/runbook/alerts.md) comments here: one comment per change of '
  + 'state, and the daily line. A world is named by its slug only when the public world list has it, else `unlisted-<n>`. '
  + 'Close this issue to start a new one on the next message.';

/** What no public message may hold: a world id after `world ` or `@` (a check of a world no longer on the machine), an
 *  IP address, a URL, an absolute path. */
export function scrubAddresses(text) {
  return text.replace(/\bworld [0-9a-f]+-[0-9a-f]+-\d+\b/g, 'a world').replace(/@[0-9a-f]+-[0-9a-f]+-\d+\b/g, '@world')
    .replace(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, '<ip>').replace(/\b[a-z][a-z0-9+.-]*:\/\/[^\s)>\]]+/gi, '<address>')
    .replace(/(^|[\s=:(])\/[A-Za-z_.~][^\s)]*/g, '$1<path>');
}

const escapeRe = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/** A message for a public sink: each world of the looks (`bodies`, by instance) by its public name (publicNames with
 *  `slugs`, the public world list's, or null), never its id or an unlisted name; then scrubAddresses. */
export function publicText(text, bodies, slugs) {
  let out = text;
  for (const body of Object.values(bodies ?? {})) {
    const names = publicNames(body, slugs);
    for (const w of body.worlds) {
      const pub = names.get(w.world);
      if (w.name) out = out.replaceAll(`${w.name} (world ${w.world})`, pub);
      out = out.replaceAll(`world ${w.world}`, pub).replaceAll(w.world, pub);
      if (w.name && w.name !== pub) out = out.replace(new RegExp(`(?<![\\w-])${escapeRe(w.name)}(?![\\w-])`, 'g'), pub);
    }
  }
  return scrubAddresses(out);
}

/** `discord-webhook`, `dry`, `file:<path>`, `discord-dm` or `github-issue`. A sink with `public` true is read by anyone. */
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
  if (spec === 'github-issue') {
    const api = env.GITHUB_API_URL || 'https://api.github.com', repo = env.GITHUB_REPOSITORY;
    let number = null;   // the issue, once found or opened
    const call = async (path, payload) => {
      const r = await fetchImpl(`${api}${path}`, { method: payload ? 'POST' : 'GET', signal: AbortSignal.timeout(20_000),
        headers: { authorization: `Bearer ${env.GH_TOKEN}`, accept: 'application/vnd.github+json', 'content-type': 'application/json' },
        ...(payload ? { body: JSON.stringify(payload) } : {}) });
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      return r.json();
    };
    const send = async (text) => {
      try {
        if (!env.GH_TOKEN || !repo) throw new Error('no GH_TOKEN or GITHUB_REPOSITORY');
        const body = scrubAddresses(text).slice(0, 60_000);
        if (number == null) {
          const q = encodeURIComponent(`repo:${repo} is:issue is:open in:title "${ISSUE_TITLE}"`);
          number = (await call(`/search/issues?q=${q}&per_page=20`)).items?.find((i) => i.title === ISSUE_TITLE)?.number ?? null;
        }
        if (number != null) await call(`/repos/${repo}/issues/${number}/comments`, { body });
        else number = (await call(`/repos/${repo}/issues`, { title: ISSUE_TITLE, body: `${ISSUE_INTRO}\n\n${body}` })).number;
        return true;
      } catch (e) { console.error(`message not delivered: ${e.message}`); return false; }
    };
    return Object.assign(send, { public: true });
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

/** `--facts`, `--report-since` or `--daily`: one look at each instance, markdown out; 2 when a look did not answer. */
async function dispatched(instances, mode, since, listUrl, io = {}) {
  const slugs = await worldList(listUrl, io), out = [];
  let code = 0;
  for (const inst of instances) {
    const r = await lookAt(inst, io);
    if (!r.body) { out.push(`## ${inst.name}: no answer (${Object.values(r.checks)[0]})`, ''); code = 2; continue; }
    const names = publicNames(r.body, slugs);
    out.push(mode === 'facts' ? factsMarkdown(inst.name, facts(r.body, names, { ...io, list: slugs }))
      : mode === 'daily' ? dailyMarkdown(inst.name, r.body, names, io) : sinceMarkdown(inst.name, since, reportSince(r.body, since, names)));
  }
  return { text: out.join('\n'), code };
}

const read = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return {}; } };

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const instances = read(opt('instances')).instances ?? [];
  const judge = { memoryPct: Number(opt('memory-pct', MEMORY_PCT)), diskPct: Number(opt('disk-pct', DISK_PCT)),
    newWorldGb: Number(opt('new-world-gb', NEW_WORLD_GB)), reserveGb: Number(opt('reserve-gb', RESERVE_GB)), dailyHour: Number(opt('daily-hour', DAILY_HOUR)) };
  if (argv.includes('--test')) {
    const sent = await sink(opt('sink'))(TEST_LINE);
    console.log(JSON.stringify({ sent: sent ? 1 : 0 }));
    process.exit(sent ? 0 : 1);
  }
  if (argv.includes('--facts') || argv.includes('--report-since') || argv.includes('--daily')) {
    const since = argv.includes('--report-since') ? Date.parse(opt('report-since')) : null;
    if (since !== null && !Number.isFinite(since)) { console.error('--report-since: not a time (give one like 2026-11-30T12:00:00Z)'); process.exit(2); }
    if (!instances.length) { console.error('no instances'); process.exit(2); }
    const mode = argv.includes('--daily') ? 'daily' : since === null ? 'facts' : 'since';
    const r = await dispatched(instances, mode, since, opt('world-list'), judge);
    console.log(r.text);
    process.exit(r.code);
  }
  const statePath = opt('state'), send = sink(opt('sink')), every = Number(opt('every', 0)) * 1000;
  for (;;) {
    const started = Date.now();
    const slugs = send.public ? await worldList(opt('world-list')) : null;
    const state = await run(instances, read(statePath), send, { ...judge, slugs });
    writeFileSync(`${statePath}.tmp`, JSON.stringify(state));
    renameSync(`${statePath}.tmp`, statePath);
    // Counts only: the log may be public (#6582).
    const looks = instances.reduce((n, i) => n + (state.last.seen[`instance ${i.name}`] ?? []).filter((v) => v === null).length, 0);
    // `daily`: 1 when the day's message was delivered on this run, the watcher's heartbeat (#6527).
    // `silent_min`: how long the watcher had not run before this run, when over SILENT_MS (#6527); 0 otherwise.
    console.log(JSON.stringify({ at: state.last.at, looks, down: Object.keys(state.checks).length, sent: state.last.sent.length, daily: state.last.daily ? 1 : 0,
      silent_min: Math.round(state.last.silent_ms / 60_000) }));
    if (!every) break;
    await new Promise((r) => setTimeout(r, Math.max(0, every - (Date.now() - started))));
  }
}
