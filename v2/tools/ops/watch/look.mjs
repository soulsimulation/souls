#!/usr/bin/env node
// The watcher's look at one machine (Engine v2 O15, #2808): GET /ops/watch, answered from files and the units' state; it
// starts, stops and wakes nothing. The watcher off the machine (watch.mjs) asks for it three times over 20 s each minute.
//
// What it reads, under the machine's worlds root ($WORLDS_ROOT):
// - the worlds this machine knows of and their O4 health files (../health/read.mjs: supervisor records, state folders,
//   W8's cached directory records);
// - the supervisor's record, `health/<world>.json` (O1): `running`, `starting`, `restarting` and `restart-loop` are
//   awake; `asleep` (a world gone to sleep, exit 75) and `stopped` (any other planned stop) are not;
// - the directory's alarm record (O2): one line per sleeping world, `<world> <due µs>` or `<world> none`. A world it
//   lists is asleep, so healthy, whatever else is on the disk.
// An awake world is in trouble when:
//   `down`         its health file is missing or older than STALE_MS (the process is gone or frozen; O4's writer
//                  thread outlives a stuck clock, so a stale file is not a stall);
//   `stalled`      its health file was rewritten between two reads PAUSE_MS apart and no tick was counted;
//   `lag`          a queue's oldest item is older than the declared bound (`--lag-bound-ms`, default LAG_BOUND_MS);
//   `restart-loop` the supervisor's own verdict: five starts in five minutes and not serving;
//   `stream`       its public stream (health `stream.state`, R12) is `stopped`, or still `recovering` more than
//                  STREAM_RECOVERING_MS after the world's last start in the restart record (#8431). Since #8424 a world
//                  listens before its stream's first flush, so a stream that fails then or never serves leaves a world
//                  that answers and that no viewer can see. `recovering` is set only at a start. `degraded` (a
//                  recovery the store refuses, tried again) has no start time in the health file, so the watcher
//                  times it from when it first saw it (watch.mjs, DEGRADED_MS); the row carries `stream` for that.
// A world the supervisor holds (`held`: the launcher refused it for good, #7783, or it was killed for memory three times
// within 30 minutes, #8105, so it is not restarted) is in trouble too, `held`, with the launcher's reason, until an
// operator starts it again, whatever the alarm record says of it.
// Memory (M10, #5490), numbers the watcher judges: the anonymous bytes of the Engine v2 programs' slice (`--cgroup`,
// default /sys/fs/cgroup/souls.slice: `memory.stat` anon) against its cap (`memory.max`), the slice's kill counter
// (`memory.events` oom_kill, which counts every kill below it and never goes back), and for each world its own
// cgroup's counter, its last `exit oom-kill` and its starts in the last 15 minutes, both from the supervisor's restart
// record (`health/<world>.log`): systemd makes a world's cgroup afresh at each restart, so its own counter is 0 again
// by the time anyone looks, and the restart record is what names the world killed. A world's public name (its slug)
// comes from the front door's world routes (`--routes`), when there are any.
// Unplanned starts (#5640), from the same restart record, each with when the world ended, when it started again and
// how it ended: see unplanned(). A start after a planned stop (a release, an operator's stop, a sleep) is not one.
// The machine itself (#6378), numbers the watcher judges:
// - `services`: one row per unit that should be up, `{unit, active, state, restarts}`, from one `systemctl show` (which
//   needs no rights and changes nothing): each of SERVICES whose unit file is enabled, and `souls-gateway@<world>` for
//   each world awake or asleep (a sleeper's gateway holds its intents and asks for the wake). A unit systemd does not
//   know is left out; `services` is null where there is no systemctl (a laptop) or with `--no-services`.
// - `disk`: `{free_bytes, total_bytes}` of the file system that holds the worlds root.
// - `tasks`: `{current, max}` of the slice (`pids.current`, `pids.max`; max null for no cap).
// What each world costs (#6526), numbers the watcher only prints: each world's row carries `unit` (its
// `worldd@<world>.service`) and `gateway` (its `souls-gateway@<world>.service`), each read from that unit's own folder
// under the slice (unitFacts), and `held_bytes` and `in_use_bytes` from an awake world's health file (`memory`,
// worldd's measures.rs). A unit with no folder (a stopped or sleeping world) is null, a file it lacks (`memory.peak` on
// an older kernel) a null field, never 0. systemd makes the folder afresh at each start, so `peak_bytes` and `cpu_usec`
// are since `last_start_ms` (the restart record's last `start`). `max_bytes` is the unit's own cap (`memory.max`), null
// for none.
// The day (#6527), from the restart record alone: each row's `day` sums the 24 hours before the look (daily()), and
// `ticks` `{count, over_budget}` are an awake world's own counters since its process started (its health file); the
// watcher takes the difference between two runs. `parts` `{count, over_250, max_us}` (#8091) are the same of its public
// stream: the parts named, how many over 250 ms after their half second ended, and the latest, µs; null for a world that
// does not count them. Numbers the watcher only prints: no trouble is judged from them.
// Yesterday's dollars (#6588): each row's `cost_usd_day` is the world's total for the UTC day before the look, priced
// from the cost meter's day file (`health/cost/<day>.jsonl`, ../cost/cost.mjs) by the meter's own pricing, or null when
// there is no day file or the world is not in it. The look's `cost` says which day and whether the machine's price is
// still the example one (`example_price`), so the daily line can say so.
// Each look writes `<root>/watcher.json` ({"at_unix_ms"}), which the site owner's health page shows as the watcher's
// last look (A4). It reports; it restarts nothing.
//
//   node look.mjs --root <worlds root> [--alarms <directory>/alarms/<machine>] [--lag-bound-ms 5000] [--port 8091] [--host 127.0.0.1]
//     [--cgroup /sys/fs/cgroup/souls.slice] [--routes /var/lib/souls/routes/worlds.json] [--no-mark] [--no-services]
// `--no-mark` leaves watcher.json alone: a look by hand that must change nothing. `--no-services` asks systemd nothing.
//   node look.mjs --restarts --root <worlds root> [--since <ISO time>] [--routes <file>]
// `--restarts` prints each world's unplanned starts since a time (a release's), and their reasons, and exits: it opens
// no port, writes nothing and reads only the records under `<root>/health` (a copy of that folder will do), the names
// of `<root>`'s world folders, and the routes.
// The watcher's last success (#8104): at its end a good watch run sends `POST /ops/watch` with the token, and the look writes
// the time to `<root>/watch-success.json`. `GET /ops/watch?last` answers `{"last_success_ms", "now_ms"}` (null: none
// yet) from that file alone, without a look and without a token, so a check on this machine (beat.mjs hear) and one
// anywhere else (#8112) read the same time; it says nothing about any world.
// With WATCH_TOKEN set, a look needs `Authorization: Bearer $WATCH_TOKEN`. The answer carries world ids and trouble
// codes only: no Soul, account, token or words.
// is-main.mjs is the ops folder's copy of tools/lib's (byte for byte): the release installs this look with it (install.sh watch).
import { isMain } from '../is-main.mjs';
import { execFileSync } from 'node:child_process';
import { readFileSync, renameSync, statSync, statfsSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { AWAKE, healthFile, worlds } from '../health/read.mjs';
import { PRICES, daySamples, examplePrice, price, rowTotal, useFromSamples, utcDay } from '../cost/cost.mjs';

export const PATH = '/ops/watch';
export const STALE_MS = 10_000;     // five missed writes of O4's 2 s health file
export const PAUSE_MS = 2_500;      // longer than one health write, so a living writer has written again
export const LAG_BOUND_MS = 5_000;  // a queue's oldest item; a tick's budget is 50 ms
export const STREAM_RECOVERING_MS = 5 * 60_000;  // #8431: a stream's first flush takes seconds
export const CGROUP = '/sys/fs/cgroup/souls.slice';
export const ROUTES = '/var/lib/souls/routes/worlds.json';
export const STARTS_WINDOW_MS = 15 * 60_000;
export const KEPT_LINES = 200;      // the lines of a restart record the supervisor keeps (health.rs KEEP)
export const DAY_MS = 24 * 3600_000;
/** The machine's own units that should be up when their unit file is enabled (v2/tools/ops/units). */
export const SERVICES = ['souls-directory', 'souls-agents', 'souls-origin', 'souls-alarms', 'souls-mcp'];
export const GATEWAY = (world) => `souls-gateway@${world}`;
const UNIT_PROPS = 'Id,LoadState,UnitFileState,ActiveState,SubState,NRestarts';

const json = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };

