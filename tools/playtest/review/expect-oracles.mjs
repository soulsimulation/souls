// Scenario-truth oracles (playtest round 2): a scripted request may carry `expect`, the world truth the scenario author
// read from the genesis template, and these oracles score the request against it. Code only: pass | fail | unknown with
// pointers. The scorers read the old evidence packs and went with #7806 (the review's verdict is on receipts, #7804);
// what is left validates a scenario's `expect` blocks and the words helpers the validator and the battery makers use.
//
// Script entry: { seat, atSec, channel, text, budgetSec, expect: {
//   kind: 'go' | 'find' | 'near' | 'which-way' | 'face' | 'look',
//   targets: [{ names: ['eden-bandstand', 'bandstand'], pos: [x, z], radiusM: 6, ref: 'eden-bandstand' }],  // any one counts
//   answer: { anyOf: ['violin', 'bench'], noneOf: [], minHits: 1 },   // near / look: words the reply must use
//   view: 'any' | 'out' | 'alt',  toleranceDeg: 45,  source: 'worlds/templates/… (op name)' } }
// kind → oracles: go/find → target-arrival · near → answer-names · which-way → answer-direction · face → facing ·
// look → view-used + named-in-description. Positions are world x/z (x east, z south; north is −z, as perception speaks).
// A near expect's targets[] are the place asked about; its answer words are measured from them against the genesis (H4).
import { validateJourney } from './journey-oracles.mjs';

export const EXPECT_ORACLE_IDS = ['target-arrival', 'answer-names', 'answer-direction', 'facing', 'view-used', 'named-in-description'];
export const EXPECT_KINDS = { go: ['target-arrival'], find: ['target-arrival'], near: ['answer-names'], 'which-way': ['answer-direction'], face: ['facing'], look: ['view-used', 'named-in-description'] };
const KIND_NEEDS = { go: ['targets'], find: ['targets'], near: ['answer'], 'which-way': ['targets'], face: ['targets'], look: ['answer'] };

const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const words = (s) => ` ${String(s ?? '').toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim()} `;
const o = (id, status, detail, pointers = []) => ({ id, status, detail, pointers });
const POINTS = ['north', 'north-east', 'east', 'south-east', 'south', 'south-west', 'west', 'north-west'];
const DEG = { north: 0, northeast: 45, east: 90, southeast: 135, south: 180, southwest: 225, west: 270, northwest: 315 };

/** Compass bearing in degrees (0 = north, 90 = east) from one ground point to another. */
export const bearing = (from, to) => ((Math.atan2(to[0] - from[0], -(to[1] - from[1])) * 180) / Math.PI + 360) % 360;
export const angleDiff = (a, b) => { const d = Math.abs(((a - b) % 360) + 360) % 360; return d > 180 ? 360 - d : d; };
export const compassName = (deg) => POINTS[Math.round(deg / 45) % 8];

/** Compass directions a text names, in order → [{word, deg}] ("north-east", "northeast", "north east" all count). */
export function compassWords(text) {
  const out = []; const re = /\b(north|south)[- ]?(east|west)\b|\b(north|south|east|west)(?:ward|wards|erly)?\b/gi; let m;
  while ((m = re.exec(String(text ?? '')))) { const w = (m[1] ? m[1] + m[2] : m[3]).toLowerCase(); out.push({ word: m[0], deg: DEG[w] }); }
  return out;
}

/** Does a text use any of these names? Whole words with a plural ending ("bench" matches "benches", never "cellophane"
 *  for "cello"), accents folded ("cafe" matches "café"), multi-word names across hyphens and spaces. → the names found. */
export function namesIn(text, names) {
  const T = words(String(text ?? '').normalize('NFD').replace(/[̀-ͯ]/g, ''));
  return (names ?? []).filter((n) => { const A = words(n).trim(); return A && new RegExp(` ${A.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(s|es)? `).test(T); });
}

// "can't tell" about the direction: a bare "can't tell" or one about which way / where, never "can't tell you how …".
const ABBREV = /\b(?:e\.g|i\.e|etc|approx|vs|dr|st|mt)\.$/i;
const FOLLOW_UP = /^(?:it|it['’]s|its|that|that['’]s|this|there)\b/i;
/** The sentences of an answer that name any of these names, each with a directly following "It…/That…" sentence; the
 *  whole answer when none does (H1). Abbreviations (e.g., i.e., approx.) and decimals do not end a sentence. */
