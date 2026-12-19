#!/usr/bin/env node
// A conversation carried across a walk and an interruption (#8647, tracker #6391).
//
// SCRIPTED. Three Souls driven by this file's fixed script, never by a mind (`BRAIN_MODE=fake`, no model). The script
// sends only what any Soul's agent could: the pinned Soul client's ordinary commands (`converse start|accept|say|leave|
// list`, `together offer|accept|leave follow`, `act walk:<x>,<z>`, `say --to`, `events`). No new command, no creator
// edit, nothing built: the world is the committed district template as it is.
//
//   node tools/playtest/conversation-walk/rehearse.mjs --dir .local/<fresh folder>
//
// The story: Ada and Ben talk on Old Town Square. Ben asks to follow Ada and she accepts; she walks to the library and
// they talk on the way, aloud and in private. At the library's doorway Cyrus stops Ada; Ben waits. Cyrus needs to get
// past, so Ben steps aside (his own walk ends his follow). Ada picks the thread up again, Ben asks to follow again, and
// they go in through the door together and talk inside. Then Ben stops following and stays while Ada walks on, and both
// leave the conversation.
//
// What it records, per step: who sent which words, the world's answer, and what a viewer of the public stream saw
// (each body's place five times a second and every public line, by observer/new-engine/stream.mjs: no token, no Soul's
// copy). Each line said is also kept in a ledger: whether it was meant aloud or for members only, who heard it by
// their own Soul's events, and whether the public stream carried its words. A step fails when its answer is not one it
// takes or a check fails: a body that changes place without the way between (`moved`), a follower who did not keep up
// or did not stay, a line not heard by whom it was for or heard by whom it was not, a private line's words in public.
// Each failure is one of: `refusal` (the world said no, with a reason), `script gap` (this scenario's own world or
// script: the step says so) or `defect` (the world or the client did what its contract forbids, or said done while the
// stream showed otherwise). The run goes on after a failure and names the first of each.
//
// Written to --dir: `rehearsal-private.json` (every command and answer; private, never attach it), `steps.json` and
// `steps.md` (names, words, outcomes, checks and the ledger only). Prints `{complete, steps, failed, byClass, first,
// firstDefect}`. It exits 0 when the script ran to its end, failed steps or not: the record is the result.
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { servedRun } from '../lib/served-run.mjs';
import { startWorld, stopWorld } from '../arena/new-engine/world.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { streamViewer, closeViewers } from '../observer/new-engine/stream.mjs';
import { factsOf, jumps, outcomeOf, worldXZ } from '../gathering/rehearse.mjs';

/** The cast, in the order they are paired. `role` is the script's, not the world's. */
export const CAST = [
  { label: 'ada', name: 'Ada', role: 'leads the walk' },
  { label: 'ben', name: 'Ben', role: 'follows and talks' },
  { label: 'cyrus', name: 'Cyrus', role: 'interrupts at the doorway' },
];

/** The scenario's world and its places, metres [x, z] (x east, z south). The library hall's one outside door is at
 *  [74, -2.9] in its south wall; the hall's floor runs north of it. */
export const STAGE = {
  template: 'worlds/templates/eden-district.json',
  door: [74, -2.9],
  start: { ada: [68, 9], ben: [69, 9.8] },
  /** Where Cyrus stands: just outside the door, in the way. */
  doorway: [74, -1.6],
  /** Where Ada is stopped: a step short of Cyrus. */
  stopped: [73.3, -0.2],
  /** Where Ben steps to let Cyrus past, and where Cyrus goes. */
  aside: [71.6, 0.8], cyrusAway: [80, 6],
  /** Inside the hall, and a few metres farther on. */
  inside: [74, -6.5], further: [77, -8.5],
};
export const HALL = { x: [74 - 5.2, 74 + 5.2], z: [-7 - 4.2, -2.9] };
export const inHall = ([x, z]) => x > HALL.x[0] && x < HALL.x[1] && z > HALL.z[0] && z < HALL.z[1];

/** The lines, by key: who says them, to whom, and whether for members only. `hears`: who must hear it; `deaf`: who must
 *  not; anyone else is only recorded. `after: 'private'`: its speaker's last turn was for members only, which the client
 *  keeps for that conversation until a turn says `--aloud` (#8720). */