/** The worlds the directory's alarm record calls asleep (O2's `alarms/<machine>`); empty when there is none. */
export function asleep(alarms) {
  if (!alarms) return new Set();
  try {
    return new Set(readFileSync(alarms, 'utf8').split('\n').map((l) => l.trim().split(/\s+/)[0]).filter(Boolean));
  } catch { return new Set(); }
}

const text = (file) => { try { return readFileSync(file, 'utf8'); } catch { return null; } };
/** `<key> <number>` lines (memory.stat, memory.events): the number for `key`, or null. */
const field = (file, key) => {
  const m = new RegExp(`^${key} (\\d+)$`, 'm').exec(text(file) ?? '');
  return m ? Number(m[1]) : null;
};

/** The slice's memory: `{anon_bytes, cap_bytes, oom_kill}` (cap null when it has none), or null with no slice here. */
export function sliceMemory(cgroup) {
  const anon = field(join(cgroup, 'memory.stat'), 'anon');
  if (anon == null) return null;
  const max = (text(join(cgroup, 'memory.max')) ?? '').trim();
  return { anon_bytes: anon, cap_bytes: /^\d+$/.test(max) ? Number(max) : null, oom_kill: field(join(cgroup, 'memory.events'), 'oom_kill') ?? 0 };
}

/** One unit's own numbers under the slice: `{anon_bytes, current_bytes, peak_bytes, max_bytes, tasks, cpu_usec}`
 *  (`memory.stat` anon, `memory.current`, `memory.peak`, `memory.max`, `pids.current`, `cpu.stat` usage_usec), a field
 *  null when its file is not there (or `max`, no cap); null when the unit has no folder (not running). */
