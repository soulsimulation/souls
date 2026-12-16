// What a form needs, decided from plain data (Soul Actions SA-F2, #2843).
//
// One function, `decide`, answers whether a form of a kind (an entry in the SA-F1 format,
// docs/soul-actions/entry-format.md) can be done now: yes; no, with a named reason, what
// changed or is missing and one act that would fix it where the data offers one; or unknown,
// naming the field or link outside the asker's audience. Every verdict carries what it read.
//
// Rules this file keeps, so that the same answer comes out of the server, the agent's client,
// a browser and, later, Engine v2's shared library (R2, #2685):
// - No imports. Plain data in, plain data out.
// - Whole numbers only. Distances are compared as squares, in big integers.
// - Loops run over lists the entry declares (needs, slots, forms); the one list the asker
//   states (a body's hands) is capped at MAX_HANDS.
// - The cases in ../cases/ are the specification. Never edit a case to make this pass.
//
// What a form does once it may be done is effects.ts (SA-F2b, #2844); the amount a transfer
// moves is measured here, so the `room` need and the effect agree on one number.

export const NEEDS = Object.freeze(['state', 'slot_free', 'within_reach', 'hand', 'held_by_actor', 'not_in_hand', 'linked', 'unlinked', 'most_per', 'room', 'enough', 'sum', 'any', 'moves']);
export const REASONS = Object.freeze([
  'field_differs',
  'slot_taken',
  'out_of_reach',
  'no_free_hand',
  'hand_not_empty',
  'not_holding_kind',
  'not_held',
  'in_hand',
  'not_linked',
  'already_linked',
  'no_room',
  'not_enough',
  'link_full',
  'moves_by',
  'motion_unsaid',
  'needs_souls',
  'none_selected',
  'bad_input',
]);
export const MAX_HANDS = 8;
/** The most children of one parent a `most_per` need reads (a board's places; the format bounds `children` well below). */
export const MAX_SIBLINGS = 1000;
/** How a thing moves (entry section 18, `motion.how`), one list with tools/entry/format.mjs and Engine v2 E5 (#2778):
 *  carried in one or two hands, pushed by one Soul or by two, or fixed. A body acts alone, so two Souls' push is refused. */
export const CARRIED: Readonly<Record<string, number>> = Object.freeze({ one_hand: 1, two_hands: 2 });
export const PUSHED: Readonly<Record<string, number>> = Object.freeze({ pushed_by_one: 1, wheeled: 1, two_souls: 2 });

export type Ref = string | { arg: string };
export type SlotRef = string | { node: string; slot: string };
export type Need = {
  need: string;
  /** A field of this kind, or a `field` argument: one of the form's own closed list of fields. */
  field?: Ref;
  is?: unknown;
  not?: unknown;
  at_least?: number;
  at_most?: number;
  slot?: Ref;
  point?: Ref;
  link?: string;
  /** A `linked` / `unlinked` need with `end: "actor"`: whether the actor is one of the link's ends on this thing. */
  end?: string;
  /** The thing a need reads, given as a form argument; omitted means this thing. `within_reach`: the thing whose point
   *  it is. `state`: the field is read through that thing's kind. */
  of?: Ref;
  /** A `sum` need: int fields of this kind added up; with `after_moves`, as this form's transfers leave them. An `any`
   *  need: at least one of these fields is `not` the value. */
  fields?: string[];
  after_moves?: boolean;
  free?: boolean;
  /** A `hand` need: every hand holds nothing. */
  empty?: boolean;
  holds?: string;
  /** The words of this need's refusal: a key of the entry's text table, returned on a `no` (SA-F6b). */
  says?: string;
  /** `held_by_actor` and `moves`: the thing argument the need is about (default, for held: this thing). */
  thing?: Ref;
  /** `moves`: how the form moves the thing, `carry` or `push`. */
  by?: string;
};
/** An argument's type. A `field` or `value` argument is a choice from the form's own closed list, `of`. */
export type Takes = Record<string, { type: string; of?: string[]; select?: Select }>;
/** A selector (E2's closed list): the candidate set, an anchor, an order and a rank; `has` keeps only things with that field (#8585). */
export type Select = { of?: string; kind?: string | string[]; has?: string; in?: string; anchor?: string; order?: string; rank?: number | string };
export type Form = {
  who?: unknown;
  starts?: string;
  takes?: Takes;
  needs?: Need[];
  steps?: { step: string; move?: string; at?: Ref; toward?: Ref; point?: Ref; slot?: Ref }[];
  effects?: Effect[];
};
/** An effect as an entry writes it. `transfer` moves an amount of one field from one node to another (SA-F2b). */
export type Effect = {
  change: string;
  event?: string;
  /** A `set` may name a `field` argument: one of the form's own closed list of fields. */
  field?: Ref;
  to?: unknown;
  link?: string;
  what?: string | { arg: string } | { held: string };
  into?: unknown;
  kind?: string;
  from?: unknown;
  amount?: unknown;
  /** A transfer between two fields of one thing: the field it lands in (`field` is the one it leaves). */
  into_field?: string;
  form?: string;
  after_us?: number;
  /** A `timer`: keep a timer of this form already pending on the node instead of replacing it. */
  keep_pending?: boolean;
  /** A `draw`: the table the world draws one outcome from (SA-F13). */
  outcomes?: DrawRow[];
  /** A set on a timed value: its new rate per second, settled at the act's time. */
  rate?: number;
  /** A set on an int field may add `by` (signed) to its value instead of naming `to`: a count, or an amount used up. */
  by?: number;
  /** A `create`'s fields of the made thing, each a value or a value argument (a candle's shape and colour). */
  set?: { field: string; to: unknown }[];
};
/** One row of a draw table. `weight` is a whole number or `{field}`, one whole-number field of the thing (a practice count): nothing else. */
export type DrawRow = { name: string; weight: number | { field: string }; event: string; set: { field: string; to: unknown }[] };
export type Entry = {
  kind: string;
  state?: Record<string, { n: number; default: unknown; audience: Audience; type?: string; unit?: string; min?: number; max?: number }>;
  /** `most_per` with `per: "parent"`: how many things of this kind under one parent one end may be linked to. */
  links?: Record<string, { n: number; from?: string; most: number; most_per?: number; per?: string; audience: Audience }>;
  /** #8300: `part`, the moving part (`geometry.parts`) the point rides on. */
  points?: Record<string, { at_mm: number[]; part?: string }>;
  /** #8300: each moving part turns about the vertical through `pivot_mm` by the millidegrees its field's value names. */
  geometry?: { parts?: Record<string, { field: string; axis?: string; pivot_mm: number[]; edge_mm?: number[]; turn_mdeg: Record<string, number> }> };
  slots?: Record<string, { admits: string; most: number; at_mm?: number[]; stand?: string; posture?: string }>;
  forms?: Record<string, Form>;
  /** A closed kind: the fields it names take the container's audience and declare none of their own (SA-F8, #2849). */
  closed?: { audience: Audience; fields?: string[] };
  motion?: { how?: string };
  /** A vehicle (SA-F14): `drive` names the body slot whose rider steers it. */
  vehicle?: { drive?: string; steer?: string };
  /** A ride (N14): `start` names the form that sets it going; its trip's end sets back what that form set. */
  ride?: { start?: string };
};
export type Node = {
  kind?: string;
  fields?: Record<string, unknown>;
  links?: Record<string, unknown[]>;
  slots?: Record<string, unknown[]>;
  hands?: Record<string, string | null>;
  effector_mm?: number[];
  /** Its child nodes (the entry's section 11): a guestbook's lines, a poll board's options. */
  children?: string[];
  /** Its origin in the frame of the place it is loose in, whole mm, supplied by the engine (an activity's places, SA-G1a). */
  at_mm?: number[];
  /** Things resting loose in this node (on its ground or a surface), not in a slot or a hand. */
  loose?: string[];
  /** Pending timers this node owns (Engine v2 T6 rule 15): each named by the form it starts. */
  timers?: { id: string; form: string; due_us?: number }[];
  /** When its trip under way next ends, world µs, supplied by the engine for a ride under way (N14, #8184). */
  trip_ends_us?: number;
};
/** A field's audience: a rule object of the entry format (SA-F8), or a bare string left in old data. */
export type Audience = string | { rule: 'everyone' | 'owner' | 'creator' } | { rule: 'linked'; link: string };

/** Whether an asker whose `sees` is `sees` belongs to `audience`: the one resolver every audience read uses. */
export function seesAudience(sees: unknown, audience: Audience): boolean {
  if (sees === 'all') return true;
  const list = Array.isArray(sees) ? sees : [];
  if (typeof audience !== 'object' || audience === null) return typeof audience === 'string' && list.includes(audience); // a bare string keeps its old meaning; none declared is seen by no list
  if (audience.rule === 'everyone') return true;
  if (audience.rule === 'linked') return list.includes(`linked:${audience.link}`);
  return list.includes(audience.rule);
}
export type Input = {
  kinds: Record<string, Entry>;
  act: { this: string; form: string; args?: Record<string, unknown> };
  /** `now_us`: world time in whole microseconds, needed only to read a `timed` field. */
  state: { actor: string; nodes: Record<string, Node>; moves?: Record<string, { reach_mm: number }>; now_us?: number };
  asker: { sees: string[] | 'all' };
};
export type Read = [string, unknown];
/** A fix's `takes`: the arguments its form needs that the fix cannot give (a television's `show` needs `words`). */
export type Fix = { form: string; args?: Record<string, unknown>; takes?: string[] } | { step: string; [key: string]: unknown };
export type Verdict =
  | { verdict: 'yes'; read: Read[] }
  | { verdict: 'no'; reason: string; need: number; detail: Record<string, unknown>; fix: Fix | null; read: Read[]; says?: string }
  | { verdict: 'unknown'; need: number; node: string; field?: string; link?: string; read: Read[] };

type Outcome = { ok: true } | { ok: false; no: Verdict } | { ok: 'unknown'; unknown: Verdict };

/** #8300: a field value's words, as a part's `turn_mdeg` names them: a bool or a whole number as written, an enum's value
 *  without its namespace. */
const words = (v: unknown): string | undefined => typeof v === 'boolean' || (typeof v === 'number' && Number.isSafeInteger(v)) ? String(v) : typeof v === 'string' ? v.slice(v.lastIndexOf(':') + 1) : undefined;

/** #8300: where point `p` of `entry` is, mm in the thing's frame: on a moving part, where the part's turn for the
 *  thing's field (`fields`, else its default) has carried it about the part's pivot (the vertical; a turn's sign as
 *  three.js turns `rotation.y`), rounded to the mm half away from zero as `replica::kinds::parts::posed` rounds it. */
function posedPoint(entry: Entry, p: { at_mm: number[]; part?: string }, fields: Record<string, unknown> | undefined): number[] {
  const part = p.part !== undefined ? entry.geometry?.parts?.[p.part] : undefined;
  if (!part || !Array.isArray(p.at_mm) || p.at_mm.length !== 3) return p.at_mm;
  const now = fields && has(fields, part.field) ? fields[part.field] : entry.state?.[part.field]?.default;
  const w = words(now), mdeg = w !== undefined && has(part.turn_mdeg, w) ? part.turn_mdeg[w] : 0;
  if (!mdeg) return p.at_mm;
  const t = mdeg / 1000 * Math.PI / 180, c = Math.cos(t), s = Math.sin(t), [px, , pz] = part.pivot_mm;
  const dx = p.at_mm[0] - px, dz = p.at_mm[2] - pz;
  const round = (v: number) => Math.sign(v) * Math.round(Math.abs(v));
  return [round(px + dx * c + dz * s), p.at_mm[1], round(pz - dx * s + dz * c)];
}

const has = (o: unknown, k: string): boolean => o !== null && typeof o === 'object' && Object.prototype.hasOwnProperty.call(o, k);
const sorted = (o: object | undefined): string[] => (o ? Object.keys(o).sort() : []);
const whole = (v: unknown): v is number => Number.isSafeInteger(v);
/** A whole number as a safe integer or a big integer (a timed value beyond 2^53, SA-F5a). */
const int = (v: unknown): v is number | bigint => whole(v) || typeof v === 'bigint';
/** A flag is stored as 0 or 1 (Engine v2's encoding has no booleans); an entry may still write true or false. */
const flag = (def: { type?: string }, v: unknown): unknown => (def.type === 'bool' && typeof v === 'boolean' ? Number(v) : v);

