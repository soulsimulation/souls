#!/usr/bin/env node
// The watcher's look at one machine (Engine v2 O15, #2808): GET /ops/watch, answered from files only, so no look
// wakes a world. The watcher off the machine (watch.mjs) asks for it three times over 20 s each minute.
//
// What it reads, under the machine's worlds root ($WORLDS_ROOT):
// - the worlds this machine knows of and their O4 health files (../health/read.mjs: supervisor records, state folders,
//   W8's cached directory records);
// - the supervisor's record, `health/<world>.json` (O1): `running`, `starting`, `restarting` and `restart-loop` are
//   awake; `stopped` (a planned stop, or a world gone to sleep, exit 75) is not;
// - the directory's alarm record (O2): one line per sleeping world, `<world> <due µs>` or `<world> none`. A world it
//   lists is asleep, so healthy, whatever else is on the disk.
// An awake world is in trouble when:
//   `down`         its health file is missing or older than STALE_MS (the process is gone or frozen; O4's writer
//                  thread outlives a stuck clock, so a stale file is not a stall);
//   `stalled`      its health file was rewritten between two reads PAUSE_MS apart and no tick was counted;
//   `lag`          a queue's oldest item is older than the declared bound (`--lag-bound-ms`, default LAG_BOUND_MS);
//   `restart-loop` the supervisor's own verdict: five starts in five minutes and not serving.
// Memory (M10, #5490), numbers the watcher judges: the anonymous bytes of the Engine v2 programs' slice (`--cgroup`,
// default /sys/fs/cgroup/souls.slice: `memory.stat` anon) against its cap (`memory.max`), the slice's kill counter
// (`memory.events` oom_kill, which counts every kill below it and never goes back), and for each world its own
// cgroup's counter, its last `exit oom-kill` and its starts in the last 15 minutes, both from the supervisor's restart
// record (`health/<world>.log`): systemd makes a world's cgroup afresh at each restart, so its own counter is 0 again
// by the time anyone looks, and the restart record is what names the world killed. A world's public name (its slug)
// comes from the front door's world routes (`--routes`), when there are any.
// Each look writes `<root>/watcher.json` ({"at_unix_ms"}), which the site owner's health page shows as the watcher's
// last look (A4). It reports; it restarts nothing.
//
//   node look.mjs --root <worlds root> [--alarms <directory>/alarms/<machine>] [--lag-bound-ms 5000] [--port 8091] [--host 127.0.0.1]
//     [--cgroup /sys/fs/cgroup/souls.slice] [--routes /var/lib/souls/routes/worlds.json] [--no-mark]
// `--no-mark` leaves watcher.json alone: a look by hand that must change nothing.
// With WATCH_TOKEN set, a look needs `Authorization: Bearer $WATCH_TOKEN`. The answer carries world ids and trouble
// codes only: no Soul, account, token or words.
// is-main.mjs is the ops folder's copy of tools/lib's (byte for byte): the release installs this look with it (install.sh watch).
import { isMain } from '../is-main.mjs';
import { readFileSync, renameSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { AWAKE, healthFile, worlds } from '../health/read.mjs';

export const PATH = '/ops/watch';
export const STALE_MS = 10_000;     // five missed writes of O4's 2 s health file
export const PAUSE_MS = 2_500;      // longer than one health write, so a living writer has written again
export const LAG_BOUND_MS = 5_000;  // a queue's oldest item; a tick's budget is 50 ms
export const CGROUP = '/sys/fs/cgroup/souls.slice';
export const ROUTES = '/var/lib/souls/routes/worlds.json';
export const STARTS_WINDOW_MS = 15 * 60_000;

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

/** From the restart record: starts within STARTS_WINDOW_MS of `now`, and the last `exit oom-kill`'s time. */
export function restarts(root, world, now) {
  let starts = 0, lastOom = null;
  for (const line of (text(join(root, 'health', `${world}.log`)) ?? '').split('\n')) {
    const [t, what, why] = line.split(' ');
    const at = Number(t);
    if (!Number.isFinite(at)) continue;
    if (what === 'start' && now - at < STARTS_WINDOW_MS) starts++;
    if (what === 'exit' && why === 'oom-kill') lastOom = at;
  }
  return { starts_15m: starts, last_oom_ms: lastOom };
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

/** One look at every world on the machine: `{at_unix_ms, memory, worlds: [{world, name, state, trouble, detail,
 *  oom_kill, last_oom_ms, starts_15m}]}`. */
export async function look(root, { alarms, lagBoundMs = LAG_BOUND_MS, cgroup = CGROUP, routes = ROUTES, mark = true, now = Date.now, pause = (ms) => new Promise((r) => setTimeout(r, ms)) } = {}) {
  const sleeping = asleep(alarms);
  const all = worlds(root);
  const first = new Map(all.map((w) => [w, healthFile(root, w)]));
  await pause(PAUSE_MS);
  const t = now();
  const named = names(routes);
  const rows = all.map((world) => {
    const sup = json(join(root, 'health', `${world}.json`));
    const state = sleeping.has(world) ? 'asleep' : (sup?.state ?? 'unknown');
    const row = { world, name: named.get(world) ?? null, state, trouble: null, detail: null,
      oom_kill: field(join(cgroup, `worldd@${world}.service`, 'memory.events'), 'oom_kill'), ...restarts(root, world, t) };
    if (!AWAKE.has(state)) return row;  // asleep, stopped, or never started here: healthy, and never probed
    if (state === 'restart-loop') return { ...row, trouble: 'restart-loop', detail: `${sup.count} starts in 5 min, last exit ${sup.last_exit}` };
    const h = healthFile(root, world), before = first.get(world);
    const age = Number.isFinite(h?.at_unix_ms) ? t - h.at_unix_ms : null;
    if (age == null || age > STALE_MS) return { ...row, trouble: 'down', detail: age == null ? 'no health file' : `no health written for ${Math.round(age / 1000)} s` };
    if (before && h.written > before.written && h.ticks?.count === before.ticks?.count) {
      return { ...row, trouble: 'stalled', detail: `no tick in ${PAUSE_MS / 1000} s while its health thread wrote` };
    }
    const lag = Math.max(0, ...Object.values(h.queues ?? {}).map((q) => q.oldest_us ?? 0)) / 1000;
    if (lag > lagBoundMs) return { ...row, trouble: 'lag', detail: `oldest queued item ${Math.round(lag)} ms > ${lagBoundMs} ms` };
    return row;
  });
  const tmp = join(root, 'watcher.json.tmp');
  if (mark) try { writeFileSync(tmp, JSON.stringify({ at_unix_ms: t })); renameSync(tmp, join(root, 'watcher.json')); } catch { /* the page shows the last look that was written */ }
  return { at_unix_ms: t, memory: sliceMemory(cgroup), worlds: rows };
}

/** A server for the look alone. */
export function serve({ root, alarms, lagBoundMs, cgroup, routes, mark, token = process.env.WATCH_TOKEN, pause }) {
  return createServer(async (req, res) => {
    const send = (status, body) => {
      res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' });
      res.end(JSON.stringify(body));
    };
    if (new URL(req.url, 'http://x').pathname !== PATH || req.method !== 'GET') return send(404, { error: 'not-found' });
    if (token && req.headers.authorization !== `Bearer ${token}`) return send(401, { error: 'not-the-watcher' });
    send(200, await look(root, { alarms, lagBoundMs, cgroup, routes, mark, pause }));
  });
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i < 0 ? d : argv[i + 1]; };
  const root = opt('root', process.env.WORLDS_ROOT ?? '/var/lib/souls/worlds');
  const server = serve({ root, alarms: opt('alarms', join(root, 'directory', 'alarms', process.env.SOULS_MACHINE ?? 'local')), lagBoundMs: Number(opt('lag-bound-ms', LAG_BOUND_MS)),
    cgroup: opt('cgroup', CGROUP), routes: opt('routes', ROUTES), mark: !argv.includes('--no-mark') });
  server.listen(Number(opt('port', 8091)), opt('host', '127.0.0.1'), () => console.log(`watch look ${server.address().port}`));
}