export function unitFacts(cgroup, unit) {
  const dir = join(cgroup, `${unit}.service`), num = (f) => { const v = (text(join(dir, f)) ?? '').trim(); return /^\d+$/.test(v) ? Number(v) : null; };
  const out = { anon_bytes: field(join(dir, 'memory.stat'), 'anon'), current_bytes: num('memory.current'), peak_bytes: num('memory.peak'), max_bytes: num('memory.max'),
    tasks: num('pids.current'), cpu_usec: field(join(dir, 'cpu.stat'), 'usage_usec') };
  return Object.values(out).every((v) => v == null) ? null : out;
}

/** The slice's tasks: `{current, max}` (max null with no cap), or null with no slice here. */
export function sliceTasks(cgroup) {
  const current = (text(join(cgroup, 'pids.current')) ?? '').trim();
  if (!/^\d+$/.test(current)) return null;
  const max = (text(join(cgroup, 'pids.max')) ?? '').trim();
  return { current: Number(current), max: /^\d+$/.test(max) ? Number(max) : null };
}

/** The file system that holds `root`: `{free_bytes, total_bytes}` (free to an unprivileged writer), or null. */
export function disk(root, statfs = statfsSync) {
  try {
    const s = statfs(root);
    return { free_bytes: Number(s.bavail) * Number(s.bsize), total_bytes: Number(s.blocks) * Number(s.bsize) };
  } catch { return null; }
}

/** One `systemctl show` for every unit at once (a machine with fifty worlds must answer inside the watcher's 8 s). */
const systemctl = (units) => execFileSync('systemctl', ['show', ...units, '-p', UNIT_PROPS, '--no-pager'],
  { encoding: 'utf8', timeout: 3000, stdio: ['ignore', 'pipe', 'ignore'] });

/** The rows of the units that should be up, `[{unit, active, state, restarts}]`, from `run(units)`'s `systemctl show`
 *  text (blank-line blocks of `Key=Value`): one of SERVICES counts only when its unit file is enabled, any other unit
 *  asked for (a gateway) always; a unit systemd does not know is left out. Null when `run` throws (no systemctl). */
export function services(units, run = systemctl) {
  const ids = units.map((u) => `${u}.service`);
  let out;
  try { out = ids.length ? run(ids) : ''; } catch { return null; }
  const blocks = new Map();
  for (const block of String(out).split(/\n\s*\n/)) {
    const kv = Object.fromEntries(block.split('\n').flatMap((l) => { const i = l.indexOf('='); return i > 0 ? [[l.slice(0, i), l.slice(i + 1)]] : []; }));
    if (kv.Id) blocks.set(kv.Id, kv);
  }
  return units.flatMap((unit) => {
    const u = blocks.get(`${unit}.service`);
    if (!u || u.LoadState === 'not-found') return [];
    if (SERVICES.includes(unit) && u.UnitFileState !== 'enabled') return [];
    return [{ unit, active: u.ActiveState === 'active', state: `${u.ActiveState} (${u.SubState})`, restarts: Number(u.NRestarts) || 0 }];
  });
}

