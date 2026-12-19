// What a form does, as generic changes plus named events (Soul Actions SA-F2b, #2844).
//
// `effects` takes a form that the rules (rules.ts) allow and the state, and returns what it does in the
// two layers of Engine v2's contract T6: generic changes any viewer can apply (set a field, link, unlink,
// reparent, create, remove) and, for each effect the entry declares, its named event and the changes it
// made. `apply` applies such a result to plain state: all of it or none, and once per receipt.
//
// - An amount moved between two things is two `set` changes on one field, each carrying its signed `by`
//   beside the value after; the `by`s of one event sum to zero, and `apply` refuses them if they do not. An amount
//   moved between two fields of one thing (`into_field`: a stock into a well) is two sets on that thing, and balances
//   the same way.
// - Holding is a parent: take and put are `reparent` into or out of a hand, a slot or the actor's place (`here`).
//   What is moved is the actor, this thing, a thing argument of the form, or the one thing at the end of a link.
// - A made thing appears where its form names: a slot, the actor's hand, or `here`, loose in the actor's
//   place (the spot is Engine v2's set-down, E4, and is not chosen here). Its id comes from the receipt.
// - Effects are worked out in order on a copy, so a later effect sees an earlier one, and a form whose
//   changes would not all apply is refused with the effect that failed.
// - A link is the actor's, or with `from: {next: <role>}` the next holder's of that role on the thing after the actor,
//   in joining order and wrapping (#6485): a turn of `most` 1, unlinked from the actor and linked to the next, goes
//   round a table of any size. An unlink of the actor's own end with none to take down changes nothing; with
//   `to: {next: <role>}` the link it held passes on to that role's next holder (a turn handed on as its holder leaves).
// - A stock's take (an entry's `stock` section names the form) is one event: the `create` into the actor's hand,
//   marked with the stock's name, and a `set` of the count with `by: -1`. The make is the other side of that `by`,
//   so `apply` counts it, and nothing is made from nothing. An empty stock is refused `empty`, a closed container
//   `closed` (the actor is not linked by the link its `closed` audience names), each before the rules are asked.
// - A timer is not a change to state: it is returned beside the changes, with its event. A timer is named by the
//   form it starts; starting one replaces the node's pending timer of that form, which it names in `replaces`, so the
//   engine clears it (Engine v2 T6 rule 15: a clear is "fired or cancelled"). A lamp put out early and lit again is
//   not put out by the earlier timer. A timer effect with `keep_pending: true` keeps a pending timer of its form and
//   sets none (a plant watered again does not move its next growth step); with none pending it sets one.
// - Every value is one Engine v2's encoding profile holds (T0, v2/docs/encoding.md): whole numbers and names,
//   never a float, a boolean or null. A flag is 0 or 1, text is a key by reference `{text: <key>}` (never
//   words), and a value that is missing is left out: a `set` without `to` clears the field to its default.
// - An event's name is `namespace:name`, the declaring kind's namespace before the name its entry writes.
// No float decides anything; nothing here imports more than the rules.

import { chosenSlots, decide, heldAsAsked, measure, valueAt, type Entry, type DrawRow, type Input, type Node, type Verdict } from './rules.ts';

export type Place = { node: string; slot: string } | { node: string; hand: string } | { node: string };
export type Change =
  | { change: 'set'; node: string; field: string; n: number; to?: unknown; by?: number }
  | { change: 'link' | 'unlink'; node: string; link: string; n: number; end: string }
  | { change: 'reparent'; node: string; to: Place }
  | { change: 'create'; node: string; kind: string; to: Place; stock?: string; carries?: string[]; fields?: Record<string, unknown> }
  | { change: 'remove'; node: string };
/** The generic changes, Engine v2 T6's list less the motion sample. */
export const CHANGES = Object.freeze(['set', 'link', 'unlink', 'reparent', 'create', 'remove']);
/** `outcome` is set on the event of a draw: the name of the row the world drew. */
export type Event = { event: string; node: string; changes: number[]; outcome?: string };
/** `replaces`: the ids of this node's pending timers of the same form, cleared by this one (present only when there are any). */
export type Timer = { node: string; form: string; after_us: number; event: number; replaces?: string[] };
export type Done = { verdict: 'yes'; receipt: string; actor: string; changes: Change[]; events: Event[]; timers: Timer[] };
/**
 * A draw was asked and the world has not answered: the client's answer for the outcome. `could_be` is the whole table
 * in order, each row with its weight now; `total` is their sum, and the world draws a whole number below it (SA-F13).
 */
export type Unknown = { verdict: 'unknown'; reason: 'draw'; effect: number; total: number; could_be: { outcome: string; weight: number; event: string }[] };
/** Refused while working out the effects: `effect` is the index of the effect that could not be done. */
export type Refused = { verdict: 'no'; reason: string; effect: number; detail: Record<string, unknown> };
export type State = Input['state'] & { applied?: string[] };

