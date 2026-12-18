#!/usr/bin/env node
// An activity from a short file (#6478): `souls-activity/1` in content/activities/<name>.json, expanded into the full
// `souls-entry/1` entry and its case files. The engine reads only the full entry; this is its one writer.
//
//   node tools/entry/activity.mjs <file>                         print the entry
//   node tools/entry/activity.mjs <file> --out <dir> [--cases <dir>]
//                                                                write <dir>/<name>.json (first key "from") and its
//                                                                rule and effect cases (default packages/form-rules/cases)
//   node tools/entry/activity.mjs --check                        every short file against its entry; exit 1 on a difference
//
// For each role the short file writes the link (`most`), the places and their stands, and two forms: `join_<role>`
// (take a free slot of its own places, sit on a free seat of its own (#8301), or sit on a free seat near the activity) and `leave_<role>` (stand up if seated, unlink, back
// into the place); a role near the activity with no posture and no slots stays where it is: link and unlink alone. A role standing on open ground near the activity (`in: "here"` with `slots`) gets its places and
// stands and no form: it is joined through the activity's offer and accept. A role's `join` and `leave` add needs, steps and effects after the written ones and name their
// events. `howto` writes the role's how-to line; `card`, `category` and `synonyms` the card. Everything else in the
// entry (state, geometry, extra points, extra slots (a place a thing rests in, #8301's bread), extra forms, looks, text) is carried as written. The cases: per role (casesOf),
// and for each form the file adds, every need met, each need unmet and done (ownFormCases, #7244); a form it cannot
// write them for is named under `cases_not_written` with why, and one whose every-need-met and effect cases another file
// gives is left to them.
//
// --check: an entry written by this tool (first key "from") must equal the expansion byte for byte. A hand-written
// entry of the same kind (the four the short files were made from) must equal it apart from form names and key order:
// regenerating those is a comparison, never a replacement.
import {existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync} from 'node:fs';
import {basename, dirname, join, relative, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isMain} from '../lib/is-main.mjs';
import {canonical, loadDir, parseEntry, validateEntry} from './format.mjs';

/** The members of an activity's roles that are not roles: its now line and how long a proposal lasts (#6481). */
const NOT_ROLES = ['now', 'lasts_s'];

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
export const ACTIVITY_FORMAT = 'souls-activity/1';
export const ACTIVITIES_DIR = join(ROOT, 'content/activities');
export const KINDS_DIR = join(ROOT, 'content/kinds');
export const CASES_DIR = join(ROOT, 'packages/form-rules/cases');

const TOP = ['format', 'kind', 'owner', 'card', 'category', 'synonyms', 'state', 'points', 'slots', 'geometry', 'roles', 'forms', 'motion', 'loose', 'looks', 'text'];
/** A role's keys carried into the entry as written (format.mjs `roles` checks them). */
const CARRIED = ['need', 'least', 'turns', 'open', 'part', 'turn', 'leads', 'move', 'on_beat', 'follows'];
const ROLE = [...CARRIED, 'most', 'places', 'join', 'leave', 'howto'];
const EXTRA = ['events', 'needs', 'steps', 'effects'];
const NAME = /^[a-z][a-z0-9_]*$/;

const isObj = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
const isInt = (v) => Number.isInteger(v);

/** Refuse, by path, each key of `obj` not in `keys`. */
function only(obj, keys, path, err) {
  for (const k of Object.keys(obj)) if (!keys.includes(k)) err(path ? `${path}.${k}` : k, `unknown key "${k}"`);
}