let priced = null;  // the last day priced, kept while its day file and prices are unchanged: a look runs 3 times a minute
/** Yesterday's dollars (#6588), the UTC day before `now`: `{day, example_price, usd: {<world>: dollars}}`, `usd` null
 *  when there is no day file. */
export function costDay(root, now, prices = PRICES) {
  const day = utcDay(now - DAY_MS), file = join(root, 'health', 'cost', `${day}.jsonl`);
  let p, stamp;
  try { p = JSON.parse(readFileSync(prices, 'utf8')); } catch { return { day, example_price: null, usd: null }; }
  try { const s = statSync(file); stamp = `${file} ${s.size} ${s.mtimeMs} ${prices} ${statSync(prices).mtimeMs}`; } catch { return { day, example_price: examplePrice(p), usd: null }; }
  if (priced?.stamp !== stamp) {
    const samples = daySamples(root, day);
    const rows = samples ? price(p, useFromSamples(samples)).rows : null;
    priced = { stamp, usd: rows && Object.fromEntries(Object.entries(rows).map(([w, row]) => [w, rowTotal(row)])) };
  }
  return { day, example_price: examplePrice(p), usd: priced.usd };
}

/** The supervisor's restart record, oldest first: `[{at, what, how}]` (`how` is an exit's text), or null when there
 *  is none to read. Lines it cannot read are skipped, as the supervisor skips them (health.rs `read`). */
export function record(root, world) {
  return text(join(root, 'health', `${world}.log`))?.split('\n').flatMap((line) => {
    const m = /^(\d+) (?:(start|ready|stop|asleep)\b|exit (.+))/.exec(line);
    return m ? [{ at: Number(m[1]), what: m[2] ?? 'exit', how: m[3] ?? null }] : [];
  }) ?? null;
}

/** A run the record has no end for: the machine stopped without stopping its worlds, or the end could not be written. */
export const NO_END = 'no end recorded';

/** Whether a record's event is the launcher holding the world (`exit held: <why>`). */
const heldExit = (e) => e?.what === 'exit' && e.how.startsWith('held: ');

/** The starts nobody planned, oldest first: `[{ended_ms, started_ms, how}]`, `how` as the supervisor wrote it
 *  (`tick-stalled (exited 86)`, `disk-failed (exited 87)`, `oom-kill (killed KILL)`, `signal (dumped SEGV)`, ...).
 *  A start is judged by how the run before it ended. The supervisor writes `stop` for an end that is no failure (a
 *  release's or an operator's stop) and `asleep` for a sleep (exit 75), whose next start is the wake. One planned stop is written as
 *  an exit: a world that takes over TimeoutStopSec to stop is killed (`timeout (killed KILL)`). Once a run has served,
 *  only a stop's time-out gives that (a frozen one is `watchdog`), so it counts only for a run known never to have
 *  served. A start after the launcher held the world is an operator's, or a reboot's that it refuses again: never
 *  counted (#8105). A record's first start is never counted: nothing says how the run before it ended. */
export function unplanned(events) {
  return events.flatMap((e, i) => {
    const before = events[i - 1];
    if (e.what !== 'start' || !before || before.what === 'stop' || before.what === 'asleep') return [];
    if (heldExit(before)) return [];
    if (before.what !== 'exit') return [{ ended_ms: null, started_ms: e.at, how: NO_END }];
    if (before.how === 'timeout (killed KILL)' && events[i - 2]?.what !== 'start') return [];
    return [{ ended_ms: before.at, started_ms: e.at, how: before.how }];
  });
}

/** The 24 hours before `now`, from the restart record alone (#6527): `{up_ms, asleep_ms, stopped_ms, planned,
 *  planned_s, unplanned, reasons, complete}`, or null with no record. Up is from a `ready` to the next `stop`, `exit`
 *  or `asleep`; asleep from an `asleep` to the next start (#6377 writes it; before that a sleep is a `stop`, so its
 *  time is stopped); stopped from a `stop`, or an exit unplanned() judges planned, to the next start, and before the
 *  record's first line when the record is not full (the world was not there yet). A start's way to its `ready`, and a
 *  run after an unplanned end or while the world is held, are in none of them: that is the time down. `planned` counts the starts after a stop
 *  (a release's, an operator's; a wake is not one), `planned_s` their seconds from the stop to the next `ready` (or
 *  to `now`); `unplanned` and `reasons` are unplanned()'s, its verdict taken as it is. `complete` is false when the
 *  record is full and begins inside the day: it may have dropped lines, so counts are "at least" and the time before
 *  its first line is in no sum. */