export const LINES = {
  open: { by: 'Ada', words: 'Ben, have you a minute? Walk with me to the library.', mode: 'invitation', hears: ['Ben'], deaf: ['Cyrus'] },
  square: { by: 'Ada', words: 'I want to show you the reading hall before the evening.', mode: 'aloud', hears: ['Ben'], deaf: ['Cyrus'] },
  secret: { by: 'Ben', words: 'Between us: I have never been inside it.', mode: 'private', hears: ['Ada'], deaf: ['Cyrus'] },
  moving: { by: 'Ada', words: 'It is just past the square, the tall door to the north.', mode: 'aloud', hears: ['Ben'], deaf: [] },
  movingSecret: { by: 'Ben', words: 'Keep walking, I am right behind you.', mode: 'private', hears: ['Ada'], deaf: ['Cyrus'] },
  interrupt: { by: 'Cyrus', words: 'Ada, a moment before you go in: the hall closes early tonight.', mode: 'to Ada', hears: ['Ada'], deaf: [] },
  reply: { by: 'Ada', words: 'Thank you, Cyrus. We will be quick.', mode: 'to Cyrus', hears: ['Cyrus'], deaf: [] },
  waiting: { by: 'Ben', words: 'I will wait here. Do we still go in?', mode: 'private', hears: ['Ada'], deaf: ['Cyrus'] },
  past: { by: 'Cyrus', words: 'Excuse me, may I get past?', mode: 'to Ben', hears: ['Ben'], deaf: [] },
  resume: { by: 'Ada', words: 'Where were we? Yes, we still go in. Follow me.', mode: 'aloud', hears: ['Ben'], deaf: [] },
  resumeReply: { by: 'Ben', words: 'Right behind you again.', mode: 'aloud', after: 'private', hears: ['Ada'], deaf: [] },
  inside: { by: 'Ada', words: 'Here it is: the reading hall.', mode: 'aloud', hears: ['Ben'], deaf: ['Cyrus'] },
  stay: { by: 'Ben', words: 'I will stay by the door and read a while.', mode: 'private', hears: ['Ada'], deaf: ['Cyrus'] },
  bye: { by: 'Ada', words: 'Good night, Ben. Thank you for the walk.', mode: 'aloud', hears: ['Ben'], deaf: ['Cyrus'] },
  // the control, after the conversation: plain talk to a Soul who has stood still, then after it has moved a step,
  // then the other way round
  stillListener: { by: 'Ada', words: 'Good night, Cyrus. We are done in there.', mode: 'aloud', hears: ['Cyrus'], deaf: ['Ben'] },
  movedListener: { by: 'Ada', words: 'Cyrus, one more thing: the door is still open.', mode: 'aloud', hears: ['Cyrus'], deaf: ['Ben'] },
  answer: { by: 'Cyrus', words: 'I hear you, Ada. I will close it.', mode: 'aloud', hears: ['Ada'], deaf: ['Ben'] },
};

/** The flag a line's turn needs: each one holds in the client until the other is given. */
export const turnFlags = ({ mode, after }) => (mode === 'private' ? ['--private'] : after === 'private' ? ['--aloud'] : []);

// ---- the step record ------------------------------------------------------------------------------------------------

/** Which of the three a failed step is. `script gap`: the scenario's own world or script (the step says so with
 *  `gap: true`). `defect`: a check of what the engine or client promises failed (`contract`), though the answer was
 *  yes, or an answer the step does not take that is no refusal. `refusal`: the world answered no with a reason. */
export function classify(row) {
  if (row.gap) return 'script gap';
  if (row.checks?.some((c) => !c.pass && c.contract)) return 'defect';
  if (/^refused:|^not-sent:/.test(row.outcome)) return 'refusal';
  return 'defect';
}

/** A step failed when its answer is not one the step takes, or a check failed. */
export const failed = (row) => !row.takes.some((t) => row.outcome === t || (t.endsWith(':') && row.outcome.startsWith(t))) || (row.checks ?? []).some((c) => !c.pass);

