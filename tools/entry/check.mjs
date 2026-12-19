#!/usr/bin/env node
// The check gate (Soul Actions SA-P2, #2862): one command says whether an entry is valid, cheap and names no engine.
//
//   node tools/entry/check.mjs [check] [<family> | <folder> | <file>...]    (no argument: every entry under content/kinds)
//
// A family is a folder of content/kinds. Prints one JSON line per file with its findings, then a summary line, and
// exits 1 if any entry has a finding. Each finding is {rule, form, field, path, reason, fix}: the rule broken, the
// form and field at fault, and the smallest change that passes. Everything the format (format.mjs) already refuses
// is reported under the rule it breaks; the rules the format cannot see are checked here. Nothing here reads a
// float or a clock, and nothing here names a part of today's engine. Rules, and which the format already makes
// impossible to break: docs/soul-actions/entry-format.md ("The check gate").
import { isMain as isMainModule } from '../lib/is-main.mjs';
import {existsSync, readFileSync} from 'node:fs';
import {join, relative} from 'node:path';
import { fileURLToPath } from 'node:url';
import * as F from './format.mjs';
import {crewGripFault, reachFindings, seatFindings} from './reach.mjs';
import {KIT_ROLES} from '../../packages/generators/src/kit.ts';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
export const KINDS_DIR = join(ROOT, 'content/kinds');

/** Kinds that stood without crew grips when the rule came (#8802), by name: the list only gets shorter (its ceiling: motion.test.mjs). */
const GRIPLESS = JSON.parse(readFileSync(new URL('./cases/no-crew-grips.json', import.meta.url), 'utf8'));
export const NO_CREW_GRIPS = Object.freeze([...GRIPLESS.end_grips_to_come, ...GRIPLESS.taller_than_wide]);

export const RULES = Object.freeze({
  exact: 'needs are plain data and exact: no float, nothing in ticks',
  targets: 'the act names every thing: a named argument, a ranked fallback or a described target from the closed list',
  makes: 'nothing is made from nothing, and a made thing appears where its form names',
  'engine-names': 'no step, need or effect names an engine verb, file or field',
  'no-waiting': 'no form waits for a time or a condition',
  bounded: 'state is bounded and counted at its maximum',
  'way-out': 'every chain of needs has a way out that needs nothing',
  moves: 'every kind says how it moves and how long it lasts loose',
  crew: 'a kind that says two Souls move it has grips a crew can lift it by',
  card: 'every kind has a card: one line of purpose, at most 80 characters',
  'no-labels': 'no card carries a label such as "quiet" or "cosy"',
  shape: 'the entry is well formed (the format\'s own rules)',
  hatch: 'a code hatch is for what no declared form can say: it reads two or more fields, and a kind has at most four',
  refs: 'every kind it refers to is loaded, and kinds do not refer to each other in a circle',
  drawn: 'every part its shape gives a role has a role the page\'s kit draws (KIT_ROLES)',
  reach: 'a body reaches every place a hand puts at or takes from, from a stand point or seat of its kind',
});

/** What "cheap" means, counted at the maximum. A kind over any of these is refused before it runs. */
// A body's family (owner `family`) holds every move a Soul can make anywhere, and cannot be split (a body has one family:
// replica's kinds::entry::family_forms), so it may hold more forms than a thing (0.134 B2).
export const BUDGET = Object.freeze({stateBytes: 9216, linkEdges: 1024, forms: 32, familyForms: 48, parts: 64, perForm: 16, hatches: 4});
const BYTES = {bool: 1, enum: 1, int: 8, duration: 8, text: 8};
const LINK_EDGE_BYTES = 8;

const CARD_MOST = 80;
const ROLES = new Set(KIT_ROLES);
const ENGINE_WORDS = new Set(['engine', 'server', 'mars', 'wire', 'tick', 'ticks', 'eden', 'mjs', 'json', 'glb', 'ts', 'js', 'file', 'path', 'api', 'rpc', 'cmd', 'sim']);
const TIME_WORDS = new Set(['hour', 'hours', 'noon', 'midnight', 'daily', 'weekly', 'weekday', 'clock', 'dawn', 'dusk', 'morning', 'evening', 'sunrise', 'sunset', 'oclock', 'am', 'pm']);
const LABEL_WORDS = ['quiet', 'cosy', 'cozy', 'calm', 'peaceful', 'lively', 'busy', 'bustling', 'crowded', 'lonely', 'relaxing', 'romantic', 'comfy', 'charming', 'popular', 'boring', 'cheerful', 'gloomy'];
const LABEL = new RegExp(`\\b(${LABEL_WORDS.join('|')})\\b`, 'i');
const isObj = v => v !== null && typeof v === 'object' && !Array.isArray(v);
const isArg = v => isObj(v) && typeof v.arg === 'string';
const tokens = s => String(s).toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);

