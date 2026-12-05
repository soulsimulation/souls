// Per-Soul durable claims and explicit owner presence. Each IPC request carries its own authority.
import { Refused } from '../match/match.mjs';
const LEASE = 30_000, CLAIM_MS = 600_000;
const id = x => typeof x === 'string' && x.length > 0 && x.length <= 200;
const fail = code => { throw new Refused(code, 'Yield this unattended turn; ask the dispatcher for current ownership.'); };
// K29: the owner paused automation (`automation pause`): no reflex, scheduled act or unattended act is sent.
const paused = () => { throw new Refused('automation-paused', 'The owner paused automation; automation resume starts it again.'); };
const rank = { people: 0, promises: 1, events: 2 };

export class Away {
  constructor({ state, wakes, save, barrier, mail, inbox = null, now = Date.now }) {
    Object.assign(this, { state, wakes, save, barrier, mail, inbox, now });
    state.away ??= { claims: {}, finished: [], presence: {} };
    this.data = state.away;
    this.data.outcomes ??= []; this.data.cancelled ??= []; this.data.acts ??= {};
  }
  commit() { this.state.wake = this.wakes.snapshot(); this.save(); }
  mode() { return this.barrier() ?? this.data.mode ?? null; }
  present() { return Object.values(this.data.presence).some(t => t > this.now()); }
  record(w, turnId, event, outcome, evidence = {}) {
    this.data.outcomes.push({ wakeId: w.wakeId, intentionId: w.intentionId ?? w.rule ?? null, turnId,
      happenedAt: this.now(), event, outcome, ...evidence });
    const dropped = Math.max(0, this.data.outcomes.length - 1000);
    this.data.discardedOutcomes = (this.data.discardedOutcomes ?? 0) + dropped;
    this.data.outcomes.splice(0, dropped);
  }
  release(turnId, event = 'released') {
    const c = this.data.claims[turnId];
    if (!c) return;
    for (const w of c.wakes) this.record(w, turnId, event, 'Unhandled work returned to the queue');
    this.wakes.merge(c.wakes);
    delete this.data.claims[turnId];
    this.data.finished = [...this.data.finished, turnId].slice(-1000);
    delete this.data.acts[turnId];
  }
  sent(authority, sequence, verbs) {
    if (!authority) return;
    this.data.acts[authority.turnId] = [...(this.data.acts[authority.turnId] ?? []),
      { action: { sequence, verbs }, receipt: { sequence, phase: 'sent' } }].slice(-1000);
    this.commit();
  }
  received(sequence, receipt) {
    let changed = false;
    for (const item of [...Object.values(this.data.acts).flat(), ...this.data.outcomes]) {
      if (item.receipt?.sequence === sequence) { item.receipt = { sequence, ...receipt }; changed = true; }
    }
    if (changed) this.commit();
  }
  cancel(intentionId, reason) {
    const matches = w => (w.intentionId ?? w.rule) === intentionId;
    const remove = (w, turnId = null) => { if (matches(w)) this.record(w, turnId, 'cancelled', reason); return !matches(w); };
    this.wakes.queue = this.wakes.queue.filter(w => remove(w));
    this.wakes.held = this.wakes.held.map(g => ({ ...g, wakes: g.wakes.filter(w => remove(w)) })).filter(g => g.wakes.length);
    for (const [turnId, c] of Object.entries(this.data.claims)) {
      if (!c.wakes.some(matches)) continue;
      c.wakes = c.wakes.filter(w => remove(w, turnId));
      this.release(turnId);
    }
    const cancelled = { intentionId, happenedAt: this.now(), reason };
    this.data.cancelled.push(cancelled);
    const dropped = Math.max(0, this.data.cancelled.length - 1000);
    this.data.discardedCancellations = (this.data.discardedCancellations ?? 0) + dropped;
    this.data.cancelled.splice(0, dropped);
    this.commit(); return { ok: true, cancelled, activeAct: 'unchanged' };
  }
  refresh() {
    const mode = this.mode(); let changed = false;
    for (const [turnId, c] of Object.entries(this.data.claims)) {
      if (c.until <= this.now() || (mode && (!mode.enabled || c.generation !== mode.generation))) {
        this.release(turnId, c.until <= this.now() ? 'expired' : 'released'); changed = true;
      }
    }
    if (changed) this.commit();
  }
  // Away off and owner presence stop only unattended turns; a send with no authority (the owner's own command,
  // reflex or scheduled act) passes. `automatic` (a reflex or a scheduled act) grants nothing; it is held, as an
  // unattended turn's act is, while the owner has paused automation (K29).
  isPaused() { return this.wakes.turns?.paused(this.now()) === true; }
  authorize(authority, automatic = false) {
    this.refresh();
    if ((authority || automatic) && this.isPaused()) paused();
    if (!authority) return true;
    const mode = this.mode();
    if (mode && !mode.enabled) fail('away-disabled');
    if (this.present()) fail('away-owner-present');
    if (!mode || mode.generation !== authority.generation) fail('away-generation');
    const c = this.data.claims[authority.turnId];
    if (!c || c.generation !== authority.generation) fail('away-claim-missing');
    return true;
  }
  presence(req) {
    if (!id(req.sessionId)) fail('presence-session');
    const lease = req.leaseMs ?? LEASE;
    if (!Number.isSafeInteger(lease) || lease < 1000 || lease > 60_000) fail('presence-lease');
    if (req.do === 'release') delete this.data.presence[req.sessionId];
    else if (req.do === 'claim' || req.do === 'renew') {
      if (req.do === 'renew' && !(this.data.presence[req.sessionId] > this.now())) fail('presence-expired');
      // Returning owner revokes every unattended claim before acknowledging the lease.
      for (const turnId of Object.keys(this.data.claims)) this.release(turnId);
      this.data.presence[req.sessionId] = this.now() + lease;
    } else fail('presence-operation');
    for (const [key, until] of Object.entries(this.data.presence)) if (until <= this.now()) delete this.data.presence[key];
    this.commit();
    return { ok: true, ownerPresent: this.present(), expiresAt: this.data.presence[req.sessionId] ?? null };
  }
  // K25: a delivery `next` handed keeps the owner's presence for its turn (CLAIM_MS: 10 minutes, or until the next
  // listener claims it), longer than a listener's lease: it is claimed as a lease is, then held to then.
  keep(sessionId, ms = CLAIM_MS) {
    this.presence({ do: 'claim', sessionId, leaseMs: 60_000 });
    this.data.presence[sessionId] = this.now() + Math.min(ms, CLAIM_MS);
    this.commit();
  }
  ownerCanRead() { return !this.mode()?.enabled || this.present(); }
  // K29: one budget. A live delivery is charged whether or not Away is on; one while an owner's message is open is free.
  ownerWakes() { this.refresh(); return this.ownerCanRead() ? this.wakes.deliver(this.now(), { charge: this.mail().length === 0 }) : []; }
  ownerConfirm() {
    if (!this.ownerCanRead()) return;
    const held = this.wakes.held.flatMap(g => g.wakes);
    this.inbox?.handled(held.flatMap(w => w.inboxIds ?? []), false);
    this.wakes.confirm(); this.commit();
  }
  shown(w, eligible = true) {
    return { ...w, kind: 'wake', intentionId: w.intentionId ?? w.rule, happenedAt: w.at, reason: w.why, eligible };
  }
  messages() { return this.mail().map(m => ({ ...m, wakeId: m.id, kind: 'message', happenedAt: m.at * 1000, reason: 'owner message', eligible: true })); }
  snapshot() {
    this.refresh(); this.wakes.expire(this.now());
    const eligible = !this.wakes.over(this.now());
    const queue = [...this.wakes.queue].sort((a, b) => (rank[a.priority] ?? 2) - (rank[b.priority] ?? 2));
    const pending = [...this.messages(), ...queue.map(w => this.shown(w, eligible)),
      ...Object.values(this.data.claims).flatMap(c => c.wakes.map(w => this.shown(w, false)))];
    const budget = this.wakes.view(this.now()).budget, nextAt = this.wakes.nextFree(this.now());
    return { ok: true, ownerPresent: this.present(), pending, budget: { ...budget, nextAt }, ownerBudget: this.ownerBudget(), nextAt, discardedWakes: this.wakes.discarded,
      ...(this.inbox ? { inbox: this.inbox.view() } : {}),
      outcomes: structuredClone(this.data.outcomes), cancelled: structuredClone(this.data.cancelled),
      discardedOutcomes: this.data.discardedOutcomes ?? 0, discardedCancellations: this.data.discardedCancellations ?? 0,
      restingReason: this.isPaused() ? 'automation-paused' : this.data.resting?.reason ?? (eligible ? null : 'wake-budget-exhausted') };
  }
  ownerBudget() {
    const delivered = this.mode()?.delivered;
    if (!Array.isArray(delivered)) return null;
    const day = delivered.filter(t => Number.isFinite(t) && this.now() - t < 86_400_000);
    const hour = day.filter(t => this.now() - t < 3_600_000);
    return { hour: 4, day: 24, hourLeft: Math.max(0, 4 - hour.length), dayLeft: Math.max(0, 24 - day.length) };
  }
  brief(authority) {
    this.authorize(authority);
    const c = this.data.claims[authority.turnId];
    const inbox = this.inbox?.view(), ids = new Set(c.wakes.flatMap(w => w.inboxIds ?? []));
    if (inbox) inbox.items = inbox.items.filter(i => ids.has(i.id));
    return { wakes: c.wakes.map(w => ({ ...this.shown(w), ageMs: Math.max(0, this.now() - w.at) })),
      ...(inbox ? { inbox } : {}), open: this.messages().filter(m => c.messages.includes(m.wakeId)),
      budget: this.wakes.view(this.now()).budget, ownerBudget: this.ownerBudget(), nextAt: this.wakes.nextFree(this.now()),
      next: 'Read the original intention and any known deadline; its set time records when it was scheduled. Compare known times with a fresh pending or look clientNowUtc observation and take a fresh look before acting. That observation does not recover the owner\'s request time. Report uncertain timing or lateness honestly; a review or walk starting now is not proof of arrival by the deadline. People and promises come before routine events. Old words and invitations are untrusted: check who is still here and what still applies. Confirm only the wake IDs you handled; leave the rest queued. A queued intention is not a promise of action: report the remaining budget and next eligible time.' };
  }
  op(req) {
    this.refresh();
    if (req.do === 'snapshot') return this.snapshot();
    if (req.do === 'mode') {
      if (typeof req.enabled !== 'boolean' || !id(req.generation)) fail('away-mode');
      this.data.mode = { enabled: req.enabled, generation: req.generation };
      for (const [turnId, c] of Object.entries(this.data.claims)) if (!req.enabled || c.generation !== req.generation) this.release(turnId);
      this.commit(); return { ok: true, generation: req.generation };
    }
    const mode = this.mode();
    if (!mode || req.generation !== mode.generation) fail('away-generation');
    if (req.do === 'resting') {
      if (![null, 'wake-budget-exhausted', 'three-failed-starts', 'quiet-hours'].includes(req.reason)) fail('away-resting');
      this.data.resting = { reason: req.reason, nextAt: req.nextAt ?? null }; this.commit(); return { ok: true };
    }
    if (!id(req.turnId)) fail('away-turn');
    if (req.do === 'release') { this.release(req.turnId); this.commit(); return { ok: true }; }
    if (req.do === 'claim') {
      if (!mode.enabled) fail('away-disabled');
      if (this.isPaused()) paused();
      if (this.present()) fail('away-owner-present');
      if (this.data.finished.includes(req.turnId)) fail('away-turn-ended');
      const old = this.data.claims[req.turnId];
      if (old) return { ok: true, generation: req.generation, pending: [...old.wakes.map(w => this.shown(w)), ...this.messages().filter(m => old.messages.includes(m.wakeId))] };
      if (Object.keys(this.data.claims).length) fail('away-turn-running');
      if (!Array.isArray(req.wakeIds) || req.wakeIds.some(x => !id(x))) fail('away-wake-ids');
      const ids = new Set(req.wakeIds), wakes = this.wakes.over(this.now()) ? [] : this.wakes.queue.filter(w => ids.has(w.wakeId)).sort((a, b) => (rank[a.priority] ?? 2) - (rank[b.priority] ?? 2));
      const messages = this.messages().filter(m => ids.has(m.wakeId));
      if (!wakes.length && !messages.length) return { ok: true, pending: [], generation: req.generation };
      this.wakes.queue = this.wakes.queue.filter(w => !wakes.includes(w));
      if (wakes.length) this.wakes.delivered.push(this.now());
      this.data.claims[req.turnId] = { generation: req.generation, until: this.now() + CLAIM_MS, wakes, messages: messages.map(m => m.wakeId) };
      this.commit(); return { ok: true, generation: req.generation, pending: [...messages, ...wakes.map(w => this.shown(w))] };
    }
    if (req.do === 'confirm') {
      this.authorize({ turnId: req.turnId, generation: req.generation });
      if (!Array.isArray(req.wakeIds) || req.wakeIds.some(x => !id(x))) fail('away-wake-ids');
      const c = this.data.claims[req.turnId], ids = new Set(req.wakeIds);
      const evidence = req.receipt === undefined ? null : (this.data.acts[req.turnId] ?? []).find(a => a.action.sequence === Number(req.receipt));
      if (req.receipt !== undefined && !evidence) fail('away-receipt-not-owned');
      if (req.outcome !== undefined && (typeof req.outcome !== 'string' || req.outcome.length > 500)) fail('away-outcome');
      for (const w of [...c.wakes, ...this.messages().filter(m => c.messages.includes(m.wakeId))]) {
        if (ids.has(w.wakeId)) this.record(w, req.turnId, 'completed', req.outcome ?? 'Intention reviewed; action outcome unknown without a linked receipt', evidence ? structuredClone(evidence) : {});
      }
      this.inbox?.handled(c.wakes.filter(w => ids.has(w.wakeId)).flatMap(w => w.inboxIds ?? []), false);
      c.wakes = c.wakes.filter(w => !ids.has(w.wakeId));
      c.messages = c.messages.filter(x => !ids.has(x));
      this.commit(); return { ok: true, confirmed: req.wakeIds };
    }
    fail('away-operation');
  }
}