export function daily(events, now) {
  if (!events?.length) return null;
  const from = now - DAY_MS, bad = unplanned(events).filter((u) => u.started_ms > from && u.started_ms <= now);
  const unplannedAt = new Set(unplanned(events).map((u) => u.started_ms));
  const out = { up_ms: 0, asleep_ms: 0, stopped_ms: 0, planned: 0, planned_s: 0, unplanned: bad.length, reasons: {},
    complete: events.length < KEPT_LINES || events[0].at <= from };
  for (const u of bad) out.reasons[u.how] = (out.reasons[u.how] ?? 0) + 1;
  const keys = { up: 'up_ms', asleep: 'asleep_ms', stopped: 'stopped_ms' };
  let state = events.length < KEPT_LINES ? 'stopped' : null, at = from, plannedMs = 0;
  const spend = (until) => {
    const a = Math.max(at, from), b = Math.min(until, now);
    if (b > a && keys[state]) out[keys[state]] += b - a;
    at = until;
  };
  events.forEach((e, i) => {
    spend(e.at);
    const next = events[i + 1];
    if (e.what === 'ready') state = 'up';
    else if (e.what === 'stop') state = 'stopped';
    else if (e.what === 'asleep') state = 'asleep';
    else if (e.what === 'exit') state = next?.what === 'start' && !unplannedAt.has(next.at) && !heldExit(e) ? 'stopped' : 'down';
    else {
      state = 'starting';
      const before = events[i - 1];
      if (before && before.what !== 'asleep' && !heldExit(before) && !unplannedAt.has(e.at) && e.at > from && e.at <= now) {
        out.planned += 1;
        plannedMs += Math.min(events.slice(i + 1).find((r) => r.what === 'ready')?.at ?? now, now) - before.at;
      }
    }
  });
  spend(now);
  out.planned_s = Math.round(plannedMs / 1000);
  return out;
}

/** From the restart record: starts within STARTS_WINDOW_MS of `now`, the last `exit oom-kill`'s time, every
 *  unplanned start it holds (null with no record), the record's first line's time and its line count, and the day. */
export function restarts(root, world, now) {
  const events = record(root, world);
  const oom = events?.findLast((e) => e.what === 'exit' && e.how.split(' ')[0] === 'oom-kill');
  return {
    starts_15m: (events ?? []).filter((e) => e.what === 'start' && now - e.at < STARTS_WINDOW_MS).length,
    last_start_ms: events?.findLast((e) => e.what === 'start')?.at ?? null,
    last_oom_ms: oom?.at ?? null,
    unplanned: events && unplanned(events),
    record_from_ms: events?.[0]?.at ?? null,   // the record's first line and its length: a full record that begins
    record_lines: events?.length ?? null,      // after a time asked about may have dropped lines from after it (#6582)
    day: daily(events, now),
  };
}

/** Each world's unplanned starts since `since` ms, with the count of each reason. `complete` is false when the
 *  record may have dropped lines from after `since`: the count is then "at least". A world with no record to read has
 *  a null count, never 0, and is never complete. */
export function report(root, { since = 0, routes = ROUTES } = {}) {
  const named = names(routes), iso = (ms) => (ms == null ? null : new Date(ms).toISOString());
  const rows = worlds(root).map((world) => {
    const events = record(root, world), name = named.get(world) ?? null;
    if (!events?.length) return { world, name, unplanned: null, reasons: {}, restarts: [], record_from: null, complete: false };
    const found = unplanned(events).filter((u) => u.started_ms >= since), reasons = {};
    for (const u of found) reasons[u.how] = (reasons[u.how] ?? 0) + 1;
    return { world, name, unplanned: found.length, reasons,
      restarts: found.map((u) => ({ ended: iso(u.ended_ms), started: iso(u.started_ms), how: u.how })),
      record_from: iso(events[0].at), complete: events.length < KEPT_LINES || events[0].at < since };
  });
  return { since: iso(since), total: rows.reduce((n, r) => n + (r.unplanned ?? 0), 0), complete: rows.every((r) => r.complete), worlds: rows };
}

