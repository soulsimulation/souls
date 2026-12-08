// Wake rules (Engine v2 R13, #2753): the rules on which the Soul's own daemon starts a model turn, within a budget
// its owner set. Carried over from today's client (tools/world-launcher/soul/wake.mjs, #1929 and #1968): rules as
// data, the budgets, one queue entry per rule, a handed wake held and queued again after 10 minutes. Changed: a rule
// matches R9's events with R9's matcher (../match/match.mjs) and its one action is a wake. Times are R15's.
//
//   wake add '{"when": <pattern>, "why": "<text>", "expires": <seconds>}'   a rule (expires optional: none is kept)
//   "called": true in a rule (`wake add called`, T6 of #5269): words heard (`souls:said`) match only when they say
//                                the Soul's own name, as a whole word, in any case; other events as the pattern says
//   wake                         the rules, the queue and the budget
//   wake remove <id>
//   wake budget quiet|normal|lively|<n per hour> [--day <n>]   the home's one turn budget (./turns.mjs, K29)
//
// - **Delivery** is R7's `wait`: a reader holds one open (the harness's own background mechanism), and the wakes
//   queued are handed to it, all at once, as one delivery, when the budget allows one more.
// - **The budget** counts deliveries in the last hour and 24 hours. Each delivery is charged once, when handed, and
//   never refunded: a reader that never confirms must not take more turns than the budget (the review of #2053).
//   Given its home (`home`), it is the home's one turn budget (./turns.mjs, K29): every Soul's deliveries and Away's
//   turns on one list, and a pause that holds every wake. Without one (a test), it is this Soul's own.
// - **With no reader**, a rule's firings merge into its one queue entry (a count and the latest why) and wait.
// - **Held, then queued again:** a handed wake is held until a command from the model's turn (any but `wait` and
//   `status`) confirms it was taken; after 10 minutes unconfirmed it goes back to the queue.
// - A wake whose event another Soul caused is marked `untrusted`: its words are that Soul's, not the owner's.
//
// `now` is the caller's clock in ms; this module reads none.

import { Refused, matches, parseWhen } from '../match/match.mjs';
import { HomeTurns, LEVELS, setAutomation } from './turns.mjs';
import { parseFilter } from '../schedule/filter.mjs';

/** Deliveries an hour per budget name. Until the owner chooses, `quiet` with a 24-a-day cap. K29: no unlimited. */
export const BUDGETS = { ...LEVELS };
export const QUEUE_MOST = 50;
export const HELD_MS = 600_000;
const HOUR_MS = 3_600_000, DAY_MS = 86_400_000;
const WHY = /^[^\n]{1,200}$/;

/** Checks a rule as `wake add` takes it; gives it in one form, with no id. Refuses by name. */
export function parseWake(rule, now) {
  if (!rule || typeof rule !== 'object' || Array.isArray(rule)) throw new Refused('wake-not-a-rule', 'a rule is an object');
  for (const k of Object.keys(rule)) if (!['when', 'filter', 'why', 'expires', 'called'].includes(k)) throw new Refused('wake-unknown-key', k);
  // K28: a rule on a catalog filter (../schedule/filter.mjs) fires when its answer changes; the daemon looks.
  const filter = 'filter' in rule ? parseFilter(rule.filter) : null, when = filter ? null : parseWhen(rule.when);
  if ('why' in rule && !(typeof rule.why === 'string' && WHY.test(rule.why))) throw new Refused('wake-why-not-a-line', 'why is one line of text');
  if ('expires' in rule && !(Number.isSafeInteger(rule.expires) && rule.expires >= 1)) throw new Refused('expires-not-a-count', 'expires is whole seconds');
  if ('called' in rule && rule.called !== true) throw new Refused('wake-called-not-true', 'called is true or left out');
  return { when, ...(filter ? { filter } : {}), why: rule.why ?? null, expiresAt: 'expires' in rule ? now + rule.expires * 1000 : null, ...(rule.called ? { called: true } : {}) };
}

/** The `budget` change: `{hour}` from a name or a number, `{day}` from `--day <n>`. Refuses by name. */
export function parseBudget({ hour, day }) {
  const out = {};
  if (hour === 'unlimited') throw new Refused('budget-unlimited-gone', 'there is no unlimited: the most is 60 an hour and 1440 a day');
  if (hour !== undefined) {
    if (!(hour in BUDGETS) && !(Number.isSafeInteger(hour) && hour >= 0)) throw new Refused('budget-not-a-budget', `${Object.keys(BUDGETS).join(', ')} or a whole number`);
    out.hour = hour;
  }
  if (day !== undefined) {
    if (!(day === null || (Number.isSafeInteger(day) && day >= 0))) throw new Refused('budget-day-not-a-count', 'day is a whole number, or null');
    out.day = day;
  }
  return out;
}

/** Whether heard words say `name` as a whole word, in any case. */
export function saysName(words, name) {
  if (typeof words !== 'string' || typeof name !== 'string' || !name.trim()) return false;
  const n = name.trim().toLowerCase(), w = words.toLowerCase();
  for (let k = w.indexOf(n); k >= 0; k = w.indexOf(n, k + 1)) {
    if (!/[\p{L}\p{N}]/u.test(w[k - 1] ?? '') && !/[\p{L}\p{N}]/u.test(w[k + n.length] ?? '')) return true;
  }
  return false;
}