/** Where a finding sits: `forms.<form>.…` gives the form; the last name on the path is the field. */
function where(path) {
  const m = /^forms\.([^.]+)/.exec(path);
  const last = path.split('.').filter(p => !/^\d+$/.test(p)).at(-1) ?? '';
  return {form: m ? m[1] : null, field: last};
}

function classify({path, reason: r}) {
  if (/floating-point|ticks/.test(r) || /(^|[_.])ticks?($|[_.])/i.test(path)) return 'exact';
  if (/closed list/.test(r)) return 'engine-names';
  if (/pause of a stated length/.test(r)) return 'no-waiting';
  if (/\.into$/.test(path)) return 'makes';
  if (/is not in takes|\.takes\.|\.select\.|names a point or slot|names a slot of this kind, or an argument|must be of type/.test(path + ' ' + r)) return 'targets';
  if (/\.needs\./.test(path)) return 'exact';
  return 'shape';
}

function finding(e) {
  const not = /^not a value of field "([^"]+)"/.exec(e.reason);
  const fix = e.reason.includes("; ") ? e.reason.split("; ")[1] : not ? `use a value that field "${not[1]}" declares, or add it to the field's values` : `make it ${e.reason}`;
  return {rule: classify(e), ...where(e.path), path: e.path, reason: e.reason, fix};
}