/** The record's summary: the first failed step and every failed step, each with its class. */
export function summarise(rows) {
  const bad = rows.filter(failed).map((r) => ({ n: r.n, phase: r.phase, who: r.who, words: r.words, outcome: r.outcome, class: classify(r), checks: (r.checks ?? []).filter((c) => !c.pass) }));
  const firstOf = (c) => bad.find((b) => b.class === c) ?? null;
  return { steps: rows.length, failed: bad.length, first: bad[0] ?? null, firstRefusal: firstOf('refusal'), firstGap: firstOf('script gap'), firstDefect: firstOf('defect'),
    byClass: bad.reduce((m, b) => ({ ...m, [b.class]: (m[b.class] ?? 0) + 1 }), {}), bad };
}

const cell = (s) => String(s ?? '').replace(/\|/g, '/').replace(/\s+/g, ' ').slice(0, 160);
/** The step record as a table, then the ledger of lines: what goes on an issue, after `publication.mjs`. */
export function stepsMarkdown(rows, ledger = []) {
  const lines = ['| # | Phase | Who | Sent | Answer | Checks |', '| --- | --- | --- | --- | --- | --- |'];
  for (const r of rows) {
    const checks = (r.checks ?? []).map((c) => `${c.pass ? 'ok' : 'FAIL'} ${c.name}${c.detail ? `: ${c.detail}` : ''}`).join('; ');
    lines.push(`| ${r.n} | ${cell(r.phase)} | ${cell(r.who)} | \`${cell(r.words.join(' '))}\` | ${failed(r) ? '**' : ''}${cell(r.outcome)}${failed(r) ? `** (${classify(r)})` : ''} | ${cell(checks || r.note)} |`);
  }
  if (ledger.length) {
    lines.push('', '| Line | By | How | Heard by (own events) | Not heard by | Public stream |', '| --- | --- | --- | --- | --- | --- |');
    for (const l of ledger) lines.push(`| ${cell(l.key)} | ${cell(l.by)} | ${cell(l.mode)} | ${cell(l.heardBy.join(', ') || 'nobody')} | ${cell(l.notHeardBy.join(', ') || '-')} | ${cell(l.stream)} |`);
  }
  return lines.join('\n') + '\n';
}

const round = (n) => Math.round(n * 10) / 10;
const dist = (a, b) => (a && b ? Math.hypot(a[0] - b[0], a[1] - b[1]) : null);
/** A body's samples between two times: [{t, x, z}]. */
export const between = (samples, t0, t1 = Infinity) => samples.filter((p) => p.t >= t0 && p.t <= t1);
/** How far a body went, end to end, over its samples (metres), and how long it took (seconds) from its first change of
 *  place to its last. */
export function travel(samples, still = 0.15) {
  if (samples.length < 2) return { metres: 0, seconds: 0 };
  const a = samples[0], b = samples.at(-1);
  const moving = samples.filter((p, i) => i > 0 && Math.hypot(p.x - samples[i - 1].x, p.z - samples[i - 1].z) > still * (p.t - samples[i - 1].t) / 1000);
  const seconds = moving.length ? (moving.at(-1).t - moving[0].t) / 1000 + 0.2 : 0;
  return { metres: round(Math.hypot(b.x - a.x, b.z - a.z)), seconds: round(seconds) };
}
/** Whether a follower kept with a leader over a stretch: the follower went at least `share` of the leader's way, ended
 *  within `near` metres, and was never more than `far` behind. `lead`, `follow`: the two bodies' samples. */
export function keptUp(lead, follow, { share = 0.6, near = 3.5, far = 6 } = {}) {
  const l = travel(lead), f = travel(follow);
  const end = lead.length && follow.length ? Math.hypot(lead.at(-1).x - follow.at(-1).x, lead.at(-1).z - follow.at(-1).z) : null;
  let most = 0;
  for (const p of follow) { const q = lead.reduce((best, s) => (Math.abs(s.t - p.t) < Math.abs(best.t - p.t) ? s : best), lead[0]); if (q) most = Math.max(most, Math.hypot(p.x - q.x, p.z - q.z)); }
  return { pass: l.metres > 0 && f.metres >= share * l.metres && end != null && end <= near && most <= far, lead: l.metres, follow: f.metres, end: end == null ? null : round(end), most: round(most) };
}
/** Whether a body stayed where it was over a stretch: no more than `metres` from its first place. */
export function stayed(samples, metres = 1.2) {
  if (!samples.length) return { pass: false, most: null };
  const most = Math.max(...samples.map((p) => Math.hypot(p.x - samples[0].x, p.z - samples[0].z)));
  return { pass: most <= metres, most: round(most) };
}