/** Who may see a state field: the container's audience when the kind is closed and names it, else the field's own. */
const audienceOf = (entry: Entry | undefined, field: string, def = entry?.state?.[field]): Audience =>
  entry?.closed?.fields?.includes(field) ? entry.closed.audience : (def?.audience as Audience);

/** Up to how many of a thing's own changes [`changesOf`] follows. */
const CHANGES_MOST = 32;

/** What ends what [`changesOf`] can follow: a need, a step or an effect the thing's own fields do not settle. */
const UNSURE = 'unsure';

/**
 * When the world itself next changes `field` of node `self` (#8184), from the entry's data alone: its pending timers of
 * forms the world starts (`who: world`, `starts: timer`), the timers those set in turn, and the end of a ride's trip
 * under way (`trip_ends_us`), which sets each flag or whole number the ride's `start` form sets back to its default
 * (sim `courses::rides::trip_ends`). Every field of the thing is carried along, and each form's needs are read at its due
 * time (a `timed` field by its formula): one that fails then changes nothing and its timer is spent, as in the world.
 * A need on anything else (a link, another thing, a field not everyone sees), a step, or an effect other than a set or a
 * timer is not known, and nothing is said past it. Says what changes it (`form`, or `trip_end`), what it sets the field
 * `to` and in how many whole seconds from `now_us` (`in_s`, rounded up), and `met_in_s` when `meets` first holds along
 * the way. When it never does but would if every other field were as its forms want, `stops`: the first form whose turn
 * it was (its needs on this field held) that another field refuses, with that field, what it will be then and what was
 * wanted. Null when there is none of these.
 */
function changesOf(entry: Entry, self: Node, field: string, value: unknown, meets: (v: unknown) => boolean, now_us: unknown): Record<string, unknown> | null {
  const def = entry.state?.[field];
  if (!int(now_us) || !def || def.type === 'timed') return null;
  const forms = entry.forms ?? {};
  type Due = { at: bigint; form: string | null };
  const pending: Due[] = [];
  for (const t of Array.isArray(self.timers) ? self.timers : []) if (t && typeof t.form === 'string' && int(t.due_us)) pending.push({ at: BigInt(t.due_us), form: t.form });
  const start = entry.ride?.start;
  const ends = (typeof start === 'string' && has(forms, start) ? forms[start].effects ?? [] : []).flatMap((e) => {
    const d = e.change === 'set' && typeof e.field === 'string' && has(entry.state, e.field) ? entry.state![e.field] : undefined;
    return d && (typeof d.default === 'boolean' || whole(d.default)) ? [{ field: e.field as string, to: d.default as unknown }] : [];
  });
  if (ends.length && int(self.trip_ends_us)) pending.push({ at: BigInt(self.trip_ends_us), form: null });
  const stored = (from: Map<string, unknown>, name: string): unknown => (from.has(name) ? from.get(name) : has(self.fields, name) ? self.fields![name] : entry.state![name].default);
  // Whether need `m` holds at `at`: not known for a need that is not a plain one on a field of this thing everyone sees.
  const holds = (held: Map<string, unknown>, m: Need, at: bigint): { ok: boolean; field: string; found: unknown } | typeof UNSURE => {
    if (m.need !== 'state' || has(m, 'of') || has(m, 'link') || typeof m.field !== 'string' || !has(entry.state, m.field)) return UNSURE;
    if (['is', 'not', 'at_least', 'at_most'].some((k) => m[k as 'is'] !== null && typeof m[k as 'is'] === 'object')) return UNSURE;
    const d = entry.state![m.field];
    if (!seesAudience([], audienceOf(entry, m.field, d))) return UNSURE;
    let v = stored(held, m.field);
    if (d.type === 'timed') {
      v = valueAt(d, v, at);
      if (typeof v === 'object') return UNSURE;
    }
    const ok = (!has(m, 'is') || flag(d, v) === flag(d, m.is)) && (!has(m, 'not') || flag(d, v) !== flag(d, m.not)) &&
      (!has(m, 'at_least') || (int(v) && int(m.at_least) && v >= m.at_least)) && (!has(m, 'at_most') || (int(v) && int(m.at_most) && v <= m.at_most));
    return { ok, field: m.field, found: v };
  };
  // What form `f` leaves the fields and the timers at `at`; null when an effect of it is not known.
  const after = (held: Map<string, unknown>, queue: Due[], f: Form, at: bigint): { fields: Map<string, unknown>; queue: Due[] } | null => {
    const fields = new Map(held);
    let next = [...queue];
    for (const e of f.effects ?? []) {
      if (e.change === 'timer' && typeof e.form === 'string' && whole(e.after_us)) {
        if (e.keep_pending && next.some((q) => q.form === e.form)) continue;
        next = next.filter((q) => q.form !== e.form);
        next.push({ at: at + BigInt(e.after_us), form: e.form });
        continue;
      }
      if (e.change !== 'set' || typeof e.field !== 'string' || !has(entry.state, e.field)) return null;
      const d = entry.state![e.field], v = stored(fields, e.field);
      if (d.type === 'timed') {
        const was = valueAt(d, v, at);
        if (typeof was === 'object' || !whole(e.rate) || (e.to !== undefined && !whole(e.to))) return null;
        fields.set(e.field, { value: e.to === undefined ? was : e.to, per_s: e.rate, set_us: at });
      } else if (has(e, 'by')) {
        const to = whole(v) && whole(e.by) ? v + e.by : null;
        if (to === null || to < (d.min ?? 0) || (whole(d.max) && to > d.max)) return null;
        fields.set(e.field, to);
      } else if (e.to === undefined || (typeof e.to === 'object')) return null;
      else fields.set(e.field, e.to);
    }
    return { fields, queue: next };
  };
  const inS = (at: bigint) => {
    const left = at - BigInt(now_us);
    return Number(left <= 0n ? 0n : (left + 999_999n) / 1_000_000n);
  };
  // Follows the changes; with `kept`, as if every need on another field held.
  const follow = (kept: boolean): { first?: Record<string, unknown>; met?: number; stops?: Record<string, unknown> } => {
    let held: Map<string, unknown> = new Map([[field, value]]);
    let queue = [...pending];
    let first: Record<string, unknown> | undefined, stops: Record<string, unknown> | undefined;
    for (let k = 0; k < CHANGES_MOST && queue.length; k++) {
      // As the world fires them: by due time, those due at once in the order the thing holds them.
      queue.sort((a, b) => (a.at < b.at ? -1 : a.at > b.at ? 1 : 0));
      const due = queue.shift()!;
      const was = stored(held, field);
      if (due.form === null) for (const e of ends) held.set(e.field, e.to);
      else {
        const f = has(forms, due.form) ? forms[due.form] : undefined;
        if (!f || f.who !== 'world' || f.starts !== 'timer') break;
        const needs = (f.needs ?? []).map((m) => ({ m, got: holds(held, m, due.at) }));
        const unsure = needs.some((n) => n.got === UNSURE);
        const failed = needs.flatMap(({ m, got }) => (got === UNSURE || got.ok || (kept && got.field !== field) ? [] : [{ m, got }]));
        if (failed.length) {
          const { m, got } = failed[0];
          if (!unsure && failed.every((n) => n.got.field !== field) && (f.effects ?? []).some((e) => e.change === 'set' && e.field === field)) {
            const wanted: Record<string, unknown> = {};
            for (const c of ['is', 'not', 'at_least', 'at_most'] as const) if (has(m, c)) wanted[c] = m[c];
            stops ??= { form: due.form, in_s: inS(due.at), field: got.field, found: got.found, wanted };
          }
          continue;
        }
        const left = unsure || f.steps?.length ? null : after(held, queue, f, due.at);
        if (!left) break;
        ({ fields: held, queue } = left);
      }
      const to = stored(held, field);
      if (flag(def, to) === flag(def, was)) continue;
      first ??= { ...(due.form === null ? { trip_end: true } : { form: due.form }), to, in_s: inS(due.at) };
      if (meets(to)) return { first, met: inS(due.at) };
    }
    return { first, stops };
  };
  const { first, met, stops } = follow(false);
  if (met !== undefined) return { ...first, met_in_s: met };
  const named = stops && follow(true).met !== undefined ? { stops } : {};
  return first || has(named, 'stops') ? { ...first, ...named } : null;
}