/** The short file's own errors, `{path, reason}` each; the expansion is then checked as any entry is. */
export function shortErrors(s) {
  const errors = [];
  const err = (path, reason) => errors.push({path, reason});
  if (!isObj(s)) return [{path: '', reason: 'a short file is an object'}];
  only(s, TOP, '', err);
  if (s.format !== ACTIVITY_FORMAT) err('format', `must be "${ACTIVITY_FORMAT}"`);
  if (typeof s.kind !== 'string') err('kind', 'must be "namespace:name"');
  if (!(typeof s.card === 'string' && s.card.length)) err('card', 'one sentence: what the activity is');
  if (!(typeof s.category === 'string' && NAME.test(s.category))) err('category', 'the card\'s category, one word of lower-case letters and "_"');
  if (s.synonyms !== undefined && !(Array.isArray(s.synonyms) && s.synonyms.every((w) => typeof w === 'string' && NAME.test(w)))) err('synonyms', 'a list of words of lower-case letters and "_", or left out');
  if (!isObj(s.geometry)) err('geometry', 'the entry\'s geometry, as written in an entry');
  // #8301: a short file's own slots come after the roles' places and never stand in for one of them
  if (s.slots !== undefined) {
    if (!isObj(s.slots)) err('slots', 'an object: each place of the thing\'s own that no role takes, by its name');
    else {
      const placed = new Set(Object.values(isObj(s.roles) ? s.roles : {}).flatMap((r) => (isObj(r?.places?.slots) ? Object.keys(r.places.slots) : [])));
      for (const k of Object.keys(s.slots)) if (placed.has(k)) err(`slots.${k}`, 'a role\'s place has this name already; name it apart');
    }
  }
  if (!isObj(s.roles) || !Object.keys(s.roles).some((r) => !NOT_ROLES.includes(r))) { err('roles', 'an object of at least one role'); return errors; }
  const verbs = new Set();
  const anyShape = Object.entries(s.roles).some(([n, r]) => !NOT_ROLES.includes(n) && r?.places?.shape !== undefined);
  for (const [name, r] of Object.entries(s.roles)) {
    if (NOT_ROLES.includes(name)) continue; // the activity's now line and how long a proposal lasts, carried as written
    const p = `roles.${name}`;
    if (!NAME.test(name)) err(p, 'a role\'s name is lower-case letters, digits and "_"');
    if (!isObj(r)) { err(p, 'a role is an object: {"need", "most", "places"}'); continue; }
    only(r, ROLE, p, err);
    if (!(isInt(r.most) && r.most > 0)) err(`${p}.most`, 'how many the role takes (its link\'s most), a whole number above zero');
    const pl = r.places;
    const sits = pl?.in === 'this' && pl.posture !== undefined;
    const ownSlots = () => {
      if (!(isObj(pl.slots) && Object.keys(pl.slots).length)) { err(`${p}.places.slots`, 'the activity\'s own slots for the role: {"<slot>": {"at_mm", "stand", "yaw_mdeg"}}'); return; }
      for (const [slot, d] of Object.entries(pl.slots)) {
        const sp = `${p}.places.slots.${slot}`;
        if (!NAME.test(slot)) err(sp, 'a slot\'s name is lower-case letters, digits and "_"');
        if (!isObj(d)) { err(sp, 'an object: {"at_mm", "stand", "yaw_mdeg"}'); continue; }
        only(d, ['at_mm', 'stand', 'yaw_mdeg', ...(sits ? ['stand_mm', 'hands_at'] : [])], sp, err);
        if (!(Array.isArray(d.at_mm) && d.at_mm.length === 3 && d.at_mm.every(isInt))) err(`${sp}.at_mm`, 'where the slot is, [x, y, z] whole millimetres');
        // #8301: a seat of the activity's own is got onto from its stand point, which stands apart from it on the floor;
        // `hands_at` names the contact its member's hands work at (a diner's bowl), checked by the entry format
        if (sits && !(Array.isArray(d.stand_mm) && d.stand_mm.length === 3 && d.stand_mm.every(isInt) && d.stand_mm[1] === 0)) err(`${sp}.stand_mm`, 'where a body stands to sit on the seat, [x, 0, z] whole millimetres on the floor');
        if (d.stand !== undefined && !(typeof d.stand === 'string' && NAME.test(d.stand))) err(`${sp}.stand`, 'the stand point\'s name, or left out for "by_<slot>"');
      }
    };
    if (!isObj(pl)) err(`${p}.places`, 'an object: {"in": "this", "slots"}, {"in": "this", "posture": "sit", "slots"}, {"in": "here", "within_mm", "slots"} or {"in": "here", "posture": "sit", "within_mm"}');
    else if (pl.in === 'this') {
      only(pl, ['in', 'posture', 'slots'], `${p}.places`, err);
      if (sits && pl.posture !== 'sit') err(`${p}.places.posture`, '"sit" for the activity\'s own seats, or left out for places to stand');
      ownSlots();
    } else if (pl.in === 'here' && pl.slots !== undefined) {
      // Standing places on open ground: joined through the activity's offer and accept, so no join or leave form.
      only(pl, ['in', 'within_mm', 'slots'], `${p}.places`, err);
      if (!(isInt(pl.within_mm) && pl.within_mm > 0)) err(`${p}.places.within_mm`, 'how near the activity a member stands, whole millimetres above zero');
      ownSlots();
      for (const k of ['join', 'leave', 'howto']) if (r[k] !== undefined) err(`${p}.${k}`, 'a standing place is joined through the activity\'s offer and accept: no join or leave form is written');
    } else if (pl.in === 'here' && (pl.shape !== undefined || (anyShape && pl.posture === undefined))) {
      // #6481: a shape on open ground sized by its members' count (the entry's own check reads it), or a lead role
      // standing in another role's shape: joined through the offer and accept, as standing places are.
      only(pl, ['in', 'within_mm', 'shape', 'apart_mm', 'row_mm', 'facing'], `${p}.places`, err);
      if (!(isInt(pl.within_mm) && pl.within_mm > 0)) err(`${p}.places.within_mm`, 'how near the activity a member stands, whole millimetres above zero');
      for (const k of ['join', 'leave', 'howto']) if (r[k] !== undefined) err(`${p}.${k}`, 'a place in a shape is joined through the activity\'s offer and accept: no join or leave form is written');
    } else if (pl.in === 'here') {
      only(pl, ['in', 'posture', 'within_mm', 'slots'], `${p}.places`, err);
      if (!(isInt(pl.within_mm) && pl.within_mm > 0)) err(`${p}.places.within_mm`, 'how near the activity a member is, whole millimetres above zero');
      // #6484: no posture is a member who stays where it is (a band's player at its instrument): joined by a link alone
      if (pl.posture !== undefined && pl.posture !== 'sit') err(`${p}.places.posture`, '"sit" for a seat near the activity, left out for a member who stays where it is, or give "slots" for standing places near it');
    } else err(`${p}.places.in`, '"this" (the activity\'s own slots) or "here" (standing places or seats near it)');
    for (const side of ['join', 'leave']) {
      const x = r[side];
      if (x === undefined) continue;
      if (!isObj(x)) { err(`${p}.${side}`, `an object: {${EXTRA.map((k) => `"${k}"`).join(', ')}}`); continue; }
      only(x, EXTRA, `${p}.${side}`, err);
      for (const k of ['needs', 'steps', 'effects']) if (x[k] !== undefined && !Array.isArray(x[k])) err(`${p}.${side}.${k}`, `a list, added after the ${k} the tool writes`);
      if (x.events !== undefined) {
        if (!isObj(x.events)) err(`${p}.${side}.events`, 'an object: {"link", "place"}');
        else {
          only(x.events, ['link', 'place'], `${p}.${side}.events`, err);
          for (const [k, v] of Object.entries(x.events)) if (!(typeof v === 'string' && NAME.test(v))) err(`${p}.${side}.events.${k}`, 'an event\'s name, lower-case letters, digits and "_"');
        }
      }
    }
    if (r.howto !== undefined) {
      const ks = isObj(r.howto) ? Object.keys(r.howto) : [];
      if (!(ks.length === 1 && NAME.test(ks[0]) && typeof r.howto[ks[0]] === 'string')) err(`${p}.howto`, 'one how-to: {"<verb>": "<one line>"}');
      else if (verbs.has(ks[0])) err(`${p}.howto`, `how-to "${ks[0]}" is another role's`);
      else verbs.add(ks[0]);
    }
  }
  for (const f of Object.keys(isObj(s.forms) ? s.forms : {})) {
    if (/^(join|leave)_/.test(f) && f.replace(/^(join|leave)_/, '') in s.roles) err(`forms.${f}`, 'a role\'s join and leave are written by the tool; add to them under the role\'s "join" and "leave"');
  }
  return errors;
}