// ---- the rehearsal --------------------------------------------------------------------------------------------------

/** Runs the script over three paired seats and a public-stream viewer. → {rows, ledger, observed} */
export async function perform({ seats, viewer, log = () => {}, record = () => {} }) {
  const [ada, ben, cyrus] = seats;
  const byName = new Map(seats.map((s) => [s.name, s]));
  const names = new Map(seats.map((s) => [s.body, s.name]));
  const rows = [], ledger = [], began = Date.now(), observed = {};

  const tracks = new Map(seats.map((s) => [s.body, []]));
  let sampling = true;
  const sampler = (async () => {
    while (sampling) {
      const t = Date.now();
      for (const s of seats) if (viewer.node(s.body)) { const [x, z] = worldXZ(viewer.nodes, s.body); tracks.get(s.body).push({ t, x, z }); }
      await sleep(200);
    }
  })();
  const where = (seat) => (viewer.node(seat.body) ? worldXZ(viewer.nodes, seat.body).map(round) : null);
  const namedText = (text) => String(text).replace(/[0-9a-f]{32}-\d+/g, (id) => names.get(id) ?? '<id>');

  async function step(phase, seat, words, { takes = ['done', 'sent'], check = null, note = null, gap = false, moved = true } = {}) {
    const t0 = Date.now();
    const answer = await seat.cli(...words);
    await sleep(500);
    const row = { n: rows.length + 1, phase, who: seat.name, words: words.map(namedText), outcome: outcomeOf(answer), takes, at: Math.round((t0 - began) / 1000), ms: Date.now() - t0,
      facts: Object.fromEntries(Object.entries(factsOf(answer)).map(([k, v]) => [k, typeof v === 'string' ? namedText(v) : v])), note, gap, checks: [] };
    if (moved) {
      const j = jumps(between(tracks.get(seat.body), t0 - 400));
      row.checks.push({ name: 'moved', contract: true, pass: j.length === 0, detail: j.length ? j.map((x) => `${x.metres} m at once, from ${x.from} to ${x.to}`).join('; ') : null });
    }
    if (check) row.checks.push(...(await check(answer, t0)).filter(Boolean));
    rows.push(row);
    record({ row, answer });
    log(`${row.n} ${phase} ${seat.name}: ${row.words.join(' ')} -> ${row.outcome}${failed(row) ? ` FAILED (${classify(row)}: ${row.checks.filter((c) => !c.pass).map((c) => c.name).join(', ') || 'answer'})` : ''}`);
    return answer;
  }
  const eventsOf = async (seat) => (await seat.cli('events')).events ?? [];
  const heard = (evs, words) => evs.some((e) => e.kind === 'heard' && String(e.words ?? '').endsWith(words));
  async function heardWithin(seat, words, ms = 8000) {
    for (const until = Date.now() + ms; Date.now() < until; await sleep(300)) if (heard(await eventsOf(seat), words)) return true;
    return false;
  }
  /** After a line: who heard it by their own events, the checks its `hears` and `deaf` lists make, and the ledger row. */
  async function hearing(key) {
    const line = LINES[key], others = seats.filter((s) => s.name !== line.by), out = [], got = {};
    for (const s of others.filter((s) => line.hears.includes(s.name))) got[s.name] = await heardWithin(s, line.words);
    await sleep(1200);
    for (const s of others.filter((s) => !(s.name in got))) got[s.name] = heard(await eventsOf(s), line.words);
    for (const n of line.hears) out.push({ name: `${n} heard`, contract: true, pass: got[n] === true, detail: `${n}'s own events ${got[n] ? 'hold' : 'lack'} the words` });
    for (const n of line.deaf) out.push({ name: `${n} did not hear`, contract: true, pass: got[n] === false, detail: `${n}'s own events ${got[n] ? 'hold' : 'lack'} the words (${round(dist(where(byName.get(line.by)), where(byName.get(n))) ?? -1)} m away)` });
    const said = viewer.said().filter((x) => String(x.words ?? '').endsWith(line.words));
    const stream = said.length ? 'words shown' : 'words not shown';
    if (line.mode === 'private') out.push({ name: 'private in public', contract: true, pass: said.length === 0, detail: `the public stream ${said.length ? 'shows' : 'does not show'} the words` });
    else if (line.mode === 'aloud') out.push({ name: 'public stream', pass: said.length > 0, detail: `the public stream ${said.length ? 'shows' : 'does not show'} the words` });
    ledger.push({ key, by: line.by, mode: line.mode, words: line.words, heardBy: Object.keys(got).filter((n) => got[n]), notHeardBy: Object.keys(got).filter((n) => !got[n]), stream,
      apart: Object.fromEntries(others.map((s) => [s.name, round(dist(where(byName.get(line.by)), where(s)) ?? -1)])) });
    return out;
  }
  const speak = (phase, key, words, opts = {}) => step(phase, byName.get(LINES[key].by), words, { moved: false, ...opts, check: async (a, t0) => [...(await hearing(key)), ...((await opts.check?.(a, t0)) ?? [])] });
  let talk = null;   // the conversation's id
  const turn = (phase, key, opts) => speak(phase, key, ['converse', 'say', talk ?? '<none>', LINES[key].words, ...turnFlags(LINES[key])], opts);
  const members = async (seat) => ((await seat.cli('converse', 'list')).conversations ?? []).some((c) => c.id === talk);
  const walkTo = (seat, p) => ['act', `walk:${p.join(',')}`, '--wait'];
  const near = (name, a, b, metres) => { const d = dist(where(a), where(b)); return { name, contract: true, pass: d != null && d <= metres, detail: d == null ? 'not in the public stream' : `${round(d)} m apart (at most ${metres})` }; };

  // ---- S. places (the scenario's own setup) -------------------------------------------------------------------------
  await Promise.all([
    step('S places', ada, walkTo(ada, STAGE.start.ada), { gap: true, takes: ['done'] }),
    step('S places', ben, walkTo(ben, STAGE.start.ben), { gap: true, takes: ['done'] }),
    step('S places', cyrus, walkTo(cyrus, STAGE.doorway), { gap: true, takes: ['done'], note: 'Cyrus stands just outside the library door' }),
  ]);

  // ---- A. the conversation starts on the square ---------------------------------------------------------------------
  await speak('A start', 'open', ['converse', 'start', 'Ben', LINES.open.words], { check: async () => {
    for (const until = Date.now() + 10_000; !talk && Date.now() < until; await sleep(300)) talk = (await eventsOf(ben)).find((e) => e.kind === 'conversation' && e.what === 'invited')?.conversation ?? null;
    if (talk) names.set(talk, 'the conversation');
    return [{ name: 'invited', pass: !!talk, detail: talk ? 'Ben\'s own events name the invitation' : 'no invitation in Ben\'s events in 10 s' }];
  } });
  await step('A start', ben, ['converse', 'accept', talk ?? '<none>'], { moved: false, check: async () => {
    await sleep(800);
    const both = [await members(ada), await members(ben)];
    return [{ name: 'both in it', contract: true, pass: both.every(Boolean), detail: `Ada ${both[0] ? 'has' : 'lacks'} it, Ben ${both[1] ? 'has' : 'lacks'} it in converse list` }];
  } });
  await turn('A talk', 'square');
  await turn('A talk', 'secret');

  // ---- B. Ben follows Ada; they talk on the way ---------------------------------------------------------------------
  await step('B follow', ben, ['together', 'offer', 'follow', 'Ada'], { moved: false });
  await step('B follow', ada, ['together', 'accept', 'follow'], { moved: false });
  const walkT0 = Date.now();
  const walking = step('B walk', ada, walkTo(ada, STAGE.stopped), { note: 'to the library door; Ben follows', check: async (a, t0) => {
    await sleep(1500);
    const lead = between(tracks.get(ada.body), t0), follow = between(tracks.get(ben.body), t0), k = keptUp(lead, follow), t = travel(lead);
    return [
      { name: 'followed', contract: true, pass: k.pass, detail: `Ada went ${k.lead} m, Ben ${k.follow} m; ${k.end} m apart at the end, at most ${k.most} m` },
      { name: 'real time', contract: true, pass: t.metres > 5 && t.seconds >= t.metres / 4, detail: `${t.metres} m in ${t.seconds} s` },
      near('at the door', ada, cyrus, 3),
      { name: 'Ben walked too', contract: true, pass: jumps(follow).length === 0, detail: jumps(follow).map((x) => `${x.metres} m at once`).join('; ') || null },
    ];
  } });
  await sleep(2500);
  await turn('B talk on the move', 'moving');
  await turn('B talk on the move', 'movingSecret');
  await walking;
  observed.walk = { seconds: round((Date.now() - walkT0) / 1000) };

  // ---- C. the interruption at the doorway ---------------------------------------------------------------------------
  const waitT0 = Date.now();
  await speak('C interruption', 'interrupt', ['say', '--to', 'Ada', LINES.interrupt.words]);
  await speak('C interruption', 'reply', ['say', '--to', 'Cyrus', LINES.reply.words]);
  await turn('C interruption', 'waiting', { check: async () => {
    const s = stayed(between(tracks.get(ben.body), waitT0));
    return [{ name: 'Ben waited', pass: s.pass, detail: `Ben moved at most ${s.most} m while Ada was stopped` }, near('Ben near Ada', ben, ada, 3.5)];
  } });
  observed.stillMembers = { Ada: await members(ada), Ben: await members(ben), Cyrus: await members(cyrus) };
  await speak('C make way', 'past', ['say', '--to', 'Ben', LINES.past.words]);
  await step('C make way', ben, walkTo(ben, STAGE.aside), { note: 'his own walk: it ends his follow' });
  const cyrusGoes = step('C make way', cyrus, walkTo(cyrus, STAGE.cyrusAway), { note: 'out of the doorway and away' });
  // Ada stands still while Ben's follow is over: he does not come back after her
  await cyrusGoes;

  // ---- D. the thread picked up again; Ben follows again; they go in -------------------------------------------------
  await turn('D resume', 'resume', { check: async () => [{ name: 'still in it', contract: true, pass: (await members(ada)) && (await members(ben)), detail: 'both still list the conversation' }] });
  await turn('D resume', 'resumeReply');
  await step('D rejoin', ben, ['together', 'offer', 'follow', 'Ada'], { moved: false });
  await step('D rejoin', ada, ['together', 'accept', 'follow'], { moved: false });
  await step('D in', ada, walkTo(ada, STAGE.inside), { note: 'through the door; Ben follows', check: async (a, t0) => {
    await sleep(2500);
    const k = keptUp(between(tracks.get(ada.body), t0), between(tracks.get(ben.body), t0)), b = where(ben), d = where(ada);
    return [
      { name: 'followed', contract: true, pass: k.pass, detail: `Ada went ${k.lead} m, Ben ${k.follow} m; ${k.end} m apart at the end, at most ${k.most} m` },
      { name: 'both inside', contract: true, pass: !!d && !!b && inHall(d) && inHall(b), detail: `Ada at ${d}, Ben at ${b}` },
    ];
  } });
  await turn('D inside', 'inside');

  // ---- E. Ben stops following and stays; the conversation ends ------------------------------------------------------
  await step('E stop', ben, ['together', 'leave', 'follow'], { moved: false });
  await turn('E stop', 'stay');
  await step('E stop', ada, walkTo(ada, STAGE.further), { note: 'Ada walks on; Ben stays', check: async (a, t0) => {
    await sleep(2000);
    const s = stayed(between(tracks.get(ben.body), t0)), t = travel(between(tracks.get(ada.body), t0));
    return [{ name: 'Ben stayed', contract: true, pass: s.pass, detail: `Ada went ${t.metres} m; Ben moved at most ${s.most} m` }];
  } });
  await turn('E end', 'bye');
  await step('E end', ben, ['converse', 'leave', talk ?? '<none>'], { moved: false });
  await step('E end', ada, ['converse', 'leave', talk ?? '<none>'], { moved: false, check: async () => {
    await sleep(1500);
    const left = [await members(ada), await members(ben)];
    return [{ name: 'over for both', contract: true, pass: !left[0] && !left[1], detail: `Ada ${left[0] ? 'still lists' : 'no longer lists'} it, Ben ${left[1] ? 'still lists' : 'no longer lists'} it` }];
  } });

  // ---- X. the control: who hears plain talk, outside any conversation ----------------------------------------------
  // Cyrus has stood still since he left the doorway. Ada walks up to him and talks; then he takes one step and she
  // talks again; then he answers. It tells a listener that stood still apart from one that moved.
  const by = [STAGE.cyrusAway[0] - 1.8, STAGE.cyrusAway[1] - 0.6];
  await step('X control', ada, walkTo(ada, by), { note: 'up to Cyrus, who stands still', check: async () => [near('beside Cyrus', ada, cyrus, 3)] });
  await speak('X control', 'stillListener', ['say', LINES.stillListener.words]);
  await step('X control', cyrus, walkTo(cyrus, [STAGE.cyrusAway[0] + 0.8, STAGE.cyrusAway[1]]), { note: 'one step', check: async () => [near('beside Ada', cyrus, ada, 3.5)] });
  await speak('X control', 'movedListener', ['say', LINES.movedListener.words]);
  await speak('X control', 'answer', ['say', LINES.answer.words]);

  sampling = false; await sampler;
  // what each Soul's own record holds of the thread, and what the public stream told a viewer
  const keys = Object.keys(LINES);
  for (const s of seats) {
    const evs = await eventsOf(s);
    observed[`${s.name} heard`] = keys.filter((k) => LINES[k].by !== s.name && heard(evs, LINES[k].words));
    observed[`${s.name} event kinds`] = evs.reduce((m, e) => ({ ...m, [e.kind]: (m[e.kind] ?? 0) + 1 }), {});
    observed[`${s.name} conversation events`] = evs.filter((e) => e.kind === 'conversation' || e.kind === 'together').map((e) => ({ kind: e.kind, what: e.what ?? null, touch: e.touch ?? null }));
  }
  observed.speech = viewer.said().map((x) => ({ who: names.get(x.speaker) ?? 'someone', words: x.words ?? null, private: x.private }));
  observed.bodies = Object.fromEntries(seats.map((s) => [s.name, where(s)]));
  return { rows, ledger, observed };
}

