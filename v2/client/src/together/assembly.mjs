// A big assembly near, in a few plain lines (E303, #5433; E101.3 of #5415): a building of 26 places would flood
// `look`'s `to_join` (at most four lines) or hide what can be done now, so `look` says it in one count line and the
// places that wait on nothing and that no crew is bringing, nearest loose part first, each ending in its exact command;
// `look <assembly id>` prints every place. Facts only, from the copy's rows: what fills a place, what it takes and how
// many hands carry that, what the world says it waits on (`F_WAITS`, through `./members.mjs` `slotsCard`), the crew
// bringing it (`F_GOAL`), the loose parts no crew has named (`F_LOAD`), and which standing parts are braced
// (`F_BRACED`), shown only where the world states it. Nothing is ranked or advised.
//
//   deck row (<id>, 6 m): 9 of 26 places filled, 3 can be filled now, 1 being brought: `look <id>`
//   you hold frame_3 of deck row (<id>) with Bo: not braced: it stands only while held: `look <id>`
//   beam_2_low_l of deck row: a deck beam, 2 hands, a loose one 4 m away (<id>): `carry open <id> --to <id> beam_2_low_l`

import { crewNeeds, isCrew } from '../carry/carry.mjs';
import { nameIn, slotsCard } from './members.mjs';

const plainKind = (k) => String(k ?? '').split('@')[0];
const local = (v) => String(v ?? '').replace(/^[^:]*:/, '');
const metresText = (m) => `${m < 10 ? Math.round(m * 10) / 10 : Math.round(m)} m`;
const handsText = (n) => `${n} ${n === 1 ? 'hand' : 'hands'}`;
const a = (what) => `${/^[aeiou]/i.test(what) ? 'an' : 'a'} ${what}`;
/** How far an assembly or a loose part may be for `look` to list it, metres (`./join.mjs` `JOIN_NEAR_M`). */
const NEAR_M = 40;

/** Whether a kind's entry stands (a frame): one of its join points counts toward a brace (E101.1). */
export const standing = (entry) => Object.values(entry?.points ?? {}).some((p) => typeof p?.brace === 'string');

/**
 * The assemblies near this Soul (`cards`: [{row, card, entry}], `slotsCard` of each), nearest first, each with its
 * counts and the places listed under it: the empty places the world says wait on nothing (`can_seat: now`) that no
 * crew is bringing, each with the nearest loose part that fits: not in an assembly (a node the world states waits for)
 * or one of this one's kind, nor in a crew or a body's hands, nor the load a crew has named (`claimed`), within
 * `within` metres; no part is named twice, so the places go nearest part first and a place no loose part fits is not
 * listed. Unfinished assemblies first, then built ones, nearest first.
 * → [{bay, m, filled, all, can, now, bringing, places: [{slot, takes, hands, part, pm}]}]
 */
export function wantedNear(rows, cards, { metres, entryOf, kinds = {}, claimed = new Set(), within = NEAR_M }) {
  const out = [];
  for (const { row, card, entry } of cards) {
    const m = metres(row.id);
    if (!card?.slots || !(m <= within)) continue;
    const c = countsOf(card);
    const takes = new Map(c.can.map((s) => [s.slot, new Set((entry.slots[s.slot]?.kinds ?? []).map(plainKind))]));
    const fits = new Set([...takes.values()].flatMap((t) => [...t]));
    const kindOf = (r) => plainKind(r.entry ?? r.kind), mine = kindOf(row);
    const loose = (up) => !up || (!isCrew(up.kind) && !(up.waits instanceof Map) && up.soul === undefined && kindOf(up) !== mine);
    const parts = [...rows.values()].filter((r) => fits.has(kindOf(r)) && r.parent !== row.id && loose(rows.get(r.parent)) && !claimed.has(r.id))
      .map((r) => ({ r, pm: metres(r.id) })).filter((x) => x.pm <= within).sort((a, b) => a.pm - b.pm);
    const open = [...c.can], places = [];
    for (const { r, pm } of parts) {
      const k = open.findIndex((s) => takes.get(s.slot).has(kindOf(r)));
      if (k < 0) continue;
      const [s] = open.splice(k, 1);
      places.push({ slot: s.slot, takes: s.takes ?? local(r.kind).replace(/_/g, ' '), hands: crewNeeds(entryOf(r) ?? kinds[kindOf(r)]), part: r, pm });
      if (!open.length) break;
    }
    out.push({ bay: row, m, ...c, places });
  }
  return out.sort((a, b) => (a.filled === a.all) - (b.filled === b.all) || a.m - b.m);
}

/** An assembly's counts from its `slotsCard`: places filled of all, those being brought, and the places that can be
 *  filled now and that no crew is bringing (`can`, its `now` counted; `now` null when the copy holds no statement of
 *  the world's that agrees with it: nothing is guessed). */
function countsOf(card) {
  const empty = card.slots.filter((s) => s.empty), stated = empty.some((s) => s.can_seat || s.waits_on);
  const can = stated ? empty.filter((s) => s.can_seat === 'now' && !s.bringing) : [];
  return { filled: card.slots.length - empty.length, all: card.slots.length, can, now: stated ? can.length : null, bringing: empty.filter((s) => s.bringing).length };
}

/** An assembly's count line: `<name> (<id>, <m>): <filled> of <all> places filled, <n> being brought, <n> more can be
 *  filled now: \`look <id>\``; a full one says built. `m` undefined: no metres. */
