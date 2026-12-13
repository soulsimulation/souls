#!/usr/bin/env node
// Daily aggregate counts (REC6, #5784): one JSON file per UTC day of counts only, under the operator's data
// directory, from the two daily usage roll-ups and the directory's pairing requests. Nothing is sent anywhere.
//
// Sources, each opened read-only and each optional (a missing one is named under `sources_missing`):
//   --v2-store        the v2 roll-up's store (./usage.mjs: usage_daily from the gateway's receipts)
//   --launcher-store  the launcher's roll-up store (tools/world-launcher/usage.mjs: <launcher data>/usage.sqlite)
//   --directory       directoryd's SQLite, for pair_requests_v1 (state, account, created_at in seconds)
//
// The file holds no id of any kind: no account, Soul, grant, device or code. Human and funnel counts are global only.
// Per world it holds acts and active agents, and a count under 5 is written "<5". An agent is "active" (running) on a
// day when it sent at least one intent the world answered (a receipt or a refusal): agent connections are not recorded.
// Soul-hours (#8161): per Soul, the UTC hours of the day that held at least one answered intent, summed over Souls; from
// a store that records hours (the v2 roll-up's `hours`), a store without them is named under `soul_hours_missing`.
//
//   node usage-counts.mjs --out <data dir> [--day YYYY-MM-DD] [--v2-store f] [--launcher-store f] [--directory f]
//   writes <data dir>/usage-counts/<day>.json (default day: yesterday) and prints its path.
// is-main.mjs is the ops folder's copy of tools/lib's: installed beside it ($LIB/ops/health, souls-usage.service).
import { isMain } from '../is-main.mjs';
import { existsSync, mkdirSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';

const DAY_MS = 86_400_000;
export const SMALL = 5;
export const dayOf = (ms) => new Date(ms).toISOString().slice(0, 10);
const startOf = (day) => Date.parse(`${day}T00:00:00Z`);
const plusDays = (day, n) => dayOf(startOf(day) + n * DAY_MS);

/** A per-world count as written: under SMALL is "<5". */
export const perWorld = (n) => (n < SMALL ? `<${SMALL}` : n);

const readOnly = (file) => new DatabaseSync(file, { readOnly: true });

/** Rows {day, world, soul, account, acts, refusals, hours} of one roll-up store up to `day`; [] if it has no
 * usage_daily. `hours` is null for every row of a store that does not record them (`hasHours` false). */
function usageRows(file, day, source) {
  const db = readOnly(file);
  try {
    const has = db.prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'usage_daily'").get();
    if (!has) return { rows: [], skipped: 0, hasHours: false };
    const hasHours = db.prepare('PRAGMA table_info(usage_daily)').all().some((c) => c.name === 'hours');
    const rows = db.prepare(`SELECT day, world, soul, account, acts, refusals, ${hasHours ? 'hours' : 'NULL AS hours'} FROM usage_daily WHERE day <= ?`).all(day)
      .map((r) => ({ ...r, world: `${source}:${r.world}` }));
    const w = db.prepare("SELECT COUNT(*) AS n FROM usage_worlds WHERE day = ? AND status = 'skipped'").get(day);
    return { rows, skipped: w?.n ?? 0, hasHours };
  } finally { db.close(); }
}

/** Each paired account's first pairing day (a request approved or delivered), up to the end of `day`. */
function pairedAccounts(file, day) {
  const db = readOnly(file);
  try {
    const end = Math.floor((startOf(day) + DAY_MS) / 1000);
    const first = new Map();
    for (const r of db.prepare("SELECT account, MIN(created_at) AS at FROM pair_requests_v1 WHERE state IN ('approved', 'delivered') AND account IS NOT NULL AND created_at < ? GROUP BY account").all(end))
      first.set(r.account, dayOf(r.at * 1000));
    return first;
  } finally { db.close(); }
}

/** The counts for one UTC day. `sources`: {v2Store, launcherStore, directory}, each a file path or undefined. */
export function counts(day, sources = {}) {
  const missing = [], rows = [], noHours = [];
  let skipped = 0, paired = null;
  // a source that is there but cannot be read (permissions, a broken file) is named missing too, never zero
  for (const [name, file] of [['v2', sources.v2Store], ['launcher', sources.launcherStore]]) {
    if (!file || !existsSync(file)) { missing.push(name); continue; }
    let got;
    try { got = usageRows(file, day, name); } catch { missing.push(name); continue; }
    rows.push(...got.rows); skipped += got.skipped;
    if (!got.hasHours) noHours.push(name);
  }
  if (sources.directory && existsSync(sources.directory)) {
    try { paired = pairedAccounts(sources.directory, day); } catch { missing.push('directory'); }
  } else missing.push('directory');

  const active = (r) => r.acts + r.refusals > 0;
  const today = rows.filter((r) => r.day === day && active(r));
  const worlds = new Map();
  for (const r of today) {
    let w = worlds.get(r.world);
    if (!w) worlds.set(r.world, w = { acts: 0, agents: new Set(), hours: null });
    w.acts += r.acts; w.agents.add(r.soul);
    if (r.hours != null) w.hours = (w.hours ?? 0) + r.hours;
  }
  // per account: the days it acted (a receipt) and the days it was active (any answered intent)
  const actDays = new Map(), activeDays = new Map();
  const add = (m, a, d) => { if (!m.has(a)) m.set(a, new Set()); m.get(a).add(d); };
  for (const r of rows) if (r.account) { if (r.acts > 0) add(actDays, r.account, r.day); if (active(r)) add(activeDays, r.account, r.day); }
  const any = (m, a, from) => [...(m.get(a) ?? [])].some((d) => d >= from && d <= day);

  let funnel = null;
  if (paired) {
    funnel = { paired: paired.size, first_act: 0, active_after_1_day: 0, active_after_7_days: 0, active_after_30_days: 0 };
    for (const [a, p] of paired) {
      if (any(actDays, a, p)) funnel.first_act++;
      if (any(activeDays, a, plusDays(p, 1))) funnel.active_after_1_day++;
      if (any(activeDays, a, plusDays(p, 7))) funnel.active_after_7_days++;
      if (any(activeDays, a, plusDays(p, 30))) funnel.active_after_30_days++;
    }
  }
  return {
    day,
    humans_with_running_agent: new Set(today.map((r) => r.account).filter(Boolean)).size,
    agents_active: new Set(today.map((r) => `${r.world}\n${r.soul}`)).size,
    acts: today.reduce((s, r) => s + r.acts, 0),
    soul_hours: today.reduce((s, r) => s + (r.hours ?? 0), 0),
    funnel,
    worlds: [...worlds.entries()].sort((a, b) => a[0].localeCompare(b[0]))
      .map(([key, w]) => ({ engine: key.slice(0, key.indexOf(':')), world: key.slice(key.indexOf(':') + 1), acts: perWorld(w.acts), agents_active: perWorld(w.agents.size), soul_hours: w.hours == null ? null : perWorld(w.hours) })),
    worlds_skipped: skipped,
    sources_missing: missing,
    soul_hours_missing: noHours,
  };
}

/** Writes `<out>/usage-counts/<day>.json` (whole, through a temporary name) and returns its path. */
export function writeCounts(out, day, sources) {
  const dir = join(out, 'usage-counts'), file = join(dir, `${day}.json`), tmp = `${file}.tmp`;
  mkdirSync(dir, { recursive: true });
  writeFileSync(tmp, `${JSON.stringify(counts(day, sources), null, 2)}\n`);
  renameSync(tmp, file);
  return file;
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i < 0 ? undefined : argv[i + 1]; };
  const out = opt('out'), day = opt('day') ?? dayOf(Date.now() - DAY_MS);
  if (!out || !/^\d{4}-\d{2}-\d{2}$/.test(day)) {
    console.error('usage: usage-counts.mjs --out <data dir> [--day YYYY-MM-DD] [--v2-store f] [--launcher-store f] [--directory f]');
    process.exit(2);
  }
  console.log(writeCounts(out, day, { v2Store: opt('v2-store'), launcherStore: opt('launcher-store'), directory: opt('directory') }));
}