export async function rehearse({ directory, log = (l) => console.error(`conversation-walk: ${l}`) }) {
  directory = resolve(directory);
  assert(!existsSync(directory), 'use a fresh output directory');
  assert(directory.startsWith(join(REPO_ROOT, '.local') + '/'), 'outputs belong in this checkout\'s ignored .local/');
  mkdirSync(directory, { recursive: true });
  const report = { scripted: true, fakeMinds: true, cast: CAST, commands: [], complete: false };
  const save = () => { const f = join(directory, 'rehearsal-private.json'); writeFileSync(f + '.tmp', JSON.stringify(report, null, 1)); renameSync(f + '.tmp', f); };
  const run = servedRun({ log });   // every client and the world end with the run, however it ends
  try {
    const world = await startWorld({ template: STAGE.template, dir: join(directory, 'world'), signal: run.signal });
    run.onStop(() => stopWorld(world));
    log(`world up in ${(world.bootMs / 1000).toFixed(1)} s`);
    const seats = [];
    for (const c of CAST) {
      const seat = await pairSeat({ world, dir: join(directory, 'seats'), label: c.label, name: c.name, run });
      const { body } = await seat.join();
      assert(body, `${c.name} joined the world`);
      seats.push(Object.assign(seat, { name: c.name, role: c.role, body }));
    }
    const viewer = await streamViewer({ world });
    assert(await viewer.until((v) => seats.every((s) => v.node(s.body)), 30_000), 'the public stream shows every body');
    const result = await perform({ seats, viewer, log, record: (c) => { report.commands.push({ at: Date.now(), ...c }); save(); } });
    closeViewers();
    Object.assign(report, { ...result, summary: summarise(result.rows), complete: true });
    save();
    writeFileSync(join(directory, 'steps.json'), JSON.stringify({ scripted: true, cast: CAST, summary: report.summary, ledger: result.ledger, observed: result.observed, rows: result.rows }, null, 1));
    writeFileSync(join(directory, 'steps.md'), stepsMarkdown(result.rows, result.ledger));
    return report;
  } catch (error) { report.failure = String(error.stack ?? error); save(); throw error; }
  finally { closeViewers(); await run.stop(); }
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  if (!args.includes('--dir')) { console.error('usage: rehearse.mjs --dir .local/<fresh folder>'); process.exit(2); }
  const report = await rehearse({ directory: args[args.indexOf('--dir') + 1] });
  const { steps, failed: count, byClass, first, firstDefect } = report.summary;
  console.log(JSON.stringify({ complete: report.complete, steps, failed: count, byClass, first, firstDefect }));
  process.exit(0);
}
