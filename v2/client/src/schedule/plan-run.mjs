// The plan's runner (K28, #6079): the part of the Soul's background process that runs a plan (`./plan.mjs`) with no
// model turn between steps. The daemon makes one and gives it what it needs as functions (`deps`), so this file holds
// the rules and the daemon only the wiring:
//
//   now()                        the clock, ms
//   paused()                     true while nothing automatic may be sent (automation paused, the owner's stop)
//   check(acts)                  async: the ranked acts sifted by the local check, `{keep, dropped}`, as a scheduled act
//   send(keep)                   sends the kept acts as one automatic intent; `{sequence}`; throws by name
//   numbers()                    `{sequence, sent, unanswered}`: the newest numbered, the newest handed to a socket, and
//                                those sent and not yet answered
//   achieved(answer, reason)     whether a final answer is the act done
//   worldDeadline('HH:MM')       the real ms of the next such world time on the published calendar, or null
//   filter(question)             the filter's answer now (`./filter.mjs`), or null while the copy is not current
//   handBack(item)               the item into the wake queue, for the agent's next turn (charged to the one budget)
//   log(line)
//
// - **Never twice.** An act's sequence is reserved and written to the file before it is sent. Started again with a
//   step marked sent: a sequence never numbered, or never handed to a socket, never reached the world and is sent
//   afresh; one sent and still unanswered is waited for; one answered while the client was off is handed back
//   (`unconfirmed`), never guessed.
// - **Never silent.** A wait on an event or a condition has a limit; an act with no final answer OVERDUE_MS after its
//   declared end is handed back.

import { matches } from '../match/match.mjs';
import { ON_TIME_MS } from './schedule.mjs';
import { STEPS_MOST, advance, go, handBack, newPlan, overdueAt, readPlan, stateOf, stopPlan, waitEnd, writePlan } from './plan.mjs';
import { Refused } from '../match/match.mjs';