/** The full entry for short file `s` (already free of shortErrors). `from` is the short file's path from the repository
 *  root; given, it is the entry's first key. */
export function expand(s, {from} = {}) {
  const roles = Object.entries(s.roles).filter(([n]) => !NOT_ROLES.includes(n));
  const links = {}, points = {}, slots = {}, entryRoles = {}, forms = {}, howtos = {}, howtoText = {};
  const anyShape = roles.some(([, r]) => r.places.shape !== undefined);
  // Two or more roles with places of their own (the activity's, or standing places near it) share the entry's slots.
  const shares = roles.filter(([, r]) => r.places.slots !== undefined).length > 1;
  roles.forEach(([name, r], i) => {
    links[name] = {n: i + 1, from: 'body', most: r.most, audience: {rule: 'everyone'}};
    const role = {};
    for (const k of CARRIED) if (r[k] !== undefined) role[k] = r[k];
    // #6481: a role in a shape (its own, or a lead's in another role's) stands as standing places do, with no form.
    const shaped = r.places.in === 'here' && r.places.slots === undefined && (r.places.shape !== undefined || (anyShape && r.places.posture === undefined));
    const standing = r.places.in === 'here' && (r.places.slots !== undefined || shaped);
    const stays = r.places.in === 'here' && !standing && r.places.posture === undefined;
    const seated = r.places.in === 'here' && !standing && !stays;
    // #8301: the activity's own seats (a table's places): walked to, sat on, risen from.
    const own = r.places.in === 'this' && r.places.posture === 'sit';
    if (shaped) {
      role.places = {in: 'here', within_mm: r.places.within_mm};
      for (const k of ['shape', 'apart_mm', 'row_mm', 'facing']) if (r.places[k] !== undefined) role.places[k] = r.places[k];
    } else if (seated) role.places = {in: 'here', posture: 'sit', within_mm: r.places.within_mm};
    else if (stays) role.places = {in: 'here', within_mm: r.places.within_mm};
    else {
      for (const [slot, d] of Object.entries(r.places.slots)) {
        const stand = d.stand ?? `by_${slot}`;
        const yaw = d.yaw_mdeg !== undefined && {yaw_mdeg: d.yaw_mdeg};
        points[stand] = {role: 'stand', at_mm: d.stand_mm ?? d.at_mm, ...yaw};
        slots[slot] = own ? {admits: 'body', posture: 'sit', most: 1, at_mm: d.at_mm, ...yaw, stand, ...(d.hands_at !== undefined && {hands_at: d.hands_at})} : {admits: 'body', most: 1, at_mm: d.at_mm, stand};
      }
      role.places = standing ? {in: 'here', slots: Object.keys(r.places.slots), within_mm: r.places.within_mm} : {in: 'this', slots: Object.keys(r.places.slots), ...(own && {posture: 'sit'})};
    }
    entryRoles[name] = role;
    if (standing) return; // joined through the activity's offer and accept: no join or leave form
    const join = r.join ?? {}, leave = r.leave ?? {};
    const arg = seated ? 'seat' : 'place';
    // A member who stays where it is takes no place: its join is the link alone, its leave the unlink alone.
    forms[`join_${name}`] = {
      who: 'anyone',
      starts: 'act',
      // Where another role has places of the activity's own too, this role's are its only choices (#7036).
      ...(!stays && {takes: {[arg]: seated ? {type: 'slot', select: {of: 'free_slots', in: 'parent', anchor: 'this', order: 'nearest', rank: 1}} : {type: 'slot', ...(shares && {of: Object.keys(r.places.slots)}), select: {of: 'free_slots', in: 'this', anchor: 'me', order: 'nearest', rank: 1}}}}),
      needs: [...(stays ? [] : [{need: 'slot_free', slot: {arg}}]), ...(join.needs ?? [])],
      steps: [...(stays ? [] : [{step: 'walk_to', point: {arg}}]), ...(seated || own ? [{step: 'sit', slot: {arg}}] : []), ...(join.steps ?? [])],
      effects: [
        {change: 'link', link: name, from: 'actor', event: join.events?.link ?? `joined_as_${name}`},
        ...(stays ? [] : [{change: 'reparent', what: 'actor', into: {arg}, event: join.events?.place ?? (seated || own ? 'sat_down' : 'took_place')}]),
        ...(join.effects ?? []),
      ],
    };
    forms[`leave_${name}`] = {
      who: {link: name},
      starts: 'act',
      needs: [...(leave.needs ?? [])],
      steps: [...(seated || own ? [{step: 'rise'}] : []), ...(leave.steps ?? [])],
      effects: [
        {change: 'unlink', link: name, from: 'actor', event: leave.events?.link ?? `left_as_${name}`},
        ...(stays ? [] : [{change: 'reparent', what: 'actor', into: 'here', event: leave.events?.place ?? (seated || own ? 'stood_up' : 'left_place')}]),
        ...(leave.effects ?? []),
      ],
    };
    if (r.howto) {
      const [verb, line] = Object.entries(r.howto)[0];
      howtoText[`howto_${verb}`] = line;
      howtos[verb] = {text: `howto_${verb}`, steps: [{form: `join_${name}`}, {form: `leave_${name}`}]};
    }
  });
  for (const k of NOT_ROLES) if (s.roles[k] !== undefined) entryRoles[k] = s.roles[k];
  const words = [s.category, ...(s.synonyms ?? [])];
  const entry = {
    ...(from !== undefined && {from}),
    format: 'souls-entry/1',
    kind: s.kind,
    owner: s.owner ?? 'thing',
    ...(s.state !== undefined && {state: s.state}),
    links,
    points: {...points, ...s.points},
    slots: {...slots, ...s.slots},
    geometry: s.geometry,
    roles: entryRoles,
    forms: {...forms, ...s.forms},
    motion: s.motion ?? {how: 'fixed'},
    loose: s.loose ?? {ever: true},
    ...(s.looks !== undefined && {looks: s.looks}),
    text: {card: s.card, ...Object.fromEntries(words.map((w) => [w, w.replace(/_/g, ' ')])), ...howtoText, ...s.text},
    card: {text: 'card', category: s.category, synonyms: s.synonyms ?? []},
    ...(Object.keys(howtos).length && {howtos}),
  };
  if (!Object.keys(entry.points).length) delete entry.points;
  if (!Object.keys(entry.slots).length) delete entry.slots;
  return entry;
}