const has = (o: unknown, k: string): boolean => o !== null && typeof o === 'object' && Object.prototype.hasOwnProperty.call(o, k);
const sorted = (o: object | undefined): string[] => (o ? Object.keys(o).sort() : []);
const arg = (v: unknown, args: Record<string, unknown>) => (v && typeof v === 'object' && has(v, 'arg') ? args[(v as { arg: string }).arg] : v);

type Stock = { name: string; kind: string; count: string; take: string; carries?: string[] };
type Closed = { audience?: { rule?: string; link?: string } };
const stockOf = (entry: Entry, form: string): Stock | undefined => {
  const all = (entry as { stock?: Record<string, Omit<Stock, 'name'>> }).stock ?? {};
  const name = sorted(all).find((k) => all[k].take === form);
  return name === undefined ? undefined : { ...all[name], name };
};
/** Whether `actor` has opened `node`: a kind with no `closed` section is always open; else the actor is linked by the audience's link. */
function opened(entry: Entry, node: Node, actor: string): boolean {
  const closed = (entry as { closed?: Closed }).closed;
  if (!closed) return true;
  const a = closed.audience;
  if (a?.rule === 'everyone') return true;
  return a?.rule === 'linked' && typeof a.link === 'string' && (node.links?.[a.link] ?? []).includes(actor);
}
const countOf = (entry: Entry, node: Node, field: string): unknown => (has(node.fields, field) ? node.fields![field] : entry.state?.[field]?.default);

/**
 * What a container is known to hold, as the actor may see it: one row per stock (its name, kind, count and the
 * text fields its things carry), or null while the container is closed to the actor.
 */
export function stockList(kinds: Record<string, Entry>, state: Input['state'], node: string): { stock: string; kind: string; count: unknown; carries: string[] }[] | null {
  const n = has(state.nodes, node) ? state.nodes[node] : undefined;
  const entry = n?.kind && has(kinds, n.kind) ? kinds[n.kind] : undefined;
  if (!n || !entry || !opened(entry, n, state.actor)) return null;
  const all = (entry as { stock?: Record<string, Stock> }).stock ?? {};
  return sorted(all).map((name) => ({ stock: name, kind: all[name].kind, count: countOf(entry, n, all[name].count), carries: all[name].carries ?? [] }));
}

/** A field's value as it is stored: a flag 0 or 1, text a key by reference, and nothing (undefined) for a missing value. */
function stored(def: { type?: string }, v: unknown): unknown {
  if (v === null || v === undefined) return undefined;
  if (def.type === 'bool' && typeof v === 'boolean') return Number(v);
  if (def.type === 'text' && typeof v === 'string') return { text: v };
  return v;
}

const NAME = /^[A-Za-z0-9_\-.:/@]*$/;
const MAX_DEPTH = 32;
/**
 * Where a value leaves Engine v2's encoding profile (T0, v2/docs/encoding.md), with the profile's name for the
 * refusal, or null when it is inside: `null`, `simple` (a boolean or undefined), `float`, `text-not-name` (a
 * string or a key outside the name characters), `too-deep`; and two a JavaScript number adds, `unsafe-integer`
 * (a whole number beyond 2^53, which only a BigInt holds) and `int-out-of-range`. Records here are keyed by
 * names; an adapter numbers them.
 */
export function outsideProfile(v: unknown, at = '', depth = 0): { at: string; refused: string } | null {
  const no = (refused: string) => ({ at, refused });
  if (v === null) return no('null');
  if (v === undefined || typeof v === 'boolean') return no('simple');
  if (typeof v === 'number') return !Number.isInteger(v) ? no('float') : Number.isSafeInteger(v) ? null : no('unsafe-integer');
  if (typeof v === 'bigint') return v >= -(2n ** 64n) && v < 2n ** 64n ? null : no('int-out-of-range');
  if (typeof v === 'string') return NAME.test(v) ? null : no('text-not-name');
  if (typeof v !== 'object') return no('not-a-value');
  if (depth >= MAX_DEPTH) return no('too-deep');
  for (const [k, item] of Object.entries(v)) {
    if (!Array.isArray(v) && !NAME.test(k)) return { at: `${at}/${k}`, refused: 'text-not-name' };
    const out = outsideProfile(item, `${at}/${k}`, depth + 1);
    if (out) return out;
  }
  return null;
}

/** The roles form `form` takes the actor out of: an unlink of the actor's own from a role's link. A leave is out of exactly one. */
export const rolesLeft = (entry: Entry, form: string): string[] => {
  const roles = (entry as { roles?: unknown }).roles;
  return ((has(entry.forms, form) ? entry.forms![form].effects : null) ?? []).filter((e) => e && e.change === 'unlink' && (e.from ?? 'actor') === 'actor' && has(roles, e.link ?? '')).map((e) => e.link!);
};

