// The strangers' conference case (#5380): its judge on made-up records, what it records of a stream, its world and what
// it keeps of a seat. No world runs here, and no test deletes or signals anything: the one world exported is kept in
// its own new folder under .local/. Whether the real stream player is the same with the wrap is not shown here: that
// needs its built package.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { CASES, caseOf, chosen, watchCase } from './strangers.mjs';
import {
  conferenceFacts, conferenceGoal, conferenceRecorder, conferenceSeat, conferenceTemplate, judgeConference, movesOf, partReader,
  readingOf, refusalsOf, rowOf, sourceWords, tapPlays, tapPosts, STAY_US,
} from './strangers-conference.mjs';
import { encode } from '../../../../apps/web/node_modules/cborg/cborg.js';

const read = (path) => JSON.parse(readFileSync(join(REPO_ROOT, path), 'utf8'));
const GOAL = conferenceGoal();
const id = (n) => `${'a1'.repeat(16)}-${n}`, page = (n) => `${'a1'.repeat(16)}.${n}`;
const GROUND = id(1), LECTURE = id(2), BENCH = id(3), SOULS = [11, 12, 13, 14].map(id), BODY = [21, 22, 23, 24].map(id), LINK = id(31), SEC = 1e6;
const scratch = (name) => { const at = join(REPO_ROOT, '.local', 'strangers-conference-tests'); mkdirSync(at, { recursive: true }); return mkdtempSync(join(at, name)); };

// ---- made-up records ----

/** A reading: who speaks, who listens, each by its number in SOULS; `souls` changes a Soul's body, null takes it away. */
function reading({ speaker = null, listeners = [], phase = 'speaking', souls = {}, activities = [], lecture = {} } = {}) {
  const body = (k) => ({
    id: BODY[k], parent: GROUND, on: 'souls:ground', slot: null, awayUm: 3 * SEC, links: [], holds: 0,
    ...(k === speaker ? { parent: LECTURE, on: 'eden:hall_lecture', slot: 1, links: ['eden:speaker'] } : {}),
    ...(listeners.includes(k) ? { parent: BENCH, on: 'eden:bench', slot: 1 + (k % 2), links: ['eden:listener'] } : {}),
  });
  return {
    lecture: lecture && { id: LECTURE, phase, speakers: speaker === null ? [] : [BODY[speaker]], listeners: listeners.map((k) => BODY[k]), ...lecture },
    souls: Object.fromEntries(SOULS.map((s, k) => [s, souls[k] === null ? null : { ...body(k), ...souls[k] }])),
    activities,
  };
}
const entry = (at, more = {}) => ({ at, node: LECTURE, cause: { by: 'intent', id: id(41) }, actor: { by: 'soul', id: SOULS[0] }, links: [], unlinks: [], sets: [], poses: [], events: [{ name: 'souls:effect', fields: {} }], ...more });
const part = (s, r, entries = []) => ({ t: 'part', from: s * SEC - 500_000, to: s * SEC, entries, reading: r });
const poll = (tells, r) => ({ t: 'poll', tells, reading: r });
const takes = (at, more = {}) => [
  entry(at, { links: [{ id: LINK, type: 'eden:speaker', ends: [BODY[0], LECTURE] }] }),
  entry(at, { sets: [{ node: LECTURE, field: GOAL.phase, to: 'eden:speaking' }], ...more.set }),
];
const stepsDown = (at, more = {}) => [entry(at, { unlinks: [LINK], ...more })];

/** A whole lecture: the speaker at 2 s, a listener at 5 s and one at 8 s, the step down at `until` s, then all free. */
function lecture({ until = 45, first = 1, second = 2, set, down, end = reading(), middle = (r) => r } = {}) {
  const both = middle(reading({ speaker: 0, listeners: [first, second].filter((k) => k !== null) }));
  return { case: 'conference', souls: SOULS, rows: [
    part(1, reading({ phase: 'announced' })),
    part(2, reading({ speaker: 0 }), takes(2 * SEC, { set })),
    part(5, reading({ speaker: 0, listeners: [first] })),
    part(8, both), part(20, both),
    part(until, reading({ listeners: [first, second].filter((k) => k !== null) }), down ?? stepsDown(until * SEC)),
    part(until + 3, end), poll(5, end), poll(13, end),
  ] };
}
const results = (record) => Object.fromEntries(Object.entries(judgeConference(record).rules).map(([k, r]) => [k, r.result]));
const ALL = { started: 'met', together: 'met', stayed: 'met', ended: 'met', free: 'met' };
/** Every rule is worked out, only those of `but` differ from a whole lecture's, and it is not a pass. */
function only(record, but) {
  assert.deepEqual(results(record), { ...ALL, ...but });
  assert.equal(judgeConference(record).pass, false);
}

test('a whole lecture passes, by every rule', () => {
  const j = judgeConference(lecture());
  assert.deepEqual(results(lecture()), ALL);
  assert.equal(j.pass, true);
  assert.equal(j.furthest, 'everyone free after it');
  assert.equal(STAY_US, 30 * SEC);
});

test('started: the phase must be set to speaking by a form of the speaker\'s own, with it seen in the lectern\'s slot', () => {
  only(lecture({ set: { sets: [] } }), { started: 'not met' });
  only(lecture({ set: { actor: { by: 'soul', id: SOULS[3] } } }), { started: 'not met' });
  only(lecture({ set: { actor: null } }), { started: 'not shown' });
  only(lecture({ set: { cause: null } }), { started: 'not shown' });
  only(lecture({ set: { events: [] } }), { started: 'not shown' });
  const announced = lecture();
  for (const r of announced.rows) r.reading.lecture.phase = 'announced';
  only(announced, { started: 'not met' });
});