/** Decide whether `input.act` can be done now. Never throws on bad data: it answers `bad_input`. */
export function decide(input: Input): Verdict {
  const read: Read[] = [];
  const bad = (need: number, what: string, extra: Record<string, unknown> = {}): Verdict => ({
    verdict: 'no',
    reason: 'bad_input',
    need,
    detail: { what, ...extra },
    fix: null,
    read,
  });
  if (!input || typeof input !== 'object' || !input.act || !input.state || !input.kinds || !input.asker) return bad(-1, 'malformed');
  const { act, state, kinds, asker } = input;
  const nodes = state.nodes ?? {};
  const self = has(nodes, act.this) ? nodes[act.this] : undefined;
  if (!self) return bad(-1, 'no_such_node', { node: act.this });
  const entry = self.kind && has(kinds, self.kind) ? kinds[self.kind] : undefined;
  if (!entry) return bad(-1, 'no_such_kind', { kind: self.kind ?? null });
  const form = has(entry.forms, act.form) ? entry.forms![act.form] : undefined;
  if (!form) return bad(-1, 'no_such_form', { form: act.form });
  const actor = has(nodes, state.actor) ? nodes[state.actor] : undefined;
  if (!actor) return bad(-1, 'no_such_node', { node: state.actor });
  // A body's slot the caller left out, which the form selects from this thing's free slots, is chosen as the engine
  // chooses it (worldd `Acts`, #3802); none free is refused by name before any need is read.
  const chosen = chosenSlots(kinds, act, state, asker.sees);
  if ('none' in chosen && !chosen.thing) return { verdict: 'no', reason: 'slot_taken', need: -1, detail: { node: act.this, arg: chosen.none, free: 0 }, fix: null, read };
  // A closed container the asker may not see into: the unknown names the container and its `closed` section only,
  // never a slot, a thing in it or a count, so it tells nothing of what the container holds.
  if ('unknown' in chosen) return { verdict: 'unknown', need: -1, node: chosen.unknown, field: 'closed', read };
  // A thing its selector finds none of is told only once every need holds (worldd checks who may and reach first), so
  // a far act is never a way to learn what a hiding place holds.
  const noneSelected = 'none' in chosen ? chosen.none : null;
  const args = 'args' in chosen ? chosen.args : { ...(act.args ?? {}) };
  // A field or value argument is one of the form's own choices, so a form never writes a field it does not name; a
  // slot argument that lists its choices (`of`: a role's own places, #7036) is one of them too.
  const takes: Takes = form.takes && typeof form.takes === 'object' ? form.takes : {};
  for (const name of sorted(takes)) {
    const t = takes[name];
    if (!t || !(t.type === 'field' || t.type === 'value' || (t.type === 'slot' && t.of !== undefined)) || !has(args, name)) continue;
    if (!Array.isArray(t.of) || !t.of.includes(args[name] as string)) return bad(-1, 'not_a_choice', { arg: name, value: (args[name] ?? null) as unknown });
  }
  // The asker's `sees` lists the audiences it belongs to: `owner`, `creator`, and `linked:<link type>` for each link
  // it holds to the thing. `everyone` is seen by any asker; a bare string keeps its old meaning.
  const sees = (audience: Audience) => seesAudience(asker.sees, audience);

  // Whether the actor is an end of this thing's link `type`, itself or its one Soul; `null` when this thing's links are
  // not stated (a copy that holds none), so nothing is guessed from an empty copy (#8183).
  const isEnd = (type: unknown): boolean | null => {
    if (!self.links || typeof self.links !== 'object') return null;
    const ends = typeof type === 'string' ? self.links[type] : undefined;
    const souls = actor.links?.soul;
    const soul = Array.isArray(souls) && souls.length === 1 ? souls[0] : null;
    return Array.isArray(ends) && ends.some((e) => e === state.actor || (soul !== null && e === soul));
  };
  // A fix's own needs on this thing that the rules can check here hold now, or it would be refused in turn (#8183): a
  // state need on one of its fields, a link need on its ends. Its other needs (a hand, a reach, a slot, another thing's
  // field) are the fix's to meet.
  const fixReady = (f: Form): boolean => (f.needs ?? []).every((m) => {
    if (m.need === 'state' && !has(m, 'of') && !has(m, 'link')) {
      if (typeof m.field !== 'string' || !has(entry.state, m.field)) return true;
      const d = entry.state![m.field];
      if (!sees(audienceOf(entry, m.field, d))) return true;
      let v = has(self.fields, m.field) ? self.fields![m.field] : d.default;
      if (d.type === 'timed') {
        const t = valueAt(d, v, state.now_us);
        if (typeof t === 'object') return true;
        v = t;
      }
      return (!has(m, 'is') || isRef(m.is) || flag(d, v) === flag(d, m.is)) &&
        (!has(m, 'not') || isRef(m.not) || flag(d, v) !== flag(d, m.not)) &&
        (!has(m, 'at_least') || (int(v) && v >= (m.at_least as number))) &&
        (!has(m, 'at_most') || (int(v) && v <= (m.at_most as number)));
    }
    if ((m.need === 'linked' || m.need === 'unlinked') && typeof m.link === 'string') {
      const def = has(entry.links, m.link) ? entry.links![m.link] : undefined;
      if (!def || !sees(def.audience)) return true;
      const list = self.links?.[m.link];
      const ends = Array.isArray(list) ? list : [];
      return (m.end === 'actor' ? ends.includes(state.actor) : ends.length > 0) === (m.need === 'linked');
    }
    return true;
  });
  // The form the actor starts to do form `name` (#8183): the form itself when anyone or its holder may start it, or the
  // actor is an end of the link its `who` names; when the actor is not, a form of this thing that anyone may start
  // and that makes the actor an end of that link (join a side, then score), while the link has room. `null`: no way,
  // and none when this thing's links are not stated. Joining only to leave again is no way to anything.
  const startBy = (name: string, f: Form, anyone = false): string | null => {
    if (f.who === 'anyone' || f.who === 'holder') return name;
    if (anyone) return null;
    const type = f.who && typeof f.who === 'object' ? (f.who as { link?: unknown }).link : undefined;
    if (typeof type !== 'string' || isEnd(type) === null) return null;
    const may = whoMay({ kinds, act: { this: act.this, form: name }, state, asker });
    if (may.verdict === 'yes') return name;
    if (may.verdict !== 'no' || may.reason !== 'not_permitted') return null;
    const def = has(entry.links, type) ? entry.links![type] : undefined;
    const list = self.links?.[type];
    if ((f.effects ?? []).some((e) => e.change === 'unlink' && e.link === type)) return null;
    if (!def || !whole(def.most) || (Array.isArray(list) ? list.length : 0) >= def.most) return null;
    return sorted(entry.forms).find((g) => {
      const j = entry.forms![g];
      return g !== act.form && j.who === 'anyone' && j.starts === 'act' && fixReady(j) &&
        (j.effects ?? []).some((e) => e.change === 'link' && e.link === type && e.from === 'actor');
    }) ?? null;
  };
  // Whether a later effect of `f` links again the link its effect `k` unlinks (a turn passed on, a floor taken over), so
  // the unlink leaves nothing free (#8183); `from`: only a link from that end (the actor put back on it).
  const relinks = (f: Form, k: number, from?: string): boolean => (f.effects ?? []).some((e, j) =>
    j > k && e.change === 'link' && e.link === f.effects![k].link && (from === undefined || e.from === from));
  // Whether `f` takes the actor off the link this act's own `who` names: after it the act is refused to the actor for
  // good (step down from the panel, then take its floor).
  const role = form.who && typeof form.who === 'object' ? (form.who as { link?: unknown }).link : undefined;
  const losesRole = (f: Form): boolean => typeof role === 'string' && (f.effects ?? []).some((e, k) =>
    e.change === 'unlink' && e.link === role && (e.from === 'actor' || e.from === 'all') && !relinks(f, k, 'actor'));
  // Who holds this thing's links, as far as the asker can tell (#8294): the types the entry says a Soul or body holds
  // (`from`; never a thing's, a place's or a kind's), and each one's ends, or `null` when the copy does not state that
  // type or the asker may not see it. The world states every type, an empty one as an empty list.
  const soulLinks = sorted(entry.links).filter((type) => entry.links![type].from === 'soul' || entry.links![type].from === 'body');
  const endsOf = (type: string): unknown[] | null => {
    const list = self.links && typeof self.links === 'object' && has(self.links, type) ? self.links[type] : undefined;
    return Array.isArray(list) && sees(entry.links![type].audience) ? list : null;
  };
  const other = (end: unknown): boolean => {
    const souls = actor.links?.soul;
    return end !== state.actor && !(Array.isArray(souls) && souls.length === 1 && end === souls[0]);
  };
  // Whether another Soul is on this thing; and whether none is, for certain (every type stated, and seen).
  const company = (): boolean => soulLinks.some((type) => endsOf(type)?.some(other) === true);
  const alone = (): boolean => soulLinks.every((type) => endsOf(type)?.some(other) === false);
  // Whether `f` would put another Soul off this thing: an unlink not the actor's own that leaves another with no link on
  // it, or of a type whose ends are not known. Ending two Souls' game or clearing everyone's interest is never
  // suggested; taking a mark from a Soul that keeps its place may be (the turn, as a round ends). The act itself stays
  // allowed.
  const takesFromOthers = (f: Form): boolean => {
    const ended = soulLinks.filter((type) => (f.effects ?? []).some((e) => e.change === 'unlink' && e.from !== 'actor' && e.link === type));
    const keeps = (end: unknown) => soulLinks.some((type) => !ended.includes(type) && endsOf(type)?.includes(end) === true);
    return ended.some((type) => endsOf(type)?.some((end) => other(end) && !keeps(end)) ?? true);
  };
  // Whether `f` would undo need `m` of this act (#8294): one on this thing's own fields or links that holds now and
  // would not after `f`'s effects, taken in order (leave the seat `begin` needs taken). Only what the entry states is
  // counted: a field set to a plain value, a link made or ended; never a `by`, a transfer or a timed field.
  const undoesNeed = (f: Form, m: Need): boolean => {
    const effects = f.effects ?? [];
    if (m.need === 'state' && !has(m, 'of') && !has(m, 'link')) {
      const field = resolve(m.field, args) ?? '';
      const d = has(entry.state, field) ? entry.state![field] : undefined;
      if (!d || d.type === 'timed' || !sees(audienceOf(entry, field, d))) return false;
      if ([m.is, m.not].some((v) => isRef(v) && !has(args, v.arg))) return false;
      const last = effects.filter((e) => e.change === 'set' && e.field === field).pop();
      if (!last || has(last, 'by') || !has(last, 'to') || (last.to !== null && typeof last.to === 'object')) return false;
      const holds = (v: unknown): boolean =>
        (!has(m, 'is') || flag(d, v) === flag(d, valueOf(m.is, args))) &&
        (!has(m, 'not') || flag(d, v) !== flag(d, valueOf(m.not, args))) &&
        (!has(m, 'at_least') || (int(v) && v >= (m.at_least as number))) &&
        (!has(m, 'at_most') || (int(v) && v <= (m.at_most as number)));
      return holds(has(self.fields, field) ? self.fields![field] : d.default) && !holds(last.to);
    }
    if ((m.need === 'linked' || m.need === 'unlinked') && typeof m.link === 'string') {
      const def = has(entry.links, m.link) ? entry.links![m.link] : undefined;
      if (!def || !sees(def.audience)) return false;
      const list = self.links?.[m.link];
      const ends = Array.isArray(list) ? list : [];
      const mine = m.end === 'actor';
      const now = mine ? Number(ends.includes(state.actor)) : ends.length;
      let left = now;
      for (const e of effects) {
        if (e.link !== m.link || (e.change !== 'link' && e.change !== 'unlink')) continue;
        if (mine && e.from !== 'actor' && e.from !== 'all') continue;
        if (e.change === 'link') left = mine ? 1 : left + 1;
        else if (mine || e.from !== 'actor') left = 0;
        else if (isEnd(m.link) === true && !has(e, 'to')) left = Math.max(0, left - 1);
      }
      const want = m.need === 'linked';
      return now > 0 === want && left > 0 !== want;
    }
    return false;
  };
  // Whether this act needs somebody on this thing, and everyone it needs is there (both players of a game).
  const together = (): boolean => {
    const wanted = (form.needs ?? []).filter((m) => m.need === 'linked');
    return wanted.length > 0 && wanted.every((m) => {
      const list = typeof m.link === 'string' && has(entry.links, m.link) ? endsOf(m.link) : null;
      return list !== null && (m.end === 'actor' ? list.includes(state.actor) : list.length > 0);
    });
  };
  // Whether this act still needs a link that nobody holds (the other player's seat).
  const wantsMore = (): boolean => (form.needs ?? []).some((m) => m.need === 'linked' && typeof m.link === 'string' &&
    m.end !== 'actor' && !(Array.isArray(self.links?.[m.link]) && self.links![m.link].length > 0));
  // How `f` stands as a fix by what it would undo of this act's needs: `clean` (nothing); `last`, named when no other fix
  // is left (a field, which may be on the way: deal the cards, then take the pile; or the actor's own place, when no
  // other Soul is on the thing: clear a game whose other player has gone); `never` (a place on a thing another Soul is
  // on, or anything once this act is already done (`done`), unless the act still needs somebody who is not there). One
  // that does all this act would (`doesAll`: leave the treble, for stop) is `last`.
  const standing = (f: Form, done: boolean): 'clean' | 'last' | 'never' => {
    const undone = (form.needs ?? []).filter((m) => undoesNeed(f, m));
    if (!undone.length) return 'clean';
    if (doesAll(f)) return 'last';
    const links = undone.filter((m) => m.need !== 'state');
    if (!links.length) return done ? 'never' : 'last';
    return links.every((m) => m.need === 'linked') && alone() && (!done || wantsMore()) ? 'last' : 'never';
  };
  // Whether `f` does all that this act would do, whatever its events are called: after it this act is not needed.
  const doesAll = (f: Form): boolean => (form.effects ?? []).length > 0 && (form.effects ?? []).every((a) => (f.effects ?? []).some((b) =>
    [...new Set([...Object.keys(a), ...Object.keys(b)])].every((k) => k === 'event' ||
      JSON.stringify((a as Record<string, unknown>)[k]) === JSON.stringify((b as Record<string, unknown>)[k]))));
  // A fix taken only from data: a form of this kind that the actor may start as an act (`startBy`), whose own needs
  // here hold (`fixReady`) and that has an effect that meets the need. A holder's form refused for want of holding names
  // its own fix (take). A form that takes the actor off the link this act's `who` names is none, unless this act does so
  // too (stop the piano, then leave the duet). Nor is one that takes another Soul off the thing (`takesFromOthers`). A
  // form that undoes another need of this act comes after every other fix, or is none (`standing`). A form that needs no argument
  // (one the world does not choose by a `select`) comes first, then name order; a fix that needs arguments names them in
  // `takes` (#5980: switch_off, not show, which needs words).
  const formFix = (meets: (e: Effect, f: Form, k: number) => boolean, anyone = false): Fix | null => {
    let first: Fix | null = null;
    let instead: Fix | null = null;
    for (const name of sorted(entry.forms)) {
      const f = entry.forms![name];
      if (name === act.form || f.starts !== 'act' || !fixReady(f) || !(f.effects ?? []).some((e, k) => meets(e, f, k))) continue;
      if ((losesRole(f) && !losesRole(form)) || takesFromOthers(f)) continue;
      const stands = standing(f, anyone);
      if (stands === 'never') continue;
      const via = startBy(name, f, anyone);
      if (via === null) continue;
      const g = entry.forms![via];
      const takes = g.takes && typeof g.takes === 'object' && !Array.isArray(g.takes) ? g.takes : {};
      const needed = sorted(takes).filter((k) => !has(takes[k], 'select'));
      const fix: Fix = needed.length ? { form: via, takes: needed } : { form: via };
      if (stands === 'last') instead ??= fix;
      else if (!needed.length) return fix;
      else first ??= fix;
    }
    return first ?? instead;
  };
  // An unlink that takes the actor off link `type` leaves `count - 1` ends, so it meets a need for `left` or fewer
  // only when the actor is an end and the link moves to nobody else (`to`); an unlink from all leaves none; one that a
  // later effect links again leaves no fewer (#8183).
  const unlinkLeaves = (type: string, count: number, left: number) => (e: Effect, f: Form, k: number) =>
    e.change === 'unlink' && e.link === type && !relinks(f, k) && (e.from === 'all' || (e.from === 'actor' && !has(e, 'to') && isEnd(type) === true && count - 1 <= left) || (e.from !== 'actor' && e.from !== 'all'));

  const hands = (): Record<string, string | null> | string => {
    const h = actor.hands ?? {};
    if (typeof h !== 'object' || Object.keys(h).length > MAX_HANDS) return 'too_many_hands';
    for (const name of sorted(h)) read.push([`${state.actor}/hand/${name}`, h[name] ?? null]);
    return h;
  };

  const checks: Record<string, (n: Need, i: number) => Outcome> = {
    state(n, i) {
      if (has(n, 'link')) return placeState(n, i);
      if (has(n, 'of')) return argState(n, i);
      // A field argument names one of the form's fields; a value argument the value compared with (a choice each).
      for (const k of ['field', 'is', 'not'] as const) if (isRef(n[k]) && !has(args, (n[k] as { arg: string }).arg)) return { ok: false, no: bad(i, 'argument_missing', { arg: (n[k] as { arg: string }).arg }) };
      const field = resolve(n.field, args) ?? '';
      const target = { is: valueOf(n.is, args), not: valueOf(n.not, args) };
      const def = has(entry.state, field) ? entry.state![field] : undefined;
      if (!def) return { ok: false, no: bad(i, 'no_such_field', { field }) };
      if (!sees(audienceOf(entry, field))) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, field, read } };
      let value = has(self.fields, field) ? self.fields![field] : def.default;
      if (def.type === 'timed') {
        const now = valueAt(def, value, state.now_us);
        if (typeof now === 'object') return { ok: false, no: bad(i, now.bad, { field }) };
        value = now;
      }
      read.push([`${act.this}/field/${def.n}`, value]);
      const ranged = has(n, 'at_least') || has(n, 'at_most');
      if (ranged && !int(value)) return { ok: false, no: bad(i, 'not_whole_number', { field }) };
      const meetsWith = (v: unknown, t: { is: unknown; not: unknown }) =>
        (!has(n, 'is') || flag(def, v) === flag(def, t.is)) &&
        (!has(n, 'not') || flag(def, v) !== flag(def, t.not)) &&
        (!has(n, 'at_least') || (int(v) && v >= (n.at_least as number))) &&
        (!has(n, 'at_most') || (int(v) && v <= (n.at_most as number)));
      const meets = (v: unknown) => meetsWith(v, target);
      if (meets(value)) return { ok: true };
      const wanted: Record<string, unknown> = {};
      for (const k of ['is', 'not', 'at_least', 'at_most']) if (has(n, k)) wanted[k] = k === 'is' || k === 'not' ? target[k] : (n as Record<string, unknown>)[k];
      // The closest fix is this same act with another choice of the value it compares with (brush the other way); a
      // field argument's other choices are other acts, not fixes (another shoot is not this one).
      for (const k of ['is', 'not'] as const) {
        const ref = n[k];
        if (!isRef(ref)) continue;
        const choices = takes[ref.arg]?.type === 'value' ? takes[ref.arg].of ?? [] : [];
        for (const c of choices) {
          if (c === args[ref.arg] || !meetsWith(value, { ...target, [k]: c })) continue;
          return { ok: false, no: { verdict: 'no', reason: 'field_differs', need: i, detail: { field, found: value, wanted }, fix: { form: act.form, args: { ...args, [ref.arg]: c } }, read } };
        }
      }
      // a transfer in fills toward the field's max and one out empties toward its min: it meets the need if that end does;
      // a set with `by` meets it if the value it adds up to does, within the field's bounds (a crank that adds charge)
      // A set with `by` meets the need once, within the field's bounds (a crank that adds charge); failing any such fix,
      // by repeats toward the bound it falls short of (score to 13, #8183).
      const after = (by: unknown, repeat: boolean): number | null => {
        if (!whole(by) || !whole(value)) return null;
        const goal = by > 0 ? (has(n, 'at_least') ? n.at_least : target.is) : has(n, 'at_most') ? n.at_most : target.is;
        if (!repeat || by === 0 || !whole(goal) || (by > 0 ? goal <= value + by : goal >= value + by)) return value + by;
        return value + Math.ceil((goal - value) / by) * by;
      };
      const setMeets = (repeat: boolean) => (e: Effect) => (e.change === 'set' && e.field === field && !has(e, 'by') && (e.to === null || typeof e.to !== 'object') && meets(e.to)) ||
        (e.change === 'set' && e.field === field && after(e.by, repeat) !== null && after(e.by, repeat)! >= (def.min ?? 0) && (!whole(def.max) || after(e.by, repeat)! <= def.max) && meets(after(e.by, repeat))) ||
        (e.change === 'transfer' && ((e.into === 'this' && (e.into_field ?? e.field) === field && whole(def.max) && meets(def.max)) || (e.from === 'this' && e.field === field && meets(def.min ?? 0))));
      // An act that takes no argument and whose every effect already holds (unlock an unlocked door, mend a whole tent)
      // needs no act (#8183): its fix is only the inverse act anyone may do (switch off a lamp that is on, the old
      // convention), never one a link's end does (lock the owner's own door), and with none the refusal says `already`.
      // One that takes arguments does something particular (a move from a square), never already done. Nor is a form the
      // world starts, nor one whose need another role's act brings back (the other side's move gives the turn): its
      // effects hold only until then, so the actor waits, it is not done. Only such an act that could run now counts (its
      // own needs here hold): a fetch at one's own end of a disc already there is done, whatever the other ends could do
      // from another state.
      const scalar = (v: unknown) => v === null || typeof v !== 'object';
      const effects = form.effects ?? [];
      const othersTurn = typeof role === 'string' && sorted(entry.forms).some((name) => {
        const g = entry.forms![name];
        const by = g.who && typeof g.who === 'object' ? (g.who as { link?: unknown }).link : undefined;
        return name !== act.form && g.starts === 'act' && typeof by === 'string' && by !== role && fixReady(g) && (g.effects ?? []).some(setMeets(true));
      });
      const already = form.starts === 'act' && !othersTurn && !sorted(form.takes).length && effects.some((e) => e.change === 'set' && e.field === field) && effects.every((e) => {
        if (e.change === 'link' && e.from === 'actor') return isEnd(e.link) === true;
        if (e.change === 'unlink' && e.from === 'actor') return isEnd(e.link) === false;
        if (e.change !== 'set' || typeof e.field !== 'string' || has(e, 'by') || !scalar(e.to) || !has(entry.state, e.field)) return false;
        const d = entry.state![e.field];
        if (d.type === 'timed') return false;
        const now = has(self.fields, e.field) ? self.fields![e.field] : d.default;
        return flag(d, now) === flag(d, e.to);
      });
      // What this act sets the field to, it already is, everyone the act needs is there and another Soul is on the thing:
      // they are in the middle of it (a game begun by the other player), so no act is named that ends it (resign, leave);
      // it is already so (#8294). Only an act that does nothing but set fields: one that would still take somebody off
      // is not done.
      const underWay = !already && form.starts === 'act' && !sorted(form.takes).length && def.type !== 'timed' && company() && effects.every((e) => e.change === 'set') &&
        effects.some((e) => e.change === 'set' && e.field === field && !has(e, 'by') && has(e, 'to') && scalar(e.to) && flag(def, value) === flag(def, e.to)) &&
        together();
      const fix = underWay ? null : formFix(setMeets(false), already) ?? formFix(setMeets(true), already);
      // When the world itself next changes the field, and when that meets the need (#8184): waiting is a way out.
      const changes = changesOf(entry, self, field, value, meets, state.now_us);
      return { ok: false, no: { verdict: 'no', reason: 'field_differs', need: i, detail: { field, found: value, wanted, ...((already || (underWay && !othersTurn)) && fix === null ? { already: true } : {}), ...(changes ? { changes } : {}) }, fix, read } };
    },

    slot_free(n, i) {
      let ref: unknown = n.slot;
      let argName: string | null = null;
      if (ref && typeof ref === 'object' && has(ref, 'arg')) {
        argName = (ref as { arg: string }).arg;
        if (!has(args, argName)) return { ok: false, no: bad(i, 'argument_missing', { arg: argName }) };
        ref = args[argName];
      }
      const at = typeof ref === 'string' ? { node: act.this, slot: ref } : (ref as { node?: unknown; slot?: unknown } | null);
      if (!at || typeof at.node !== 'string' || typeof at.slot !== 'string') return { ok: false, no: bad(i, 'malformed_slot') };
      const holder = has(nodes, at.node) ? nodes[at.node] : undefined;
      const kind = holder?.kind && has(kinds, holder.kind) ? kinds[holder.kind] : undefined;
      const def = kind && has(kind.slots, at.slot) ? kind.slots![at.slot] : undefined;
      if (!holder || !def) return { ok: false, no: bad(i, 'no_such_slot', { node: at.node, slot: at.slot }) };
      const count = (name: string) => {
        const list = holder.slots?.[name];
        return Array.isArray(list) ? list.length : 0;
      };
      const taken = count(at.slot);
      read.push([`${at.node}/slot/${at.slot}`, taken]);
      if (taken < def.most) return { ok: true };
      // The place the actor itself sits or lies in is not taken from it by a form that takes one posture and keeps it,
      // the posture it holds the place in (a sleep asked by a Soul lying in the bed, #7193; not a sit asked lying,
      // #7272): it is where it is.
      const mine = holder.slots?.[at.slot];
      if (at.node === act.this && heldAsAsked(form, def, nodes[state.actor]) && Array.isArray(mine) && mine.includes(state.actor)) return { ok: true };
      let fix: Fix | null = null;
      if (argName) {
        // Another of the argument's own choices only, when it lists them (#7036).
        const of = typeof ref === 'string' ? takes[argName]?.of : undefined;
        for (const other of sorted(kind!.slots)) {
          const d = kind!.slots![other];
          if (other === at.slot || d.admits !== def.admits || count(other) >= d.most || (Array.isArray(of) && !of.includes(other))) continue;
          read.push([`${at.node}/slot/${other}`, count(other)]);
          fix = { form: act.form, args: { ...args, [argName]: typeof ref === 'string' ? other : { node: at.node, slot: other } } };
          break;
        }
      }
      return { ok: false, no: { verdict: 'no', reason: 'slot_taken', need: i, detail: { node: at.node, slot: at.slot }, fix, read } };
    },

    within_reach(n, i) {
      const name = resolve(n.point, args);
      if (name === null) return { ok: false, no: bad(i, 'argument_missing', { arg: (n.point as { arg: string })?.arg ?? null }) };
      // Reach to another thing, in this order (decided 17 Nov): (1) walk-first: a form that walks to the thing first
      // reaches it by that walk, so the need is met when the thing is in the actor's place (the engine walks); (2) else
      // the measured pose: `of` names the thing by a form argument, its point is in its own frame, placed by its
      // `at_mm` in the input; (3) else unknown.
      const thingRef = n.of !== undefined ? n.of : n.point;
      const thingId = n.of !== undefined ? (n.of && typeof n.of === 'object' ? resolve(n.of, args) : null) : name;
      const walks = (form.steps ?? []).some((s) => s.step === 'walk_to' && sameRef(s.point, thingRef));
      const isThing = thingId !== null && has(nodes, thingId) && (n.of !== undefined || (!has(entry.points, name) && !has(entry.slots, name)));
      if (walks && isThing) {
        const there = placeOf(nodes, thingId!), mine = placeOf(nodes, state.actor);
        read.push([`${thingId}/place`, there]);
        if (there !== null && there === mine) return { ok: true };
        return { ok: false, no: { verdict: 'no', reason: 'out_of_reach', need: i, detail: { thing: thingId }, fix: { step: 'walk_to', thing: thingId }, read } };
      }
      if (n.of === undefined && isThing) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: thingId!, field: 'at_mm', read } };
      let owner = entry;
      let ownerId: string | null = null;
      let origin: number[] | null = null;
      if (n.of !== undefined) {
        const argName = (n.of as { arg?: unknown } | null)?.arg;
        if (typeof argName !== 'string') return { ok: false, no: bad(i, 'malformed_need') };
        if (!has(args, argName)) return { ok: false, no: bad(i, 'argument_missing', { arg: argName }) };
        ownerId = typeof args[argName] === 'string' ? (args[argName] as string) : null;
        const other = ownerId !== null && has(nodes, ownerId) ? nodes[ownerId] : undefined;
        const otherKind = other?.kind && has(kinds, other.kind) ? kinds[other.kind] : undefined;
        if (!other || !otherKind) return { ok: false, no: bad(i, 'no_such_node', { node: ownerId }) };
        owner = otherKind;
        origin = Array.isArray(other.at_mm) && other.at_mm.length === 3 && other.at_mm.every(whole) ? other.at_mm : null;
      }
      // #8300: a point on a moving part is where the part has carried it, by the owner's fields as the input gives them
      // (a door's leaf, open): the posing the world measures by (`replica::kinds::parts::posed`).
      const ownerFields = (ownerId !== null ? nodes[ownerId] : has(nodes, act.this) ? nodes[act.this] : undefined)?.fields;
      const place = has(owner.points, name) ? posedPoint(owner, owner.points![name], ownerFields) : has(owner.slots, name) ? owner.slots![name].at_mm : undefined;
      if (!Array.isArray(place) || place.length !== 3 || !place.every(whole)) return { ok: false, no: bad(i, 'no_such_point', { point: name }) };
      if (ownerId !== null && !origin) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: ownerId, field: 'at_mm', read } };
      const same = (s: { at?: Ref; toward?: Ref }) => (ownerId === null ? resolve(s.at, args) === name : (s.toward as { arg?: string } | undefined)?.arg === (n.of as { arg: string }).arg);
      const step = (form.steps ?? []).find((s) => s.step === 'move' && same(s));
      if (!step || typeof step.move !== 'string') return { ok: false, no: bad(i, 'no_move_at_point', { point: name }) };
      const move = has(state.moves, step.move) ? state.moves![step.move] : undefined;
      if (!move || !whole(move.reach_mm) || move.reach_mm < 0) return { ok: false, no: bad(i, 'no_move_reach', { move: step.move }) };
      const from = actor.effector_mm;
      if (!Array.isArray(from) || from.length !== 3 || !from.every(whole)) return { ok: false, no: bad(i, 'no_effector') };
      read.push([`${state.actor}/effector_mm`, from]);
      read.push([`move/${step.move}/reach_mm`, move.reach_mm]);
      let distanceSq = 0n;
      if (ownerId !== null) read.push([`${ownerId}/at_mm`, origin]);
      for (let k = 0; k < 3; k++) {
        const d = BigInt(from[k]) - BigInt(place[k]) - BigInt(origin ? origin[k] : 0);
        distanceSq += d * d;
      }
      const reach = BigInt(move.reach_mm);
      if (distanceSq <= reach * reach) return { ok: true };
      return { ok: false, no: { verdict: 'no', reason: 'out_of_reach', need: i, detail: ownerId === null ? { point: name, move: step.move } : { point: name, of: ownerId, move: step.move }, fix: ownerId === null ? { step: 'walk_to', point: name } : { step: 'walk_to', point: has(owner.points, 'stand') ? 'stand' : name, thing: ownerId }, read } };
    },

    hand(n, i) {
      const h = hands();
      if (typeof h === 'string') return { ok: false, no: bad(i, h) };
      const names = sorted(h);
      if (n.free === true) {
        if (names.some((k) => h[k] === null || h[k] === undefined)) return { ok: true };
        return { ok: false, no: { verdict: 'no', reason: 'no_free_hand', need: i, detail: {}, fix: names.length ? { step: 'put' } : null, read } };
      }
      if (n.empty === true) {
        const holding = names.filter((k) => h[k] !== null && h[k] !== undefined).length;
        if (!holding) return { ok: true };
        return { ok: false, no: { verdict: 'no', reason: 'hand_not_empty', need: i, detail: { holding }, fix: { step: 'put' }, read } };
      }
      if (typeof n.holds === 'string') {
        const kind = n.holds;
        if (names.some((k) => typeof h[k] === 'string' && nodes[h[k] as string]?.kind === kind)) return { ok: true };
        return { ok: false, no: { verdict: 'no', reason: 'not_holding_kind', need: i, detail: { kind }, fix: names.length ? { step: 'take', kind } : null, read } };
      }
      return { ok: false, no: bad(i, 'malformed_need') };
    },

    held_by_actor(n, i) {
      const thing = n.thing === undefined ? act.this : resolve(n.thing, args);
      if (thing === null) return { ok: false, no: bad(i, 'argument_missing', { arg: (n.thing as { arg: string })?.arg ?? null }) };
      const h = hands();
      if (typeof h === 'string') return { ok: false, no: bad(i, h) };
      if (sorted(h).some((k) => h[k] === thing)) return { ok: true };
      return { ok: false, no: { verdict: 'no', reason: 'not_held', need: i, detail: n.thing === undefined ? {} : { thing }, fix: { step: 'take', thing }, read } };
    },

    // How the thing moves, from its kind's section 18: carried needs that many free hands, pushed needs one Soul.
    moves(n, i) {
      const thing = resolve(n.thing, args);
      if (thing === null) return { ok: false, no: bad(i, 'argument_missing', { arg: (n.thing as { arg: string })?.arg ?? null }) };
      const node = has(nodes, thing) ? nodes[thing] : undefined;
      const kind = node?.kind && has(kinds, node.kind) ? kinds[node.kind] : undefined;
      if (!kind) return { ok: false, no: bad(i, 'no_such_kind', { node: thing }) };
      if (n.by !== 'carry' && n.by !== 'push') return { ok: false, no: bad(i, 'malformed_need') };
      const how = kind.motion?.how;
      read.push([`${node!.kind}/motion`, how ?? null]);
      const no = (reason: string, detail: Record<string, unknown>): Outcome => ({ ok: false, no: { verdict: 'no', reason, need: i, detail: { thing, by: n.by, ...detail }, fix: null, read } });
      if (typeof how !== 'string' || !(has(CARRIED, how) || has(PUSHED, how) || how === 'fixed')) return no('motion_unsaid', {});
      const table = n.by === 'carry' ? CARRIED : PUSHED;
      if (!has(table, how)) return no('moves_by', { how });
      if (n.by === 'push') return PUSHED[how] > 1 ? no('needs_souls', { how, souls: PUSHED[how] }) : { ok: true };
      const h = hands();
      if (typeof h === 'string') return { ok: false, no: bad(i, h) };
      const free = sorted(h).filter((k) => h[k] === null || h[k] === undefined).length;
      if (free >= CARRIED[how]) return { ok: true };
      return { ok: false, no: { verdict: 'no', reason: 'no_free_hand', need: i, detail: { thing, how, hands: CARRIED[how] }, fix: { step: 'put' }, read } };
    },

    linked: (n, i) => link(n, i, true),
    unlinked: (n, i) => link(n, i, false),

    // This thing is in nobody's hand: a lantern is set down on a surface before its wick is worked. Read from every
    // node the state gives, so a thing in another Soul's hand is refused too; only the actor's own hold names a fix.
    not_in_hand(_n, i) {
      for (const holder of sorted(nodes)) {
        const h = nodes[holder].hands;
        if (!h || typeof h !== 'object') continue;
        const hand = sorted(h).find((k) => h[k] === act.this);
        if (hand === undefined) continue;
        read.push([`${holder}/hand/${hand}`, act.this]);
        return { ok: false, no: { verdict: 'no', reason: 'in_hand', need: i, detail: { node: holder, hand }, fix: holder === state.actor ? { step: 'put' } : null, read } };
      }
      return { ok: true };
    },

    // One end may be linked to at most `most_per` things of this kind under one parent (one signature per guestbook,
    // one vote per poll), counted on this thing and its siblings: its parent's children of the same kind. A thing under
    // no parent counts alone. A refusal lists the things that hold the actor (`on`); taking one back is an act there.
    most_per(n, i) {
      const type = n.link ?? '';
      const def = has(entry.links, type) ? entry.links![type] : undefined;
      if (!def) return { ok: false, no: bad(i, 'no_such_link', { link: type }) };
      if (!whole(def.most_per) || def.per !== 'parent') return { ok: false, no: bad(i, 'malformed_need') };
      if (!sees(def.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, link: type, read } };
      const parent = sorted(nodes).find((id) => Array.isArray(nodes[id].children) && nodes[id].children!.includes(act.this));
      const siblings = parent === undefined ? [act.this] : nodes[parent].children!.filter((id) => has(nodes, id) && nodes[id].kind === self.kind);
      if (siblings.length > MAX_SIBLINGS) return { ok: false, no: bad(i, 'too_many_children') };
      const on: string[] = [];
      for (const id of [...siblings].sort()) {
        const ends = nodes[id].links?.[type];
        read.push([`${id}/link/${def.n}`, Array.isArray(ends) ? ends.length : 0]);
        if (Array.isArray(ends) && ends.includes(state.actor)) on.push(id);
      }
      if (on.length < def.most_per) return { ok: true };
      // A relink to any end, not only the actor's, keeps the unlink from counting: the cautious choice, since where the
      // link goes is not known here.
      const fix = on.includes(act.this) ? formFix((e, f, k) => e.change === 'unlink' && e.link === type && !relinks(f, k) && (e.from !== 'actor' || (!has(e, 'to') && on.length - 1 < (def.most_per as number)))) : null;
      return { ok: false, no: { verdict: 'no', reason: 'already_linked', need: i, detail: { link: type, most_per: def.most_per, on }, fix, read } };
    },

    // Every amount the form moves has room where it lands (SA-F2b): a pour never overflows. `enough`: every amount the
    // form asks is there to give, so a pour of three units from a pitcher holding two is refused rather than made smaller.
    room: (_n, i) => moves(i, 'room'),
    enough: (_n, i) => moves(i, 'enough'),

    // The sum of int fields of this kind (a well whose portions are kept in two fields). With `after_moves`, each
    // field as this form's transfers would leave it, measured as the `room` need measures them: a capacity shared
    // by several fields is never overfilled.
    sum(n, i) {
      const fields = Array.isArray(n.fields) ? n.fields : [];
      if (fields.length < 2) return { ok: false, no: bad(i, 'malformed_need') };
      let total = 0;
      for (const field of fields) {
        const def = has(entry.state, field) ? entry.state![field] : undefined;
        if (!def || def.type !== 'int') return { ok: false, no: bad(i, 'no_such_field', { field }) };
        if (!sees(def.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, field, read } };
        const value = has(self.fields, field) ? self.fields![field] : def.default;
        if (!whole(value)) return { ok: false, no: bad(i, 'not_whole_number', { field }) };
        read.push([`${act.this}/field/${def.n}`, value]);
        total += value;
      }
      if (n.after_moves === true) {
        for (const e of (form.effects ?? []).filter((x) => x && x.change === 'transfer')) {
          const m = measure(kinds, nodes, act.this, args, e, state.now_us);
          if ('bad' in m) return { ok: false, no: bad(i, m.bad, m.detail) };
          if (m.from === act.this && fields.includes(m.field)) total -= m.moved;
          if (m.into === act.this && fields.includes(m.intoField)) total += m.moved * m.scale;
        }
      }
      const wanted: Record<string, unknown> = {};
      for (const k of ['at_least', 'at_most']) if (has(n, k)) wanted[k] = (n as Record<string, unknown>)[k];
      if (!Object.keys(wanted).length || !Object.values(wanted).every(whole)) return { ok: false, no: bad(i, 'malformed_need') };
      if ((!has(n, 'at_least') || total >= n.at_least!) && (!has(n, 'at_most') || total <= n.at_most!)) return { ok: true };
      const detail = { fields, found: total, wanted, ...(n.after_moves === true ? { after_moves: true } : {}) };
      return { ok: false, no: { verdict: 'no', reason: 'field_differs', need: i, detail, fix: null, read } };
    },

    // At least one of two or more fields of this kind is not a value (sand not yet smooth everywhere). A refusal lists
    // every field's value; its fix is a form that sets one of them to another value, where the data offers one.
    any(n, i) {
      const fields = Array.isArray(n.fields) ? n.fields : [];
      if (fields.length < 2 || !has(n, 'not')) return { ok: false, no: bad(i, 'malformed_need') };
      const found: unknown[] = [];
      let differs = false;
      for (const field of fields) {
        const def = has(entry.state, field) ? entry.state![field] : undefined;
        if (!def || def.type === 'timed') return { ok: false, no: bad(i, 'no_such_field', { field }) };
        if (!sees(def.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, field, read } };
        const value = has(self.fields, field) ? self.fields![field] : def.default;
        read.push([`${act.this}/field/${def.n}`, value]);
        found.push(value);
        if (flag(def, value) !== flag(def, n.not)) differs = true;
      }
      if (differs) return { ok: true };
      const fix = formFix((e) => e.change === 'set' && typeof e.field === 'string' && fields.includes(e.field) && !has(e, 'by') && e.to !== null && typeof e.to !== 'object' && flag(entry.state![e.field], e.to) !== flag(entry.state![e.field], n.not));
      return { ok: false, no: { verdict: 'no', reason: 'field_differs', need: i, detail: { fields, found, wanted: { not: n.not } }, fix, read } };
    },
  };

  // A field of the place this thing stands in, read through its link to the place (from "place", most 1), never from
  // the tree: a parent means lifetime and frame only (Engine v2 T2). The field is the place kind's, read by its number
  // and seen only by that field's audience. Nothing this kind does changes the place, so a refusal names no fix.
  function placeState(n: Need, i: number): Outcome {
    const type = n.link ?? '';
    const ldef = has(entry!.links, type) ? entry!.links![type] : undefined;
    if (!ldef) return { ok: false, no: bad(i, 'no_such_link', { link: type }) };
    if (!sees(ldef.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, link: type, read } };
    const ends = self!.links?.[type];
    const count = Array.isArray(ends) ? ends.length : 0;
    read.push([`${act.this}/link/${ldef.n}`, count]);
    if (!count) return { ok: false, no: { verdict: 'no', reason: 'not_linked', need: i, detail: { link: type, count }, fix: null, read } };
    return otherField(n, i, String(ends![0]));
  }

  // A field of the thing a `thing` argument names: the dose's mug, the toast's skewer. It is read through that thing's
  // own kind, by its number and only by its audience; a refusal names no fix (this kind's forms do not change it).
  function argState(n: Need, i: number): Outcome {
    const ref = n.of as { arg?: unknown } | undefined;
    if (!ref || typeof ref !== 'object' || typeof ref.arg !== 'string') return { ok: false, no: bad(i, 'malformed_need') };
    if (!has(args, ref.arg)) return { ok: false, no: bad(i, 'argument_missing', { arg: ref.arg }) };
    const id = args[ref.arg];
    if (typeof id !== 'string' || !has(nodes, id)) return { ok: false, no: bad(i, 'no_such_node', { node: typeof id === 'string' ? id : null }) };
    return otherField(n, i, id);
  }

  // The field `n.field` of another node, read through that node's kind and compared as a state need compares.
  function otherField(n: Need, i: number, id: string): Outcome {
    const other = has(nodes, id) ? nodes[id] : undefined;
    const kind = other?.kind && has(kinds, other.kind) ? kinds[other.kind] : undefined;
    const field = typeof n.field === 'string' ? n.field : '';
    const def = kind && has(kind.state, field) ? kind.state![field] : undefined;
    if (!def) return { ok: false, no: bad(i, 'no_such_field', { node: id, field }) };
    if (!sees(def.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: id, field, read } };
    let value = has(other!.fields, field) ? other!.fields![field] : def.default;
    if (def.type === 'timed') {
      const now = valueAt(def, value, state.now_us);
      if (typeof now === 'object') return { ok: false, no: bad(i, now.bad, { node: id, field }) };
      value = now;
    }
    read.push([`${id}/field/${def.n}`, value]);
    const wanted: Record<string, unknown> = {};
    for (const k of ['is', 'not', 'at_least', 'at_most']) if (has(n, k)) wanted[k] = (n as Record<string, unknown>)[k];
    const ranged = has(n, 'at_least') || has(n, 'at_most');
    if (ranged && !int(value)) return { ok: false, no: bad(i, 'not_whole_number', { node: id, field }) };
    if ((!has(n, 'is') || flag(def, value) === flag(def, n.is)) &&
      (!has(n, 'not') || flag(def, value) !== flag(def, n.not)) &&
      (!has(n, 'at_least') || (int(value) && value >= (n.at_least as number))) &&
      (!has(n, 'at_most') || (int(value) && value <= (n.at_most as number)))) return { ok: true };
    return { ok: false, no: { verdict: 'no', reason: 'field_differs', need: i, detail: { node: id, field, found: value, wanted }, fix: null, read } };
  }

  function moves(i: number, which: 'room' | 'enough'): Outcome {
    const transfers = (form!.effects ?? []).filter((e) => e && e.change === 'transfer');
    if (!transfers.length) return { ok: false, no: bad(i, 'no_transfer') };
    for (const e of transfers) {
      const m = measure(kinds, nodes, act.this, args, e, state.now_us);
      if ('bad' in m) return { ok: false, no: bad(i, m.bad, m.detail) };
      for (const [node, def] of [[m.from, m.fromDef], [m.into, m.intoDef]] as const) {
        if (!sees(audienceOf(kinds[nodes[node]?.kind ?? ''], m.field, def))) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node, field: m.field, read } };
      }
      read.push([`${m.from}/field/${m.fromDef.n}`, m.there]);
      read.push([`${m.into}/field/${m.intoDef.n}`, m.has]);
      if (which === 'room' && m.room !== null && m.moved > m.room) {
        const detail = { node: m.into, field: m.intoField, room: m.room, amount: m.moved };
        return { ok: false, no: { verdict: 'no', reason: 'no_room', need: i, detail, fix: null, read } };
      }
      if (which === 'enough' && m.moved < m.asked) {
        const detail = { node: m.from, field: m.field, has: m.moved, amount: m.asked };
        return { ok: false, no: { verdict: 'no', reason: 'not_enough', need: i, detail, fix: null, read } };
      }
    }
    return { ok: true };
  }

  function link(n: Need, i: number, wantLinked: boolean): Outcome {
    const type = n.link ?? '';
    const def = has(entry!.links, type) ? entry!.links![type] : undefined;
    if (!def) return { ok: false, no: bad(i, 'no_such_link', { link: type }) };
    if (!sees(def.audience)) return { ok: 'unknown', unknown: { verdict: 'unknown', need: i, node: act.this, link: type, read } };
    const list = self!.links?.[type];
    const count = Array.isArray(list) ? list.length : 0;
    read.push([`${act.this}/link/${def.n}`, count]);
    const change = wantLinked ? 'link' : 'unlink';
    if (n.end === 'actor') {
      // Whether the actor is one of the ends (only its author takes a note down; a Soul signs a line once).
      if ((Array.isArray(list) && list.includes(state.actor)) === wantLinked) return { ok: true };
      // Not on it: linking is a fix only while the link has room; another's place is not this actor's to free.
      const fix = !wantLinked || count < def.most ? formFix((e) => e.change === change && e.link === type) : null;
      return { ok: false, no: { verdict: 'no', reason: wantLinked ? 'not_linked' : 'already_linked', need: i, detail: { link: type, count }, fix, read } };
    }
    if (count > 0 === wantLinked) return { ok: true };
    const fix = formFix(wantLinked ? (e) => e.change === change && e.link === type : unlinkLeaves(type, count, 0));
    return { ok: false, no: { verdict: 'no', reason: wantLinked ? 'not_linked' : 'already_linked', need: i, detail: { link: type, count }, fix, read } };
  }

  let unknown: Verdict | null = null;
  const needs = Array.isArray(form.needs) ? form.needs : [];
  for (let i = 0; i < needs.length; i++) {
    const n = needs[i];
    const check = n && typeof n.need === 'string' && has(checks, n.need) ? checks[n.need] : undefined;
    if (!check) return bad(i, 'unknown_need', { need: n?.need ?? null });
    const out = check(n, i);
    // A need that reads the thing its selector found none of is refused by that, as the world refuses it before any need
    // (`thing.none-selected`, #7638), not as an argument missing.
    const missing = out.ok === false && out.no.verdict === 'no' && out.no.reason === 'bad_input' ? (out.no.detail as { what?: unknown; arg?: unknown } | undefined) : undefined;
    if (noneSelected !== null && missing?.what === 'argument_missing' && missing.arg === noneSelected) return { verdict: 'no', reason: 'none_selected', need: -1, detail: { node: act.this, arg: noneSelected }, fix: null, read };
    // A need that names its words returns them with its refusal, by key; bad input is the data's fault, not the need's.
    if (out.ok === false) return typeof n.says === 'string' && out.no.verdict === 'no' && out.no.reason !== 'bad_input' ? { ...out.no, says: n.says } : out.no;
    if (out.ok === 'unknown' && !unknown) unknown = out.unknown;
  }
  if (noneSelected !== null && !unknown) return { verdict: 'no', reason: 'none_selected', need: -1, detail: { node: act.this, arg: noneSelected }, fix: null, read };
  return unknown ?? { verdict: 'yes', read };
}