/** World id -> public name, from the front door's routes (`stream: /s/w/<world>/...`). */
export function names(routes) {
  const out = new Map();
  try {
    for (const [slug, e] of Object.entries(JSON.parse(readFileSync(routes, 'utf8')).worlds ?? {})) {
      const m = /^\/s\/w\/([0-9a-f]+-[0-9a-f]+-\d+)\//.exec(e?.stream ?? '');
      if (m && !out.has(m[1])) out.set(m[1], slug);
    }
  } catch { /* no routes here: ids only */ }
  return out;
}

/** One look at every world on the machine: `{at_unix_ms, memory, services, disk, tasks, worlds: [{world, name, state,
 *  trouble, detail, oom_kill, last_oom_ms, starts_15m, last_start_ms, unplanned, record_from_ms, record_lines, day,
 *  unit, gateway, held_bytes, in_use_bytes, ticks, parts, cost_usd_day}], cost: {day, example_price}}`. `systemctl` is `services`' run (null: no rows),
 *  `statfs` `disk`'s; tests pass stand-ins. */
export async function look(root, { alarms, lagBoundMs = LAG_BOUND_MS, cgroup = CGROUP, routes = ROUTES, mark = true, now = Date.now, pause = (ms) => new Promise((r) => setTimeout(r, ms)), systemctl: run, statfs, prices = PRICES } = {}) {
  const sleeping = asleep(alarms);
  const all = worlds(root);
  const first = new Map(all.map((w) => [w, healthFile(root, w)]));
  await pause(PAUSE_MS);
  const t = now();
  const named = names(routes), cost = costDay(root, t, prices);
  const rows = all.map((world) => {
    const sup = json(join(root, 'health', `${world}.json`));
    const state = sleeping.has(world) && sup?.state !== 'held' ? 'asleep' : (sup?.state ?? 'unknown');
    const awake = AWAKE.has(state), live = awake ? healthFile(root, world) : null, mem = live?.memory;
    const row = { world, name: named.get(world) ?? null, state, trouble: null, detail: null,
      oom_kill: field(join(cgroup, `worldd@${world}.service`, 'memory.events'), 'oom_kill'), ...restarts(root, world, t),
      unit: unitFacts(cgroup, `worldd@${world}`), gateway: unitFacts(cgroup, GATEWAY(world)),
      held_bytes: Number.isFinite(mem?.held_bytes) ? mem.held_bytes : null, in_use_bytes: Number.isFinite(mem?.in_use_bytes) ? mem.in_use_bytes : null,
      // #8431: the public stream's state, for the watcher, which times how long it stays `degraded`.
      stream: live?.stream?.state ? { state: live.stream.state, fault: live.stream.fault ?? null, tries: live.stream.tries ?? null } : null,
      ticks: Number.isFinite(live?.ticks?.count) ? { count: live.ticks.count, over_budget: Number.isFinite(live.over_budget) ? live.over_budget : null } : null,
      parts: Number.isFinite(live?.stream_named?.count) ? { count: live.stream_named.count, over_250: live.stream_named.over_250_ms ?? null, max_us: live.stream_named.max_us ?? null } : null,
      cost_usd_day: cost.usd?.[world] ?? null };
    // #7783: a world the launcher refused for good is not restarted; it is listed with the reason until an operator acts.
    if (state === 'held') return { ...row, trouble: 'held', detail: sup?.last_exit ?? 'no reason recorded' };
    if (!awake) return row;  // asleep, stopped, or never started here: healthy, and never probed
    if (state === 'restart-loop') return { ...row, trouble: 'restart-loop', detail: `${sup.count} starts in 5 min, last exit ${sup.last_exit}` };
    const h = healthFile(root, world), before = first.get(world);
    const age = Number.isFinite(h?.at_unix_ms) ? t - h.at_unix_ms : null;
    if (age == null || age > STALE_MS) return { ...row, trouble: 'down', detail: age == null ? 'no health file' : `no health written for ${Math.round(age / 1000)} s` };
    if (before && h.written > before.written && h.ticks?.count === before.ticks?.count) {
      return { ...row, trouble: 'stalled', detail: `no tick in ${PAUSE_MS / 1000} s while its health thread wrote` };
    }
    const lag = Math.max(0, ...Object.values(h.queues ?? {}).map((q) => q.oldest_us ?? 0)) / 1000;
    if (lag > lagBoundMs) return { ...row, trouble: 'lag', detail: `oldest queued item ${Math.round(lag)} ms > ${lagBoundMs} ms` };
    // #8431: a world that answers but whose public stream does not serve.
    const stream = h.stream?.state;
    if (stream === 'stopped') return { ...row, trouble: 'stream', detail: `its public stream stopped: ${String(h.stream.fault ?? 'no fault recorded').slice(0, 200)}` };
    if (stream === 'recovering' && Number.isFinite(row.last_start_ms) && t - row.last_start_ms > STREAM_RECOVERING_MS) {
      return { ...row, trouble: 'stream', detail: `its public stream has not served since the world started, ${Math.round((t - row.last_start_ms) / 60_000)} min ago` };
    }
    return row;
  });
  const tmp = join(root, 'watcher.json.tmp');
  if (mark) try { writeFileSync(tmp, JSON.stringify({ at_unix_ms: t })); renameSync(tmp, join(root, 'watcher.json')); } catch { /* the page shows the last look that was written */ }
  const units = [...SERVICES, ...rows.filter((w) => AWAKE.has(w.state) || w.state === 'asleep').map((w) => GATEWAY(w.world))];
  return { at_unix_ms: t, memory: sliceMemory(cgroup), services: run === null ? null : services(units, run),
    disk: disk(root, statfs), tasks: sliceTasks(cgroup), cost: { day: cost.day, example_price: cost.example_price }, worlds: rows };
}