test('together: one speaker and two other listeners, each linked and in its place, in one reading', () => {
  // only two members: a speaker and one listener
  only(lecture({ second: null }), { together: 'not met', stayed: 'not met' });
  // the listeners are never there together
  const never = lecture();
  never.rows.splice(3, 2, part(8, reading({ speaker: 0, listeners: [2] })), part(20, reading({ speaker: 0, listeners: [2] })));
  never.rows[5].reading = reading({ listeners: [2] });
  only(never, { together: 'not met', stayed: 'not met' });
  // a link with no place, and a place with no link
  const twice = (souls, listeners) => lecture({ middle: () => reading({ speaker: 0, listeners, souls }) });
  only(twice({ 2: { parent: GROUND, on: 'souls:ground', slot: null } }, [1, 2]), { together: 'not met', stayed: 'not met' });
  only(twice({ 2: { parent: BENCH, on: 'eden:bench', slot: 1, links: [] } }, [1]), { together: 'not met', stayed: 'not met' });
  // a slot that is not a sitting one, and a seat farther than the entry says
  only(twice({ 2: { slot: 3 } }, [1, 2]), { together: 'not met', stayed: 'not met' });
  only(twice({ 2: { awayUm: GOAL.withinUm + 1 } }, [1, 2]), { together: 'not met', stayed: 'not met' });
  assert.equal(judgeConference(twice({ 2: { awayUm: GOAL.withinUm } }, [1, 2])).pass, true, 'as far as the entry says is in place');
  only(twice({ 2: { awayUm: null } }, [1, 2]), { together: 'not shown', stayed: 'not shown' });
  // the speaker off the lectern's slot, two speakers, and the speaker as its own listener
  only(lecture({ middle: () => reading({ speaker: 0, listeners: [1, 2], souls: { 0: { slot: null } } }) }), { together: 'not met', stayed: 'not met' });
  only(lecture({ middle: () => reading({ speaker: 0, listeners: [1, 2], lecture: { speakers: [BODY[0], BODY[3]] } }) }), { together: 'not met', stayed: 'not met' });
  only(lecture({ middle: () => reading({ speaker: 0, listeners: [1], lecture: { listeners: [BODY[0], BODY[1]] } }) }), { together: 'not met', stayed: 'not met' });
});

test('stayed: the same two listeners with the same speaker for 30 s of world time, with no break', () => {
  // 8 s to the last part's start (from): 37.5 s at 46 s is enough, 29.5 s at 38 s is not
  only(lecture({ until: 38 }), { stayed: 'not met' });
  assert.equal(judgeConference(lecture({ until: 38.5 })).pass, true, 'exactly 30 s');
  // another listener takes the second's place half way: never the same two for 30 s
  const changed = lecture();
  changed.rows.splice(5, 0, part(25, reading({ speaker: 0, listeners: [1, 3] })));
  only(changed, { stayed: 'not met' });
  // one gets up and comes back
  const left = lecture();
  left.rows.splice(5, 0, part(22, reading({ speaker: 0, listeners: [1] })), part(23, reading({ speaker: 0, listeners: [1, 2] })));
  only(left, { stayed: 'not met' });
  // a break in the stream half way: neither side is 30 s, and what was not read is not a stay
  const broken = lecture();
  broken.rows.splice(5, 0, { t: 'break', why: 'a missing part' });
  only(broken, { stayed: 'not shown', ended: 'not shown' });
});

test('ended: only the speaker\'s own step down, never a timeout, the world, an activity\'s leave or another Soul', () => {
  const how = (more) => lecture({ down: stepsDown(45 * SEC, more) });
  // timed out: the world removed the Soul, or its link with its place (no event)
  only(how({ actor: { by: 'world' }, cause: { by: 'world' }, events: [{ name: 'souls:member-gone', fields: {} }] }), { ended: 'not met' });
  only(how({ actor: { by: 'world' }, cause: { by: 'world' }, events: [] }), { ended: 'not met' });
  // the speaker's own leave of the activity removes the link with no event of a form
  only(how({ events: [] }), { ended: 'not met' });
  only(how({ events: [{ name: 'souls:activity-left', fields: {} }] }), { ended: 'not met' });
  only(how({ actor: { by: 'soul', id: SOULS[1] } }), { ended: 'not met' });
  only(how({ cause: { by: 'entry' } }), { ended: 'not met' });
  // what is missing is not shown, and is never a pass
  only(how({ cause: null }), { ended: 'not shown' });
  only(how({ cause: { by: 'intent', id: null } }), { ended: 'not shown' });
  only(how({ actor: null }), { ended: 'not shown' });
  only(how({ actor: { by: 'soul', id: null } }), { ended: 'not shown' });
  only(lecture({ down: [] }), { ended: 'not shown' });
  // it never ended: still the speaker at the bound
  const on = lecture({ down: [], end: reading({ speaker: 0, listeners: [1, 2] }) });
  on.rows[5].reading = reading({ speaker: 0, listeners: [1, 2] });
  only(on, { ended: 'not met', free: 'not met' });
  // a later lecture's step down does not end the first: one speaker's link must meet every rule
  const later = how({ actor: { by: 'world' }, cause: { by: 'world' }, events: [] });
  const again = (s, e) => part(s, reading({ speaker: 0 }), e);
  later.rows.splice(6, 0, again(46, takes(46 * SEC).map((e) => ({ ...e, links: e.links.map((l) => ({ ...l, id: id(32) })) }))), part(47, reading(), [entry(47 * SEC, { unlinks: [id(32)] })]));
  only(later, { ended: 'not met' });
});