/** What `input.act` does, or why it is not done. The rules are asked as the world (every field seen). */
export function effects(input: Omit<Input, 'asker'> & { receipt: string; draw?: number[] }): Done | Refused | Verdict | Unknown {
  const refuse = (effect: number, reason: string, detail: Record<string, unknown> = {}): Refused => ({ verdict: 'no', reason, effect, detail });
  if (!input || typeof input.receipt !== 'string' || !input.receipt) return refuse(-1, 'bad_input', { what: 'no_receipt' });
  const { kinds, act, state, receipt } = input;
  const pre = stockRefusal(kinds, act, state);
  if (pre) return pre;
  const verdict = decide({ ...input, asker: { sees: 'all' } });
  if (verdict.verdict !== 'yes') return verdict;
  const self = act.this, actor = state.actor, chosen = chosenSlots(kinds, act, state), args = 'args' in chosen ? chosen.args : {};
  const entry = kinds[state.nodes[self].kind!];
  const namespace = entry.kind.slice(0, entry.kind.indexOf(':') + 1);
  const work: Record<string, Node> = structuredClone(state.nodes);
  const done: Done = { verdict: 'yes', receipt, actor, changes: [], events: [], timers: [] };
  let made = 0, drawn = 0;

  const freeHand = (): Place | null => {
    const hands = work[actor].hands ?? {};
    const name = sorted(hands).find((k) => hands[k] === null || hands[k] === undefined);
    return name === undefined ? null : { node: actor, hand: name };
  };
  // `moving`: the node going in; a place it already holds is not taken by it (the DJ stepping back to its own deck)
  const slotPlace = (ref: unknown, moving?: string | null): Place | string => {
    const v = arg(ref, args);
    const at = typeof v === 'string' ? { node: self, slot: v } : (v as { node?: unknown; slot?: unknown } | null);
    if (!at || typeof at.node !== 'string' || typeof at.slot !== 'string') return 'malformed_slot';
    const holder = has(work, at.node) ? work[at.node] : undefined;
    const def = holder?.kind && has(kinds, holder.kind) ? kinds[holder.kind].slots?.[at.slot] : undefined;
    if (!def) return 'no_such_slot';
    return (holder!.slots?.[at.slot] ?? []).filter((n) => n !== moving).length < def.most ? { node: at.node, slot: at.slot } : 'slot_taken';
  };
  const place = (into: unknown, moving?: string | null): Place | string => {
    if (into === 'actor_hand') return freeHand() ?? 'no_free_hand';
    if (into === 'here') {
      const where = here(work, actor);
      return where === null ? 'nowhere' : { node: where };
    }
    return slotPlace(into, moving);
  };
  // The node an effect moves or removes: the actor, this thing, a thing argument of the form (a body's pick_up), or
  // `{link}`: the one thing at the end of that link of this node (what a give hands over, SA-G4); never a body.
  const subject = (what: unknown): string | null => {
    if (what === 'actor' || what === 'this') return what === 'actor' ? actor : self;
    if (has(what, 'arg')) {
      const id = args[(what as { arg: string }).arg];
      return typeof id === 'string' && has(work, id) ? id : null;
    }
    const link = what && typeof what === 'object' ? (what as { link?: unknown }).link : undefined;
    const ends = typeof link === 'string' ? ((work[self].links?.[link] ?? []) as string[]) : [];
    return ends.length === 1 && has(work, ends[0]) && !has(work[ends[0]], 'hands') ? ends[0] : null;
  };

  const effectList = entry.forms![act.form].effects ?? [];
  const whoLink = (entry.forms![act.form].who as { link?: unknown } | undefined)?.link;
  // The slot the actor already sits or lies in, when it is the one this form puts it in (a sleep asked by a Soul lying
  // in the bed, #7193): the form is done where it is, so that reparent and a link of the actor's own it already holds
  // here change nothing, as the engine's (its sit is not made again), and their events carry no change.
  const inOwn = (e: (typeof effectList)[number]): boolean => {
    if (!e || e.change !== 'reparent' || e.what !== 'actor') return false;
    const p = slotPlace(e.into, actor);
    if (typeof p === 'string' || !('slot' in p) || p.node !== self) return false;
    const def = kinds[work[p.node]?.kind ?? '']?.slots?.[p.slot];
    return heldAsAsked(entry.forms![act.form], def, work[actor]) && (work[p.node].slots?.[p.slot] ?? []).includes(actor);
  };
  const there = effectList.some(inOwn);
  // Whether the actor holds a place in some thing's slot now (#7943): a form that moves it rises from there first.
  const placed = Object.values(work).some((n) => Object.values(n?.slots ?? {}).some((held) => (held as unknown[]).includes(actor)));
  for (let i = 0; i < effectList.length; i++) {
    const e = effectList[i];
    const out: Change[] = [];
    let event: Event;
    if (e && e.change === 'draw') {
      // The world draws: a whole number below the table's total, passed in as data (one per draw, in order). No draw, no outcome.
      const table = tableOf(e, work[self], entry);
      if (typeof table === 'string') return refuse(i, 'bad_input', { what: table });
      if (!input.draw || input.draw.length <= drawn) return { verdict: 'unknown', reason: 'draw', effect: i, total: table.total, could_be: table.rows.map((r) => ({ outcome: r.name, weight: r.weight, event: r.event })) };
      const r = input.draw[drawn++];
      if (!Number.isSafeInteger(r) || r < 0 || r >= table.total) return refuse(i, 'bad_input', { what: 'draw_out_of_range', draw: r, total: table.total });
      let acc = 0;
      const row = table.rows.find((x) => (acc += x.weight) > r)!;
      for (const s of row.set) {
        const def = has(entry.state, s?.field ?? '') ? entry.state![s.field] : undefined;
        if (!def) return refuse(i, 'bad_input', { what: 'no_such_field', field: s?.field ?? null });
        const to = stored(def, s.to);
        out.push({ change: 'set', node: self, field: s.field, n: def.n, ...(to === undefined ? {} : { to }) });
      }
      event = { event: row.event.includes(':') ? row.event : namespace + row.event, node: self, changes: [], outcome: row.name };
    } else {
    if (!e || typeof e.event !== 'string') return refuse(i, 'bad_input', { what: 'no_event' });
    if (e.change === 'set') {
      // A field argument names one of the form's own fields (the rules refused any other choice); the change names the field.
      const named = arg(e.field, args);
      const field = typeof named === 'string' ? named : '';
      const def = has(entry.state, field) ? entry.state![field] : undefined;
      if (!def) return refuse(i, 'bad_input', { what: 'no_such_field', field: (named ?? null) as unknown });
      if (def.type === 'timed') {
        // a timed value is settled at the act's time and given its new rate: the three stored numbers are rewritten
        const held = has(work[self].fields, field) ? work[self].fields![field] : def.default;
        const now = valueAt(def, held, state.now_us);
        if (typeof now === 'object' || !Number.isSafeInteger(e.rate)) return refuse(i, 'bad_input', { what: typeof now === 'object' ? now.bad : 'malformed_rate', field: field });
        // a set may also give the value from now on (a planter watered full), else the value settles where it is
        if (e.to !== undefined && !Number.isSafeInteger(e.to)) return refuse(i, 'bad_input', { what: 'malformed_value', field: field });
        out.push({ change: 'set', node: self, field: field, n: def.n, to: { value: e.to === undefined ? now : e.to as number, per_s: e.rate!, set_us: state.now_us! } });
      } else if (has(e, 'by')) {
        // a count or an amount used up (a sip): the field's value plus `by`, within its bounds; nothing balances it
        const held = has(work[self].fields, field) ? work[self].fields![field] : def.default;
        const to = Number.isSafeInteger(held) && Number.isSafeInteger(e.by) ? (held as number) + e.by! : null;
        if (to === null || to < (def.min ?? 0) || (def.max !== undefined && to > def.max)) return refuse(i, 'bad_input', { what: 'out_of_range', field: field });
        out.push({ change: 'set', node: self, field: field, n: def.n, to });
      } else {
      const to = stored(def, arg(e.to, args));
      out.push({ change: 'set', node: self, field: field, n: def.n, ...(to === undefined ? {} : { to }) });
      }
    } else if (e.change === 'transfer' && has(e.from, 'held')) {
      // #8854: out of what the actor holds of a kind, into this thing: every one of that kind in its hands counts as one
      // amount, drawn in order of their ids. Holding none (or more than there is room for) is refused, but never in a
      // leave (`rolesLeft`): that moves what it can, so it stays always accepted.
      const kind = (e.from as { held?: unknown }).held, field = typeof e.field === 'string' ? e.field : '';
      const amount = (node: string) => {
        const k = work[node]?.kind, d = k && has(kinds, k) && has(kinds[k].state, field) ? kinds[k].state![field] : undefined;
        const v = d && (has(work[node].fields, field) ? work[node].fields![field] : d.default);
        return d?.type === 'int' && Number.isSafeInteger(v) ? { node, def: d, has: v as number } : null;
      };
      const into = e.into === 'this' && !has(e, 'into_field') ? amount(self) : null, asked = arg(e.amount, args);
      if (typeof kind !== 'string' || !into || !(asked === 'room' || (Number.isSafeInteger(asked) && (asked as number) >= 0))) return refuse(i, 'bad_input', { what: 'malformed_transfer' });
      const plain = (k: unknown) => (typeof k === 'string' ? k.split('@')[0] : null);
      const ids = Object.values(work[actor].hands ?? {}).filter((id): id is string => typeof id === 'string' && has(work, id) && plain(work[id].kind) === plain(kind));
      const held = [...new Set(ids)].sort().map(amount).filter((x) => x !== null && x.def.unit === into.def.unit) as NonNullable<ReturnType<typeof amount>>[];
      const leaves = rolesLeft(entry, act.form).length === 1;
      if (!held.length && !leaves) return refuse(i, 'not_holding_kind', { kind });
      const room = into.def.max === undefined ? Infinity : Math.max(0, into.def.max - into.has);
      const above = (h: (typeof held)[number]) => Math.max(0, h.has - (h.def.min ?? 0));
      let moved = Math.min(asked === 'room' ? room : (asked as number), held.reduce((n, h) => n + above(h), 0));
      if (moved > room && !leaves) return refuse(i, 'no_room', { node: self, field, room, amount: moved });
      moved = Math.min(moved, room);
      let left = moved;
      for (const h of held) {
        const n = Math.min(left, above(h));
        if (n) out.push({ change: 'set', node: h.node, field, n: h.def.n, to: h.has - n, by: 0 - n });
        left -= n;
      }
      if (moved) out.push({ change: 'set', node: self, field, n: into.def.n, to: into.has + moved, by: moved });
    } else if (e.change === 'transfer') {
      const m = measure(kinds, work, self, args, e, state.now_us);
      if ('bad' in m) return refuse(i, 'bad_input', { what: m.bad, ...m.detail });
      if (m.room !== null && m.moved > m.room) return refuse(i, 'no_room', { node: m.into, field: m.intoField, room: m.room, amount: m.moved });
      const lands = m.has + m.moved * m.scale;
      // A timed target, or one in a finer unit, is written as two plain sets: the balance sums `by`s of one field in
      // one unit, and the one number worked out here keeps the total. A timed one keeps its rate from now (#7264).
      if (m.rate !== null || m.scale !== 1) {
        out.push({ change: 'set', node: m.from, field: m.field, n: m.fromDef.n, to: m.there - m.moved });
        out.push({ change: 'set', node: m.into, field: m.intoField, n: m.intoDef.n, to: m.rate === null ? lands : { value: lands, per_s: m.rate, set_us: state.now_us! } });
      } else {
        out.push({ change: 'set', node: m.from, field: m.field, n: m.fromDef.n, to: m.there - m.moved, by: 0 - m.moved });
        out.push({ change: 'set', node: m.into, field: m.intoField, n: m.intoDef.n, to: lands, by: m.moved });
      }
    } else if (e.change === 'link' || e.change === 'unlink') {
      const def = has(entry.links, e.link ?? '') ? entry.links![e.link!] : undefined;
      if (!def) return refuse(i, 'bad_input', { what: 'no_such_link', link: e.link ?? null });
      const ends = work[self].links?.[e.link!] ?? [];
      // `from: {next: <role>}` links the holder of that role who joined next after the actor, wrapping to the first
      // (a turn passed round a table): the role's ends on this thing are in joining order. A role of one gives the
      // actor again; an actor who does not hold the role has no next.
      const next = e.change === 'link' && has(e.from, 'next') ? (e.from as { next: unknown }).next : undefined;
      let end = actor;
      if (next !== undefined) {
        const role = typeof next === 'string' && has(entry.links, next) ? ((work[self].links?.[next] ?? []) as string[]) : null;
        if (!role) return refuse(i, 'bad_input', { what: 'no_such_link', link: (next ?? null) as unknown });
        const at = role.indexOf(actor);
        if (at < 0) return refuse(i, 'not_linked', { link: next });
        end = role[(at + 1) % role.length];
      }
      // A link of the actor's own it already holds is kept, never made twice, as the engine's `links::link` keeps it:
      // done where it is (`there`, #7193), or by an actor in no place it would rise from first (#7943: a member near
      // its thing who stood up and sits back down). One that holds a place and would rise from it to be put elsewhere
      // is refused `already_linked` before it moves, as the engine's start refuses it.
      const kept = e.change === 'link' && ends.includes(end) && next === undefined && (there || !placed);
      if (e.change === 'link' && ends.includes(end) && !kept) return refuse(i, 'already_linked', { link: e.link });
      if (e.change === 'link' && !kept && ends.length >= def.most) return refuse(i, 'link_full', { link: e.link, most: def.most });
      // `from: "all"` frees every end of the link on this thing, each its own unlink, all of them this thing's own links
      // (Engine v2 T6: a link's node is its owning end). An empty link frees nothing.
      // `to: {next: <role>}` on an unlink of the actor's passes the link it held on to that role's next holder after it,
      // wrapping, as the engine's `links::pass`: with no other holder (the actor the last) it is only taken down, the
      // round over. One it does not hold changes nothing, so a leave that passes its turn is always taken.
      const to = e.change === 'unlink' && has(e.to, 'next') ? (e.to as { next: unknown }).next : undefined;
      if (to !== undefined) {
        const role = typeof to === 'string' && has(entry.links, to) ? ((work[self].links?.[to] ?? []) as string[]) : null;
        if (!role) return refuse(i, 'bad_input', { what: 'no_such_link', link: (to ?? null) as unknown });
        if (ends.includes(actor)) {
          out.push({ change: 'unlink', node: self, link: e.link!, n: def.n, end: actor });
          const at = role.indexOf(actor);
          const after = at < 0 ? undefined : role[(at + 1) % role.length];
          if (after !== undefined && after !== actor && !ends.includes(after)) out.push({ change: 'link', node: self, link: e.link!, n: def.n, end: after });
        }
      } else if (e.change === 'unlink' && e.from === 'all') for (const end of [...ends].sort() as string[]) out.push({ change: 'unlink', node: self, link: e.link!, n: def.n, end });
      else {
        // An unlink of the actor's own end with none to take down changes nothing, as the engine's (a leave frees the
        // turn if the leaver holds it): its event carries no change. The form's own `who` link is the exception: the
        // world refuses anyone who does not hold it before the form starts, and the rules here do not ask who may.
        if (e.change === 'unlink' && !ends.includes(actor) && e.link === whoLink) return refuse(i, 'not_linked', { link: e.link });
        if ((e.change === 'link' && !kept) || (e.change === 'unlink' && ends.includes(actor))) out.push({ change: e.change, node: self, link: e.link!, n: def.n, end });
      }
    } else if (e.change === 'reparent' || e.change === 'create') {
      const to = place(e.into, e.change === 'reparent' ? subject(e.what) : null);
      if (typeof to === 'string') return refuse(i, to === 'no_free_hand' || to === 'slot_taken' ? to : 'bad_input', { what: to });
      if (e.change === 'create') {
        if (typeof e.kind !== 'string' || !has(kinds, e.kind)) return refuse(i, 'bad_input', { what: 'no_such_kind', kind: e.kind ?? null });
        // Fields of the made thing chosen at the bench (a candle's shape and colour): T6's create carries its fields.
        const fields: Record<string, unknown> = {};
        for (const x of Array.isArray(e.set) ? e.set : []) {
          const def = has(kinds[e.kind].state, x?.field) ? kinds[e.kind].state![x.field] : undefined;
          const v = arg(x?.to, args);
          const ok = def && (def.type === 'bool' ? typeof v === 'boolean' : def.type === 'enum' ? (def as { values?: unknown[] }).values?.includes(v) : def.type === 'int' && Number.isSafeInteger(v));
          if (!ok) return refuse(i, 'bad_input', { what: def ? 'not_a_value' : 'no_such_field', kind: e.kind, field: x?.field ?? null });
          fields[x.field] = stored(def, v);
        }
        const stock = stockOf(entry, act.form);
        if (stock && stock.kind === e.kind && e.into === 'actor_hand') {
          const def = entry.state?.[stock.count];
          const count = countOf(entry, work[self], stock.count);
          if (!def || !Number.isSafeInteger(count) || (count as number) < 1) return refuse(i, 'bad_input', { what: 'bad_stock', stock: stock.name });
          out.push({ change: 'create', node: `${receipt}.${made++}`, kind: e.kind, to, stock: stock.name, ...(stock.carries?.length ? { carries: [...stock.carries] } : {}), ...(Object.keys(fields).length ? { fields } : {}) });
          out.push({ change: 'set', node: self, field: stock.count, n: def.n, to: (count as number) - 1, by: -1 });
        } else out.push({ change: 'create', node: `${receipt}.${made++}`, kind: e.kind, to, ...(Object.keys(fields).length ? { fields } : {}) });
      } else {
        const node = subject(e.what);
        if (!node) return refuse(i, 'bad_input', { what: 'malformed_subject' });
        // the actor put where it already sits or lies (`inOwn`, above) is not moved
        if (!inOwn(e)) out.push({ change: 'reparent', node, to });
      }
    } else if (e.change === 'remove' && has(e.what, 'held')) {
      // #8219: what the actor holds of a kind, every one in its hands; holding none changes nothing and is never refused
      // (as an unlink of the actor's own link it does not hold), so a leave that lays a held thing down stays accepted.
      const kind = (e.what as { held?: unknown }).held;
      if (typeof kind !== 'string') return refuse(i, 'bad_input', { what: 'malformed_subject' });
      const plain = (k: unknown) => (typeof k === 'string' ? k.split('@')[0] : null);
      const hands = work[actor].hands ?? {};
      // #8854: a thing that still holds some of an amount this form moves out of what is held is kept: what did not fit
      // is never removed with it.
      const moved = (has(entry.forms, act.form) ? entry.forms![act.form].effects ?? [] : []).filter((x) => x && x.change === 'transfer' && has(x.from, 'held') && plain((x.from as { held?: unknown }).held) === plain(kind)).map((x) => x.field);
      const holds = (id: string) => moved.some((f) => {
        const k = work[id].kind, d = typeof f === 'string' && k && has(kinds, k) && has(kinds[k].state, f) ? kinds[k].state![f] : undefined;
        return d?.type === 'int' && ((has(work[id].fields, f as string) ? work[id].fields![f as string] : d.default) as number) > (d.min ?? 0);
      });
      for (const hand of sorted(hands)) {
        const id = hands[hand];
        if (typeof id === 'string' && has(work, id) && plain(work[id].kind) === plain(kind) && !holds(id)) out.push({ change: 'remove', node: id });
      }
    } else if (e.change === 'remove') {
      const node = subject(e.what);
      if (!node) return refuse(i, 'bad_input', { what: 'malformed_subject' });
      out.push({ change: 'remove', node });
    } else if (e.change === 'timer') {
      if (typeof e.form !== 'string' || !Number.isSafeInteger(e.after_us) || e.after_us! <= 0 || (has(e, 'keep_pending') && e.keep_pending !== true)) return refuse(i, 'bad_input', { what: 'malformed_timer' });
      const pending = (Array.isArray(work[self].timers) ? work[self].timers! : []).filter((t) => t && t.form === e.form).map((t) => t.id);
      // `keep_pending`: a timer of this form already pending is kept, and none is set; the event is still written.
      if (!(e.keep_pending && pending.length)) done.timers.push({ node: self, form: e.form, after_us: e.after_us!, event: done.events.length, ...(pending.length ? { replaces: pending } : {}) });
    } else return refuse(i, 'bad_input', { what: 'unknown_change', change: e.change ?? null });

    event = { event: e.event.includes(':') ? e.event : namespace + e.event, node: self, changes: [] };
    }
    const outside = outsideProfile({ out, event, timers: done.timers });
    if (outside) return refuse(i, 'bad_input', { what: 'outside_profile', ...outside });
    for (const c of out) {
      const failed = applyChange(work, c);
      if (failed) return refuse(i, 'bad_input', { what: failed });
      event.changes.push(done.changes.length);
      done.changes.push(c);
    }
    done.events.push(event);
  }
  return done;
}