const SUCCESS = 'watch-success.json';

/** A server for the look, and for the time of the watcher's last success. */
export function serve({ root, alarms, lagBoundMs, cgroup, routes, mark, token = process.env.WATCH_TOKEN, now = Date.now, pause, systemctl, statfs }) {
  return createServer(async (req, res) => {
    const send = (status, body) => {
      res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' });
      res.end(JSON.stringify(body));
    };
    const url = new URL(req.url, 'http://x');
    if (url.pathname !== PATH || !['GET', 'POST'].includes(req.method)) return send(404, { error: 'not-found' });
    if (req.method === 'GET' && url.searchParams.has('last')) {
      return send(200, { last_success_ms: json(join(root, SUCCESS))?.at_unix_ms ?? null, now_ms: now() });
    }
    // A write always needs the token: a look with none configured records nothing.
    if (req.method === 'POST' && !token) return send(401, { error: 'not-the-watcher' });
    if (token && req.headers.authorization !== `Bearer ${token}`) return send(401, { error: 'not-the-watcher' });
    if (req.method === 'POST') {
      req.resume();   // the time is this machine's own; nothing is read from the request
      const at = now(), tmp = join(root, `${SUCCESS}.tmp`);
      try { writeFileSync(tmp, JSON.stringify({ at_unix_ms: at })); renameSync(tmp, join(root, SUCCESS)); } catch { return send(500, { error: 'not-written' }); }
      return send(200, { last_success_ms: at });
    }
    send(200, await look(root, { alarms, lagBoundMs, cgroup, routes, mark, pause, systemctl, statfs }));
  });
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const root = opt('root', process.env.WORLDS_ROOT ?? '/var/lib/souls/worlds');
  if (argv.includes('--restarts')) {
    const since = argv.includes('--since') ? Date.parse(opt('since')) : 0;
    const told = Number.isFinite(since) ? report(root, { since, routes: opt('routes', ROUTES) }) : null;
    if (told?.worlds.length) console.log(JSON.stringify(told, null, 2));
    else {
      console.error(told ? `no worlds under ${root}` : '--since: not a time (give one like 2026-11-30T12:00:00Z)');
      process.exitCode = 2;
    }
  } else {
    const server = serve({ root, alarms: opt('alarms', join(root, 'directory', 'alarms', process.env.SOULS_MACHINE ?? 'local')), lagBoundMs: Number(opt('lag-bound-ms', LAG_BOUND_MS)),
      cgroup: opt('cgroup', CGROUP), routes: opt('routes', ROUTES), mark: !argv.includes('--no-mark'), ...(argv.includes('--no-services') ? { systemctl: null } : {}) });
    server.listen(Number(opt('port', 8091)), opt('host', '127.0.0.1'), () => console.log(`watch look ${server.address().port}`));
  }
}
