// Plans (K28, #6079; v2/docs/automation-contract.md section 3): an ordered list of steps the client's background
// process runs by itself, with no model turn between them. One plan per Soul, at most 20 steps, dropped at its end time
// (24 hours unless given).
//
//   plan '<step>' '<step>' ... [--ends <n>s|m|h]     a new plan (it replaces the one before)
//   plan                                             the plan and the step it is on
//   plan go [--skip]                                 answer a hand-back: carry on (send a refused step again), or skip it
//   plan stop                                        end it
//
// A step, one line each:
//   act <act> [<act> ...]                 a ranked list, as `act` takes it: the first is the act, the rest its fallbacks
//   wait <n>s|m|h                         a length of time (stored as the real time it ends at)
//   wait until <ISO time>                 a real time
//   wait until world HH:MM                a world time, on the published calendar
//   wait for <event pattern> [within <n>s|m|h]      an event, R9's pattern as JSON (a wake rule's `when`)
//   wait until <filter> [within <n>s|m|h]           a condition: a catalog filter (`./filter.mjs`) that finds something
//   wake <note>                           a wake point: a note to the agent's own future turn
//
// An event or a condition waits one hour unless `within` says otherwise. What the plan hands back (`handBack`) is one
// item for the agent's next turn, with the plan's state; the client never retries or skips a step by itself.
//
// The file, `<home>/souls/<soul>/plan.json`, is written whole (a temporary file, then a rename) before each step
// starts and when it ends. `now` is the caller's clock in ms; this module reads none.

import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { Refused, parseWhen } from '../match/match.mjs';
import { ACTS_MOST } from './schedule.mjs';
import { parseFilter } from './filter.mjs';

export const STEPS_MOST = 20;
export const ENDS_MS = 86_400_000;
export const LIMIT_MS = 3_600_000;
/** An act with no final receipt this long after its declared end (or its send) is overdue. */
export const OVERDUE_MS = 600_000;
const UNIT = { s: 1000, m: 60_000, h: 3_600_000 };
const DURATION = /^(\d{1,6})(s|m|h)$/;
const ISO = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d{1,3})?)?(Z|[+-]\d{2}:\d{2})$/;
const WORLD = /^world (\d{2}):(\d{2})$/;
const WITHIN = /\s+within (\d{1,6})(s|m|h)$/;

export const planFile = (home, soul) => join(home, 'souls', soul, 'plan.json');

export const durationMs = (text) => {
  const d = DURATION.exec(String(text ?? '').trim());
  return d ? Number(d[1]) * UNIT[d[2]] : null;
};

const json = (text, code) => {
  try { return JSON.parse(text); } catch { throw new Refused(code, `${text.slice(0, 60)}: JSON on one line`); }
};