/** A take from an empty stock or a closed container, refused by name before the rules are asked. */
function stockRefusal(kinds: Record<string, Entry>, act: Input['act'], state: Input['state']): Refused | null {
  const n = act && state?.nodes && has(state.nodes, act.this) ? state.nodes[act.this] : undefined;
  const entry = n?.kind && has(kinds, n.kind) ? kinds[n.kind] : undefined;
  const stock = entry && has(entry.forms, act.form) ? (stockOf(entry, act.form)) : undefined;
  if (!n || !entry || !stock) return null;
  const effect = (entry.forms![act.form].effects ?? []).findIndex((e) => e.change === 'create' && e.kind === stock.kind);
  const no = (reason: string): Refused => ({ verdict: 'no', reason, effect: Math.max(effect, 0), detail: { kind: entry.kind, stock: stock.name } });
  if (!opened(entry, n, state.actor)) return no('closed');
  const count = countOf(entry, n, stock.count);
  return Number.isSafeInteger(count) && (count as number) < 1 ? no('empty') : null;
}

/**
 * Apply a result of `effects` to plain state: every change or none, and once per receipt. A refusal changes
 * nothing; a receipt already applied changes nothing (`again: true`). Needs no kinds.
 */
export function apply(
  state: State,
  result: Done | Refused | Verdict | Unknown,
): { ok: true; state: State; again: boolean } | { ok: false; reason: string; change?: number; event?: number; at?: string } {
  if (result.verdict !== 'yes' || !('changes' in result)) return { ok: true, state, again: false };
  const applied = state.applied ?? [];
  if (applied.includes(result.receipt)) return { ok: true, state, again: true };
  const changes = Array.isArray(result.changes) ? result.changes : [];
  // Only values inside Engine v2's encoding profile are accepted, named by the profile's refusal.
  for (const [list, key] of [[changes, 'change'], [result.events ?? [], 'event']] as const) {
    for (let k = 0; k < list.length; k++) {
      const outside = outsideProfile(list[k]);
      if (outside) return { ok: false, reason: outside.refused, [key]: k, at: outside.at };
    }
  }
  for (const event of result.events ?? []) {
    let sum = 0n;
    for (const k of event.changes) {
      // A thing made from a stock is the other side of the count's `by`.
      if ((changes[k] as { change?: string; stock?: unknown } | undefined)?.change === 'create' && typeof (changes[k] as { stock?: unknown }).stock === 'string') sum += 1n;
      const by = (changes[k] as { by?: unknown } | undefined)?.by;
      if (by === undefined) continue;
      if (!Number.isSafeInteger(by)) return { ok: false, reason: 'not_whole_number', change: k };
      sum += BigInt(by as number);
    }
    if (sum !== 0n) return { ok: false, reason: 'amounts_do_not_balance', change: event.changes[0] };
  }
  const nodes: Record<string, Node> = structuredClone(state.nodes);
  for (let k = 0; k < changes.length; k++) {
    const failed = applyChange(nodes, changes[k]);
    if (failed) return { ok: false, reason: failed, change: k };
  }
  return { ok: true, state: { ...state, nodes, applied: [...applied, result.receipt] }, again: false };
}