/** One Soul's wake rules, queue, held wakes and deliveries. `nameOf()`: the Soul's own name now, or null. */
export class Wakes {
  constructor(self, { nameOf = () => null, saved, home } = {}) {
    this.self = self;
    this.nameOf = nameOf;
    this.rules = [];
    this.next = 1;
    this.queue = []; // one entry per rule: { rule, why, count, at, untrusted? }
    this.held = []; // { at, wakes }
    this.delivered = []; // when each delivery was made, the last 24 hours
    this.budget = { hour: 'quiet', day: 24 };
    this.nextWake = 1; this.discarded = 0;
    this.turns = home ? new HomeTurns(home, self) : null; // K29: the home's one budget and its pause
    if (saved) for (const key of ['rules', 'next', 'queue', 'held', 'delivered', 'budget', 'nextWake', 'discarded']) {
      if (saved[key] !== undefined) this[key] = structuredClone(saved[key]);
    }
  }

  snapshot() {
    return structuredClone(Object.fromEntries(['rules', 'next', 'queue', 'held', 'delivered', 'budget', 'nextWake', 'discarded'].map(k => [k, this[k]])));
  }

  perHour(now = Date.now()) {
    if (this.turns) return this.turns.budget(now).hour;
    const h = this.budget.hour;
    return typeof h === 'number' ? h : BUDGETS[h];
  }

  add(rule, now) {
    const r = { id: `w${this.next++}`, ...parseWake(rule, now), fired: 0, setAt: now };
    this.rules.push(r);
    return r;
  }

  remove(id) {
    const k = this.rules.findIndex((r) => r.id === id);
    if (k < 0) throw new Refused('wake-not-found', `no wake rule ${String(id).slice(0, 40)}: wake lists them`);
    return this.rules.splice(k, 1)[0];
  }

  /** One event, as a frame is applied: each matching rule's firing merges into its queue entry. True if any fired. */
  onEvent(event, now) {
    let any = false;
    this.rules = this.rules.filter((r) => r.expiresAt === null || r.expiresAt > now);
    for (const r of this.rules) {
      if (!r.when || !matches(r.when, event, this.self)) continue;
      if (r.called && event.name === 'souls:said' && !saysName(event.fields?.[1], this.nameOf())) continue;
      r.fired++;
      any = true;
      const why = r.why ?? `${event.name}${event.actor ? ` from ${event.actor}` : ''}`;
      const untrusted = event.actor != null && event.actor !== this.self;
      this.merge([{ rule: r.id, why, count: 1, at: now, intention: { words: r.why, setAt: r.setAt },
        priority: untrusted ? 'people' : 'events', ...(untrusted ? { untrusted: true } : {}) }]);
    }
    return any;
  }

  merge(wakes) {
    for (const w of wakes) {
      const e = this.queue.find((x) => w.wakeId ? x.wakeId === w.wakeId : x.rule === w.rule);
      if (e) Object.assign(e, { why: w.why, at: w.at, count: e.count + w.count, ...(w.untrusted ? { untrusted: true } : {}),
        ...(w.inboxIds ? { inboxIds: [...new Set([...(e.inboxIds ?? []), ...w.inboxIds])].slice(-64) } : {}) });
      else this.queue.push({ ...w, wakeId: w.wakeId ?? `wake-${this.nextWake++}` });
    }
    if (this.queue.length > QUEUE_MOST) {
      const priority = { people: 0, promises: 1, events: 2 };
      this.discarded += this.queue.length - QUEUE_MOST;
      this.queue = this.queue.sort((a, b) => (priority[a.priority] ?? 2) - (priority[b.priority] ?? 2)).slice(0, QUEUE_MOST);
    }
  }

  /** Held wakes older than HELD_MS go back to the queue; what queued since is newer, so its why stands. */
  expire(now) {
    const old = this.held.filter((g) => now - g.at >= HELD_MS);
    if (!old.length) return;
    this.held = this.held.filter((g) => !old.includes(g));
    const since = this.queue;
    this.queue = [];
    this.merge(old.flatMap((g) => g.wakes));
    this.merge(since);
  }

  /** Whether a charged delivery must wait: over the budget, or (the home's) automation paused. */
  over(now) {
    this.delivered = this.delivered.filter((t) => now - t < DAY_MS);
    if (this.turns) return this.turns.paused(now) || this.turns.budget(now).over;
    const hour = this.perHour(), day = this.budget.day;
    return (hour !== null && this.delivered.filter((t) => now - t < HOUR_MS).length >= hour)
      || (day !== null && this.delivered.length >= day);
  }