/** The entry's text, as the entries are written (two-space JSON and a newline). */
export const entryText = (entry) => `${JSON.stringify(entry, null, 2)}\n`;

/** Read and expand one short file. Returns {entry, errors}; errors name the short file's paths, or the entry's. */
export function expandFile(file, {activities = ACTIVITIES_DIR} = {}) {
  const {entry: s, errors} = parseEntry(readFileSync(file, 'utf8'));
  if (!s) return {errors};
  const own = [...errors, ...shortErrors(s)];
  if (own.length) return {errors: own};
  const from = `content/activities/${relative(activities, resolve(file)).split('\\').join('/')}`;
  const entry = expand(s, {from});
  return {entry, errors: validateEntry(entry).map((e) => ({path: `entry: ${e.path}`, reason: e.reason}))};
}

// ---- cases ----------------------------------------------------------------------------------------------------------

/** A field's value as a change writes it (as @souls/form-rules stores it): a bool as 1 or 0, anything else as given. */
const storedTo = (def, v) => (def?.type === 'bool' && typeof v === 'boolean' ? Number(v) : v);

/** What doing `form` on t1 gives, as an effect case expects it: its changes, events and timers. An effect this writer
 *  does not spell out (a value from an argument, `by`, a timed field, a move other than the role's) leaves the
 *  expectation at the verdict, and the run is still checked by it. */