// timed:begin. A value that changes with time (SA-F5a, #2845), shared with Engine v2 F5 (#2770).
// It is stored as three whole numbers, `{value, per_s, set_us}`: the value when it was set, its rate per second
// (in the field's unit) and the world time it was set, in microseconds. Nothing is written between events.
// World time is a signed 64-bit count that never stops, so every number may arrive as a safe integer or a big
// integer (as T0's encoding reads one beyond 2^53), is worked as a big integer, and is refused (`beyond_i64`) only
// outside the signed 64-bit range. A result is a number when it is a safe integer, else a big integer.
// Every number here is a big integer; the lint in timed.test.ts refuses any number literal that is not.

export type Int = number | bigint;
export type Timed = { value: Int; per_s: Int; set_us: Int };
type Bounds = { min?: Int; max?: Int };
type Exact = { v0: bigint; rate: bigint; set: bigint; at: bigint; lo: bigint | null; hi: bigint | null };
const I64_MIN = -(1n << 63n), I64_MAX = (1n << 63n) - 1n;

/** A whole number as a big integer; `null` if it is not one; `beyond` if it lies outside the signed 64-bit range. */
function big(v: unknown): bigint | null | 'beyond' {
  const b = typeof v === 'bigint' ? v : whole(v) ? BigInt(v) : null;
  return b === null ? null : b < I64_MIN || b > I64_MAX ? 'beyond' : b;
}