/** One step as written. Refuses by name. */
export function parseStep(text) {
  const t = String(text ?? '').trim();
  if (!t || t.includes('\n')) throw new Refused('plan-step-empty', 'a step is one line');
  const [verb, ...rest] = t.split(/\s+/);
  if (verb === 'act') {
    if (rest.length < 1 || rest.length > ACTS_MOST) throw new Refused('plan-step-act', `act <act> [...] (1 to ${ACTS_MOST})`);
    return { kind: 'act', acts: rest, text: t };
  }
  if (verb === 'wake') {
    const note = t.slice(4).trim().replace(/^"(.*)"$/, '$1');
    if (!note || note.length > 200) throw new Refused('plan-step-wake', 'wake <note>, one line up to 200 characters');
    return { kind: 'wake', note, text: t };
  }
  if (verb !== 'wait') throw new Refused('plan-step-unknown', `${verb.slice(0, 20)}: act, wait or wake`);
  let body = t.slice(4).trim(), limitMs = LIMIT_MS;
  const w = WITHIN.exec(body);
  if (w) { limitMs = Number(w[1]) * UNIT[w[2]]; body = body.slice(0, w.index).trim(); }
  const ms = durationMs(body);
  if (ms !== null) return { kind: 'wait', ms, text: t };
  if (body.startsWith('for ')) {
    const pattern = parseWhen(json(body.slice(4).trim(), 'plan-step-event'));
    return { kind: 'wait', event: pattern, limitMs, text: t };
  }
  if (body.startsWith('until ')) {
    const what = body.slice(6).trim();
    if (what.startsWith('{')) return { kind: 'wait', filter: parseFilter(json(what, 'plan-step-filter')), limitMs, text: t };
    const wt = WORLD.exec(what);
    if (wt) {
      if (Number(wt[1]) > 23 || Number(wt[2]) > 59) throw new Refused('plan-step-time', what);
      return { kind: 'wait', world: `${wt[1]}:${wt[2]}`, text: t };
    }
    if (ISO.test(what) && !Number.isNaN(Date.parse(what))) return { kind: 'wait', at: Date.parse(what), text: t };
    throw new Refused('plan-step-time', `${what.slice(0, 40)}: an ISO time with its zone, world HH:MM, or a filter as JSON`);
  }
  throw new Refused('plan-step-wait', 'wait <n>s|m|h | wait until <time> | wait until world HH:MM | wait for <pattern> | wait until <filter>');
}

/** A new plan from its steps' words. Refuses by name; nothing is kept from a plan that does not parse. */
export function newPlan(texts, now, { endsMs = ENDS_MS } = {}) {
  if (!Array.isArray(texts) || texts.length < 1 || texts.length > STEPS_MOST) throw new Refused('plan-steps', `1 to ${STEPS_MOST} steps, each one quoted line`);
  const steps = texts.map((x, k) => {
    try { return parseStep(x); } catch (e) { throw new Refused(e.code ?? 'plan-step', `step ${k + 1}: ${e.message}`); }
  });
  return { v: 1, id: `p${now.toString(36)}`, setAt: now, endsAt: now + endsMs, status: 'running', step: 0, steps, current: null, done: [], paused: null };
}

export function readPlan(file) {
  if (!existsSync(file)) return null;
  try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; }
}

/** Written whole: a temporary file, then a rename, so a crash leaves the old plan or the new one. */
export function writePlan(file, plan) {
  mkdirSync(dirname(file), { recursive: true, mode: 0o700 });
  writeFileSync(`${file}.tmp`, JSON.stringify(plan) + '\n', { mode: 0o600 });
  renameSync(`${file}.tmp`, file);
}

const iso = (t) => (Number.isFinite(t) ? new Date(t).toISOString() : null);

/** The plan's state as a hand-back and `plan` show it: the step it is on, the steps done and left. */
export function stateOf(p) {
  if (!p) return null;
  const s = p.steps[p.step];
  return {
    id: p.id, status: p.status, ...(p.paused ? { what: p.paused.what } : {}),
    ...(s ? { step: p.step + 1, of: p.steps.length, on: s.text } : { of: p.steps.length }),
    ...(p.current?.sequence !== undefined ? { sequence: p.current.sequence } : {}),
    ...(p.current?.until !== undefined ? { until: iso(p.current.until) } : {}),
    ...(p.current?.limitAt !== undefined ? { limit: iso(p.current.limitAt) } : {}),
    ...(p.paused?.note ? { note: p.paused.note } : {}), ...(p.paused?.reason ? { reason: p.paused.reason } : {}),
    ...(p.paused?.detail ? { detail: p.paused.detail } : {}), ...(p.paused?.try ? { try: p.paused.try } : {}),
    ...(p.paused?.lateMs ? { lateMs: p.paused.lateMs } : {}),
    done: p.done.map((d) => ({ step: d.n + 1, ...(d.skipped ? { skipped: true } : {}), ...(d.lateMs ? { lateMs: d.lateMs } : {}), ...(d.found ? { found: d.found } : {}) })),
    left: p.steps.slice(p.step + (p.status === 'done' ? 0 : 1)).map((x) => x.text),
    ends: iso(p.endsAt),
  };
}