/** Where a node is: in a slot, in a hand, or loose in another node; null if nowhere. */
export function parentOf(nodes: Record<string, Node>, id: string): Place | null {
  for (const holder of sorted(nodes)) {
    const n = nodes[holder];
    if (n.loose?.includes(id)) return { node: holder };
    for (const slot of sorted(n.slots)) if (n.slots![slot]?.includes(id)) return { node: holder, slot };
    for (const hand of sorted(n.hands)) if (n.hands![hand] === id) return { node: holder, hand };
  }
  return null;
}

/** The node the actor is loose in, through any seat or hand it is in: where a thing made "here" appears. */
function here(nodes: Record<string, Node>, actor: string): string | null {
  let at = parentOf(nodes, actor);
  for (let hops = 0; at && hops < Object.keys(nodes).length; hops++) {
    if (!has(at, 'slot') && !has(at, 'hand')) return at.node;
    at = parentOf(nodes, at.node);
  }
  return null;
}

function contents(n: Node): string[] {
  const out = [...(n.loose ?? [])];
  for (const slot of sorted(n.slots)) out.push(...((n.slots![slot] ?? []) as string[]));
  for (const hand of sorted(n.hands)) if (typeof n.hands![hand] === 'string') out.push(n.hands![hand] as string);
  return out;
}