function exact(def: Bounds, stored: unknown, at: unknown): Exact | { bad: string } {
  if (!stored || typeof stored !== 'object') return { bad: 'not_timed' };
  const { value, per_s, set_us } = stored as Partial<Timed>;
  const three = [value, per_s, set_us].map(big);
  if (three.includes(null)) return { bad: 'not_whole_number' };
  const now = big(at);
  if (now === null) return { bad: 'no_time' };
  const bounds = [def.min, def.max].map((b) => (b === undefined ? undefined : big(b)));
  if (bounds.includes(null)) return { bad: 'not_whole_number' };
  if ([...three, now, ...bounds].includes('beyond')) return { bad: 'beyond_i64' };
  const [v0, rate, set] = three as bigint[];
  const [lo, hi] = bounds.map((b) => (b === undefined ? null : (b as bigint)));
  if ((now as bigint) < set) return { bad: 'time_before_set' };
  if (lo !== null && hi !== null && lo > hi) return { bad: 'bounds_crossed' };
  return { v0: clamp(v0, lo, hi), rate, set, at: now as bigint, lo, hi };
}

function clamp(v: bigint, lo: bigint | null, hi: bigint | null): bigint {
  if (lo !== null && v < lo) return lo;
  if (hi !== null && v > hi) return hi;
  return v;
}