function expectedOf(entry, form, receipt, actor, {holder = 't1', slot = null} = {}) {
  const ns = entry.kind.split(':')[0], state = entry.state ?? {};
  const changes = [], events = [], timers = [];
  for (const e of entry.forms[form].effects) {
    let c = null;
    if (e.change === 'link' || e.change === 'unlink') c = {change: e.change, node: 't1', link: e.link, n: entry.links[e.link].n, end: actor};
    else if (e.change === 'reparent' && (e.into === 'here' || slot)) c = {change: 'reparent', node: actor, to: e.into === 'here' ? {node: 'room'} : {node: holder, slot}};
    else if (e.change === 'set' && state[e.field] && state[e.field].type !== 'timed' && e.by === undefined && !isObj(e.to)) c = {change: 'set', node: 't1', field: e.field, n: state[e.field].n, ...(e.to !== undefined && {to: storedTo(state[e.field], e.to)})};
    else if (e.change === 'timer' && !e.keep_pending) timers.push({node: 't1', form: e.form, after_us: e.after_us, event: events.length});
    else return {verdict: 'yes'};
    if (c) changes.push(c);
    if (e.event) events.push({event: `${ns}:${e.event}`, node: 't1', changes: c ? [changes.length - 1] : []});
  }
  return {verdict: 'yes', changes, events, ...(timers.length && {timers}), receipt};
}

/** Another value of field `def` than `v`, for a case where a need of it is unmet; undefined when there is none to pick. */
function otherValue(def, v) {
  if (def?.type === 'bool') return !v;
  if (def?.type === 'enum') return (def.values ?? []).find((x) => x !== v);
  if (def?.type === 'int' && Number.isSafeInteger(v)) return v === (def.max ?? Infinity) ? v - 1 : v + 1;
  return undefined;
}

/**
 * The cases of the forms a short file adds itself (#7244): for each, a rule case with every need met, one per need
 * unmet, and an effect case doing it. Written for a form whose `who` is anyone, the world or a role's link and whose
 * needs are each a field that `is` a value (the thing's own state); any other form is left out, with why (`skipped`),
 * for its cases to be written by hand.
 */
export function ownFormCases(entry, names) {
  const local = entry.kind.split(':')[1], state = entry.state ?? {};
  const rules = [], effects = [], skipped = [];
  for (const fn of names) {
    const f = entry.forms[fn];
    const who = f.who ?? 'anyone';
    const link = isObj(who) && typeof who.link === 'string' ? who.link : null;
    if (!(who === 'anyone' || who === 'world' || link)) { skipped.push({form: fn, why: `who ${JSON.stringify(who)}: only anyone, the world or a role's link are written`}); continue; }
    const needs = f.needs ?? [];
    const odd = needs.findIndex((n) => !(n.need === 'state' && state[n.field] && 'is' in n && otherValue(state[n.field], n.is) !== undefined));
    if (odd >= 0) { skipped.push({form: fn, why: `need ${odd} (${needs[odd].need}): only a field of the thing's state that "is" a value is written`}); continue; }
    const met = () => {
      const t1 = {kind: entry.kind, ...(needs.length && {fields: Object.fromEntries(needs.map((n) => [n.field, n.is]))}), ...(link && {links: {[link]: ['b1']}})};
      return {room: {loose: ['b1', 't1']}, t1, b1: {hands: {left: null, right: null}}};
    };
    const asker = {sees: who === 'world' ? 'all' : ['public']};
    rules.push({name: `${local}/${fn}_every_need_met`, act: {this: 't1', form: fn}, state: {actor: 'b1', nodes: met()}, asker, expect: {verdict: 'yes'}});
    needs.forEach((n, i) => {
      const nodes = met();
      nodes.t1.fields[n.field] = otherValue(state[n.field], n.is);
      rules.push({name: `${local}/${fn}_refused_when_${n.field}_is_not_${String(n.is)}`, act: {this: 't1', form: fn}, state: {actor: 'b1', nodes}, asker, expect: {verdict: 'no', reason: 'field_differs', need: i}});
    });
    const receipt = `${local}_${fn}_1`;
    effects.push({name: `${local}/${fn}`, state: {actor: 'b1', nodes: met()}, do: [{act: {this: 't1', form: fn}, receipt, expect: expectedOf(entry, fn, receipt, 'b1')}]});
  }
  return {rules, effects, skipped};
}