function detach(nodes: Record<string, Node>, id: string): void {
  const at = parentOf(nodes, id);
  if (!at) return;
  const holder = nodes[at.node];
  if (has(at, 'slot')) {
    const slot = (at as { slot: string }).slot;
    holder.slots![slot] = holder.slots![slot].filter((x) => x !== id);
  } else if (has(at, 'hand')) holder.hands![(at as { hand: string }).hand] = null;
  else holder.loose = holder.loose!.filter((x) => x !== id);
}

function attach(nodes: Record<string, Node>, to: Place, id: string): string | null {
  const holder = to && has(nodes, to.node) ? nodes[to.node] : undefined;
  if (!holder) return 'no_such_node';
  // A node never goes inside itself.
  for (let at: Place | null = to, hops = 0; at && hops <= Object.keys(nodes).length; at = parentOf(nodes, at.node), hops++) {
    if (at.node === id) return 'inside_itself';
  }
  if (has(to, 'slot')) {
    const slot = (to as { slot: string }).slot;
    holder.slots = { ...holder.slots, [slot]: [...(holder.slots?.[slot] ?? []), id] };
  } else if (has(to, 'hand')) {
    const hand = (to as { hand: string }).hand;
    if (!has(holder.hands, hand)) return 'no_such_hand';
    if (holder.hands![hand] !== null && holder.hands![hand] !== undefined) return 'hand_taken';
    holder.hands![hand] = id;
  } else holder.loose = [...(holder.loose ?? []), id];
  return null;
}