/** A result: a number if it is a safe integer, a big integer beyond that, refused outside the signed 64-bit range. */
function out(v: bigint): Int | { bad: string } {
  if (v < I64_MIN || v > I64_MAX) return { bad: 'beyond_i64' };
  return v >= BigInt(Number.MIN_SAFE_INTEGER) && v <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(v) : v;
}

function at(x: Exact, t: bigint): bigint {
  return clamp(x.v0 + (x.rate * (t - x.set)) / 1000000n, x.lo, x.hi);
}

/**
 * The value of a timed field at `now_us`: the whole units accrued since it was set (rate x elapsed / 1,000,000,
 * truncated toward zero) added to its value, held within the field's `min` and `max`.
 */
export function valueAt(def: Bounds, stored: unknown, now_us: unknown): Int | { bad: string } {
  const x = exact(def, stored, now_us);
  if ('bad' in x) return x;
  return out(at(x, x.at));
}

/**
 * The first whole microsecond, at or after `from_us`, at which the value is `at_least` (or `at_most`) the level: the
 * time it crosses, rounded up, so a need on the field turns from no to yes at exactly that time. `null` when it never
 * does: the rate is zero or points away, or a bound stops the value short of the level.
 */
export function crossing(def: Bounds, stored: unknown, level: { at_least?: Int; at_most?: Int }, from_us: unknown): Int | null | { bad: string } {
  const x = exact(def, stored, from_us);
  if ('bad' in x) return x;
  const rising = level && has(level, 'at_least') && !has(level, 'at_most');
  const falling = level && has(level, 'at_most') && !has(level, 'at_least');
  const L = big(rising ? level.at_least : falling ? level.at_most : undefined);
  if (L === null) return { bad: 'malformed_level' };
  if (L === 'beyond') return { bad: 'beyond_i64' };
  const now = at(x, x.at);
  if (rising ? now >= L : now <= L) return out(x.at);
  if (rising ? x.rate <= 0n || (x.hi !== null && x.hi < L) : x.rate >= 0n || (x.lo !== null && x.lo > L)) return null;
  const gap = rising ? L - x.v0 : x.v0 - L;
  const speed = rising ? x.rate : -x.rate;
  return out(x.set + (gap * 1000000n + speed - 1n) / speed);
}
// timed:end