export function planRunner(file, self, deps) {
  let plan = readPlan(file);
  let busy = false, again = false;
  const save = () => writePlan(file, plan);
  const back = (what, extra, now) => {
    const item = handBack(plan, what, extra, now);
    save();
    deps.handBack(item);
    deps.log(`plan ${plan.id}: ${what}${what === 'finished' || what === 'ended' ? '' : ` at step ${plan.step + 1}`}`);
  };

  /** One step's work; true when the plan moved on and the next step may start now. */
  async function once() {
    const p = plan;
    if (!p || p.status !== 'running') return false;
    const now = deps.now();
    if (now > p.endsAt) { back('ended', {}, now); return false; }
    if (p.step >= p.steps.length) { back('finished', {}, now); return false; }
    if (deps.paused()) return false;
    const s = p.steps[p.step];
    let cur = p.current;
    if (!cur || cur.n !== p.step) {
      cur = p.current = { n: p.step, startedAt: now };
      if (s.ms !== undefined) cur.until = now + s.ms;
      if (s.at !== undefined) cur.until = s.at;
      if (s.world !== undefined) cur.until = deps.worldDeadline(s.world);
      if (s.event || s.filter) cur.limitAt = now + s.limitMs;
      save();
    }
    if (s.kind === 'wake') { back('wake', { note: s.note }, now); return false; }
    if (s.kind === 'wait') {
      // A world time waits for the copy's calendar; then it is a real time like the others.
      if (s.world !== undefined && (cur.until === null || cur.until === undefined)) {
        cur.until = deps.worldDeadline(s.world);
        if (cur.until === null || cur.until === undefined) return false;
        save();
      }
      const holds = s.filter ? deps.filter(s.filter) : null;
      if (s.filter && holds === null && now < cur.limitAt) return false;
      const end = waitEnd(s, cur, now, { hit: cur.hit === true, holds });
      if (!end) return false;
      if (end.overdue) { back('overdue', {}, now); return false; }
      advance(p, now, { ...(end.late > ON_TIME_MS ? { lateMs: end.late } : {}), ...(end.found ? { found: end.found } : {}) });
      save();
      return true;
    }
    // An act.
    if (cur.answer) {
      if (cur.answer.ok) { advance(p, now); save(); return true; }
      back('refused', { reason: cur.answer.reason ?? cur.answer.answer, ...(cur.answer.detail ? { detail: cur.answer.detail } : {}) }, now);
      return false;
    }
    if (cur.sequence !== undefined) {
      if (now >= overdueAt(cur)) back('overdue', {}, now);
      return false;
    }
    const { keep, dropped } = await deps.check(s.acts);
    if (plan !== p || p.status !== 'running' || p.current !== cur || cur.sequence !== undefined) return false; // changed while checked
    if (!keep.length) { back('refused', { reason: 'stopped-locally', detail: dropped.map((d) => d.reason).join('; ').slice(0, 300) }, now); return false; }
    if (deps.paused()) return false;
    // Reserved and written before it goes: a crash after this never sends it twice.
    cur.sequence = deps.numbers().sequence + 1;
    save();
    try {
      const { sequence } = deps.send(keep);
      cur.sequence = sequence;
      cur.sentAt = deps.now();
      save();
      deps.log(`plan ${p.id}: step ${p.step + 1} sent as ${sequence}`);
    } catch (err) {
      delete cur.sequence;
      back('refused', { reason: err.code ?? 'refused' }, now);
    }
    return false;
  }

  /** Runs what can run now: steps that end at once (a passed time, a held condition) follow each other. */
  async function tick() {
    if (busy) { again = true; return; }
    busy = true;
    try {
      for (let k = 0; k <= STEPS_MOST + 1; k++) if (!(await once())) break;
    } catch (e) {
      deps.log(`plan: ${String(e.message ?? e).slice(0, 200)}`);
    } finally {
      busy = false;
      if (again) { again = false; setImmediate(tick); }
    }
  }

  /** Started again: an act marked sent is looked up by its number (see the header). */
  function resume() {
    const cur = plan?.current, s = plan?.steps[plan.step];
    if (!cur || s?.kind !== 'act' || cur.sequence === undefined || cur.answer) return;
    if (plan.status !== 'running' && plan.status !== 'paused') return;
    const n = deps.numbers();
    if (cur.sequence > n.sequence || (n.sent ?? 0) < cur.sequence) {
      deps.log(`plan ${plan.id}: step ${plan.step + 1} never reached the world; it goes again`);
      delete cur.sequence; delete cur.sentAt;
      save();
    } else if (!n.unanswered.includes(cur.sequence)) {
      if (plan.status === 'running') back('unconfirmed', { sequence: cur.sequence }, deps.now());
    }
  }

  return {
    get plan() { return plan; },
    tick,
    resume,
    /** An answer to one of this Soul's intents (the daemon's `answer` event). */
    answered(e) {
      const cur = plan?.current;
      if (!cur || e.sequence === null || cur.sequence !== e.sequence || cur.answer) return;
      if (e.answer === 3) { if (e.left_ms !== undefined) { cur.endsBy = deps.now() + e.left_ms; save(); } return; }
      cur.answer = { ok: deps.achieved(e.answer, e.reason), answer: e.answer, ...(e.reason ? { reason: e.reason } : {}), ...(e.detail ? { detail: String(e.detail).slice(0, 300) } : {}) };
      save();
      tick();
    },
    /** An event near the Soul: a wait for it ends. */
    event(ev) {
      const s = plan?.steps[plan.step], cur = plan?.current;
      if (!s?.event || !cur || cur.n !== plan.step || cur.hit || !matches(s.event, ev, self)) return;
      cur.hit = true;
      save();
      tick();
    },
    /** The owner's message: no new step is sent; the act under way is left to end. */
    owner() {
      if (plan?.status === 'running') back('owner', {}, deps.now());
    },
    /** A body act the agent sent itself: the plan pauses, and the answer says so. */
    hand() {
      if (plan?.status !== 'running') return null;
      plan.status = 'paused';
      plan.paused = { what: 'agent', n: plan.step, at: deps.now() };
      save();
      return { ...stateOf(plan), say: 'your plan is paused by your own act: plan go carries on, plan stop ends it' };
    },
    /** The daemon's `{"op":"plan"}`: `do` set (with `steps`), go (with `skip`), stop, or list. */
    op(req) {
      const now = deps.now();
      if (req.do === 'set') {
        const old = plan && (plan.status === 'running' || plan.status === 'paused') ? plan.id : null;
        plan = newPlan(req.steps, now, req.endsMs ? { endsMs: req.endsMs } : {});
        save();
        tick();
        return { ok: true, plan: stateOf(plan), ...(old ? { replaced: old } : {}) };
      }
      if (req.do === 'go') { go(plan, { skip: req.skip === true }, now); save(); tick(); return { ok: true, plan: stateOf(plan) }; }
      if (req.do === 'stop') { stopPlan(plan, now); save(); return { ok: true, plan: stateOf(plan) }; }
      if (req.do === undefined || req.do === 'list') return { ok: true, plan: stateOf(plan) };
      throw new Refused('plan-unknown-do', 'set, go, stop or list');
    },
  };
}