/** Apply one generic change in place; returns why it cannot apply, or null. Callers work on a copy and drop it on failure. */
function applyChange(nodes: Record<string, Node>, c: Change): string | null {
  if (!c || typeof c.node !== 'string') return 'malformed_change';
  const node = has(nodes, c.node) ? nodes[c.node] : undefined;
  switch (c.change) {
    case 'set':
      if (!node) return 'no_such_node';
      if (c.by !== undefined && !(Number.isSafeInteger(c.to) && (c.to as number) >= 0)) return 'not_whole_number';
      node.fields = { ...node.fields, [c.field]: c.to };
      // A set without a value clears the field: it reads as its default again.
      if (!has(c, 'to')) delete node.fields[c.field];
      return null;
    case 'link':
    case 'unlink': {
      if (!node) return 'no_such_node';
      const ends = node.links?.[c.link] ?? [];
      if (c.change === 'link' && ends.includes(c.end)) return 'already_linked';
      if (c.change === 'unlink' && !ends.includes(c.end)) return 'not_linked';
      node.links = { ...node.links, [c.link]: c.change === 'link' ? [...ends, c.end] : ends.filter((x) => x !== c.end) };
      return null;
    }
    case 'reparent':
      if (!node) return 'no_such_node';
      if (!parentOf(nodes, c.node)) return 'not_contained';
      detach(nodes, c.node);
      return attach(nodes, c.to, c.node);
    case 'create':
      if (node) return 'node_exists';
      if (typeof c.kind !== 'string') return 'malformed_change';
      nodes[c.node] = { kind: c.kind, ...(c.fields ? { fields: { ...c.fields } } : {}) };
      return attach(nodes, c.to, c.node);
    case 'remove': {
      if (!node) return 'no_such_node';
      detach(nodes, c.node);
      // Removing a node removes what it holds (T2: a parent is lifetime).
      const gone = new Set([c.node]);
      for (const id of gone) if (nodes[id]) for (const child of contents(nodes[id])) gone.add(child);
      for (const id of gone) delete nodes[id];
      return null;
    }
    default:
      return 'unknown_change';
  }
}

