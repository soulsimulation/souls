#!/usr/bin/env node
// A card gathering rehearsed in a borrowed room from one host intention (#8646, tracker #6391).
//
// SCRIPTED. Every Soul here is driven by this file's fixed script, never by a mind (`BRAIN_MODE=fake`, no model). The
// script sends only what any Soul's agent could: the pinned Soul client's ordinary commands (`now`, `calendar`, `say`,
// `act push|pick_up|walk|sit|deal|play_card|take_the_pile`, `set-down`, `join`, `leave`). No club or card command, no
// construction, no creator edit after the world starts. A rehearsal that passes shows the steps can be done; it is not
// a voluntary return (#8659) and its "return" is minutes later, not a real day (#8649).
//
//   node tools/playtest/gathering/rehearse.mjs --dir .local/<fresh folder>
//
// The room is the reading hall of the committed district template (`worlds/templates/eden-district.json`). The stock
// is what that world already holds (the houses' kitchen chairs) plus two things the scenario's setup stores outside
// the room before the world starts: one card table on the square, and a notice board on the commons (a calendar item
// is a notice taken from a board). Five Souls: a host, a helper who agrees, a helper who declines, a guest and a late
// guest. The host's one intention is the line in `INTENTION`; everything after it is the script's reading of it.
//
// What it records, per step: who sent which words, the world's answer (done, refused with its reason, or not sent),
// and what a viewer of the public stream saw meanwhile (where each body was in each part of the stream, by
// observer/new-engine/stream.mjs: no token, no Soul's copy). A check looks at the picture once it has reached the moment
// of the answer: a busy disk publishes it late (#8092), which each step says as a time of its own, apart from a failure.
// A step fails when its answer is not the one the step needs, or when its check on the public stream fails: a body that
// changes place faster than a body moves (`moved`), a thing put down out of its holder's reach (`reach`). The run goes on
// after a failure where it can, and names the first one. Each failure is one of: `refusal` (the world said no, with a
// reason), `setup` (this scenario's own world or script), `picture` (the stream did not reach the moment in a minute, so
// nothing on it was judged) or `defect` (the world or the client did what its contract forbids); `classify` holds the rule.
//
// Written to --dir: `rehearsal-private.json` (every command and answer; private, never attach it), `steps.json` and
// `steps.md` (the step record: names, words, outcomes and checks only). Prints `{complete, steps, failed, late, copies,
// unjudged, byClass, first, firstDefect}`. It exits 0 when the script ran to its end, failed steps or not: the record is the result.
// Near its end one Soul sits on and rises from a bench nobody moved, as the control for the `moved` check.
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { servedRun } from '../lib/served-run.mjs';
import { startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { placeBoard } from '../arena/new-engine/battery.mjs';
import { streamViewer, closeViewers, pageKey } from '../observer/new-engine/stream.mjs';
import { worldOf } from '../../launch-video/scene.mjs';

export const INTENTION = 'Host one round of cards in the library hall this evening: a table for four, a chair for anyone late, and the hall left ready for whoever comes next.';

/** The cast, in the order they are paired. `role` is the script's, not the world's. */
export const CAST = [
  { label: 'hana', name: 'Hana', role: 'host' },
  { label: 'idris', name: 'Idris', role: 'helper who agrees' },
  { label: 'juno', name: 'Juno', role: 'helper who declines' },
  { label: 'kofi', name: 'Kofi', role: 'guest' },
  { label: 'lena', name: 'Lena', role: 'late guest' },
];

/** The scenario's world: the district as committed, the card table's entry, and the two stored things. Metres. */
export const STAGE = {
  template: 'worlds/templates/eden-district.json',
  map: 'content/worlds/eden/map.json',
  entries: ['content/kinds/games/card_table.json'],
  add: [{ op: 'place', def: 'core/card_table@1', name: 'stored-card-table', p: [76, 0, 2] }],
  board: { name: 'commons notice board', at: [6, 4], yaw: 0 },
  /** Where the host stands in the hall to put the table down, and to put the second chair down. */
  tableSpot: [71.2, -4.2], chairSpot: [75.6, -4.4],
  /** Open ground on the square where everyone goes when they leave. */
  away: [75, 8],
};

/** Exports the scenario's facts into `dir` (the district, the stored card table, the notice board). → the facts file */
export function gatheringFacts(dir) {
  const { facts } = worldOf({ template: STAGE.template, map: STAGE.map, entries: STAGE.entries, add: STAGE.add }, dir);
  writeFileSync(facts, JSON.stringify(placeBoard(JSON.parse(readFileSync(facts, 'utf8')), STAGE.board)));
  return facts;
}

// ---- what an answer was ---------------------------------------------------------------------------------------------

/** One word for a client answer: `done`, `refused:<reason>` (the world's), `not-sent:<code>` (the client's own stop),
 *  `sent` (accepted, no terminal receipt asked for) or `failed:<code>`. */
export function outcomeOf(answer) {
  if (!answer || typeof answer !== 'object') return 'failed:no-answer';
  if (answer.phase === 'refused') return `refused:${answer.reason ?? answer.code ?? 'unnamed'}`;
  if (answer.ok === false && answer.sent === false) return `not-sent:${answer.code ?? 'unnamed'}`;
  if (answer.ok === false) return `${answer.sent ? 'refused' : 'failed'}:${answer.code ?? answer.reason ?? 'unnamed'}`;
  if (answer.phase === 'done' || answer.joined || answer.left) return 'done';
  return 'sent';
}

/** The facts of an answer worth keeping in the public step record (no ids of homes, no tokens: the client prints none). */
export function factsOf(answer) {
  const out = {};
  for (const k of ['code', 'reason', 'detail', 'away_m', 'role', 'next', 'step']) if (answer?.[k] != null) out[k] = answer[k];
  if (answer?.try?.act) out.try = String(answer.try.act).split(':')[0];
  if (Array.isArray(answer?.holding)) out.holding = answer.holding.map((h) => h.kind);
  return out;
}

// ---- what the public stream showed ----------------------------------------------------------------------------------

/** A stream node's place in the world's frame, metres [x, z]: its own offset under each parent's (a seat's own offset
 *  inside its thing, under a metre, is left out). Turned parents (a table, a chair) hold only seated bodies at their
 *  origin, so a parent's turn moves nothing here. */
export function worldXZ(nodes, id) {
  let x = 0, z = 0, hops = 0;
  for (let n = nodes.get(pageKey(id)); n && hops < 32; n = n.parent ? nodes.get(n.parent) : null, hops++) {
    x += Number(n.pos?.[0] ?? 0) / 1e6; z += Number(n.pos?.[2] ?? 0) / 1e6;
  }
  return [x, z];
}

/** A body moves at a few metres a second. Two samples of one body further apart than `far` metres, at more than
 *  `speed` metres a second, are a place changed without the way between: [{at, from, to, metres}]. */
export function jumps(samples, { far = 2.5, speed = 8 } = {}) {
  const out = [];
  for (let i = 1; i < samples.length; i++) {
    const a = samples[i - 1], b = samples[i], metres = Math.hypot(b.x - a.x, b.z - a.z), s = Math.max(0.05, (b.t - a.t) / 1000);
    if (metres > far && metres / s > speed) out.push({ at: b.t, from: [round(a.x), round(a.z)], to: [round(b.x), round(b.z)], metres: round(metres) });
  }
  return out;
}
const round = (n) => Math.round(n * 10) / 10;

/** The time one part of the stream shows, ms. */
const PART_MS = 500;
/** A walk is under 3 m/s; a body that covers more than `far` metres faster than this did not walk it. */
const WALKS = { speed: 4 };
/** Adds where a part of the stream has a body, at the world time `t` (ms) the part shows. A still world writes no part, so
 *  the body stood at its last place until this part began: that is added first, and a move in the first part after a still
 *  time is measured over that part alone. `copied`: the stream gave a whole copy since, so the way between is not known. */
export function seenAt(samples, { t, x, z }, { copied = false } = {}) {
  const last = samples.at(-1);
  if (last && !copied && last.t < t - PART_MS) samples.push({ ...last, t: t - PART_MS });
  samples.push({ t, x, z, ...(copied ? { copied } : {}) });
}
/** Follows each body of `tracks` through the stream: call the answer on every part. */
export function follow(tracks, viewer) {
  let copies = viewer.copies;
  return (v) => {
    for (const [body, samples] of tracks) if (v.nodes.has(pageKey(body))) { const [x, z] = worldXZ(v.nodes, body); seenAt(samples, { t: Number(v.played) / 1000, x, z }, { copied: v.copies !== copies }); }
    copies = v.copies;
  };
}
/** The samples from the last one before `t0` on: where the body was when the command was sent, however long ago it was seen. */
export const fromLast = (samples, t0) => samples.slice(Math.max(0, samples.findLastIndex((p) => p.t <= t0)));

/** This machine's time `ms` on the world's clock, ms, by the anchor the stream's pointer gives (as the page does it). */
export const worldMs = (pointer, ms) => pointer.anchorWorld / 1000 + ms - pointer.anchorWallMs;
/** How much of the world up to this machine's time `ms` the picture does not show yet, ms. `played`: the world time the
 *  newest part shows, µs; `quietUntil`: nothing was written before it, so a still world is no late picture. */
export const picBehind = ({ pointer, played }, ms) => (pointer ? Math.max(0, worldMs(pointer, ms) - Math.max(Number(played ?? -Infinity), Number(pointer.quietUntil ?? -Infinity)) / 1000) : Infinity);

// ---- the step record ------------------------------------------------------------------------------------------------

/** A check that failed. One that could judge nothing (`unjudged`) neither passed nor failed. */
const bad = (c) => !c.pass && !c.unjudged;
const taken = (row) => row.takes.some((t) => row.outcome === t || (t.endsWith(':') && row.outcome.startsWith(t)));

/** Which of the four a failed step is. `refusal`: the world answered no with a reason, and nothing else is wrong.
 *  `defect`: the public stream shows what the engine's contract forbids (a body changing place without the way
 *  between, a thing put down out of reach) though the answer was yes, or an answer that contradicts the world's own
 *  published state. `picture`: the answer was the one needed, but the stream did not show its moment in a minute, so what the
 *  other checks saw is an old picture and says nothing of the world. `setup`: the scenario's own world or script (the step says so with `setup: true`). */
export function classify(row) {
  if (row.setup) return 'setup';
  const old = row.checks?.some((c) => bad(c) && c.name === 'picture');
  if (old && taken(row)) return 'picture';
  if (!old && row.checks?.some((c) => bad(c) && c.contract)) return 'defect';
  if (/^refused:|^not-sent:/.test(row.outcome)) return 'refusal';
  return 'defect';
}

/** A step failed when its answer is not one the step takes, or a check failed. */
export const failed = (row) => !taken(row) || (row.checks ?? []).some(bad);

/** A step whose picture came more than this after the world's answer is counted as late, ms. */
export const LATE_MS = 2000;

/** The record's summary: the first failed step and every failed step, each with its class; and, apart, the late pictures, the
 *  whole copies of the stream (`copies`) and the steps in which one left a check unjudged. */
export function summarise(rows, { copies = 0 } = {}) {
  const steps = rows.filter(failed).map((r) => ({ n: r.n, phase: r.phase, who: r.who, words: r.words, outcome: r.outcome, class: classify(r), checks: (r.checks ?? []).filter(bad) }));
  const firstOf = (c) => steps.find((b) => b.class === c) ?? null;
  const late = rows.filter((r) => r.late_ms > LATE_MS).map((r) => ({ n: r.n, s: round(r.late_ms / 1000) }));
  return { steps: rows.length, failed: steps.length, late, copies, unjudged: rows.filter((r) => r.checks?.some((c) => c.unjudged)).map((r) => r.n), first: steps[0] ?? null, firstRefusal: firstOf('refusal'), firstSetup: firstOf('setup'), firstDefect: firstOf('defect'),
    byClass: steps.reduce((m, b) => ({ ...m, [b.class]: (m[b.class] ?? 0) + 1 }), {}), bad: steps };
}

/** The step record as a table (names, words, outcomes, checks): what goes on an issue, after `publication.mjs`. */
export function stepsMarkdown(rows) {
  const cell = (s) => String(s ?? '').replace(/\|/g, '/').replace(/\s+/g, ' ').slice(0, 140);
  const lines = ['| # | Phase | Who | Sent | Answer | Public stream |', '| --- | --- | --- | --- | --- | --- |'];
  for (const r of rows) {
    const checks = (r.checks ?? []).map((c) => (c.unjudged ? `${c.name} not judged: ${c.unjudged}` : `${c.pass ? 'ok' : 'FAIL'} ${c.name}${c.detail ? `: ${c.detail}` : ''}`)).join('; '), late = r.late_ms > LATE_MS ? `picture late by ${round(r.late_ms / 1000)} s` : '';
    lines.push(`| ${r.n} | ${cell(r.phase)} | ${cell(r.who)} | \`${cell(r.words.join(' '))}\` | ${failed(r) ? '**' : ''}${cell(r.outcome)}${failed(r) ? `** (${classify(r)})` : ''} | ${cell([late, checks || r.note].filter(Boolean).join('; '))} |`);
  }
  return lines.join('\n') + '\n';
}

/** A thing's id in a command's words or an answer's text, written by its name in the public record. */
const namedText = (text, names) => String(text).replace(/[0-9a-f]{32}-\d+/g, (id) => names.get(id) ?? '<id>');
const named = (words, names) => words.map((w) => namedText(w, names));

/** Where the reading hall is, metres in the world's frame (the template's hall: its centre, width and depth). */
export const HALL = { x: [74 - 5.2, 74 + 5.2], z: [-7 - 4.2, -7 + 4.2] };
export const inHall = (p) => p.x > HALL.x[0] && p.x < HALL.x[1] && p.z > HALL.z[0] && p.z < HALL.z[1];

/** When a body was in the hall, from its samples: [[in, out], …] in seconds after `t0` (`out` null: still there). */
export function presence(samples, t0) {
  const out = [];
  for (const p of samples) {
    const inside = inHall(p), open = out.length && out.at(-1)[1] === null;
    if (inside && !open) out.push([Math.round((p.t - t0) / 1000), null]);
    else if (!inside && open) out.at(-1)[1] = Math.round((p.t - t0) / 1000);
  }
  return out;
}

/** A Soul's own events that were not there `before`, oldest first: what its client told it meanwhile. */
export function toldSince(before, after) {
  const had = new Set((before ?? []).map((e) => JSON.stringify(e)));
  return (after ?? []).filter((e) => !had.has(JSON.stringify(e)));
}

/** Who holds a hand of cards, from the public stream's nodes: {name: cards in it}. A hand is given on sitting down. */
export function handsOf(nodes, seats) {
  const out = {};
  for (const n of nodes.values()) {
    if (!String(n.kind).startsWith('eden:table_hand')) continue;
    let up = n.parent;
    for (let hops = 0; up && hops < 8 && !seats.some((s) => pageKey(s.body) === up); hops++) up = nodes.get(up)?.parent;
    out[seats.find((s) => pageKey(s.body) === up)?.name ?? 'nobody'] = Number(n.fields?.[28] ?? 0);
  }
  return out;
}

// ---- the rehearsal --------------------------------------------------------------------------------------------------

/** How long a wait for the picture lasts at most, ms. */
const PICTURE_MS = 60_000;

/** Sends steps and keeps their rows. `tracks`: each body's samples (`seenAt`); `clock`: this machine's, or a test's own.
 *  → {step, caughtUp} */
export function stepper({ viewer, tracks, names = new Map(), rows, record = () => {}, log = () => {}, clock = { now: Date.now, sleep } }) {
  const began = clock.now();
  /** Waits until the picture shows the world as it is now. → how long that took, ms; null when not in a minute. */
  async function caughtUp() {
    const then = clock.now();
    while (picBehind(viewer, then) > 0) { if (clock.now() - then > PICTURE_MS) return null; await clock.sleep(100); }
    return clock.now() - then;
  }
  /** One step: `who` sends `words`; `takes` the outcomes the step needs; `check(answer, settle)` → [{name, pass, detail,
   *  contract}]. `settle(ms)` waits `ms`, then for the picture; the step's row keeps the longest of its waits, and one that
   *  ran out is a failed check of the row, wherever it was made. */
  async function step(phase, seat, words, { takes = ['done', 'sent'], check = null, note = null, setup = false, moved = true } = {}) {
    const t0 = clock.now(), waits = [], copies = viewer.copies;
    const settle = async (ms = 700) => { await clock.sleep(ms); waits.push(await caughtUp()); };
    const answer = await seat.cli(...words);
    await settle();
    const row = { n: 0, phase, who: seat.name, words: named(words, names), outcome: outcomeOf(answer), takes, at: Math.round((t0 - began) / 1000), ms: clock.now() - t0,
      facts: Object.fromEntries(Object.entries(factsOf(answer)).map(([k, v]) => [k, typeof v === 'string' ? namedText(v, names) : v])), note, setup, checks: [] };
    const checks = check ? (await check(answer, settle)).filter(Boolean) : [];
    if (waits.includes(null)) row.checks.push({ name: 'picture', pass: false, detail: 'not at the moment looked for after a minute' });
    if (moved) {
      const way = fromLast(tracks.get(seat.body), worldMs(viewer.pointer, t0)), j = jumps(way, WALKS);
      // a whole copy of the stream, in this step or just before its first part, hides the way: no jump seen is no proof
      const hidden = !j.length && (viewer.copies !== copies || way.slice(1).some((p) => p.copied));
      row.checks.push(hidden ? { name: 'moved', contract: true, pass: null, unjudged: 'whole copy' }
        : { name: 'moved', contract: true, pass: j.length === 0, detail: j.length ? j.map((x) => `${x.metres} m at once, from ${x.from} to ${x.to}`).join('; ') : null });
    }
    row.checks.push(...checks);
    row.late_ms = Math.max(...waits.map((w) => w ?? PICTURE_MS));
    row.n = rows.length + 1;   // two Souls' steps can run at once: the number is the place in the record
    rows.push(row);
    record({ row, answer });
    log(`${row.n} ${phase} ${seat.name}: ${row.words.join(' ')} -> ${row.outcome}${failed(row) ? ` FAILED (${classify(row)})` : ''}`);
    return answer;
  }
  return { step, caughtUp };
}

/** Runs the script over five paired seats and a public-stream viewer. → {rows, room, observed} */
export async function perform({ seats, viewer, onPart, log = () => {}, record = () => {} }) {
  const [hana, idris, juno, kofi, lena] = seats;
  const bySoul = new Map(seats.map((s) => [s.soul.replace(/^s_/, ''), s]));
  const names = new Map(seats.map((s) => [s.body, s.name]));
  const rows = [], began = Date.now();
  const observed = { turns: [], said: 0, inspectNamesLinks: null, whatson: null };

  // where each part of the public stream has each body, on the world's own clock: two parts that come together are no jump
  const tracks = new Map(seats.map((s) => [s.body, []]));
  const copiesFirst = viewer.copies;
  onPart(follow(tracks, viewer));
  const where = (id) => (viewer.node(id) ? worldXZ(viewer.nodes, id).map(round) : null);
  const { step, caughtUp } = stepper({ viewer, tracks, names, rows, record, log });
  const find = async (seat, words, kind, pick = (rows_) => rows_[0]) => pick(((await seat.cli('find', ...words)).found ?? []).filter((r) => r.kind === kind));
  const heard = async (seat, words, ms = 8000) => {
    for (const until = Date.now() + ms; Date.now() < until; await sleep(250)) if (((await seat.events()).events ?? []).some((e) => e.kind === 'heard' && String(e.words).endsWith(words))) return true;
    return false;
  };
  const says = (phase, from, to, words) => step(phase, from, ['say', '--to', to.name, words], { moved: false,
    check: async () => [{ name: 'heard', pass: await heard(to, words), detail: `${to.name}'s own events hold the words` }] });
  const within = (name, a, b, metres) => { const p = where(a), q = where(b), d = p && q ? Math.hypot(p[0] - q[0], p[1] - q[1]) : null; return { name, contract: true, pass: d != null && d <= metres, detail: d == null ? 'not in the public stream' : `${round(d)} m apart (at most ${metres})` }; };
  /** `seat` picks `thing` up: the hand takes it from where it stood, so the holder must be there. */
  const picksUp = (phase, seat, thing, opts = {}) => { const stood = where(thing); return step(phase, seat, ['act', 'pick_up', thing, '--wait'], { ...opts,
    check: async () => { const at = where(seat.body), d = stood && at ? Math.hypot(stood[0] - at[0], stood[1] - at[1]) : null; return [{ name: 'taken within reach', contract: true, pass: d != null && d <= 2.5, detail: d == null ? 'not in the public stream' : `the thing stood ${round(d)} m from where its taker stands (at most 2.5)` }]; } }); };
  const table = () => { const n = viewer.node(ids.table) ?? {}; const f = n.fields ?? {}; return { cards: f[28] ?? null, phase: String(f[29] ?? '').replace(/^eden:/, '') || null, pile: f[30] ?? null, links: viewer.links(ids.table).map((l) => ({ link: l.type.replace(/^eden:/, ''), who: bySoul.get(l.end)?.name ?? l.end })) }; };
  const holder = (link) => bySoul.get(viewer.links(ids.table).find((l) => l.type === `eden:${link}`)?.end) ?? null;
  const turn = async (ms = 10_000) => { for (const until = Date.now() + ms; Date.now() < until; await sleep(150)) { const s = holder('turn'); if (s) return s; } return null; };

  // ---- A. one intention, and the asking -----------------------------------------------------------------------------
  const ids = {};
  ids.table = (await find(hana, ['card', 'table'], 'eden:card_table'))?.id;
  ids.hall = ((await hana.cli('find', 'Hall', '--in', 'library')).near ?? []).find((r) => r.kind === 'eden:room')?.id;
  const chairs = ((await hana.cli('find', 'chair')).found ?? []).filter((r) => r.kind === 'eden:chair');
  [ids.chairA, ids.chairB] = chairs.map((c) => c.id);
  const chairHouse = String(chairs[0]?.in ?? '').split(', ').at(-1);
  assert(ids.table && ids.hall && ids.chairA && ids.chairB, 'the scenario world holds the hall, the stored card table and two chairs');
  for (const [k, n] of [['table', 'the card table'], ['hall', 'the hall'], ['chairA', 'chair A'], ['chairB', 'chair B']]) names.set(ids[k], n);
  const start = { table: where(ids.table), chairA: where(ids.chairA), chairB: where(ids.chairB) };

  await step('A intention', hana, ['now', INTENTION.slice(0, 140)], { moved: false, note: 'the one host intention, as the host\'s public line' });
  // a calendar item is a notice: the client walks the host to the board, takes a blank one, writes it and puts it up
  let item = null;
  const posted = async (ms = 120_000) => {
    for (const until = Date.now() + ms; Date.now() < until; await sleep(500)) { const e = ((await hana.events()).events ?? []).find((x) => x.kind === 'calendar' && ['posted', 'failed'].includes(x.what)); if (e) return e; }
    return null;
  };
  await step('A invite', hana, ['calendar', 'add', 'Cards in the library hall', '--place', ids.hall, '--in', '10', '--for', '45'],
    { check: async () => { const e = await posted(); item = e?.what === 'posted' ? e.item : null; return [{ name: 'posted', pass: !!item, detail: !e ? 'no calendar event in two minutes' : item ? 'the notice is up on the board' : `failed at ${e.step}: ${e.detail}` }]; } });
  // words carry a few metres: the host walks to each Soul before asking
  const asks = async (phase, to, words) => { await step(phase, hana, ['act', `walk:${to.body}`, '--wait']); await says(phase, hana, to, words); };
  await asks('A ask', idris, 'Cards in the library hall tonight. Will you bring a chair over from the houses?');
  await says('A ask', idris, hana, 'Yes. I will bring one.');
  await asks('A ask', juno, 'Cards in the library hall tonight. Could you bring a second chair?');
  await says('A decline', juno, hana, 'Sorry, I cannot carry tonight. I will come and play.');
  await asks('A ask', kofi, 'Cards in the library hall tonight. Come and play.');
  await says('A ask', kofi, hana, 'I will be there.');
  if (item) {
    names.set(item, 'the calendar item');
    for (const s of [idris, juno, kofi]) await step('A reply', s, ['calendar', 'interest', String(item)], { moved: false });
    // the late guest was not asked: what the calendar alone tells a Soul who was not there
    const listed = ((await lena.cli('calendar')).items ?? []).find((i) => i.id === item);
    observed.calendar = listed ? { title: listed.title ?? null, by: listed.by ?? null, coming: listed.coming ?? null, startsInMinutes: listed.startsInMinutes ?? null } : null;
  }

  // ---- B. the room is prepared with what is there; the host covers the helper who declined ---------------------------
  const tableIn = async () => { const at = where(ids.table); return [{ name: 'in the hall', pass: !!at && inHall({ x: at[0], z: at[1] }), detail: `the table at ${at}` }]; };
  const hostTable = (async () => {
    await step('B table', hana, ['act', 'pick_up', ids.table, '--wait'], { takes: ['refused:moves_by'], note: 'a table is not carried: the refusal should say how it moves',
      check: async (a) => [{ name: 'try', pass: a.try?.act?.startsWith('push'), detail: `its try is ${a.try?.act ? String(a.try.act).split(':')[0] : 'none'} (the body's own push takes hold of it)` }] });
    await step('B table', hana, ['act', `push:${ids.table}`, '--wait']);
    await step('B table', hana, ['act', `walk:${STAGE.tableSpot.join(',')}`, '--wait']);
    await step('B table', hana, ['set-down', ids.table, 'here'], { check: async (_, settle) => { await settle(1500); return [...(await tableIn()), within('reach', hana.body, ids.table, 2.5)]; } });
  })();
  const helperChair = (async () => {
    await picksUp('B chair', idris, ids.chairA);
    await hostTable;   // the helper brings the chair to the table, so the table is put down first
    await step('B chair', idris, ['act', `walk:${ids.table}`, '--wait'], { note: 'a walk to the table, by its id', check: async () => [within('at the table', idris.body, ids.table, 2.5)] });
    await step('B chair', idris, ['set-down', ids.chairA, 'next_to', ids.table], { check: async (_, settle) => { await settle(1500); return [within('by the table', ids.chairA, ids.table, 2.5), within('reach', idris.body, ids.chairA, 2.5)]; } });
  })();
  await Promise.all([hostTable, helperChair]);
  await picksUp('B chair', hana, ids.chairB, { note: 'the host covers the helper who declined' });
  await step('B chair', hana, ['act', `walk:${STAGE.chairSpot.join(',')}`, '--wait']);
  await step('B chair', hana, ['set-down', ids.chairB, 'here'], { check: async (_, settle) => { await settle(1500); return [within('reach', hana.body, ids.chairB, 2.5)]; } });

  // ---- C. entry, one round, a late guest, an interrupted hand --------------------------------------------------------
  const seated = (seat) => async () => [{ name: 'seated', pass: viewer.node(seat.body)?.parent === pageKey(ids.table), detail: 'the public stream has the body in the table\'s seat' }];
  for (const s of [hana, idris, juno, kofi]) await step('C entry', s, ['join', ids.table], { check: seated(s) });
  observed.whatson = (await lena.cli('whatson')).souls?.find((r) => r.placeId === ids.table)?.souls ?? null;
  const linked = (await lena.cli('inspect', ids.table)).linked ?? {};
  observed.inspectNamesLinks = Object.values(linked).flat().every((l) => l.name && l.name !== l.id);
  await step('C deal', hana, ['act', `deal:${ids.table}`, '--wait'], { moved: false, check: async (_, settle) => { await settle(); const t = table(); return [{ name: 'round on', pass: t.phase === 'playing', detail: `phase ${t.phase}, turn ${t.links.find((l) => l.link === 'turn')?.who ?? 'nobody'}` }]; } });

  const dealt = table();
  observed.dealt = { phase: dealt.phase, cards: dealt.cards, players: dealt.links.filter((l) => l.link === 'player').map((l) => l.who), turn: dealt.links.find((l) => l.link === 'turn')?.who ?? null, hands: handsOf(viewer.nodes, seats) };

  let interrupted = null;
  async function play(n) {
    const who = await turn();
    if (!who) {
      const late = await caughtUp();   // an old picture names nobody either, and that is not the world's doing
      rows.push({ n: rows.length + 1, phase: 'C play', who: '-', words: ['(whose turn?)'], outcome: 'failed:no-turn', takes: late === null ? ['failed:no-turn'] : ['done'], facts: {}, late_ms: late ?? PICTURE_MS,
        checks: [...(late === null ? [{ name: 'picture', pass: false, detail: 'not at the moment looked for after a minute' }] : []), { name: 'turn', contract: true, pass: false, detail: 'the public stream names no turn holder' }] });
      return null;
    }
    observed.turns.push({ card: n, turn: who.name });
    const before = table();
    for (let tries = 0; ; tries++) {
      // the Soul's own copy can be a moment behind another Soul's act: its client then stops the act itself
      const a = await step('C play', who, ['act', `play_card:${ids.table}`, '--wait'], { moved: false, takes: tries < 3 ? ['done', 'not-sent:stopped-locally'] : ['done'],
        check: async (ans, settle) => { if (outcomeOf(ans) !== 'done') return []; await settle(); const t = table(); return [{ name: 'card down', pass: t.pile === Number(before.pile) + 1 && t.links.some((l) => l.link === 'top' && l.who === who.name), detail: `pile ${before.pile} to ${t.pile}, top ${t.links.find((l) => l.link === 'top')?.who ?? 'nobody'}, cards ${t.cards}` }]; } });
      if (outcomeOf(a) === 'done' || tries >= 3) return who;
      await sleep(800);
    }
  }
  await play(1);
  // the late guest: the table is full
  await step('C late guest', lena, ['join', ids.table], { takes: ['refused:', 'failed:', 'not-sent:'], note: 'four of four seats are taken: a no with its reason is the right answer' });
  await step('C late guest', lena, ['act', `sit:${ids.chairA}`, '--wait'], { note: 'the chair the helper brought', check: async () => [{ name: 'seated', pass: viewer.node(lena.body)?.parent === pageKey(ids.chairA), detail: 'the public stream has the body in the chair' }] });
  await play(2);
  // the interruption: whoever holds the turn now steps out mid-hand
  interrupted = await turn();
  if (interrupted) {
    const next = seats.find((s) => s !== interrupted && viewer.node(s.body)?.parent === pageKey(ids.table));
    await says('C interruption', interrupted, next, 'Sorry, I have to step out. Play on without me.');
    // what each of the others is told by its own client when one leaves, and what it finds when it looks
    const others = seats.filter((s) => s !== interrupted), own = async (s) => (await s.events()).events ?? [];
    const was = await Promise.all(others.map(own));
    await step('C interruption', interrupted, ['leave', ids.table], { note: 'leaves while holding the turn',
      check: async (_, settle) => { await settle(1200); const t = table(), now = t.links.find((l) => l.link === 'turn')?.who; return [{ name: 'turn passed', pass: !!now && now !== interrupted.name && !t.links.some((l) => l.link === 'player' && l.who === interrupted.name), detail: `turn ${now ?? 'nobody'}, players ${t.links.filter((l) => l.link === 'player').map((l) => l.who).join(', ')}` }, within('stood up by the table', interrupted.body, ids.table, 3)]; } });
    const is = await Promise.all(others.map(own));
    const finds = await Promise.all(others.map(async (s) => ((await s.cli('whatson')).souls ?? []).find((r) => r.placeId === ids.table)?.souls ?? null));
    observed.told = Object.fromEntries(others.map((s, i) => [s.name, { events: JSON.parse(namedText(JSON.stringify(toldSince(was[i], is[i])), names)), whatson: finds[i] }]));
    await step('C late guest', lena, ['join', ids.table], { note: 'the freed seat', check: seated(lena) });
  }
  await play(3);
  await play(4);
  const top = holder('top');
  if (top) await step('C round ends', top, ['act', `take_the_pile:${ids.table}`, '--wait'], { moved: false, check: async (_, settle) => { await settle(); const t = table(); return [{ name: 'won', pass: t.phase === 'over' && t.links.some((l) => l.link === 'winner' && l.who === top.name), detail: `phase ${t.phase}, winner ${t.links.find((l) => l.link === 'winner')?.who ?? 'nobody'}` }]; } });
  observed.said = viewer.said().length;
  observed.afterRound = { ...table(), hands: handsOf(viewer.nodes, seats) };

  // ---- D. a useful ending: thanks, everyone leaves, the borrowed chair goes home, the hall is left ready -------------
  const players = seats.filter((s) => viewer.node(s.body)?.parent === pageKey(ids.table));
  if (top && players.length > 1) await says('D ending', hana, players.find((s) => s !== hana) ?? idris, 'Thank you all. The hall is free again; the table stays for whoever comes next.');
  for (const s of players) await step('D ending', s, ['leave', ids.table], { check: async (_, settle) => { await settle(1200); return [within('stood up by the table', s.body, ids.table, 3)]; } });
  const kitchen = await find(idris, ['kitchen', 'table', '--in', chairHouse], 'eden:table');
  if (kitchen) names.set(kitchen.id, 'the kitchen table');
  // a chair somebody sits in is not taken (#8725): the helper asks for it, and its sitter gets up
  if (viewer.node(lena.body)?.parent === pageKey(ids.chairA)) {
    await step('D tidy', idris, ['act', `walk:${lena.body}`, '--wait']);
    await says('D tidy', idris, lena, 'Lena, may I have that chair? It goes back to its kitchen.');
    await step('D tidy', lena, ['act', 'stand', '--wait'], { note: 'gives the chair up', check: async (_, settle) => { await settle(1200); return [within('stood up by the chair', lena.body, ids.chairA, 3)]; } });
  }
  await picksUp('D tidy', idris, ids.chairA, { note: 'the borrowed chair goes back to its kitchen' });
  if (kitchen) {
    await step('D tidy', idris, ['act', `walk:${kitchen.id}`, '--wait']);
    await step('D tidy', idris, ['set-down', ids.chairA, 'next_to', kitchen.id], { check: async (_, settle) => { await settle(1500); return [within('by the kitchen table', ids.chairA, kitchen.id, 3), within('reach', idris.body, ids.chairA, 2.5)]; } });
  }
  await step('D tidy', hana, ['act', `push_in:${ids.chairB}`, '--wait'], { note: 'the spare chair stays, pushed in' });
  await Promise.all(seats.filter((s) => s !== idris).map((s) => step('D exit', s, ['act', `walk:${STAGE.away.join(',')}`, '--wait'], { takes: ['done', 'refused:walk.stopped-short'] })));
  // the control: a seat nobody moved (a bench on the square) is sat on and risen from with no change of place, so the
  // `moved` failures above are the moved things' and not the checker's
  const bench = await find(lena, ['plaza', 'bench'], 'eden:bench');
  if (bench) {
    names.set(bench.id, 'the plaza bench');
    await step('D control', lena, ['act', `sit:${bench.id}`, '--wait'], { note: 'a seat nobody moved', check: async () => [{ name: 'seated', pass: viewer.node(lena.body)?.parent === pageKey(bench.id), detail: 'the public stream has the body on the bench' }] });
    await step('D control', lena, ['act', 'stand', '--wait'], { note: 'rising from it', check: async (_, settle) => { await settle(1200); return [within('stood up by the bench', lena.body, bench.id, 3)]; } });
  }

  // the return: the room as the next person finds it, and whether it works for them
  const before = table();
  await step('D return', kofi, ['join', ids.table], { note: 'the next person to come: minutes later here, not a day', check: seated(kofi) });
  await step('D return', kofi, ['act', `deal:${ids.table}`, '--wait'], { moved: false, check: async (_, settle) => { await settle(); const t = table(); return [{ name: 'a new round', pass: t.phase === 'playing' && t.pile === 0 && !t.links.some((l) => l.link === 'winner'), detail: `phase ${t.phase}, pile ${t.pile}, cards ${t.cards}` }]; } });
  await step('D return', kofi, ['leave', ids.table], { check: async (_, settle) => { await settle(1200); return [within('stood up by the table', kofi.body, ids.table, 3)]; } });

  onPart(null);
  // the whole run, between a Soul's own commands too; the way over each whole copy of the stream was not judged
  observed.copies = viewer.copies - copiesFirst;
  observed.jumps = Object.fromEntries(seats.map((s) => [s.name, jumps(tracks.get(s.body), WALKS).map((j) => ({ ...j, at: Math.round((j.at - worldMs(viewer.pointer, began)) / 1000) }))]));
  observed.speech = viewer.said().map((x) => ({ who: names.get(x.speaker) ?? 'someone', words: x.words, private: x.private }));
  observed.inTheHall = Object.fromEntries(seats.map((s) => [s.name, presence(tracks.get(s.body), worldMs(viewer.pointer, began))]));
  const room = {
    start, end: { table: where(ids.table), chairA: where(ids.chairA), chairB: where(ids.chairB) },
    tableInHall: (await tableIn())[0].pass, tableAsFound: before, tableAtEnd: table(),
    chairAHome: start.chairA && where(ids.chairA) ? round(Math.hypot(where(ids.chairA)[0] - start.chairA[0], where(ids.chairA)[1] - start.chairA[1])) : null,
    bodies: Object.fromEntries(seats.map((s) => [s.name, where(s.body)])),
  };
  return { rows, room, observed, interrupted: interrupted?.name ?? null };
}

export async function rehearse({ directory, log = (l) => console.error(`gathering: ${l}`) }) {
  directory = resolve(directory);
  assert(!existsSync(directory), 'use a fresh output directory');
  assert(directory.startsWith(join(REPO_ROOT, '.local') + '/'), 'outputs belong in this checkout\'s ignored .local/');
  mkdirSync(directory, { recursive: true });
  const report = { scripted: true, fakeMinds: true, intention: INTENTION, cast: CAST, commands: [], complete: false };
  const save = () => { const f = join(directory, 'rehearsal-private.json'); writeFileSync(f + '.tmp', JSON.stringify(report, null, 1)); renameSync(f + '.tmp', f); };
  const run = servedRun({ log });   // every client and the world end with the run, however it ends
  try {
    const facts = gatheringFacts(join(directory, 'stage'));
    const world = await startWorld({ template: STAGE.template, facts, dir: join(directory, 'world'), signal: run.signal });
    run.onStop(() => stopWorld(world));
    log(`world up in ${(world.bootMs / 1000).toFixed(1)} s`);
    const seats = [];
    for (const c of CAST) {
      const seat = await pairSeat({ world, dir: join(directory, 'seats'), label: c.label, name: c.name, run });
      const { body } = await seat.join();
      assert(body, `${c.name} joined the world`);
      seats.push(Object.assign(seat, { name: c.name, role: c.role, body }));
    }
    let watch = null;
    const viewer = await streamViewer({ world, onPart: (v) => watch?.(v) });
    assert(await viewer.until((v) => seats.every((s) => v.node(s.body)), 30_000), 'the public stream shows every body');
    const result = await perform({ seats, viewer, onPart: (f) => { watch = f; }, log, record: (c) => { report.commands.push({ at: Date.now(), ...c }); save(); } });
    closeViewers();
    Object.assign(report, { ...result, summary: summarise(result.rows, result.observed), complete: true });
    save();
    writeFileSync(join(directory, 'steps.json'), JSON.stringify({ scripted: true, intention: INTENTION, cast: CAST, summary: report.summary, room: result.room, observed: result.observed, interrupted: result.interrupted, rows: result.rows }, null, 1));
    writeFileSync(join(directory, 'steps.md'), stepsMarkdown(result.rows));
    return report;
  } catch (error) { report.failure = String(error.stack ?? error); save(); throw error; }
  finally { closeViewers(); await run.stop(); }
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  if (!args.includes('--dir')) { console.error('usage: rehearse.mjs --dir .local/<fresh folder>'); process.exit(2); }
  const report = await rehearse({ directory: args[args.indexOf('--dir') + 1] });
  const { steps, failed: count, late, copies, unjudged, byClass, first, firstDefect } = report.summary;
  console.log(JSON.stringify({ complete: report.complete, steps, failed: count, late: late.length, copies, unjudged, byClass, first, firstDefect }));
  process.exit(0);
}