/** The rule and effect cases of a generated entry, per role: joined, refused (its place taken, another role's place,
 *  and each `unlinked` need unmet), full (the link at its most), and left; and the forms of its own (`ownFormCases`)
 *  but those in `written` (cases written by hand elsewhere), with `skipped` naming each it wrote none for. Needs of other kinds get no case here; prove names them. */
export function casesOf(entry, {written = new Set()} = {}) {
  const local = entry.kind.split(':')[1];
  const body = () => ({hands: {left: null, right: null}});
  const roles = Object.entries(entry.roles).filter(([n]) => !NOT_ROLES.includes(n));
  const rules = [], effects = [];
  const base = (seated) => ({room: {loose: ['b1', 't1', ...(seated ? ['c1'] : [])]}, t1: {kind: entry.kind}, ...(seated && {c1: {kind: 'eden:chair'}}), b1: body()});
  for (const [name, role] of roles) {
    if (!entry.forms[`join_${name}`]) continue; // a standing place: no form, so no case
    const stays = role.places.in === 'here' && role.places.posture === undefined && role.places.slots === undefined;
    const seated = role.places.in === 'here' && !stays, join = `join_${name}`, leave = `leave_${name}`;
    const slot = seated ? 'seat' : stays ? null : role.places.slots[0];
    const holder = seated ? 'c1' : 't1';
    const args = seated ? {seat: {node: 'c1', slot: 'seat'}} : stays ? undefined : {place: slot};
    const rule = (n, form, nodes, expect, act = {this: 't1', form, ...(form === join && args && {args})}) => rules.push({name: `${local}/${n}`, act, state: {actor: 'b1', nodes}, asker: {sees: ['public']}, expect});
    const sat = (nodes) => { if (slot) nodes[holder].slots = {[slot]: ['b1']}; return nodes; };
    const linked = (nodes, link = name) => { nodes.t1.links = {...nodes.t1.links, [link]: ['b1']}; return nodes; };
    rule(`${join}_every_need_met`, join, base(seated), {verdict: 'yes'});
    if (!stays) rule(`${join}_its_place_is_taken`, join, {...base(seated), [holder]: {...base(seated)[holder], slots: {[slot]: ['b2']}}, b2: body()}, {verdict: 'no', reason: 'slot_taken', need: 0, detail: {node: holder, slot}});
    // #7036: another role's own place is not this role's choice.
    const other = seated || stays ? undefined : roles.find(([n, o]) => n !== name && Array.isArray(o.places.slots))?.[1].places.slots[0];
    if (other) {
      rule(`${join}_refused_another_role_s_place`, join, base(false), {verdict: 'no', reason: 'bad_input', need: -1, detail: {what: 'not_a_choice', arg: 'place', value: other}, fix: null}, {this: 't1', form: join, args: {place: other}});
      // Its own places all held and its place left out: none is chosen for it, though another role's are free.
      const held = base(false), own = role.places.slots;
      held.t1.slots = Object.fromEntries(own.map((s, k) => [s, [`h${k + 1}`]]));
      own.forEach((_, k) => { held[`h${k + 1}`] = body(); });
      rule(`${join}_refused_when_its_own_places_are_held`, join, held, {verdict: 'no', reason: 'slot_taken', need: -1, detail: {node: 't1', arg: 'place', free: 0}, fix: null}, {this: 't1', form: join});
      // Its place named and held, and every other own place held too: no fix, though another role's place is free.
      rule(`${join}_its_place_is_taken_and_no_own_place_is_free`, join, held, {verdict: 'no', reason: 'slot_taken', need: 0, detail: {node: 't1', slot}, fix: null});
    }
    for (const [form, needs] of [[join, entry.forms[join].needs], [leave, entry.forms[leave].needs]]) {
      needs.forEach((n, i) => {
        if (n.need !== 'unlinked' || n.end !== 'actor') return;
        const nodes = form === leave ? sat(linked(base(seated))) : base(seated);
        rule(`${form}_refused_to_a_${n.link}`, form, linked(nodes, n.link), {verdict: 'no', reason: 'already_linked', need: i});
      });
    }
    rule(`${leave}_every_need_met`, leave, sat(linked(base(seated))), {verdict: 'yes'});
    // The effect cases: joined and left, then refused when the role is full.
    const expected = (form, receipt, actor) => expectedOf(entry, form, receipt, actor, {holder, slot});
    effects.push({
      name: `${local}/${join}_then_${leave}`,
      state: {actor: 'b1', nodes: base(seated)},
      do: [
        {act: {this: 't1', form: join, ...(args && {args})}, receipt: `${local}_${name}_1`, expect: expected(join, `${local}_${name}_1`, 'b1')},
        {act: {this: 't1', form: leave}, receipt: `${local}_${name}_2`, expect: expected(leave, `${local}_${name}_2`, 'b1')},
      ],
    });
    const most = entry.links[name].most;
    const others = Array.from({length: most}, (_, k) => `m${k + 1}`);
    const full = base(seated);
    full.t1.links = {[name]: others};
    for (const m of others) full[m] = body();
    effects.push({
      name: `${local}/${join}_refused_when_full`,
      state: {actor: 'b1', nodes: full},
      do: [{act: {this: 't1', form: join, ...(args && {args})}, receipt: `${local}_${name}_full`, expect: {verdict: 'no', reason: 'link_full'}}],
    });
  }
  // The forms the short file adds itself (#7244).
  const made = new Set(roles.flatMap(([n]) => [`join_${n}`, `leave_${n}`]));
  const own = ownFormCases(entry, Object.keys(entry.forms).filter((f) => !made.has(f) && !written.has(f)));
  rules.push(...own.rules);
  effects.push(...own.effects);
  const about = `${entry.kind}, written by tools/entry/activity.mjs from ${entry.from ?? 'its short file'}: per role, joined, refused when its place is taken, another role's or the role is full, and left${own.rules.length ? '; each form of its own, every need met, each need unmet, and done' : ''}.`;
  return {rules: {format: 'souls-form-cases/1', about, cases: rules}, effects: {format: 'souls-effect-cases/1', about, cases: effects}, skipped: own.skipped};
}