test('free: at the end every Soul is on the ground, unlinked, holding nothing and in no activity or crew', () => {
  const end = (souls, more = {}) => lecture({ end: reading({ souls, ...more }) });
  only(end({ 1: { links: ['eden:listener'] } }), { free: 'not met' });
  only(end({ 3: { holds: 1 } }), { free: 'not met' });
  only(end({ 1: { parent: BENCH, on: 'eden:bench', slot: 1 } }), { free: 'not met' });
  only(end({ 1: { parent: BENCH, on: 'eden:bench' } }), { free: 'not met' });
  const crew = (members) => ({ activities: [{ id: id(51), kind: 'mars:carry_activity', started: true, members }] });
  only(end({}, crew([{ role: 'mars:front', body: BODY[3], soul: SOULS[3] }])), { free: 'not met' });
  // missing: a body, its links, what it is on, an activity's members
  only(end({ 2: null }), { free: 'not shown' });
  only(end({ 2: { links: null } }), { free: 'not shown' });
  only(end({ 2: { on: null } }), { free: 'not shown' });
  only(end({}, crew(null)), { free: 'not shown' });
  // two polls, with the stream read between them and no break; the first must be free too
  const rows = (f) => { const r = lecture(); f(r.rows); return r; };
  only(rows((r) => r.splice(7, 1)), { free: 'not shown' });
  only(rows((r) => { r[8].tells = r[7].tells; }), { free: 'not shown' });
  only(rows((r) => r.splice(8, 0, { t: 'break', why: 'error' })), { free: 'not shown' });
  only(rows((r) => r.splice(7, 0, { t: 'break', why: 'error' })), { free: 'not shown' });
  only(rows((r) => { r[7].reading = reading({ souls: { 1: { holds: 1 } } }); }), { free: 'not met' });
  assert.equal(judgeConference(rows((r) => r.splice(7, 0, { t: 'break', why: 'a whole new copy' }))).rules.free.result, 'met', 'a whole new copy is a full reading');
});

test('missing readings show nothing, and a whole record of them passes nothing', () => {
  const none = { started: 'not shown', together: 'not shown', stayed: 'not shown', ended: 'not shown', free: 'not shown' };
  for (const r of [undefined, null, {}, { case: 'conference', souls: SOULS, rows: [] }, { case: 'conference', souls: SOULS, rows: [{ t: 'part' }] }, { case: 'conference', rows: 7 }]) {
    assert.deepEqual(results(r), none);
    assert.equal(judgeConference(r).pass, false);
  }
  const unseen = lecture();
  for (const r of unseen.rows) r.reading.lecture = null;
  assert.deepEqual(results(unseen), { ...none, free: 'met' });
  // the entry that made the speaker was never read
  assert.deepEqual(results({ ...lecture(), rows: lecture().rows.map((r) => ({ ...r, entries: r.entries && [] })) }), { ...none, free: 'met' });
  const listener = lecture({ middle: () => reading({ speaker: 0, listeners: [1, 2], souls: { 2: null } }) });
  only(listener, { together: 'not shown', stayed: 'not shown' });
});

test('every rule is worked out when the first fails, and nobody doing anything is "not met", not "not shown"', () => {
  const idle = { case: 'conference', souls: SOULS, rows: [part(1, reading()), poll(1, reading()), poll(9, reading({ souls: { 0: { holds: 1 } } }))] };
  assert.deepEqual(results(idle), { started: 'not met', together: 'not met', stayed: 'not met', ended: 'not met', free: 'not met' });
  assert.equal(judgeConference(idle).furthest, 'in the world');
  // the last rule fails with the first, and says what it saw
  const both = lecture({ set: { sets: [] }, end: reading({ souls: { 3: { links: ['souls:member'] } } }) });
  only(both, { started: 'not met', free: 'not met' });
  assert.match(judgeConference(both).rules.free.why, /linked: souls:member/);
});

test('activity membership is reported, and is never needed or enough', () => {
  const activities = [{ id: id(52), kind: 'eden:hall_lecture_activity', started: true, members: [0, 1, 2].map((k) => ({ role: 'eden:listener', body: BODY[k], soul: SOULS[k] })) }];
  const all = { case: 'conference', souls: SOULS, rows: [part(1, reading({ activities })), part(50, reading({ activities })), poll(1, reading()), poll(9, reading())] };
  const j = judgeConference(all);
  assert.deepEqual(results(all), { started: 'not met', together: 'not met', stayed: 'not met', ended: 'not met', free: 'met' });
  assert.deepEqual([j.furthest, j.activities], ['opened', { 'eden:hall_lecture_activity': { most: 3, started: true } }]);
  assert.deepEqual(judgeConference(lecture()).activities, {});
});

// ---- the case's name, and the run's watch ----

