// #6084 (K33): the page's basics for each Soul, read from this home's files and each Soul's own running client only.
// It sends nothing anywhere, starts no client and no model turn: a Soul whose client is down shows what is on disk.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { request } from '../daemon/client.mjs';
import { readSchedule } from '../schedule/schedule.mjs';
import { clientVersions } from '../upgrade/served.mjs';
import { runtimeOf } from './home.mjs';

const JOURNAL_LINES = 30;
const text = (v, most = 400) => (typeof v === 'string' ? v.slice(0, most) : null);
const json = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };
const files = (dir) => { try { return readdirSync(dir); } catch { return []; } };
// A journal line is Markdown-escaped when written (memory-folder.mjs `md`); shown here as the words it holds.
const plain = (line) => line.replace(/^- /, '').replace(/\\([\\`*_{}[\]()#+\-.!|<>])/g, '$1');
const when = (w) => { const s = JSON.stringify(w ?? null); return s.length > 120 ? `${s.slice(0, 117)}…` : s; };

/** Where the Soul was last seen, from its presence files (`worlds/<key>.json`): the newest sighting first. */
function whereOf(dir) {
  const seen = files(join(dir, 'worlds')).filter((f) => f.endsWith('.json')).map((f) => json(join(dir, 'worlds', f))).filter((p) => p && typeof p === 'object');
  seen.sort((a, b) => String(b.lastSeen?.real ?? '').localeCompare(String(a.lastSeen?.real ?? '')));
  const p = seen[0];
  if (!p) return null;
  return { world: text(p.world, 80), place: text(p.place, 200), placeName: text(p.placeName, 200), posture: text(p.posture, 40),
    seenAt: text(p.lastSeen?.real, 40), worldDay: Number.isSafeInteger(p.worldDay) ? p.worldDay : null, time: text(p.time, 20) };
}

/** The newest journal lines, newest first, from `memory/journal/<day>.md`: today's client and Souls brought over alike. */
function journalOf(dir) {
  const folder = join(dir, 'memory', 'journal'), days = files(folder).filter((f) => /^\d{4}-\d{2}-\d{2}\.md$/.test(f)).sort().reverse();
  const lines = [];
  for (const f of days) {
    if (lines.length >= JOURNAL_LINES) break;
    let body; try { body = readFileSync(join(folder, f), 'utf8'); } catch { continue; }
    const day = f.slice(0, 10), rows = body.split('\n').filter((l) => l.startsWith('- ')).reverse();
    for (const l of rows.slice(0, JOURNAL_LINES - lines.length)) lines.push({ day, line: text(plain(l), 600) });
  }
  return { days: days.length, newest: days[0]?.slice(0, 10) ?? null, lines };
}

/** The automatic parts as the Soul's client last saved them: wake rules and their budget, reflexes and the schedule. */
function automationOf(dir, state, now) {
  const wake = state?.wake ?? {}, reflex = state?.reflex ?? {}, marks = state?.schedule?.marks ?? {};
  const read = readSchedule(join(dir, 'memory', 'schedule.md'));
  return {
    saved: !!state,
    wakes: (Array.isArray(wake.rules) ? wake.rules : []).map((r) => ({ id: text(r.id, 40), why: text(r.why, 200) ?? when(r.when), called: r.called === true, fired: Number(r.fired) || 0, expiresAt: Number.isFinite(r.expiresAt) ? new Date(r.expiresAt).toISOString() : null })),
    budget: wake.budget ? { hour: typeof wake.budget.hour === 'number' || typeof wake.budget.hour === 'string' ? wake.budget.hour : null, day: Number.isSafeInteger(wake.budget.day) ? wake.budget.day : null } : null,
    queued: Array.isArray(wake.queue) ? wake.queue.length : 0,
    deliveredLastDay: Array.isArray(wake.delivered) ? wake.delivered.filter((t) => Number.isFinite(t) && now - t < 86_400_000).length : 0,
    reflexes: (Array.isArray(reflex.rules) ? reflex.rules : []).map((r) => ({ id: text(r.id, 40), when: when(r.when), send: text(r.send?.verb, 80), fired: Number(r.fired) || 0 })),
    schedule: read.entries.map((e) => ({ id: text(e.id, 40), line: text(e.line.replace(/^- /, ''), 300), status: marks[e.key]?.missed ? 'missed' : marks[e.key] ? 'due or sent' : 'waiting' })),
    scheduleUnread: read.bad.length,
  };
}

/** Connected, and current: the client running is the one installed, and no newer one is known to be served. */
function clientOf(status, versions) {
  const running = text(status?.daemonClient?.version, 20), installed = versions.local, latest = versions.latest;
  const current = !status ? 'not running'
    : !running ? (installed ? 'unknown' : 'source')
      : installed && running !== installed ? 'restart'
        : latest && latest !== running ? 'behind' : 'current';
  return { running: !!status, connected: !!status?.connected, version: running, installed, latest, current };
}

/** One answer per Soul in `souls` (`{id}` rows). `now` is ms. */
export async function soulBasics(home, souls, { now = Date.now(), within = 1500 } = {}) {
  let versions = { local: null, latest: null };
  try { versions = clientVersions(home); } catch { /* none readable */ }
  return Promise.all(souls.map(async ({ id }) => {
    const dir = join(home, 'souls', id), state = json(join(dir, 'runtime', 'daemon.json')); // the daemon's saved state
    let status = null;
    // `peek`: the page's read takes nothing the agent's next answer carries (reflexes fired, a missed schedule) (#6110)
    try { const st = await request(runtimeOf(home, id).socket, { op: 'status', peek: true }, within); if (st?.ok && st.soul === id) status = st; } catch { /* not running */ }
    const line = status ? status.now : state?.now;
    return {
      soul: id,
      where: whereOf(dir),
      doing: { status: text(line?.text ?? line, 200), inWorld: status ? status.in_world !== false : null, say: text(status?.say, 300),
        lastActAt: text(state?.lastActAt, 40), unanswered: Array.isArray(status?.unanswered) ? status.unanswered.length : null, lastCommand: status?.lastCommand ? { op: text(status.lastCommand.op, 40), at: text(status.lastCommand.at, 40) } : null },
      client: clientOf(status, versions),
      automation: automationOf(dir, state, now),
      journal: journalOf(dir),
    };
  }));
}
