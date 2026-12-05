// The turn budget (K29, #6080; the automation contract, v2/docs/automation-contract.md section 4): one budget for the
// whole home, counted in turns the client causes, and one list of those turns. A turn is one delivery handed to a
// listener or one Away turn started, whichever Souls and however many items it carries.
//
//   <home>/automation.json   the owner's settings: {budget: {hour, day}, paused, pausedAt}; unset is 4 an hour, 24 a day
//   <home>/turns.jsonl       one row a turn: {at, cause, souls, mode: live|away, charged, turnId?}; the newest
//                            512 KB, then the file before it as turns.1.jsonl, so a day at the most is always kept
//
// - A delivery that holds an owner's message is free: listed with `charged: false`. So is a turn that found nothing
//   (a time limit reached): counted and shown, never charged.
// - Over the budget, items wait. Paused, nothing automatic runs: no item handed but the owner's messages, no
//   scheduled act, no reflex, no Away turn.
// - Away keeps its own cap inside this budget (../away/budget.mjs): raising this one never raises what runs unattended.
// - Only the owner changes it: an unattended turn is refused.
//
// Several Souls' clients append to the one list; a line is one write in append mode, so rows never interleave.

import { appendFileSync, mkdirSync, readFileSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { randomUUID } from 'node:crypto';
import { Refused } from '../match/match.mjs';

/** Named levels, turns an hour. */
export const LEVELS = { quiet: 4, normal: 12, lively: 60 };
export const HOUR_DEFAULT = 4, DAY_DEFAULT = 24, HOUR_MOST = 60, DAY_MOST = 1440;
const HOUR_MS = 3_600_000, DAY_MS = 86_400_000, ROTATE_BYTES = 512 * 1024, CACHE_MS = 500;

const settingsFile = (home) => join(home, 'automation.json');
const listFile = (home, older = false) => join(home, older ? 'turns.1.jsonl' : 'turns.jsonl');

/** The owner's settings, defaults filled in. A file that cannot be read is the defaults, never a lifted limit. */
export function readAutomation(home) {
  let s = {};
  try { s = JSON.parse(readFileSync(settingsFile(home), 'utf8')) ?? {}; } catch { /* none yet: the defaults */ }
  const n = (v, most, d) => (Number.isSafeInteger(v) && v >= 0 && v <= most ? v : d);
  const hour = n(s.budget?.hour, HOUR_MOST, HOUR_DEFAULT), day = n(s.budget?.day, DAY_MOST, DAY_DEFAULT);
  return { budget: { hour, day, ...(s.budget ? {} : { default: true }) }, paused: s.paused === true, pausedAt: s.paused === true ? s.pausedAt ?? null : null };
}

function writeAutomation(home, change) {
  const s = readAutomation(home), next = { budget: { hour: s.budget.hour, day: s.budget.day }, paused: s.paused, pausedAt: s.pausedAt };
  if (s.budget.default) delete next.budget;
  change(next);
  mkdirSync(home, { recursive: true, mode: 0o700 });
  const tmp = `${settingsFile(home)}.${randomUUID()}.tmp`;
  writeFileSync(tmp, JSON.stringify(next) + '\n', { mode: 0o600 });
  renameSync(tmp, settingsFile(home));
  return readAutomation(home);
}

/** `{hour, day}` as `automation budget` and `wake budget` take them: a level or a number an hour, `--day <n>`. */
export function parseTurnBudget({ hour, day }, current = { hour: HOUR_DEFAULT, day: DAY_DEFAULT }) {
  if (hour === 'unlimited') throw new Refused('budget-unlimited-gone', `there is no unlimited: the most is ${HOUR_MOST} an hour and ${DAY_MOST} a day`);
  const h = hour === undefined ? current.hour : hour in LEVELS ? LEVELS[hour] : hour;
  if (!(Number.isSafeInteger(h) && h >= 0 && h <= HOUR_MOST)) throw new Refused('budget-not-a-budget', `${Object.keys(LEVELS).join(', ')}, or a whole number from 0 to ${HOUR_MOST} an hour`);
  // A day limit always stands; a new hour above the old day raises the day to match.
  const d = day === undefined ? Math.max(current.day, h) : day;
  if (!(Number.isSafeInteger(d) && d >= 0 && d <= DAY_MOST)) throw new Refused('budget-day-not-a-count', `--day is a whole number from 0 to ${DAY_MOST}`);
  if (h > d) throw new Refused('budget-hour-over-day', 'the hour can be no more than the day');
  return { hour: h, day: d };
}

/** The owner's change: `{hour, day}`, `{paused: true|false}`. `unattended`: asked from an Away turn, which is refused. */
export function setAutomation(home, { hour, day, paused }, { unattended = false, now = Date.now() } = {}) {
  if (unattended) throw new Refused('automation-owner-only', 'the budget and pause are the owner\'s; an unattended turn cannot change them');
  return writeAutomation(home, (s) => {
    if (hour !== undefined || day !== undefined) s.budget = parseTurnBudget({ hour, day }, readAutomation(home).budget);
    if (paused !== undefined) { s.paused = paused === true; s.pausedAt = paused ? now : null; }
  });
}

/** Every row kept, oldest first. A line that cannot be read is skipped. */
export function readTurns(home) {
  const rows = [];
  for (const file of [listFile(home, true), listFile(home)]) {
    let text = '';
    try { text = readFileSync(file, 'utf8'); } catch { continue; }
    for (const line of text.split('\n')) {
      if (!line.startsWith('{')) continue;
      try { const r = JSON.parse(line); if (Number.isFinite(r.at)) rows.push(r); } catch { /* a torn line */ }
    }
  }
  return rows.sort((a, b) => a.at - b.at);
}

/** One row to the list: `{at, cause, souls, mode, charged, turnId?}`. */
export function recordTurn(home, row) {
  const r = { at: row.at, cause: String(row.cause ?? 'not recorded').slice(0, 200), souls: [...(row.souls ?? [])].slice(0, 32),
    mode: row.mode === 'away' ? 'away' : 'live', charged: row.charged !== false, ...(row.why ? { why: String(row.why).slice(0, 80) } : {}),
    ...(row.turnId ? { turnId: String(row.turnId).slice(0, 80) } : {}) };
  mkdirSync(home, { recursive: true, mode: 0o700 });
  try { if (statSync(listFile(home)).size > ROTATE_BYTES) renameSync(listFile(home), listFile(home, true)); } catch { /* none yet, or another client rotated it */ }
  appendFileSync(listFile(home), JSON.stringify(r) + '\n', { mode: 0o600 });
  return r;
}

/** What the budget allows at `now`, from the settings and the rows. */
export function budgetOf(settings, rows, now) {
  const day = rows.filter((r) => r.charged && now - r.at < DAY_MS && r.at <= now), hour = day.filter((r) => now - r.at < HOUR_MS);
  const { hour: perHour, day: perDay } = settings.budget;
  const overHour = hour.length >= perHour, overDay = day.length >= perDay;
  // A budget of 0 holds every turn: it is free again an hour or a day on, and then held again.
  const nextAt = overHour || overDay ? Math.max(overHour ? (hour[hour.length - perHour]?.at ?? now) + HOUR_MS : now,
    overDay ? (day[day.length - perDay]?.at ?? now) + DAY_MS : now) : null;
  return { hour: perHour, day: perDay, spentLastHour: hour.length, spentLastDay: day.length,
    hourLeft: Math.max(0, perHour - hour.length), dayLeft: Math.max(0, perDay - day.length), over: overHour || overDay, nextAt };
}

/** A Soul's client's view of the home's budget, read from the files at most every half second. */
export class HomeTurns {
  constructor(home, soul) { this.home = home; this.soul = soul; this.read = null; }
  now(now) {
    if (!this.read || now - this.read.at > CACHE_MS || now < this.read.at) this.read = { at: now, settings: readAutomation(this.home), rows: readTurns(this.home) };
    return this.read;
  }
  paused(now = Date.now()) { return this.now(now).settings.paused; }
  budget(now) { const { settings, rows } = this.now(now); return budgetOf(settings, rows, now); }
  charge(now, { cause, charged = true, why }) {
    const r = recordTurn(this.home, { at: now, cause, souls: [this.soul], mode: 'live', charged, why });
    if (this.read) this.read.rows.push(r);
    return r;
  }
}