/** A draw's table with its weights worked out now, or why it is malformed. A weight is a whole number or one whole-number field of the thing, and nothing else. */
function tableOf(e: { outcomes?: DrawRow[] }, self: Node, entry: Entry): { rows: (DrawRow & { weight: number })[]; total: number } | string {
  const rows = e.outcomes;
  if (!Array.isArray(rows) || rows.length === 0) return 'empty_table';
  const out: (DrawRow & { weight: number })[] = [];
  let total = 0;
  for (const o of rows) {
    if (!o || typeof o.name !== 'string' || typeof o.event !== 'string' || !Array.isArray(o.set)) return 'malformed_outcome';
    let w: unknown = o.weight;
    if (w !== null && typeof w === 'object') {
      const keys = Object.keys(w);
      const field = (w as { field?: unknown }).field;
      const def = typeof field === 'string' && has(entry.state, field) ? entry.state![field] : undefined;
      if (keys.length !== 1 || !def || def.type !== 'int') return 'malformed_weight';
      w = has(self.fields, field as string) ? self.fields![field as string] : def.default;
    }
    if (!Number.isSafeInteger(w) || (w as number) < 0) return 'malformed_weight';
    total += w as number;
    out.push({ ...o, weight: w as number });
  }
  return Number.isSafeInteger(total) && total > 0 ? { rows: out, total } : 'no_weight';
}