  /** What a reader is handed now: the whole queue, as one delivery charged once, if the budget allows; else none. */
  // K29: `charge: false` is a delivery that holds an owner's message: listed on the home's turns, free. Paused, none.
  deliver(now, { charge = true } = {}) {
    this.expire(now);
    // Another Soul's client may have spent the budget a moment ago: a charge is checked against the list as it is.
    if (this.turns && charge && this.queue.length) this.turns.read = null;
    if (!this.queue.length || (charge && this.over(now)) || this.turns?.paused(now)) return [];
    const priority = { people: 0, promises: 1, events: 2 };
    const wakes = this.queue.sort((a, b) => (priority[a.priority] ?? 2) - (priority[b.priority] ?? 2));
    this.queue = [];
    this.held.push({ at: now, wakes });
    if (charge) this.delivered.push(now);
    this.turns?.charge(now, { cause: wakes.map((w) => `${w.why}${w.count > 1 ? ` (${w.count}x)` : ''}`).join('; '), charged: charge,
      ...(charge ? {} : { why: 'with an owner message' }) });
    return wakes;
  }

  /** When the budget next allows a delivery, if the queue waits on it (ms on the caller's clock), else null. */
  nextFree(now) {
    if (!this.queue.length || !this.over(now)) return null;
    // Paused: looked at again each second, so a resume hands what waits at once.
    if (this.turns) return this.turns.paused(now) ? now + 1000 : this.turns.budget(now).nextAt;
    const inHour = this.delivered.filter((t) => now - t < HOUR_MS);
    const day = this.budget.day;
    const byHour = this.perHour() !== null && inHour.length >= this.perHour() ? inHour[inHour.length - this.perHour()] + HOUR_MS : now;
    const byDay = day !== null && this.delivered.length >= day ? this.delivered[this.delivered.length - day] + DAY_MS : now;
    return Math.max(byHour, byDay);
  }

  /** R20: whether a reader would be handed wakes now. Charges nothing. */
  due(now) {
    this.expire(now);
    return this.queue.length > 0 && !this.over(now);
  }

  /** K47 (#6181): handed wakes a reader left out (its character budget) go back to the queue, before what queued since,
   *  as expire() puts them back. Their delivery stays charged; they are handed at the next. Returns how many. */
  unhand(ids) {
    const back = this.held.flatMap((g) => g.wakes).filter((w) => ids.includes(w.wakeId));
    if (!back.length) return 0;
    for (const g of this.held) g.wakes = g.wakes.filter((w) => !back.includes(w));
    this.held = this.held.filter((g) => g.wakes.length);
    const since = this.queue;
    this.queue = [];
    this.merge(back);
    this.merge(since);
    return back.length;
  }

  /** A command from the model's turn: what was handed was taken. */
  confirm() {
    this.held = [];
  }

  view(now) {
    this.expire(now);
    this.over(now);
    if (this.turns) {
      const b = this.turns.budget(now);
      return { ...this.listed(), budget: { hour: b.hour, day: b.day, perHour: b.hour, home: true, paused: this.turns.paused(now),
        deliveredLastHour: b.spentLastHour, deliveredLast24h: b.spentLastDay, hourLeft: b.hourLeft, dayLeft: b.dayLeft } };
    }
    return {
      ...this.listed(),
      budget: { ...this.budget, perHour: this.perHour(),
        deliveredLastHour: this.delivered.filter((t) => now - t < HOUR_MS).length, deliveredLast24h: this.delivered.length,
        hourLeft: this.perHour() === null ? null : Math.max(0, this.perHour() - this.delivered.filter(t => now - t < HOUR_MS).length),
        dayLeft: this.budget.day === null ? null : Math.max(0, this.budget.day - this.delivered.length) },
    };
  }

  listed() {
    return {
      rules: this.rules.map((r) => ({ id: r.id, when: r.when, ...(r.filter ? { filter: r.filter } : {}), why: r.why, fired: r.fired, ...(r.called ? { called: true } : {}),
        expiresAt: r.expiresAt === null ? null : new Date(r.expiresAt).toISOString() })),
      discarded: this.discarded, queued: this.queue, held: this.held.reduce((n, g) => n + g.wakes.length, 0),
    };
  }

  /** The daemon's `{"op":"wake"}`: `{do: "add", rule}`, `{do: "remove", id}`, `{do: "budget", hour, day}`, or a list. */
  op(req, now) {
    if (req.do === 'add') return { ok: true, added: this.add(req.rule, now).id, ...this.view(now) };
    if (req.do === 'remove') return { ok: true, removed: this.remove(req.id).id, ...this.view(now) };
    if (req.do === 'budget' && this.turns) {
      // K29: the home's one budget; asked from an Away turn (`away` on the request), refused.
      setAutomation(this.turns.home, { hour: req.hour, day: req.day }, { unattended: req.away != null, now });
      this.turns.read = null;
      return { ok: true, ...this.view(now), say: 'This is the home\'s one turn budget, for every Soul here and for Away. automation shows it.' };
    }
    if (req.do === 'budget') { Object.assign(this.budget, parseBudget(req)); return { ok: true, ...this.view(now) }; }
    if (req.do === undefined || req.do === 'list') return { ok: true, ...this.view(now) };
    throw new Refused('wake-unknown-do', 'add, remove, budget or list');
  }
}