/** The step by which `form` takes one posture and keeps it: its only `sit`, `lie`, `rise` or `settle` step, when that
 *  is a sit or a lie (worldd `seats_once`, #7193); else null. */
function seatsOnce(form: Form | undefined): string | null {
  const posture = (form?.steps ?? []).map((s) => s?.step).filter((s) => s === 'sit' || s === 'lie' || s === 'rise' || s === 'settle');
  return posture.length === 1 && (posture[0] === 'sit' || posture[0] === 'lie') ? posture[0] : null;
}

/** Whether a body in a slot defined `def` is already as `form` would put it there (worldd `Acts` and `sim::forms`,
 *  #7193, #7272): the form takes one posture and keeps it, and it is the posture the body holds the slot in. A `lie`
 *  step, or a sit into a slot whose posture is `lie`, lays the body, else seats it; how the body is held is its
 *  `posture` field (`sit`, `lie` or `stand`, as the world states its stance there), or, with none, the slot's own
 *  posture (D8). A body held standing is never already seated or laid. A seat held in another posture is not the
 *  act's own, so the pick goes on to a free one, as the world's does. The world admits that act (its needs are met)
 *  and then refuses its walk to another seat of the same thing at run time, `resource-held`, because the body's hold
 *  on the seat it is in keeps its legs; these rules read needs, not the world's holds, so they answer yes there. With
 *  no seat free they refuse `slot_taken` (need -1), their name for the world's `place.none-free` (#3802). */
export function heldAsAsked(form: Form | undefined, def: { posture?: string } | undefined, body: Node | undefined): boolean {
  const step = seatsOnce(form);
  if (step === null || typeof def?.posture !== 'string') return false;
  const held = typeof body?.fields?.posture === 'string' ? body.fields.posture : def.posture;
  return held === (step === 'lie' || def.posture === 'lie' ? 'lie' : 'sit');
}

/** A selector's `has` (#8585): whether node `n` has state field `field`, by its kind's entry or a value it states. */
export const hasField = (n: Node, field: string, kinds: Input['kinds']): boolean =>
  has(n.fields, field) || (typeof n.kind === 'string' && has(kinds, n.kind) && has(kinds[n.kind].state, field));

// who:begin. Who may do a form (SA-F7a, #2848): one closed list, shared with Engine v2 F6 (#2771). A form's `who` is a
// test on links, never on a field: `anyone` (the default: owning does not lock); `holder`, the thing is in one of the
// actor's hands (holding is a parent), or the actor sits in the slot its `vehicle.drive` names while it is in nobody's
// hand (E10b: one holder, the hand first); `world`, a form a timer starts, which no Soul's act may do; or
// `{"link": <type>}`, the actor or the actor's Soul (the end of the body's `soul` link, T2) is an end of a link of that
// type on the thing: its owner, a member, the Soul whose turn it is, a role in the activity, a relation its creator
// set. The rule is the form's own data, so it is read before anyone tries; a refusal names it and, for a link, its ends.
// The lint in who.test.ts refuses any read of a field between these markers.

export const WHO = Object.freeze(['anyone', 'holder', 'world', 'link']);
export type WhoVerdict =
  | { verdict: 'yes'; who: unknown; read: Read[] }
  | { verdict: 'no'; reason: 'not_permitted' | 'bad_input'; who: unknown; detail: Record<string, unknown>; read: Read[] }
  | { verdict: 'unknown'; who: unknown; node: string; link: string; read: Read[] };

/** Whether the actor may do `input.act` at all, before its needs: yes, no naming who may, or unknown. Never throws. */

/** Whether slot argument `key` of `form` is the body's own place: a `select` of free slots that a `sit` or `lie` step
 *  takes, or that an effect reparents the actor into (worldd `selects_body_slot`, #3802). */
function selectsBodySlot(form: Form, key: string): boolean {
  const t = form.takes?.[key], isArg = (r: unknown) => !!r && typeof r === 'object' && (r as { arg?: unknown }).arg === key;
  if (t?.type !== 'slot' || t.select?.of !== 'free_slots') return false;
  return (form.steps ?? []).some((s) => (s.step === 'sit' || s.step === 'lie') && isArg(s.slot))
    || (form.effects ?? []).some((e) => e.change === 'reparent' && e.what === 'actor' && isArg(e.into));
}

/**
 * The act's arguments with each body slot the caller left out chosen as the engine chooses it (worldd `Acts`, #3802):
 * the free body slot of this thing nearest the actor, measured from the slot's stand point (else the slot) when the
 * input places both the actor and this thing (`at_mm`, one frame, the thing unturned), else the first free one in the
 * entry's order. `none` names an argument with no slot free.
 */
export function chosenSlots(kinds: Record<string, Entry>, act: Input['act'], state: Input['state'], sees: Input['asker']['sees'] = 'all'): { args: Record<string, unknown> } | { none: string; thing?: true } | { unknown: string } {
  const args = { ...(act.args ?? {}) }, nodes = state?.nodes ?? {};
  const self = has(nodes, act.this) ? nodes[act.this] : undefined;
  const entry = self?.kind && has(kinds, self.kind) ? kinds[self.kind] : undefined;
  const form = entry && has(entry.forms, act.form) ? entry.forms![act.form] : undefined;
  if (!self || !entry || !form || !form.takes || typeof form.takes !== 'object') return { args };
  const actor = has(nodes, state.actor) ? nodes[state.actor] : undefined;
  const sq = (a: number[], b: number[]) => [0, 1, 2].reduce((n, k) => { const d = BigInt(a[k] ?? 0) - BigInt(b[k] ?? 0); return n + d * d; }, 0n);
  for (const key of sorted(form.takes)) {
    if (has(args, key) || !selectsBodySlot(form, key)) continue;
    // Only the argument's own choices, when it lists them (a role's own places, #7036).
    const of = form.takes[key]?.of;
    // A body seated or lying in one of them is given its own: it is where it is (worldd `Acts`, #7193).
    const own = Object.keys(entry.slots ?? {}).find((name) => {
      const d = entry.slots![name], list = self.slots?.[name];
      return heldAsAsked(form, d, actor) && d.admits === 'body' && Array.isArray(list) && list.includes(state.actor) && (!Array.isArray(of) || of.includes(name));
    });
    if (own !== undefined) { args[key] = own; continue; }
    const free = Object.keys(entry.slots ?? {}).filter((name) => {
      const d = entry.slots![name], list = self.slots?.[name];
      return d.admits === 'body' && (Array.isArray(list) ? list.length : 0) < d.most && (!Array.isArray(of) || of.includes(name));
    });
    if (!free.length) return { none: key };
    const origin = self.at_mm, me = actor?.at_mm;
    const far = (name: string): bigint | null => {
      const d = entry.slots![name], p = d.stand && has(entry.points, d.stand) ? entry.points![d.stand].at_mm : d.at_mm;
      return Array.isArray(origin) && Array.isArray(me) && Array.isArray(p) ? sq(me, [0, 1, 2].map((k) => (origin[k] ?? 0) + (p[k] ?? 0))) : null;
    };
    let best = free[0];
    for (const name of free) { const a = far(name), b = far(best); if (a !== null && b !== null && a < b) best = name; }
    args[key] = best;
  }
  // A thing the caller left out that the form describes by a selector is chosen as the engine chooses it (worldd
  // `select_thing`, #3914); none qualifying is refused `none_selected` (worldd `thing.none-selected`).
  for (const key of sorted(form.takes)) {
    const t = form.takes[key];
    if (has(args, key) || t?.type !== 'thing' || !t.select) continue;
    // What a closed container the asker may not see into holds is not in its copy: the choice is the world's.
    const closed = t.select.in === 'this' ? entry.closed : undefined;
    if (closed && !seesAudience(sees, closed.audience)) return { unknown: act.this };
    const picked = selectThing(t.select, act.this, state, kinds);
    if (picked === undefined) continue;
    if (picked === null) return { none: key, thing: true };
    args[key] = picked;
  }
  // A thing's place the caller left out, which the form selects from this thing's free slots (a rack's stand), is the
  // free one nearest the anchor as the engine picks it (worldd `thing_slot_pick`, #7196); none free is refused by name.
  for (const key of sorted(form.takes)) {
    const t = form.takes[key];
    if (has(args, key) || t?.type !== 'slot' || t.select?.of !== 'free_slots' || t.select?.in !== 'this' || selectsBodySlot(form, key)) continue;
    const of = t.of;
    const free = Object.keys(entry.slots ?? {}).filter((name) => {
      const d = entry.slots![name], list = self.slots?.[name];
      return d.admits === 'thing' && (Array.isArray(list) ? list.length : 0) < d.most && (!Array.isArray(of) || of.includes(name));
    });
    if (!free.length) return { none: key };
    const origin = self.at_mm, from = t.select.anchor === 'this' ? origin : actor?.at_mm;
    // by the slot's own point, where the thing goes (a rack's stands share one stand point)
    const far = (name: string): bigint | null => {
      const p = entry.slots![name].at_mm;
      return Array.isArray(origin) && Array.isArray(from) && Array.isArray(p) ? sq(from, [0, 1, 2].map((k) => (origin[k] ?? 0) + (p[k] ?? 0))) : null;
    };
    let best = free[0];
    for (const name of free) { const a = far(name), b = far(best); if (a !== null && b !== null && a < b) best = name; }
    args[key] = best;
  }
  return { args };
}

/** How far from the anchor a thing `here` may be, mm (worldd `HERE_REACH_MM`; today's tea's `TAP_REACH`). */
export const HERE_REACH_MM = 20_000n;

/** The nodes a node holds as this input states them: its children, what rests loose in it and its slots' occupants. */
const held = (n: Node | undefined): string[] => n ? [...(n.children ?? []), ...(n.loose ?? []), ...Object.values(n.slots ?? {}).flatMap((l) => (Array.isArray(l) ? l : []) as string[])] : [];

/**
 * A thing selector bound as worldd binds it (`select_thing`, #3914): `in` `this` the act's node's things, `here` those
 * of the node holding the actor, `parent` those of the node holding the act's node, `held` what the actor holds
 * (#7638); never the act's node, the actor or a body (a node with hands); `kind` only that kind, or one of a list; `has`
 * only a thing that has that state field (`hasField`, #8585). Ordered by squared distance between `at_mm` (x, y, z) from the
 * anchor (`me` the actor, `this` the act's node), `nearest` or `furthest` first, ties by id, one without a place after
 * every placed one; then the rank (1, 2, ... or `last`). The id, null when none qualifies, undefined for a selector
 * this does not read or a set the input does not state.
 */