export function countLine({ bay, m, filled, all, now, bringing }) {
  const at = `${bay.name ?? 'an assembly'} (${bay.id}${m === undefined ? '' : `, ${metresText(m)}`})`;
  const counts = filled === all ? `built, ${filled} of ${all} places filled`
    : `${filled} of ${all} places filled, ${bringing} being brought${now === null ? '' : `, ${now} more can be filled now`}`;
  return `${at}: ${counts}: \`look ${bay.id}\``;
}

/** A listed place's line: `<place> of <assembly>: a <part kind>, <n> hands, a loose one <m> away (<id>): \`carry open
 *  <part> --to <assembly> <place>\``. */
export const placeLine = (bay, p) => `${p.slot} of ${bay.name ?? 'the assembly'}: ${a(p.takes)}, ${handsText(p.hands)}, a loose one ${metresText(p.pm)} away (${p.part.id}): `
  + `\`carry open ${p.part.id} --to ${bay.id} ${p.slot}\``;

/** `look`'s lines for the assemblies near (`wantedNear`), at most `most`: each one's count line, then as many of its
 *  listed places as leave room for the count lines of those after it. */
export function assemblyLines(wanted, most = Infinity) {
  const out = [];
  wanted.forEach((w, k) => {
    const room = Math.max(0, most - out.length - (wanted.length - k));
    if (out.length < most) out.push(countLine(w), ...w.places.slice(0, room).map((p) => placeLine(w.bay, p)));
  });
  return out.slice(0, most);
}

/** Whether a standing part is braced, as the world states it (`F_BRACED`), in words; null where it does not. */
const bracedText = (site, n) => (site.braced instanceof Set
  ? (site.braced.has(n) ? 'braced: it stands without its holders' : 'not braced: it stands only while held') : null);

/**
 * The lines for a Soul whose crew (`crew`) holds a standing part seated in an assembly (E303.3): the assembly's count
 * line and `you hold <place> of <assembly> with <others>: braced: it stands without its holders` (its command: `carry
 * leave <crew>`), or `not braced: it stands only while held` (its command: `look <assembly>`). Null when the part is
 * no standing part seated in an assembly, or the world does not state `F_BRACED` there. `slotOf(id)`: a node's place
 * number (from 1); `metres(id)`: from this Soul; `mine`: this Soul's ids.
 */
export function holderLines(rows, crew, { slotOf, kinds, mine, metres = () => undefined }) {
  const part = crew && isCrew(crew.kind) ? rows.get(crew.parent) : null, n = part ? slotOf(part.id) : null;
  const site = n != null ? rows.get(part.parent) : null, entry = site && kinds[site.entry ?? site.kind];
  if (!site || !standing(kinds[part.entry ?? part.kind])) return null;
  const braced = bracedText(site, n), place = Object.keys(entry?.slots ?? {})[n - 1];
  if (!braced || !place) return null;
  const count = countLine({ bay: site, m: metres(site.id), ...countsOf(slotsCard(rows, site, entry, slotOf, (k) => kinds[k])) });
  const others = (crew.members ?? []).filter((x) => !mine.includes(x.body) && !mine.includes(x.soul)).map((x) => nameIn(rows, x.body, mine));
  // #5658: how many it takes to hold it standing (its entry's `hold_crew`) and how many do: with more than it takes,
  // one may let go before it is braced (the world refuses the leave that would leave it with too few).
  const need = kinds[part.entry ?? part.kind]?.state?.hold_crew?.default, have = (crew.members ?? []).length;
  const spare = !site.braced.has(n) && Number.isInteger(need) && have > need;
  const held = site.braced.has(n) || !Number.isInteger(need) ? braced : `${braced}: it takes ${need} to hold it and ${have} ${have === 1 ? 'does' : 'do'}${spare ? ', so one of you may let go' : ', so stay with it until it is braced'}`;
  const cmd = site.braced.has(n) || spare ? `carry leave ${crew.id}` : `look ${site.id}`;
  return [count, `you hold ${place} of ${site.name ?? 'the assembly'} (${site.id})${others.length ? ` with ${others.join(', ')}` : ''}: ${held}: \`${cmd}\``];
}

/**
 * `look <assembly id>`: every place of it, a line each, in the plan's order: what fills it and, for a standing part
 * where the world states it, whether it is braced; else what it takes, how many hands, and that it can be filled now
 * or what it waits on, and the crew bringing it. Null for a thing with no places for things.
 * → {assembly, id, kind, filled, status?: 'built', places: [line]}
 */
export function assemblyLook(rows, row, entry, { slotOf, kinds }) {
  const card = slotsCard(rows, row, entry, slotOf, (k) => kinds[k]);
  if (!card) return null;
  const places = card.slots.map((s, k) => {
    if (!s.empty) {
      const part = [...rows.values()].find((r) => r.parent === row.id && slotOf(r.id) === k + 1);
      const braced = part && standing(kinds[part.entry ?? part.kind]) ? bracedText(row, k + 1) : null;
      return `${s.slot}: ${s.holds}${braced ? `, ${braced}` : ''}`;
    }
    const state = s.can_seat ? 'can be filled now' : s.waits_on ? `waits on ${s.waits_on}` : null;
    return `${s.slot}: ${a(s.takes ?? 'part')}${s.hands !== undefined ? `, ${handsText(s.hands)}` : ''}${state ? `, ${state}` : ''}${s.bringing ? `; being brought by ${s.bringing}` : ''}`;
  });
  const c = countsOf(card);
  return { assembly: row.name, id: row.id, kind: row.kind, filled: `${c.filled} of ${c.all} places filled`, ...(c.filled === c.all ? { status: 'built' } : {}), places };
}