/** Findings of rules the format cannot see, from a parsed and format-valid entry. */
function rules(entry) {
  const out = [];
  const add = (rule, path, reason, fix) => out.push({rule, ...where(path), path, reason, fix});
  const state = entry.state ?? {}, links = entry.links ?? {}, forms = entry.forms ?? {};

  // engine-names: a name borrowed from today's engine. The closed lists are the format's; this catches the open
  // names an entry chooses itself.
  const named = (path, s) => { const bad = tokens(s).find(t => ENGINE_WORDS.has(t)); if (bad) add('engine-names', path, `"${s}" uses "${bad}", a word of today's engine`, `rename it for what it means in the world, without "${bad}"`); };
  for (const sec of ['state', 'links', 'points', 'slots', 'forms']) for (const k of Object.keys(entry[sec] ?? {})) named(`${sec}.${k}`, k);
  for (const [fn, f] of Object.entries(forms)) {
    for (const [i, s] of (f.steps ?? []).entries()) if (typeof s.move === 'string') named(`forms.${fn}.steps.${i}.move`, s.move);
    for (const [i, e] of (f.effects ?? []).entries()) if (typeof e.event === 'string') named(`forms.${fn}.effects.${i}.event`, e.event);
    for (const k of Object.keys(f.takes ?? {})) named(`forms.${fn}.takes.${k}`, k);
  }

  const isBody = entry.kind === BODY_KIND || isObj(links.soul);
  const howtoArgs = (fn) => new Set(Object.values(entry.howtos ?? {}).flatMap(h => h?.steps ?? []).filter(s => s?.form === fn && isObj(s.args)).flatMap(s => Object.keys(s.args)));
  for (const [fn, f] of Object.entries(forms)) {
    const p = `forms.${fn}`;
    // targets: an argument that picks a thing or a slot is described with the list its type needs, and is used.
    const used = new Set(JSON.stringify([f.needs, f.steps, f.effects, f.hatch?.reads]).match(/"arg":"[^"]+"/g)?.map(s => s.slice(7, -1)));
    for (const [an, a] of Object.entries(f.takes ?? {})) {
      const wantOf = a.type === 'slot' ? 'free_slots' : a.type === 'thing' ? 'things' : null;
      if (a.select && wantOf && a.select.of !== wantOf) add('targets', `${p}.takes.${an}.select.of`, `argument "${an}" is a ${a.type} but its selector picks ${a.select.of}`, `set select.of to "${wantOf}"`);
      if (!used.has(an)) add('targets', `${p}.takes.${an}`, `argument "${an}" is taken but nothing in the form uses it`, `use {"arg": "${an}"} in a need, step or effect, or remove it`);
      // ... and an agent can fill it from published facts (#8533): a count from a how-to step's value or a choice list,
      // a thing or a slot from a selector or a choice list. A body's own moves (their counts are the Soul's) are not
      // offers on a thing; a duration is a time the agent picks (a calendar entry's start).
      if (f.starts !== 'act' || isBody || Array.isArray(a.of) || a.select) continue;
      if (a.type === 'count' && !howtoArgs(fn).has(an)) add('targets', `${p}.takes.${an}`, `no how-to step gives "${an}" a value, so an agent has no published count to send`, `add a how-to step {"form": "${fn}", "args": {"${an}": <a count>}}, or list its choices in "of"`);
      if (a.type === 'thing' || a.type === 'slot') add('targets', `${p}.takes.${an}`, `argument "${an}" is a ${a.type} with no selector and no choices, so an agent has no published ${a.type} to send`, `add "select" (its kind and where it is, such as "in": "held") or list its choices in "of"`);
    }
    // makes: a create is paid for in its own form (something is removed, or a field the form needed is spent). A stock's
    // take form is paid by its count, which the engine lowers by one in the same batch (SA-F12): the format forbids it
    // setting the count itself.
    (f.effects ?? []).forEach((e, i) => {
      if (e.change !== 'create') return;
      const spent = Object.values(isObj(entry.stock) ? entry.stock : {}).some(s => isObj(s) && s.take === fn && s.kind === e.kind)
        || f.effects.some(x => x.change === 'remove') || f.effects.some(x => x.change === 'set' && (f.needs ?? []).some(n => n.need === 'state' && !n.link && !n.of && n.field === x.field));
      if (!spent) add('makes', `${p}.effects.${i}`, `creates ${e.kind} and pays for nothing`, 'add a remove effect for what it is made from, or a set of a field the form needs (spending it)');
    });
    // no-waiting: a timer that arms its own form again waits on a condition by polling; a name that counts a time of day.
    if (f.starts === 'timer' && (f.effects ?? []).some(x => x.change === 'timer' && x.form === fn)) add('no-waiting', `${p}.effects`, 'a timer form that arms itself again waits on a condition by polling', 'end the form, or make a different form the next one');
    for (const t of tokens(fn)) if (TIME_WORDS.has(t)) add('no-waiting', p, `"${fn}" names a time of day ("${t}"); times are the agent's, schedules are SA-F16's`, 'name the form for what it does');
    for (const k of ['needs', 'steps', 'effects']) if ((f[k]?.length ?? 0) > BUDGET.perForm) add('bounded', `${p}.${k}`, `${f[k].length} ${k}, more than ${BUDGET.perForm}`, `split the form so each has at most ${BUDGET.perForm} ${k}`);
  }
  // drawn (#8251): the kit refuses a def whose shape names a role it does not know (`def.invalid`), so the thing is not drawn
  (entry.looks?.shape?.shapes ?? []).forEach((s, i) => {
    if (isObj(s) && s.role !== undefined && !ROLES.has(s.role)) add('drawn', `looks.shape.shapes.${i}.role`, `"${s.role}" is not a role of the page's kit, which refuses the shape`, 'use a role of KIT_ROLES (packages/generators/src/kit.ts) that fits the part, or add one there');
  });
  // reach (#8405): the world's own rules for a put or a take (sim slots/hand_places.rs) and for a seat (SEATDEF), before the kind lands
  for (const r of [...reachFindings(entry), ...seatFindings(entry)]) add('reach', r.path, r.reason, r.fix);
  for (const fname of Object.keys(state)) for (const t of tokens(fname)) if (TIME_WORDS.has(t)) add('no-waiting', `state.${fname}`, `"${fname}" names a time of day ("${t}")`, 'a schedule is SA-F16\'s; name the field for what it holds');

  // bounded: every link type says how many edges it holds, and state at its maximum is within the budget.
  let edges = 0;
  for (const [ln, l] of Object.entries(links)) { if (l.most === undefined) add('bounded', `links.${ln}.most`, `link "${ln}" has no most, so its count is unbounded`, 'set most to a whole number above zero'); else edges += l.most; }
  if (edges > BUDGET.linkEdges) add('bounded', 'links', `links at their maximum hold ${edges} edges, over ${BUDGET.linkEdges}`, 'lower a link\'s most');
  const bytes = stateBytes(entry);
  if (bytes > BUDGET.stateBytes) add('bounded', 'state', `state at its maximum is ${bytes} bytes, over ${BUDGET.stateBytes}`, 'drop a field or make a field smaller');
  const formsMost = entry.owner === 'family' ? BUDGET.familyForms : BUDGET.forms;
  if (Object.keys(forms).length > formsMost) add('bounded', 'forms', `${Object.keys(forms).length} forms, over ${formsMost}`, 'split the kind');
  const parts = Object.keys(entry.points ?? {}).length + Object.keys(entry.slots ?? {}).length;
  if (parts > BUDGET.parts) add('bounded', 'points', `${parts} points and slots, over ${BUDGET.parts}`, 'drop some, or split the kind');

  wayOut(entry, add);

  // hatch: the hatch must not become a way round the closed lists. A function of one field is a state need or a set, which a
  // declared form says; a hatch that only reads and answers one thing is refused with that pointer.
  const hatches = F.hatchesOf(entry);
  if (hatches.length > BUDGET.hatches) add('hatch', 'forms', `${hatches.length} hatches, over ${BUDGET.hatches}`, 'express the rest with declared forms, or split the kind');
  for (const h of hatches) {
    const p = `forms.${h.form}.hatch`;
    if (h.reads.length < 2) add('hatch', `${p}.reads`, `reads only ${h.reads.length === 1 ? JSON.stringify(h.reads[0]) : 'nothing'}; a function of one value is a state need (is, not, at_least, at_most) or a set effect`, 'write the form with a need or an effect and drop the hatch');
    if (h.answers === 'verdict' && h.reads.every(r => 'field' in r && entry.state?.[r.field]?.type === 'bool')) add('hatch', `${p}.answers`, 'a verdict over bool fields only is a list of state needs', 'write each field as a state need and drop the hatch');
  }

  // moves: a thing says how it moves and how long it lasts loose (SA-F10, sections 18 and 19), whether or not it can be carried.
  if (entry.owner === 'thing') {
    if (entry.motion === undefined) add('moves', 'motion', 'the kind does not say how it moves', `add "motion": {"how": "<one of ${F.MOTIONS.join(', ')}>"}`);
    if (entry.loose === undefined) add('moves', 'loose', 'the kind does not say how long it lasts loose', 'add "loose": {"ever": true}, or {"us": <microseconds>} for a stated time');
  }

  // crew (#8802): what says two Souls move it can be lifted by them, as the world reads a load; else it answers `lift-not-a-load`.
  if (entry.owner === 'thing' && entry.motion?.how === 'two_souls') {
    const f = crewGripFault(entry), listed = NO_CREW_GRIPS.includes(entry.kind);
    if (f && !listed) add('crew', f.path, f.reason, f.fix);
    if (!f && listed) add('crew', 'points', 'a crew can lift it now, and it is still listed as having no grips', 'take it out of tools/entry/cases/no-crew-grips.json');
  }

  // card: a kind has one line of purpose, short enough to read at a glance.
  if (entry.card === undefined) add('card', 'card', 'the kind has no card', 'add "card": {"text": "<key>"} naming a text entry that says what it is for, in one line');
  else if (typeof entry.text?.[entry.card.text] === 'string' && [...entry.text[entry.card.text]].length > CARD_MOST) add('card', `text.${entry.card.text}`, `the card is ${[...entry.text[entry.card.text]].length} characters, over ${CARD_MOST}`, `shorten it to at most ${CARD_MOST} characters: what it is and what can be done`);

  // no-labels: the card is facts, not a mood.
  const card = entry.text?.[entry.card?.text];
  const label = typeof card === 'string' && LABEL.exec(card);
  if (label) add('no-labels', `text.${entry.card.text}`, `the card says "${label[1]}", a label`, `cut "${label[1]}" and say the facts: what it has and what can be done`);
  return out;
}

/** Every chain of needs has a way out. A form is reachable when the state its needs ask for can be reached from the
 *  defaults through reachable forms (a timer form also needs a reachable form to arm it). A field something outside
 *  must set (no form sets it, or a declared value no form of this kind sets) is open: any value can come. */
function wayOut(entry, add) {
  const state = entry.state ?? {}, forms = entry.forms ?? {}, links = entry.links ?? {};
  const setters = {}, linkers = {};
  // A field or value argument stands for each of its choices (the form's own closed list); any other argument for any value.
  const choices = (f, v) => isArg(v) && Array.isArray(f.takes?.[v.arg]?.of) ? f.takes[v.arg].of : null;
  const fieldsOf = (f, v) => choices(f, v) ?? [v];
  const valuesOf = (f, v) => choices(f, v)?.map(x => JSON.stringify(x)) ?? [isArg(v) ? '*' : JSON.stringify(v)];
  for (const f of Object.values(forms)) for (const e of f.effects ?? []) {
    if (e.change === 'set') for (const x of fieldsOf(f, e.field)) for (const v of valuesOf(f, e.to)) (setters[x] ??= new Set()).add(v);
    if (e.change === 'link') linkers[e.link] = true;
  }
  const reach = {}, open = new Set();
  for (const [n, fd] of Object.entries(state)) {
    reach[n] = new Set([JSON.stringify(fd.default)]);
    const s = setters[n];
    if (!s || s.has('*') || (fd.type === 'enum' && fd.values.some(v => !s.has(JSON.stringify(v)) && v !== fd.default))) open.add(n);
  }
  const linked = new Set(Object.keys(links).filter(l => !linkers[l]));
  const armed = new Set(), on = new Set();
  const ok = (n, f) => {
    if (n.need === 'state' && (n.link || n.of)) return true; // another node's field (its place, a named thing) is set from outside
    if (n.need === 'state') return fieldsOf(f, n.field).some(field => {
      if (open.has(field) || !reach[field]) return true;
      const v = 'is' in n ? n.is : n.not;
      if (isArg(v)) return true;
      const j = JSON.stringify(v);
      return 'is' in n ? reach[field].has(j) : [...reach[field]].some(x => x !== j);
    });
    // any of several fields differs from a value: one of them can be made something else
    if (n.need === 'any') return (n.fields ?? []).some(field => open.has(field) || !reach[field] || [...reach[field]].some(x => x !== JSON.stringify(n.not)));
    return n.need === 'linked' ? linked.has(n.link) : true;
  };
  for (let changed = true; changed;) {
    changed = false;
    for (const [fn, f] of Object.entries(forms)) {
      if (on.has(fn) || (f.starts === 'timer' && !armed.has(fn)) || (isObj(f.who) && !linked.has(f.who.link)) || !(f.needs ?? []).every(n => ok(n, f))) continue;
      on.add(fn); changed = true;
      for (const e of f.effects ?? []) {
        if (e.change === 'set') for (const x of fieldsOf(f, e.field)) if (reach[x]) for (const v of valuesOf(f, e.to)) reach[x].add(v);
        if (e.change === 'link') linked.add(e.link);
        if (e.change === 'timer') armed.add(e.form);
      }
    }
  }
  // #8186: a form for its holder needs a way to come to hold the thing: a form of its own that puts it in the actor's hand
  // (a take), or, for a vehicle, a drive seat a body can take (its holder is whoever sits there, replica's who_may).
  const takes = Object.values(forms).some(f => (f.effects ?? []).some(e => e?.change === 'reparent' && e.what === 'this' && e.into === 'actor_hand'));
  const drive = entry.vehicle?.drive, seat = typeof drive === 'string' && entry.slots?.[drive]?.admits === 'body';
  if (entry.owner === 'thing' && !takes && !seat) {
    for (const [fn, f] of Object.entries(forms)) {
      if (f.who === 'holder' && (f.starts ?? 'act') === 'act') add('way-out', `forms.${fn}.who`, `"${fn}" is for whoever holds it, and nothing this kind offers puts it in a hand`, 'add a take: {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}], "steps": [{"step": "take"}], "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}');
    }
  }
  for (const [fn, f] of Object.entries(forms)) {
    if (on.has(fn)) continue;
    const i = (f.needs ?? []).findIndex(n => !ok(n, f));
    if (f.starts === 'timer' && !armed.has(fn)) add('way-out', `forms.${fn}`, 'a timer form that no reachable form arms', `add a timer effect for "${fn}" to a form that can be done`);
    else if (isObj(f.who) && !linked.has(f.who.link)) add('way-out', `forms.${fn}.who`, `needs the link "${f.who.link}" and nothing reachable makes it`, 'link it in a form that needs nothing');
    else if (i >= 0) { const n = f.needs[i]; add('way-out', `forms.${fn}.needs.${i}`, `needs ${n.need} ${isArg(n.field) ? `{arg: ${n.field.arg}}` : n.field ?? n.fields?.join('|') ?? n.link ?? ''} that only forms stuck behind this need can bring about`, 'let a form that needs nothing bring it about, or make the default what the need asks'); }
  }
}

/** State at its maximum, in bytes. format.mjs's own count (`stateAtMax`, SA-F6a) is used when it exists. */
function stateBytes(entry) {
  if (typeof F.stateAtMax === 'function') {
    // SA-F6a's count: whole values with every list at its maximum, and children. Counted as 8 bytes each, plus the link edges.
    const r = F.stateAtMax(entry);
    if (isObj(r) && Number.isFinite(r.values)) return (r.values + (r.children ?? 0)) * 8 + Object.values(entry.links ?? {}).reduce((a, l) => a + (l.most ?? 0) * LINK_EDGE_BYTES, 0);
  }
  let n = 0;
  for (const fd of Object.values(entry.state ?? {})) n += BYTES[fd.type] ?? 8;
  for (const l of Object.values(entry.links ?? {})) n += (l.most ?? 0) * LINK_EDGE_BYTES;
  return n;
}

/** Check one entry's text. */
export function checkText(text) {
  const {entry, errors} = F.parseEntry(text);
  if (!entry) return {entry, findings: errors.map(finding)};
  const findings = [...errors, ...F.validateEntry(entry)].map(finding);
  if (!findings.length) findings.push(...rules(entry));
  return {entry, findings};
}

/** A `create` that sets the made thing's fields: each is a field of the made kind, and each value (or each choice of a
 *  value argument) a value of it. A text, list, schedule or timed field is set its own way, never at the bench. */
export function madeFields(entry, loaded) {
  const out = [];
  for (const [fn, f] of Object.entries(entry.forms ?? {})) (f.effects ?? []).forEach((e, i) => {
    if (e.change !== 'create' || !Array.isArray(e.set)) return;
    const made = loaded.get(e.kind);
    if (!made) return;
    e.set.forEach((x, j) => {
      const path = `forms.${fn}.effects.${i}.set.${j}`, def = made.state?.[x.field];
      const add = reason => out.push({rule: 'refs', form: fn, field: x.field, path, reason, fix: `set a bool, enum or int field of ${e.kind} to one of its values`});
      if (!def) return add(`"${x.field}" is not a state field of ${e.kind}`);
      if (!['bool', 'enum', 'int'].includes(def.type)) return add(`"${x.field}" of ${e.kind} is ${def.type}; a bench sets a bool, enum or int field`);
      const values = isObj(x.to) ? f.takes?.[x.to.arg]?.of ?? [] : [x.to];
      for (const v of values) {
        const ok = def.type === 'bool' ? typeof v === 'boolean' : def.type === 'enum' ? def.values?.includes(v) : Number.isSafeInteger(v) && (def.min === undefined || v >= def.min) && (def.max === undefined || v <= def.max);
        if (!ok) add(`${JSON.stringify(v)} is not a value of "${x.field}" of ${e.kind}`);
      }
    });
  });
  return out;
}

/** The body's own kind: a role's part is one of its forms (#6592). */
export const BODY_KIND = 'eden:humanoid';

/** A role's part (#6592): its act is a form of the body's kind that takes nothing, or only counts, so nobody has to
 *  choose a thing or a place for a Soul. */
export function roleParts(entry, loaded) {
  const out = [], body = loaded.get(BODY_KIND);
  for (const [name, r] of Object.entries(entry.roles ?? {})) {
    // #8301: a part on this kind's own form is checked with the entry's forms (format.mjs)
    if (name === 'now' || !r?.part || r.part.on === 'this') continue;
    const path = `roles.${name}.part.act`, act = r.part.act;
    const add = reason => out.push({rule: 'refs', form: null, field: name, path, reason, fix: `name a form of ${BODY_KIND} that takes no argument or only counts (dance, clap, cheer, wave, ...)`});
    if (!body) { add(`refers to ${BODY_KIND}, which is not loaded`); continue; }
    const form = body.forms?.[act];
    if (!form) { add(`"${act}" is not a form of ${BODY_KIND}`); continue; }
    const other = Object.entries(form.takes ?? {}).filter(([, t]) => t?.type !== 'count').map(([a, t]) => `${a} (${t?.type})`);
    if (other.length) add(`"${act}" of ${BODY_KIND} takes ${other.join(', ')}: a part takes no thing or place`);
  }
  return out;
}

/** Check files. Kinds an entry refers to are looked for among `all`, so one family can refer to another. */
export function checkFiles(files, all = files) {
  const rows = files.map(file => ({file, ...checkText(readFileSync(file, 'utf8'))}));
  const loaded = new Map();
  for (const f of all) {
    const r = rows.find(x => x.file === f) ?? checkText(readFileSync(f, 'utf8'));
    if (r.entry && !r.findings.length) loaded.set(r.entry.kind, r.entry);
  }
  for (const r of rows) {
    if (!r.entry || r.findings.length) continue;
    for (const k of F.kindRefs(r.entry)) if (!loaded.has(k)) r.findings.push({rule: 'refs', form: null, field: 'kind', path: 'forms', reason: `refers to ${k}, which is not loaded`, fix: `add ${k} under content/kinds, or name a kind that exists`});
    r.findings.push(...madeFields(r.entry, loaded));
    r.findings.push(...roleParts(r.entry, loaded));
  }
  try { F.hashKinds([...loaded.values()].filter(e => F.kindRefs(e).every(k => loaded.has(k)))); } catch (e) {
    const names = new Set(e.message.match(/[a-z][a-z0-9-]*:[a-z][a-z0-9_]*/g) ?? []);
    for (const r of rows) if (r.entry && names.has(r.entry.kind)) r.findings.push({rule: 'refs', form: null, field: 'kind', path: 'forms', reason: e.message, fix: 'break the circle: one of the kinds stops naming the other'});
  }
  return rows;
}

const isMain = isMainModule(import.meta.url);
// `entry prove <family>` runs every gate that needs no engine (prove.mjs, SA-P8).
if (isMain && process.argv[2] === 'prove') import('./prove.mjs').then(m => { process.exitCode = m.main(process.argv.slice(3)); });
// `entry run <family> --world <address>` drives a world from outside through the family's cases (run.mjs, SA-P3a).
else if (isMain && process.argv[2] === 'run') import('./run.mjs').then(async m => { process.exitCode = await m.main(process.argv.slice(3)); });
// `entry find <family> --goal "..."` gives a real model only a goal and reports what it found and did (find.mjs, SA-P7).
else if (isMain && process.argv[2] === 'find') import('./find.mjs').then(async m => { process.exitCode = await m.main(process.argv.slice(3)); });
else if (isMain) {
  const args = process.argv.slice(2).filter((a, i) => !(i === 0 && a === 'check'));
  const all = F.loadDir(KINDS_DIR);
  const resolve = a => existsSync(a) ? F.loadDir(a) : existsSync(join(KINDS_DIR, a)) ? F.loadDir(join(KINDS_DIR, a)) : null;
  const missing = args.find(a => !resolve(a));
  if (missing) { console.log(JSON.stringify({error: `no such family, folder or file: ${missing}`})); process.exit(2); }
  const files = args.length ? args.flatMap(resolve) : all;
  const rows = checkFiles(files, [...new Set([...all, ...files])]);
  let bad = 0;
  for (const r of rows) { if (r.findings.length) bad++; console.log(JSON.stringify({file: relative(ROOT, r.file), kind: r.entry?.kind, ok: !r.findings.length, ...(r.entry && F.hatchesOf(r.entry).length ? {hatches: F.hatchesOf(r.entry).length, waiting_for_engine: true} : {}), findings: r.findings})); }
  const hatches = rows.reduce((n, r) => n + (r.entry ? F.hatchesOf(r.entry).length : 0), 0);
  console.log(JSON.stringify({checked: rows.length, refused: bad, ok: bad === 0, hatches, waiting_for_engine: rows.filter(r => r.entry && F.hatchesOf(r.entry).length).length}));
  process.exitCode = bad ? 1 : 0;
}