/** The forms of `kind` whose cases other files in `dir` (not `mine`, this tool's own) already give as prove asks for
 *  them: a rule case where every need is met (verdict yes) and an effect case under `dir/effects` that does the form.
 *  A form another file names only in passing (a refusal in a theme's file, the meal's `finish` in #8183's) is still
 *  written here (#8533), so this tool and prove agree. */
function formsWithCases(dir, kind, mine) {
  const read = (d) => (existsSync(d) ? readdirSync(d).filter((n) => n.endsWith('.json') && n !== mine) : []).flatMap((f) => {
    try { const file = JSON.parse(readFileSync(join(d, f), 'utf8')); return Array.isArray(file?.cases) ? file.cases : []; } catch { return []; }
  });
  const yes = new Set(), done = new Set();
  for (const c of read(dir)) if (c?.state?.nodes?.[c.act?.this]?.kind === kind && c.expect?.verdict === 'yes') yes.add(c.act.form);
  for (const c of read(join(dir, 'effects'))) for (const d of Array.isArray(c?.do) ? c.do : []) if (c?.state?.nodes?.[d?.act?.this]?.kind === kind && d.expect?.verdict === 'yes') done.add(d.act.form);
  return new Set([...yes].filter((f) => done.has(f)));
}

/** Write a short file's entry under `out` and its cases under `cases`. Refuses to overwrite a hand-written entry. */
export function write(file, {out, cases = CASES_DIR, activities = ACTIVITIES_DIR}) {
  const {entry, errors} = expandFile(file, {activities});
  if (errors.length) return {ok: false, errors};
  const local = entry.kind.split(':')[1];
  const at = join(out, `${local}.json`);
  if (existsSync(at)) {
    const was = JSON.parse(readFileSync(at, 'utf8'));
    if (was.from !== entry.from) return {ok: false, errors: [{path: relative(ROOT, at), reason: `an entry not written from ${entry.from} is there; existing entries keep their bytes`}]};
  }
  const {rules, effects, skipped} = casesOf(entry, {written: formsWithCases(cases, entry.kind, `${local}.json`)});
  // An activity of standing places only has no form, so no case file.
  const files = {[at]: entryText(entry), ...(rules.cases.length && {[join(cases, `${local}.json`)]: `${JSON.stringify(rules)}\n`}), ...(effects.cases.length && {[join(cases, 'effects', `${local}.json`)]: `${JSON.stringify(effects)}\n`})};
  for (const [f, text] of Object.entries(files)) { mkdirSync(dirname(f), {recursive: true}); writeFileSync(f, text); }
  // A form of its own whose cases this tool does not write is named, with why: its cases are written by hand.
  return {ok: true, kind: entry.kind, files: Object.keys(files).map((f) => relative(ROOT, f) || f), ...(skipped.length && {cases_not_written: skipped})};
}

// ---- the check ------------------------------------------------------------------------------------------------------

/** `entry` with its forms renamed by `names` (old -> new), in howtos too. */
function renamed(entry, names) {
  const e = structuredClone(entry);
  e.forms = Object.fromEntries(Object.entries(e.forms ?? {}).map(([n, f]) => [names[n] ?? n, f]));
  for (const h of Object.values(e.howtos ?? {})) for (const st of h.steps ?? []) if (st.form in names) st.form = names[st.form];
  return e;
}