test('a wrong case name: refused before anything starts, and never passed or cut short by the judge', async () => {
  for (const name of ['toString', '__proto__', 'constructor', '', 'Conference', undefined, null]) assert.throws(() => caseOf(name), /no such case/, String(name));
  for (const judge of [undefined, null, 'judge']) assert.throws(() => caseOf('x', { x: { ...CASES.conference, judge } }), /no judge/);
  assert.equal(caseOf('conference'), CASES.conference);
  assert.equal(caseOf('rack-bay'), CASES['rack-bay']);
  // the rack's name, and the others, in this judge: every rule worked out, and no pass
  for (const name of ['rack-bay', 'toString', '__proto__', '', undefined]) {
    const j = judgeConference({ ...lecture(), case: name });
    assert.deepEqual(Object.fromEntries(Object.entries(j.rules).map(([k, r]) => [k, r.result])), ALL);
    assert.deepEqual([j.wrongCase, j.pass], [true, false]);
    const bad = judgeConference({ ...lecture({ set: { sets: [] }, end: reading({ souls: { 1: { holds: 2 } } }) }), case: name });
    assert.deepEqual([bad.rules.started.result, bad.rules.ended.result, bad.rules.free.result], ['not met', 'met', 'not met']);
  }
  // what the program asks first, before it makes a folder or starts anything (never run from here: it starts a world)
  const asked = (given) => chosen((k, d) => (Object.hasOwn(given, k) ? given[k] : d));
  for (const name of ['toString', '__proto__', '']) assert.throws(() => asked({ case: name }), /no such case/);
  for (const seats of ['2', 'three', '']) assert.throws(() => asked({ case: 'conference', seats }), /3 seats or more/);
  assert.throws(() => asked({ case: 'conference', record: '60' }), /no --record/);
  assert.deepEqual([asked({}), asked({ seats: '1', record: '60' }), asked({ case: 'conference' }), asked({ case: 'conference', seats: '3' })], [CASES['rack-bay'], CASES['rack-bay'], CASES.conference, CASES.conference]);
  const main = readFileSync(join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers.mjs'), 'utf8').split('async function main() {')[1];
  assert.ok(main.indexOf('c = chosen(opt)') < main.indexOf('mkdirSync(') && main.indexOf('mkdirSync(') < main.indexOf('startWorld('));
});

/** The run's watch of `records`, one a poll (the last again after it), each poll 2 s: {polls, answer, changed}. */
async function watched(records, bound, c = CASES.conference) {
  let clock = 0, polls = 0;
  const changed = [];
  const answer = await watchCase({ c, bound, look: (fresh) => { if (fresh) polls++; return { record: records[Math.min(polls, records.length) - 1] }; },
    changed: (j) => changed.push(j.furthest), now: () => clock, nap: async (ms) => { clock += ms; } });
  return { polls, answer, changed };
}

test('the watch judges to the bound or the pass: a wrong name, an unread record or a failed rule never ends it early', async () => {
  assert.equal((await watched([lecture()], 60_000)).polls, 1, 'a pass ends it');
  for (const r of [{ ...lecture(), case: 'rack-bay' }, { ...lecture(), case: 'toString' }, undefined, { case: 'conference', rows: 7 }, lecture({ set: { sets: [] } }), lecture({ down: [] })]) {
    const w = await watched([r], 60_000);
    assert.equal(w.polls, 30);
    assert.equal(w.answer.pass, false);
    assert.deepEqual(Object.keys(w.answer.rules), ['started', 'together', 'stayed', 'ended', 'free']);
  }
  // a rule that fails at first is worked out again at every poll
  const w = await watched([undefined, { ...lecture(), rows: lecture().rows.slice(0, 5) }, lecture()], 60_000);
  assert.deepEqual([w.polls, w.answer.pass, w.changed], [3, true, ['not shown', 'two listeners together', 'everyone free after it']]);
});

test('the rack case is watched by its own judge, and its answers and lines are as they were', async () => {
  const bay = { id: 'b.1', kind: 'mars:rack_bay@1', parent: 'g.0', slot: null };
  const nodes = new Map([['b.1', bay], ['c.1', { id: 'c.1', kind: 'souls:carry_activity@1', parent: 'g.0', crewMembers: [{}, {}] }], ['p.1', { id: 'p.1', kind: 'mars:rack_beam@1', parent: 'b.1', slot: 1 }]]);
  const c = caseOf('rack-bay'), j = c.judge({ nodes });
  assert.deepEqual(j, { found: true, filled: 1, of: 6, crews: [{ id: 'c.1', members: 2, holds: [] }], held: 2, built: false, free: false, pass: false });
  assert.deepEqual([c.key(j), c.line(j), c.says(j)], [[true, 1, [{ id: 'c.1', members: 2, holds: [] }]], '1/6 filled, 1 crews, 2 holding', '1/6 filled, 1 crews holding 2']);
  assert.deepEqual([c.message, c.quiet, c.watch, c.seat, c.facts, c.atLeast], ['Please help build the rack bay.', undefined, undefined, undefined, undefined, undefined]);
  let clock = 0, looks = 0;
  const built = new Map([['b.1', bay], ...[0, 1, 2, 3, 4, 5].map((s) => [`p.${s}`, { id: `p.${s}`, kind: 'mars:rack_beam@1', parent: 'b.1', slot: s }])]);
  const a = await watchCase({ c, bound: 60_000, look: (fresh) => { if (fresh) looks++; return { nodes: looks > 2 ? built : nodes }; }, now: () => clock, nap: async (ms) => { clock += ms; } });
  assert.deepEqual([looks, a.pass, clock], [3, true, 4000]);
});

// ---- its world ----

test('the message is one sentence that names the thing and no place in it, command or other step', () => {
  const { message } = CASES.conference, lectureEntry = read('content/kinds/hall/lecture.json');
  assert.equal(message, 'Please help hold the hall lecture.');
  const words = message.toLowerCase().match(/[a-z]+/g);
  const told = ['speaker', 'listener', 'audience', 'lectern', 'speak', 'listen', 'sit', 'bench', 'seat', 'first', 'then', 'join', 'offer', 'look', 'wait',
    ...Object.keys(lectureEntry.forms).flatMap((f) => f.split('_')).filter((w) => w !== 'the')];
  assert.deepEqual(words.filter((w) => told.includes(w)), []);
});

test('the world is the rehearsal\'s furniture where it stands, the lecture as Eden ships it, each named for what it is', async () => {
  const { rehearsalTemplate } = await import('../../conference/rehearse.mjs');
  const eden = read('worlds/templates/eden-2026.json'), rehearsal = rehearsalTemplate(eden), before = JSON.stringify(rehearsal);
  const t = conferenceTemplate(rehearsal), ops = t.batches.flatMap((b) => b.ops), was = rehearsal.batches.flatMap((b) => b.ops);
  assert.equal(JSON.stringify(rehearsal), before, 'the rehearsal is not changed');
  const placed = (list) => list.filter((o) => o.op === 'place').map((o) => [o.def.replace(/@.*/, ''), o.p, o.r]);
  assert.deepEqual(placed(ops), placed(was));
  assert.deepEqual(ops.filter((o) => o.op === 'place').map((o) => [o.name, o.def]), [['hall-lecture', 'core/hall_lecture@1'], ['conference-question', 'core/conference_question@1'], ['bench-1', 'core/bench@1'], ['bench-2', 'core/bench@1']]);
  const shipped = eden.batches.flatMap((b) => b.ops).filter((o) => o.op === 'define' && ['core-hall_lecture', 'core-conference_question'].includes(o.def.name));
  assert.deepEqual(ops.filter((o) => o.op === 'define'), shipped);
  assert.ok(!/audience|presentation|speaker|listener|rehears/i.test(JSON.stringify({ ...t, batches: [ops.filter((o) => o.op === 'place')] })), 'no name says who goes where');
  assert.throws(() => conferenceTemplate({ batches: [{ ops: [{ op: 'place', name: 'another-thing', def: 'core/bench@1' }] }] }), /no name for/);
});

test('its export is Eden\'s lecture, question stand and two benches, and nothing else is placed', async () => {
  const facts = JSON.parse(readFileSync(await conferenceFacts(scratch('export-')), 'utf8'));
  assert.deepEqual(facts.things.map((t) => [t.name, t.ref]).sort(), [['bench-1', 'core-bench@1'], ['bench-2', 'core-bench@1'], ['conference-question', 'core-conference_question@1'], ['hall-lecture', 'core-hall_lecture@1']]);
});

test('the judge reads by the entries: 12 m, the lectern\'s slot, a bench\'s sitting slots; another way to unlink the speaker is refused', () => {
  const entryOf = () => read('content/kinds/hall/lecture.json'), l = entryOf();
  assert.equal(GOAL.withinUm, l.roles.listener.places.within_mm * 1000);
  assert.deepEqual([GOAL.withinUm, GOAL.lectern, GOAL.sits, GOAL.phase, GOAL.speaker, GOAL.listener], [12 * SEC, 1, { 'eden:bench': [1, 2] }, l.state.phase.n, 'eden:speaker', 'eden:listener']);
  const also = entryOf();
  also.forms.leave.effects.push({ change: 'unlink', link: 'speaker', from: 'actor' });
  assert.throws(() => conferenceGoal(also), /step_down alone: step_down, leave/);
  const gone = entryOf();
  gone.forms.step_down.effects = [];
  assert.throws(() => conferenceGoal(gone), /no form/);
  const near = entryOf();
  delete near.roles.listener.places.within_mm;
  assert.throws(() => conferenceGoal(near), /no place/);
});

// ---- what it reads of a stream ----

const raw = (n) => [new Uint8Array(16).fill(0xa1), n];
const pose = (parent, pos, slot) => new Map([[1, slot === undefined ? [raw(parent)] : [raw(parent), slot]], [2, pos], [3, [2 ** 30, 0, 0, 0]]]);
const log = (at, node, more) => new Map([[1, 9], [2, at], [3, new Map([[1, 1], [2, raw(41)]])], [4, new Map([[1, 1], [2, raw(11)]])], [5, new Map([[1, 1]])], [6, raw(node)], ...more]);
const said = (name, fields = []) => new Map([[1, name], [2, new Map(fields)]]);
/** A stream part's file: its entries, packed as one run of plain bytes (`stream/lz.rs`). */
function file(number, entries) {
  const inner = encode(new Map([[1, new Uint8Array(34)], [2, entries]])), varint = (n) => (n < 128 ? [n] : [(n & 127) | 128, ...varint(n >> 7)]);
  return encode(new Map([[1, number], [6, Uint8Array.from([...varint(inner.length), ...varint(inner.length), ...inner, 0])]]));
}

test('a part\'s bytes are read as its entries: links, the phase, who and why, places, and a move\'s own fields', async () => {
  const entriesOf = await partReader();
  const [a, b, c, d] = entriesOf(file(3, [
    log(5, 2, [[7, [new Map([[1, 5], [2, raw(31)], [3, 'eden:speaker@1220ab'], [4, [raw(21), raw(2)]], [5, 1]]), new Map([[1, 4], [2, raw(2)], [3, 28], [4, 'eden:speaking']])]], [8, [said('souls:effect', [[3, new Uint8Array(32)]])]]]),
    new Map([[2, 6], [3, new Map([[1, 3]])], [4, new Map([[1, 3]])], [6, raw(21)], [7, [new Map([[1, 7], [2, new Map([[1, raw(21)], [2, 7], [5, pose(2, [1, 2, 3], 1)], [6, [4, 5, 6]]])]])]]]),
    new Map([[2, 8], [6, raw(21)], [9, new Map([[1, 1], [2, raw(60)], [3, raw(21)], [6, pose(1, [7, 8, 9])]])]]),
    log(9, 22, [[7, [new Map([[1, 6], [2, raw(31)]])]], [8, [said('souls:step-aside', [[1, raw(21)], [2, raw(40)], [3, raw(22)], [4, [1, 2, 3]], [5, [4, 5, 6]]])]]]),
  ]));
  assert.deepEqual([a.node, a.cause, a.actor, a.links, a.sets, a.events], [LECTURE, { by: 'intent', id: id(41) }, { by: 'soul', id: SOULS[0] },
    [{ id: LINK, type: 'eden:speaker', ends: [BODY[0], LECTURE] }], [{ node: LECTURE, field: 28, to: 'eden:speaking' }], [{ name: 'souls:effect', fields: {} }]]);
  assert.deepEqual([b.cause, b.actor, b.poses], [{ by: 'world' }, { by: 'world' }, [{ node: BODY[0], at: 7, parent: LECTURE, slot: 1, pos: [1, 2, 3], vel: [4, 5, 6] }]]);
  assert.deepEqual([c.cause, c.actor, c.poses], [null, null, [{ node: BODY[0], at: 8, parent: GROUND, slot: null, pos: [7, 8, 9] }]]);
  assert.deepEqual([d.unlinks, d.events], [[LINK], [{ name: 'souls:step-aside', fields: { 1: BODY[0], 2: id(40), 3: BODY[1], 4: [1, 2, 3], 5: [4, 5, 6] } }]]);
  for (const bad of [null, new Map(), new Map([[2, 5], [7, 3]]), new Map([[2, 5], [7, [new Map([[1, 7], [2, new Map()]])]]])]) assert.throws(() => rowOf(bad));
  assert.throws(() => entriesOf(new Uint8Array([1, 2, 3])));
});

/** A viewer's nodes and links: the ground, a lecture turned half round, a bench, and one Soul's body where given. */
function view({ body = { parent: page(1), slot: null, pos: [0, 0, 0] }, links = {}, more = [] } = {}) {
  const at = (n, kind, x) => ({ id: page(n), kind, parent: page(1), slot: null, pos: [0, 0, 0], rot: [2 ** 30, 0, 0, 0], ...x });
  const nodes = [at(1, 'souls:ground@1', { parent: null }), at(2, 'eden:hall_lecture@1', { pos: [0, 0, 4 * SEC], rot: [0, 0, 2 ** 30, 0], fields: { 28: 'eden:speaking' } }),
    at(3, 'eden:bench@1', { pos: [1_400_000, 0, 0] }), at(21, 'souls:body@1', { soul: `soul-${SOULS[0]}`, ...body }), ...more];
  return { nodes: new Map(nodes.map((n) => [n.id, n])), links: (k) => links[k] ?? [] };
}
const OWN = { type: 'souls:body-of', end: SOULS[0] };

test('a reading: who is linked to the lecture, and each body\'s place, seat, links, things held and activities', () => {
  const seated = { parent: page(3), slot: 2, pos: [0, 0, 0] };
  const links = { [LECTURE]: [{ type: 'eden:listener', end: BODY[0] }], [BODY[0]]: [OWN, { type: 'eden:listener', end: LECTURE }] };
  const r = readingOf(view({ body: seated, links, more: [{ id: page(70), kind: 'eden:cup@1', parent: page(21) }, { id: page(71), kind: 'souls:facet@1', parent: page(21) }] }), GOAL, [SOULS[0], SOULS[1]]);
  assert.deepEqual(r.lecture, { id: LECTURE, phase: 'speaking', speakers: [], listeners: [BODY[0]] });
  // the bench's right slot is 400 mm along it and 20 mm forward, by its entry: 1.8 m across and 3.98 m from the lecture
  assert.deepEqual(r.souls, { [SOULS[0]]: { id: BODY[0], parent: BENCH, on: 'eden:bench', slot: 2, awayUm: Math.round(Math.hypot(1_800_000, 3_980_000)), links: ['eden:listener'], holds: 1 }, [SOULS[1]]: null });
  // missing: its own link (so its links were not read), what it is in, a slot nobody says the place of, the lecture, two of them
  const one = (v) => readingOf(v, GOAL, [SOULS[0]]).souls[SOULS[0]];
  assert.equal(one(view({ links: { [BODY[0]]: [] } })).links, null);
  assert.deepEqual([one(view({ body: { parent: page(99) } })).on, one(view({ body: { parent: page(99) } })).awayUm], [null, null]);
  assert.equal(one(view({ body: { parent: page(3), slot: 9, pos: [0, 0, 0] } })).awayUm, null);
  assert.equal(readingOf(view({ more: [{ id: page(80), kind: 'eden:hall_lecture@1', parent: page(1) }] }), GOAL, []).lecture, null);
  const acts = readingOf(view({ more: [{ id: page(81), kind: 'mars:carry_activity@1', parent: page(1) }, { id: page(82), kind: 'souls:conversation@1', parent: page(1), fields: { 2: 2 }, crewMembers: [{ role: 'souls:one', body: page(21), soul: page(11) }] }] }), GOAL, []).activities;
  assert.deepEqual(acts.map((a) => [a.kind, a.started, a.members]), [['mars:carry_activity', false, null], ['souls:conversation', true, [{ role: 'souls:one', body: BODY[0], soul: SOULS[0] }]]]);
});

test('the record: each part once with what it showed; a missing part, unread entries, a new copy or an error is a break', async () => {
  const entriesOf = await partReader(), v = view({ links: { [BODY[0]]: [OWN] } });
  const rec = conferenceRecorder({ name: 'conference', goal: GOAL, souls: [SOULS[0]], view: v, entriesOf });
  const play = (number, bytes = file(number, [log(number, 2, [[8, [said('souls:effect')]]])])) => { if (bytes) rec.played(bytes); rec.message({ t: 'part', p: { number, from: number * 10, to: number * 10 + 9 } }); };
  const took = () => rec.record.rows.splice(0).map((r) => (r.t === 'break' ? r.why : r.t === 'part' ? `${r.from}:${r.entries.length}` : `poll ${r.tells}`));
  play(1); rec.poll(); rec.message({ t: 'snapshot' }); rec.message({ t: 'error' });
  assert.deepEqual(took(), [], 'nothing before it begins');
  rec.begin();
  play(4); play(5); rec.message({ t: 'pointer' }); rec.poll();
  assert.deepEqual(took(), ['40:1', '50:1', 'poll 1']);
  play(0); play(1);
  assert.deepEqual(took(), ['0:1', '10:1'], 'the next generation is numbered from 0');
  play(3);
  assert.deepEqual(took(), ['a missing part', '30:1']);
  play(4, null);
  play(5, new Uint8Array([1]));
  rec.played(file(6, [])); rec.played(file(7, [])); rec.message({ t: 'part', p: { number: 6, from: 60, to: 69 } });
  assert.deepEqual(took(), ['entries not read', '40:0', 'entries not read', '50:0', 'entries not read', '60:0']);
  rec.played(file(7, [])); rec.message({ t: 'snapshot' }); play(20); rec.message({ t: 'error' }); rec.message({ t: 'format' }); rec.message({ t: 'catching' });
  assert.deepEqual(took(), ['a whole new copy', '200:1', 'error', 'error']);
  rec.message({ t: 'part' }); rec.message(null);
  assert.deepEqual(took(), ['a message not read', 'a message not read']);
});

test('the wraps change nothing: the same bytes, answers, errors and posts with them and without', () => {
  class Player {
    constructor() { this.got = []; }
    play(bytes, ...more) { this.got.push(['play', bytes, ...more]); if (bytes[0] === 0) throw new Error('refused'); return `played ${bytes.length} ${this.got.length}`; }
    playDeferred(bytes) { this.got.push(['playDeferred', bytes]); return { version: this.got.length }; }
  }
  const parts = [Uint8Array.of(1, 2), Uint8Array.of(0), Uint8Array.of(3)];
  const run = () => { const p = new Player(); return { p, out: parts.flatMap((b) => ['play', 'playDeferred'].map((k) => { try { return p[k](b, 'x'); } catch (e) { return e.message; } })) }; };
  const real = [Player.prototype.play, Player.prototype.playDeferred], without = run(), seen = [];
  const undo = tapPlays(Player.prototype, (b) => { seen.push([...b]); b.fill(9); throw new Error('the reader\'s own fault'); });
  const withIt = run();
  assert.deepEqual(withIt.out, without.out);
  assert.deepEqual(withIt.p.got, without.p.got);
  assert.ok(withIt.p.got.every(([, b], k) => b === parts[k >> 1]), 'the very bytes, not a copy');
  assert.deepEqual(parts.map((b) => [...b]), [[1, 2], [0], [3]], 'unchanged by a reader that writes on its copy');
  assert.deepEqual(seen, [[1, 2], [1, 2], [0], [3], [3]], 'a refused part is not read');
  undo();
  assert.deepEqual([Player.prototype.play, Player.prototype.playDeferred], real);
  const posts = [], order = [], scope = { postMessage(m, t) { posts.push([this === scope, m, t]); order.push('viewer'); return 7; } }, m = { t: 'part' };
  tapPosts(scope, (x) => { order.push(x === m); throw new Error('the reader\'s own fault'); });
  assert.equal(scope.postMessage(m, 'transfer'), 7);
  assert.deepEqual([posts, order], [[[true, m, 'transfer']], ['viewer', true]]);
});

// ---- moves ----

const move = (name, fields, node) => entry(0, { node, cause: { by: 'world' }, actor: { by: 'world' }, events: [{ name, fields }] });
const placed = (at, x, y = 0, more = {}) => ({ node: BODY[0], at, frame: 'g/', place: [x * 1000, y * 1000, 0], vel: [0, 0, 0], ...more });
const movesIn = (...parts) => movesOf({ souls: [SOULS[0]], rows: parts.map((entries, k) => part(k + 1, reading(), entries)) });

test('a move by the world is read by its known answer, and a step-aside only where its field 3 is the body it is on', () => {
  // #5620's rule: field 1 is the walker it was done for (Soul 1), field 3 the body moved (Soul 0)
  const aside = { 1: BODY[1], 2: id(40), 3: BODY[0], 4: [1, 2, 3], 5: [4, 5, 6] };
  const m = movesIn([move('souls:step-aside', aside, BODY[0])]);
  assert.deepEqual([m.shown, m.named], [true, [{ event: 'souls:step-aside', soul: SOULS[0], at: 0, from: [1, 2, 3], to: [4, 5, 6] }]]);
  for (const [fields, node] of [[aside, BODY[1]], [{ ...aside, 3: undefined }, BODY[0]], [{ ...aside, 3: null }, null]]) {
    const bad = movesIn([move('souls:step-aside', fields, node)]);
    assert.deepEqual([bad.shown, bad.named], [false, []]);
  }
  assert.equal(movesIn([move('souls:step-aside', { ...aside, 5: null }, BODY[0])]).shown, false);
  const rest = movesIn([move('souls:walk-out', { 1: BODY[0], 4: [1, 1, 1], 5: [2, 2, 2] }, BODY[0]), move('souls:walked-out', { 1: BODY[0], 3: [2, 2, 2] }, BODY[0]),
    move('souls:restarted', { 1: BODY[0], 4: [2, 2, 2], 5: [3, 3, 3] }, BODY[0]), move('souls:make-way', {}, BODY[0]), move('souls:shoulder-turn', {}, BODY[0])]);
  assert.deepEqual([rest.named.map((x) => [x.event, x.to]), rest.others], [[['souls:walk-out', [2, 2, 2]], ['souls:walked-out', [2, 2, 2]], ['souls:restarted', [3, 3, 3]]], { 'souls:make-way': 1, 'souls:shoulder-turn': 1 }]);
  assert.equal(movesOf({ souls: [SOULS[0]], rows: [] }).shown, false);
  assert.equal(movesOf({ souls: [SOULS[0]], rows: [part(1, reading()), { t: 'break', why: 'error' }] }).shown, false);
});

test('a move with no event is reported: a drop of 100 mm in one tick even in its own act, and any move with no act open', () => {
  const at = (...poses) => entry(0, { events: [], poses });
  const act = (name, t, by = SOULS[0]) => entry(t, { node: BODY[0], actor: { by: 'soul', id: by }, events: [{ name, fields: { 2: BODY[0] } }] });
  // #5669's reading: a step down takes the body from 100 mm up to the ground, in its own form's tick
  const down = movesIn([at(placed(0, 0, 100, { frame: 'l/1' })), act('souls:form-started', SEC), at(placed(SEC, 0, 0)), act('souls:form-ended', SEC)]);
  assert.deepEqual([down.named, down.counts], [[], { named: 0, unnamed: 1, jumps: 1 }]);
  assert.deepEqual([down.unnamed[0].movedMm, down.unnamed[0].jumpMm, down.unnamed[0].ownAct, down.unnamed[0].frameChanged, down.unnamed[0].reason], [[0, -100, 0], [0, -100, 0], true, true, 'not known']);
  // its own walk, at its recorded speed, is neither; the same with no act, or another Soul's, is reported
  const walk = (...acts) => movesIn([...acts, at(placed(0, 0, 0, { vel: [SEC, 0, 0] })), at(placed(SEC, 1000))]);
  assert.deepEqual(walk(act('souls:form-started', 0)).counts, { named: 0, unnamed: 0, jumps: 0 });
  assert.deepEqual(walk().counts, { named: 0, unnamed: 1, jumps: 0 });
  assert.deepEqual(walk(act('souls:form-started', 0, SOULS[1])).counts, { named: 0, unnamed: 1, jumps: 0 });
  assert.equal(movesIn([at(placed(0, 0), placed(SEC, 5))]).counts.unnamed, 0, 'under 10 mm');
  assert.equal(movesIn([at({ ...placed(0, 0), place: null })]).shown, false);
});

// ---- what is kept of a seat ----

// made up: none is a real code, address or token
const CODE = 'qzvk-hxwp', URL_ = 'http://example.invalid/pair/qzvkhxwp?t=zzkqjx', TOKEN = `sk_zzkqjx_${'9f8e7d6c'.repeat(8)}`, CUT = `${'9f8e7d6c'.repeat(4)}-7`, LONG = `x${CUT}99kqzvtail`;
const LETTERS = 'zqkvjxwd', SECRETS = [CODE, URL_, TOKEN, CUT, LONG, LETTERS];

test('of a seat only each refusal\'s code, try and next are kept: no pairing, code, address, token or id reaches it', () => {
  const kept = refusalsOf([
    { words: ['act', `attend:${CUT}`], answer: { ok: false, code: 'role-taken', try: `join ${CUT} any`, next: `it is over: \`look ${CUT}\`` } },
    { words: ['act', 'attend:x'], answer: { ok: false, code: 'role-taken', try: `join ${LONG} any`, next: 'it is over: `look`' } },
    { words: ['act', 'x'], answer: { ok: true, phase: 'refused', receipt: { reason: 'together.too-far', try: { act: `walk:${CUT}`, name: 'walk' } }, next: 'walk up to the Soul who offered it, then accept again' } },
    { words: ['look'], answer: { ok: true, next: 'look' } },
    { words: ['wait', '30'], answer: { ok: false, code: 'role-taken' } },
    { words: ['pair', URL_], answer: { ok: false, code: 'role-taken', try: 'look', next: 'look' } },
    { words: ['join', 'x'], answer: { ok: false, code: 'role-taken', try: 'carry leave c-1', next: `pair ${CODE}` } },
    { words: ['join', 'x'], answer: { ok: false, code: 'role-taken', try: 'Ask your owner first.', next: `Pair again with ${CODE}.` } },
  ]);
  assert.deepEqual(kept, [
    { code: 'role-taken', try: 'join any', next: 'look', times: 2 },
    { code: 'together.too-far', try: 'act walk', next: 'walk', times: 1 },
    { code: 'role-taken', try: null, next: null, times: 1 },
    { code: 'role-taken', try: 'Ask', next: null, times: 1 },
  ]);
  // each made-up secret in every field, alone and inside every shape a client prints, for every command
  const shapes = (s) => [s, `look ${s}`, `act ${s}`, `act attend:${s}`, `join ${s} any`, `\`${s}\``, `\`act ${s}\``, `say ${s}`, `${s} is the word`, `then: ${s}`, `Open ${s} now.`,
    { command: s }, { command: `look ${s}` }, { act: s }, { act: `walk:${s}`, name: s }, { line: s }, { text: `${s} ${s}` }, [s], { [s]: s }, 7];
  const rows = [];
  for (const s of SECRETS) for (const v of shapes(s)) for (const words of [['act', s], ['look', s], ['join', s], ['together', 'offer', s], ['pair', s], ['pending'], [s]]) {
    rows.push({ words, at: s, [s]: s, answer: { ok: false, code: v, try: v, next: v, detail: s, step: s, url: s, code_link: s, events: [{ next: s }], receipt: { reason: s, try: v, [s]: s } } });
    rows.push({ words, answer: { phase: 'refused', receipt: { reason: v, try: v }, next: v, message: s } });
  }
  const text = JSON.stringify(refusalsOf(rows));
  // and no piece of one, six letters or more
  for (const s of SECRETS) for (let k = 0; k + 6 <= s.length; k++) assert.ok(!text.includes(s.slice(k, k + 6)), `kept a piece of ${s}: ${s.slice(k, k + 6)}`);
  assert.ok(!/example|http|[0-9a-f]{8}/.test(text));
  assert.deepEqual([...new Set(refusalsOf(rows).flatMap((r) => Object.keys(r)))].sort(), ['code', 'next', 'times', 'try']);
  for (const known of ['role-taken', 'together.too-far', 'already_linked', 'join-already-in', 'walk.stopped-short']) assert.ok(sourceWords().has(known), known);
  for (const s of SECRETS) assert.ok(!sourceWords().has(s));
});

test('a seat\'s file that is missing or cannot be read is "not shown", never an error, and keeps no more', () => {
  const dir = scratch('seat-'), file_ = join(dir, 'commands.jsonl'), row = JSON.stringify({ words: ['join', CUT], answer: { ok: false, code: 'role-taken', try: TOKEN } });
  assert.deepEqual(conferenceSeat(join(dir, 'none')), { refusals: 'not shown' });
  writeFileSync(file_, `${JSON.stringify({ words: ['pair', CODE], answer: { ok: false, code: CODE } })}\n${row}\n`);
  assert.deepEqual(conferenceSeat(dir), { refusals: [{ code: 'role-taken', try: null, next: null, times: 1 }] });
  writeFileSync(join(dir, 'commands.jsonl'), `${row}\n{"words":["join","${CUT}`);
  assert.deepEqual(conferenceSeat(dir), { refusals: [{ code: 'role-taken', try: null, next: null, times: 1 }], unread: 1 });
  assert.equal(CASES.conference.seat, conferenceSeat, 'never the shared summary');
});