export function sentencesNaming(text, names) {
  const all = [];
  for (const part of String(text ?? '').split(/(?<=[.!?\n])\s+/).map((x) => x.trim()).filter(Boolean)) {
    if (all.length && ABBREV.test(all.at(-1))) all[all.length - 1] += ` ${part}`; else all.push(part);
  }
  const keep = all.map((x) => namesIn(x, names).length > 0);
  const out = all.filter((x, i) => keep[i] || (i > 0 && keep[i - 1] && FOLLOW_UP.test(x)));
  return keep.some(Boolean) ? out : all;
}

/** Problems with one expect block (scenario validation). → [string] */
export function validateExpect(x) {
  const errs = [];
  if (!x || typeof x !== 'object') return ['expect must be an object'];
  if (x.kind === 'journey') return validateJourney(x.journey);
  if (!EXPECT_KINDS[x.kind]) errs.push(`expect.kind must be one of ${Object.keys(EXPECT_KINDS).join(', ')}`);
  for (const need of KIND_NEEDS[x.kind] ?? []) if (need === 'targets' ? !(Array.isArray(x.targets) && x.targets.length) : !(Array.isArray(x.answer?.anyOf) && x.answer.anyOf.length)) errs.push(`expect.${need === 'targets' ? 'targets[]' : 'answer.anyOf[]'} required for ${x.kind}`);
  for (const [i, t] of (x.targets ?? []).entries()) {
    if (!Array.isArray(t.names) || !t.names.length) errs.push(`targets[${i}].names[] required`);
    if (!(Array.isArray(t.pos) && t.pos.length === 2 && t.pos.every(Number.isFinite))) errs.push(`targets[${i}].pos must be [x, z]`);
    if (t.radiusM != null && !(t.radiusM > 0)) errs.push(`targets[${i}].radiusM must be > 0`);
  }
  if (x.view != null && !['any', 'out', 'alt'].includes(x.view)) errs.push('expect.view must be any, out or alt');
  if (!x.source) errs.push('expect.source required (where the names and positions came from)');
  return errs;
}

const defWords = (d) => String(d ?? '').replace(/^.*\//, '').replace(/@.*$/, '');

/** Placed things (templateNames values: {name, def, pos}) that a word names: whole words of the name or the def, singular
 *  or plural ("shower" names `showers`, "benches" names `street-bench-1`). */
export function placedNamed(things, word) {
  const w = words(word).trim();
  if (!w) return [];
  const forms = [...new Set([w, w.replace(/(?<=[a-z]{3})s$/, ''), w.replace(/(?<=[a-z]{3})es$/, '')])]; // tables → table, benches → bench
  const re = new RegExp(` (?:${forms.map((v) => v.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|')})(?:s|es)? `);
  return [...(things?.values?.() ?? [])].filter((n) => n.pos && (re.test(words(n.name)) || re.test(words(defWords(n.def)))));
}

/** H4: an answer word measured from the targets, not the Soul. → {word, placed: false} for a word that names nothing placed
 *  (an alias); {word, placed: true, near: false, self: true} for a word that names only the place asked about; else
 *  {word, placed: true, near, thing, target, d}: the placed thing nearest a target (the targets themselves excluded), its
 *  distance and whether it lies within that target's radiusM. */
export function wordFromTargets(things, targets, word) {
  const own = new Set(targets.flatMap((t) => [t.ref, ...(t.names ?? [])]).filter(Boolean));
  const placed = placedNamed(things, word);
  // A thing named after a target (`cottage-door-1` beside `cottage`) that the word names only through that prefix is the
  // target again, not a thing near it: "cottage" names the cottage, "door" names its door.
  const viaTarget = (n) => [...own].some((o) => n.name.startsWith(`${o}-`) && !placedNamed([{ ...n, name: n.name.slice(o.length + 1) }], word).length);
  let best = null;
  for (const n of placed) {
    if (own.has(n.name) || viaTarget(n)) continue;
    for (const t of targets) { const d = dist(n.pos, t.pos), over = d - (t.radiusM ?? 5); if (!best || over < best.over) best = { thing: n.name, target: t, d, over }; }
  }
  if (best) return { word, placed: true, near: best.over <= 0, thing: best.thing, target: best.target, d: best.d };
  return placed.length ? { word, placed: true, near: false, self: true, thing: placed[0].name, target: targets[0], d: 0 } : { word, placed: false };
}