export function selectThing(select: Select, self: string, state: Input['state'], kinds: Input['kinds'] = {}): string | null | undefined {
  const nodes = state?.nodes ?? {};
  if (select.of !== 'things') return undefined;
  const holder = (id: string) => Object.keys(nodes).sort().find((k) => held(nodes[k]).includes(id));
  const set = select.in === 'this' ? self : select.in === 'here' ? holder(state.actor) ?? holder(self) : select.in === 'parent' ? holder(self) : select.in === 'held' ? state.actor : undefined;
  const here = select.in === 'here';
  if (select.in !== 'this' && select.in !== 'here' && select.in !== 'parent' && select.in !== 'held') return undefined;
  if (select.anchor !== 'me' && select.anchor !== 'this') return undefined;
  if (select.order !== 'nearest' && select.order !== 'furthest') return undefined;
  if (!(select.rank === 'last' || (Number.isSafeInteger(select.rank) && (select.rank as number) >= 1))) return undefined;
  if (set === undefined || !has(nodes, set)) return undefined;
  const from = nodes[select.anchor === 'me' ? state.actor : self]?.at_mm;
  const sq = (a: number[], b: number[]) => [0, 1, 2].reduce((n, k) => { const d = BigInt(a[k] ?? 0) - BigInt(b[k] ?? 0); return n + d * d; }, 0n);
  // `here` is also what the actor holds, and only within today's reach of a thing used nearby (20 m).
  const inHand = here || select.in === 'held' ? Object.values(nodes[state.actor]?.hands ?? {}).filter((h): h is string => typeof h === 'string') : [];
  const body = (id: string) => !!nodes[id].hands || has(nodes[id].links, 'souls:body-of');
  const wanted = select.kind === undefined ? undefined : ([] as string[]).concat(select.kind);
  if (select.has !== undefined && typeof select.has !== 'string') return undefined;
  const field = select.has;
  const ranked = [...new Set([...(select.in === 'held' ? [] : held(nodes[set])), ...inHand])]
    .filter((id) => id !== self && id !== state.actor && has(nodes, id) && !body(id))
    .filter((id) => wanted === undefined || wanted.includes(nodes[id].kind as string))
    .filter((id) => field === undefined || hasField(nodes[id], field, kinds))
    .map((id) => ({ id, d: Array.isArray(from) && Array.isArray(nodes[id].at_mm) ? sq(from, nodes[id].at_mm!) : null }))
    .filter((r) => !here || r.d === null || r.d <= HERE_REACH_MM * HERE_REACH_MM)
    .sort((a, b) => {
      if (a.d !== null && b.d !== null && a.d !== b.d) return (select.order === 'furthest' ? b.d > a.d : a.d > b.d) ? 1 : -1;
      if (a.d === null && b.d !== null) return 1;
      if (a.d !== null && b.d === null) return -1;
      return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
    });
  const pick = select.rank === 'last' ? ranked.at(-1) : ranked[(select.rank as number) - 1];
  return pick ? pick.id : null;
}

export function whoMay(input: Input): WhoVerdict {
  const read: Read[] = [];
  const bad = (what: string, extra: Record<string, unknown> = {}): WhoVerdict => ({ verdict: 'no', reason: 'bad_input', who: null, detail: { what, ...extra }, read });
  if (!input || typeof input !== 'object' || !input.act || !input.state || !input.kinds || !input.asker) return bad('malformed');
  const { act, state, kinds, asker } = input;
  const nodes = state.nodes ?? {};
  const self = has(nodes, act.this) ? nodes[act.this] : undefined;
  if (!self) return bad('no_such_node', { node: act.this });
  const entry = self.kind && has(kinds, self.kind) ? kinds[self.kind] : undefined;
  if (!entry) return bad('no_such_kind', { kind: self.kind ?? null });
  const form = has(entry.forms, act.form) ? entry.forms![act.form] : undefined;
  if (!form) return bad('no_such_form', { form: act.form });
  const actor = has(nodes, state.actor) ? nodes[state.actor] : undefined;
  if (!actor) return bad('no_such_node', { node: state.actor });
  const who = form.who ?? 'anyone';
  const yes: WhoVerdict = { verdict: 'yes', who, read };
  const refuse = (detail: Record<string, unknown>): WhoVerdict => ({ verdict: 'no', reason: 'not_permitted', who, detail, read });

  if (who === 'anyone') return yes;
  if (who === 'world') return refuse({});
  if (who === 'holder') {
    const h = actor.hands ?? {};
    if (typeof h !== 'object' || Object.keys(h).length > MAX_HANDS) return bad('too_many_hands');
    for (const name of sorted(h)) read.push([`${state.actor}/hand/${name}`, h[name] ?? null]);
    if (sorted(h).some((k) => h[k] === act.this)) return yes;
    // A vehicle's rider in its drive seat holds it (E10, world `sim::forms::may`); a passenger does not. A vehicle in
    // someone's hand is that body's alone, so there is never a second holder and the carrier can always put it down.
    const drive = entry.vehicle?.drive;
    if (typeof drive !== 'string' || !has(entry.slots, drive)) return refuse({});
    const seated = self.slots?.[drive];
    const riders = Array.isArray(seated) ? seated : [];
    read.push([`${act.this}/slot/${drive}/occupants`, riders]);
    if (!riders.includes(state.actor)) return refuse({});
    for (const holder of sorted(nodes)) {
      // Only a plain object of hands holds anything: a missing node or a list of hands is no hand (as `who_may.rs`).
      const hands = nodes[holder]?.hands;
      const hand = hands && typeof hands === 'object' && !Array.isArray(hands) ? sorted(hands).find((k) => hands[k] === act.this) : undefined;
      if (hand === undefined) continue;
      read.push([`${holder}/hand/${hand}`, act.this]);
      return refuse({});
    }
    return yes;
  }
  const type = who && typeof who === 'object' && Object.keys(who).length === 1 ? (who as { link?: unknown }).link : undefined;
  if (typeof type !== 'string') return bad('unknown_who', { who });
  const def = has(entry.links, type) ? entry.links![type] : undefined;
  if (!def) return bad('no_such_link', { link: type });
  const sees = seesAudience(asker.sees, def.audience);
  if (!sees) return { verdict: 'unknown', who, node: act.this, link: type, read };
  const list = self.links?.[type];
  const ends = Array.isArray(list) ? list : [];
  if (!whole(def.most) || ends.length > def.most) return bad('link_over_most', { link: type });
  // The actor's Soul: a body is linked to its Soul (T2), at most one.
  const souls = actor.links?.soul;
  const soul = Array.isArray(souls) && souls.length === 1 && typeof souls[0] === 'string' ? souls[0] : null;
  read.push([`${state.actor}/soul`, soul]);
  read.push([`${act.this}/link/${def.n}/ends`, ends]);
  return ends.some((e) => e === state.actor || (soul !== null && e === soul)) ? yes : refuse({ link: type, ends });
}
// who:end
const sameRef = (a: unknown, b: unknown): boolean =>
  typeof a === 'string' ? a === b : !!a && typeof a === 'object' && !!b && typeof b === 'object' && has(a, 'arg') && (a as { arg: unknown }).arg === (b as { arg: unknown }).arg;

/** The node a node stands loose in, through any slot or hand it is in; null if nowhere. Bounded by the number of nodes. */
function placeOf(nodes: Record<string, Node>, id: string): string | null {
  const ids = sorted(nodes);
  const parent = (x: string): { node: string; loose: boolean } | null => {
    for (const holder of ids) {
      const n = nodes[holder];
      if (n.loose?.includes(x)) return { node: holder, loose: true };
      for (const slot of sorted(n.slots)) if (n.slots![slot]?.includes(x)) return { node: holder, loose: false };
      for (const hand of sorted(n.hands)) if (n.hands![hand] === x) return { node: holder, loose: false };
    }
    return null;
  };
  let at = parent(id);
  for (let hops = 0; at && hops < ids.length; hops++) {
    if (at.loose) return at.node;
    at = parent(at.node);
  }
  return null;
}
const isRef = (v: unknown): v is { arg: string } => v !== null && typeof v === 'object' && has(v, 'arg') && typeof (v as { arg: unknown }).arg === 'string';
/** A value as written, or the value an argument holds. */
function valueOf(v: unknown, args: Record<string, unknown>): unknown {
  return isRef(v) ? args[v.arg] : v;
}

function resolve(ref: unknown, args: Record<string, unknown>): string | null {
  if (typeof ref === 'string') return ref;
  if (ref && typeof ref === 'object' && has(ref, 'arg')) {
    const v = args[(ref as { arg: string }).arg];
    return typeof v === 'string' ? v : null;
  }
  return null;
}

type FieldDef = NonNullable<Entry['state']>[string];
export type Measure = {
  /** The field it leaves, and the field it lands in: the same but for a transfer between two fields of one thing. */
  field: string;
  intoField: string;
  from: string;
  into: string;
  fromDef: FieldDef;
  intoDef: FieldDef;
  /** What the source has, what the target has, the target's room (null: no capacity) and the amount moved. */
  there: number;
  has: number;
  room: number | null;
  moved: number;
  /** The amount asked, before the source's limit. */
  asked: number;
  /** How many of the target's unit one of the source's makes (`scaleOf`): the target gains `moved x scale`. */
  scale: number;
  /** A timed target's rate per second, kept as it was; null for an int target. */
  rate: number | null;
};

/** A source unit, and the finer units of the same quantity it may land in, with how many of each make one of it. */
export const FINER: Readonly<Record<string, Readonly<Record<string, number>>>> = Object.freeze({ g: Object.freeze({ mg: 1000 }) });

/** How many of unit `into` make one of unit `from`: 1 for one unit, a whole number into a finer one, else null. */
export function scaleOf(from: unknown, into: unknown): number | null {
  if (from === into) return 1;
  return typeof from === 'string' && typeof into === 'string' && has(FINER, from) && has(FINER[from], into) ? FINER[from][into] : null;
}

/**
 * The amount a `transfer` effect moves: the least of what it asks (a whole number, an argument, or `"room"`, the
 * target's room up to its field's `max`) and what the source has above its `min`. The source is an int field; the
 * target an int field or a timed one (#7264: a can poured into a planter whose water dries), settled at `now_us`.
 * Their units are one, or the target's is a finer unit of the same quantity (`FINER`: grams into milligrams), and the
 * target gains `moved x scale`. Amounts are whole and never negative; `moved`, `asked` and `room` are in the source's
 * unit (the room rounded down), `has` in the target's. Shared by the `room` need and by effects.ts, so both work out
 * one number.
 */
export function measure(kinds: Record<string, Entry>, nodes: Record<string, Node>, self: string, args: Record<string, unknown>, e: Effect, now_us?: unknown): Measure | { bad: string; detail: Record<string, unknown> } {
  const end = (ref: unknown) => (ref === 'this' ? self : resolve(ref, args));
  const from = end(e.from), into = end(e.into), field = typeof e.field === 'string' ? e.field : '';
  const intoField = typeof e.into_field === 'string' ? e.into_field : field;
  // One node gives and takes only between two of its fields; two nodes move one field.
  if (!from || !into || (from === into) === (intoField === field)) return { bad: 'malformed_transfer', detail: { from, into } };
  const defs: FieldDef[] = [];
  const values: number[] = [];
  let rate: number | null = null;
  for (const [id, name] of [[from, field], [into, intoField]]) {
    const node = has(nodes, id) ? nodes[id] : undefined;
    const entry = node?.kind && has(kinds, node.kind) ? kinds[node.kind] : undefined;
    const def = entry && has(entry.state, name) ? entry.state![name] : undefined;
    // The target alone may be timed: its value now, and the rate it keeps after the transfer.
    const timed = id === into && name === intoField && def?.type === 'timed';
    if (!node || !def || (def.type !== 'int' && !timed)) return { bad: 'no_such_field', detail: { node: id, field: name } };
    const stored = has(node.fields, name) ? node.fields![name] : def.default;
    let value: unknown = stored;
    if (timed) {
      const now = valueAt(def, stored, now_us);
      if (typeof now === 'object') return { bad: now.bad, detail: { node: id, field: name } };
      value = now;
      rate = Number((stored as Partial<Timed>).per_s);
    }
    if (!whole(value) || value < 0) return { bad: 'not_whole_number', detail: { node: id, field: name } };
    defs.push(def);
    values.push(value);
  }
  const [fromDef, intoDef] = defs;
  const [there, held] = values;
  const scale = scaleOf(fromDef.unit, intoDef.unit);
  if (scale === null) return { bad: 'units_differ', detail: { field } };
  // The target's room is up to its field's `max`, in the source's unit; the source gives down to its `min` (0 if none).
  let room: number | null = null;
  if (has(intoDef, 'max')) {
    if (!whole(intoDef.max) || intoDef.max < held) return { bad: 'over_capacity', detail: { node: into, field: intoField } };
    room = Math.floor((intoDef.max - held) / scale);
  }
  const floor = has(fromDef, 'min') ? fromDef.min : 0;
  if (!whole(floor) || floor < 0) return { bad: 'not_whole_number', detail: { node: from, field } };
  let want: unknown = e.amount;
  if (e.amount === 'room') {
    if (room === null) return { bad: 'no_capacity', detail: { node: into, field: intoField } };
    want = room;
  } else if (e.amount && typeof e.amount === 'object' && has(e.amount, 'arg')) want = args[(e.amount as { arg: string }).arg];
  if (!whole(want) || want < 0) return { bad: 'not_whole_number', detail: { amount: e.amount ?? null } };
  return { field, intoField, from, into, fromDef, intoDef, there, has: held, room, moved: Math.min(want, Math.max(0, there - floor)), asked: want, scale, rate };
}