/** How a hand-written entry differs from a generated one apart from form names and key order: a list of lines, empty
 *  when they are the same. `names` (generated form -> hand-written form) is set for each form matched by its body. */
export function differences(generated, written, names = {}) {
  const out = [];
  const gen = {...generated};
  delete gen.from;
  const left = new Map(Object.entries(written.forms ?? {}).map(([n, f]) => [canonical(f), n]));
  for (const [n, f] of Object.entries(gen.forms)) {
    const k = canonical(f);
    if (left.has(k)) { names[n] = left.get(k); left.delete(k); }
  }
  const a = renamed(gen, names);
  for (const key of new Set([...Object.keys(a), ...Object.keys(written)])) {
    if (key === 'forms') {
      for (const f of new Set([...Object.keys(a.forms), ...Object.keys(written.forms ?? {})])) {
        if (canonical(a.forms[f]) !== canonical(written.forms?.[f])) out.push(`forms.${f}: ${f in a.forms ? (f in (written.forms ?? {}) ? 'differs' : 'only in the expansion') : 'only in the written entry'}`);
      }
    } else if (canonical(a[key]) !== canonical(written[key])) {
      const sub = isObj(a[key]) && isObj(written[key]) ? [...new Set([...Object.keys(a[key]), ...Object.keys(written[key])])].filter((k) => canonical(a[key][k]) !== canonical(written[key][k])) : [];
      out.push(`${key}${sub.length ? `: ${sub.join(', ')}` : ''} differs`);
    }
  }
  return out;
}

/** Every short file against its entry. Returns one row per short file, and one per generated entry whose short file
 *  is gone: {file, kind, entry, mode: "generated" | "hand-written", names, differences}. */
export function check({activities = ACTIVITIES_DIR, kinds = KINDS_DIR} = {}) {
  const library = loadDir(kinds).map((f) => ({f, text: readFileSync(f, 'utf8')})).map(({f, text}) => {
    try { return {f, text, e: JSON.parse(text)}; } catch { return {f, text, e: null}; }
  }).filter((x) => isObj(x.e));
  const rows = [];
  const shorts = existsSync(activities) ? loadDir(activities) : [];
  const seen = new Set();
  for (const file of shorts) {
    const name = relative(ROOT, file);
    const {entry, errors} = expandFile(file, {activities});
    if (errors.length) { rows.push({file: name, differences: errors.map((e) => `${e.path}: ${e.reason}`)}); continue; }
    const mine = library.find((x) => x.e.from === entry.from) ?? library.find((x) => x.e.kind === entry.kind);
    if (!mine) { rows.push({file: name, kind: entry.kind, differences: [`no entry of ${entry.kind} under ${relative(ROOT, kinds)}; write it with --out`]}); continue; }
    seen.add(mine.f);
    if (mine.e.from !== undefined) {
      const diff = mine.text === entryText(entry) ? [] : [`${relative(ROOT, mine.f)} is not the expansion of ${name}; write it again with --out`];
      rows.push({file: name, kind: entry.kind, entry: relative(ROOT, mine.f), mode: 'generated', differences: diff});
    } else {
      const names = {};
      rows.push({file: name, kind: entry.kind, entry: relative(ROOT, mine.f), mode: 'hand-written', names, differences: differences(entry, mine.e, names)});
    }
  }
  for (const x of library) if (x.e.from !== undefined && !seen.has(x.f)) rows.push({file: x.e.from, kind: x.e.kind, entry: relative(ROOT, x.f), differences: [`its short file ${x.e.from} is gone or names another kind`]});
  return rows;
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const flag = (k) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : undefined; };
  if (args.includes('--check')) {
    const rows = check();
    for (const r of rows) console.log(JSON.stringify(r));
    process.exitCode = rows.some((r) => r.differences.length) ? 1 : 0;
  } else {
    const file = args.find((a, i) => !a.startsWith('--') && !(i > 0 && args[i - 1].startsWith('--')));
    if (!file) {
      console.log(JSON.stringify({error: 'usage: node tools/entry/activity.mjs <file> [--out <dir>] [--cases <dir>] | --check'}));
      process.exitCode = 2;
    } else if (flag('out')) {
      const r = write(file, {out: resolve(flag('out')), cases: flag('cases') ? resolve(flag('cases')) : CASES_DIR});
      console.log(JSON.stringify(r));
      process.exitCode = r.ok ? 0 : 1;
    } else {
      const {entry, errors} = expandFile(file);
      if (errors.length) { console.log(JSON.stringify({file: basename(file), errors})); process.exitCode = 1; } else process.stdout.write(entryText(entry));
    }
  }
}