const SAY = {
  wake: 'a wake point: plan go carries on, plan stop ends it, or set a new plan',
  refused: 'a step was refused: plan go sends it again, plan go --skip skips it, plan stop ends it',
  overdue: 'a step is overdue: plan go waits again, plan go --skip skips it, plan stop ends it',
  unconfirmed: 'a sent step was never confirmed (the client restarted): plan go sends it again, plan go --skip skips it',
  owner: 'paused for your owner\'s message: plan go carries on, plan stop ends it',
  agent: 'paused by your own act: plan go carries on, plan stop ends it',
  finished: 'the plan finished: decide what comes next',
  ended: 'the plan reached its end time and was dropped',
};

/**
 * Pauses the plan (or ends it, for `finished` and `ended`) and gives the item the agent's next turn is handed: one
 * `plan` item, charged to the one budget like any wake. `extra` is what the step's end said (a reason, a note).
 */
export function handBack(p, what, extra, now) {
  p.paused = { what, n: p.step, at: now, ...extra };
  if (what === 'finished') p.status = 'done';
  else if (what === 'ended') p.status = 'ended';
  else p.status = 'paused';
  const plan = { ...stateOf(p), say: SAY[what] };
  return { rule: `plan:${p.id}`, intentionId: p.id, why: `plan ${p.id}: ${what}${p.paused.note ? `: ${p.paused.note}` : ''}`, count: 1, at: now,
    plan, priority: 'promises' };
}

/** The step is done: on to the next, or the plan finished. */
export function advance(p, now, extra = {}) {
  p.done.push({ n: p.step, at: now, ...extra });
  p.step++;
  p.current = null;
  p.paused = null;
}

/**
 * `plan go`: carry on from a pause. A refused or unconfirmed act is sent again (its step starts afresh); an overdue
 * step waits again; a wake point is passed; with `skip`, the step it stopped at is skipped. Refuses by name.
 */
export function go(p, { skip = false } = {}, now) {
  if (!p || p.status === 'done' || p.status === 'ended' || p.status === 'stopped') throw new Refused('plan-none', 'no plan is paused or running: plan lists it');
  if (p.status === 'running' && !skip) return p;
  const what = p.paused?.what;
  if (skip) advance(p, now, { skipped: true });
  else if (what === 'wake') advance(p, now);
  else if (what === 'refused' || what === 'unconfirmed') p.current = null;
  else if (what === 'overdue' && p.current) {
    if (p.current.limitAt !== undefined) p.current.limitAt = now + (p.steps[p.step].limitMs ?? LIMIT_MS);
    else p.current.overdueFrom = now;
  }
  p.status = 'running';
  p.paused = null;
  return p;
}

/** `plan stop`. */
export function stopPlan(p, now) {
  if (!p || p.status === 'done' || p.status === 'ended' || p.status === 'stopped') throw new Refused('plan-none', 'no plan is paused or running');
  p.status = 'stopped';
  p.paused = { what: 'stopped', n: p.step, at: now };
  return p;
}

/** A wait's end, or null while it waits. `holds` is the filter's answer now (for a condition). */
export function waitEnd(s, cur, now, { hit = false, holds = null } = {}) {
  if (s.ms !== undefined || s.at !== undefined || s.world !== undefined) {
    if (cur.until === null || cur.until === undefined) return null;
    return now >= cur.until ? { done: true, late: now - cur.until } : null;
  }
  if (s.event && hit) return { done: true };
  if (s.filter && holds?.ids.length) return { done: true, found: holds.names };
  return now >= cur.limitAt ? { overdue: true } : null;
}

/** When an act step with no final receipt is overdue (ms on the caller's clock). */
export const overdueAt = (cur) => Math.max(cur.overdueFrom ?? 0, cur.endsBy ?? cur.sentAt ?? 0) + OVERDUE_MS;
