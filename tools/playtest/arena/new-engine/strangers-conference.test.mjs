// The strangers' conference case (#5380): its judge on made-up records, what it records of a stream, its world and what
// it keeps of a seat. No world runs here, and no test deletes or signals anything: the one world exported is kept in
// its own new folder under .local/. Whether the real stream player is the same with the wrap is not shown here: that
// needs its built package.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join, relative } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { pinnedClient } from '../../../../v2/client/test/compat/pinned/source.mjs';
import { CASES, FAILED_AFTER, NOT_SAVED, caseOf, chosen, run, watchCase } from './strangers.mjs';
import {
  conferenceFacts, conferenceGoal, conferenceRecorder, conferenceSeat, conferenceTemplate, judgeConference, movesOf, partReader,
  otherRefusals, readingOf, refusalsOf, rowOf, sourceWords, tapPlays, tapPosts, STAY_US,
} from './strangers-conference.mjs';
import { decode, encode } from '../../../../apps/web/node_modules/cborg/cborg.js';

// the client's refusal codes (sourceWords) are the pinned release's (#7363): unpacked here if no seat has yet
await pinnedClient();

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
/** A poll at world time `s` s, with the newest part the pointer names played (`stream` changes what the pointer named). */
const poll = (s, r, stream = {}) => ({ t: 'poll', stream: { generation: 'g1', newest: 7, played: 7, world: s * SEC, through: s * SEC - 100_000, asleep: false, ...stream }, reading: r });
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
  only(rows((r) => r.splice(8, 0, { t: 'break', why: 'error' })), { free: 'not shown' });
  only(rows((r) => r.splice(7, 0, { t: 'break', why: 'error' })), { free: 'not shown' });
  only(rows((r) => { r[7].reading = reading({ souls: { 1: { holds: 1 } } }); }), { free: 'not met' });
  assert.equal(judgeConference(rows((r) => r.splice(7, 0, { t: 'break', why: 'a whole new copy' }))).rules.free.result, 'met', 'a whole new copy is a full reading');
});

test('the end is current only with the newest part played, in one generation, and the pointer moved on; else it is not shown', () => {
  const end = (first, second, at = [5, 13]) => {
    const r = lecture();
    r.rows.splice(7, 2, poll(at[0], reading(), first), poll(at[1], reading(), second));
    return r;
  };
  const stale = (...a) => {
    only(end(...a), { free: 'not shown' });
    assert.equal(judgeConference(end(...a)).moves.shown, false, 'nor is it shown that nothing moved after it');
  };
  // a still world passes: no new part, and its pointer moves on
  assert.equal(judgeConference(end({}, {})).pass, true);
  assert.equal(judgeConference(end({ newest: 6, played: 6 }, {})).pass, true, 'and one with a part between them, played');
  // part 8 cannot be read: the pointer names it, the copy stays at 7 and shows everyone free
  stale({}, { newest: 8 });
  stale({ newest: 8 }, { newest: 8 });
  // the newest named ahead of what was played at the first reading only, however soon it was played after
  stale({ newest: 8, played: 7 }, { newest: 8, played: 8 });
  stale({ played: null }, {});
  stale({ newest: null, played: null }, { newest: null, played: null });
  // a pointer that does not change: a world that has gone, or a pointer that is no longer there
  stale({}, {}, [5, 5]);
  stale({ world: 9 * SEC }, { world: 9 * SEC });
  stale({ through: 9 * SEC }, { through: 9 * SEC });
  stale({}, {}, [13, 5]);
  // another generation, though each was played to its newest; a newest part that went back; asleep; not read whole
  stale({}, { generation: 'g2' });
  stale({}, { newest: 6, played: 6 });
  stale({}, { asleep: true });
  for (const k of ['generation', 'newest', 'world', 'through']) stale({}, { [k]: null });
  const none = lecture();
  none.rows[8].stream = null;
  only(none, { free: 'not shown' });
});

test('what was not seen is "not shown", not "not met", when the end is not current or anything was not read', () => {
  const unplayed = { newest: 8 }, all = { started: 'not shown', together: 'not shown', stayed: 'not shown', ended: 'not shown', free: 'not shown' };
  const idle = { case: 'conference', souls: SOULS, rows: [part(1, reading()), poll(1, reading()), poll(9, reading(), unplayed)] };
  assert.deepEqual(results(idle), all);
  // a term that failed every rule, with a part after it that cannot be read: another may have met them
  const failed = lecture({ second: null, set: { sets: [] }, down: stepsDown(45 * SEC, { events: [] }) });
  assert.deepEqual(results(failed), { ...ALL, started: 'not met', together: 'not met', stayed: 'not met', ended: 'not met' });
  failed.rows[8] = poll(13, reading(), unplayed);
  assert.deepEqual(results(failed), all);
  // still the speaker at the last reading, which is not current
  const on = lecture({ down: [], end: reading({ speaker: 0, listeners: [1, 2] }) });
  on.rows[5].reading = reading({ speaker: 0, listeners: [1, 2] });
  on.rows[8] = poll(13, on.rows[8].reading, unplayed);
  only(on, { ended: 'not shown', free: 'not shown' });
  // a break anywhere does the same, outside the term too
  const before = lecture({ second: null });
  before.rows.unshift({ t: 'break', why: 'a missing part' });
  only(before, { together: 'not shown', stayed: 'not shown' });
});

test('a listener or a speaker who leaves and comes back inside one part starts the stay again', () => {
  const listens = (id_, k) => entry(5 * SEC, { links: [{ id: id_, type: 'eden:listener', ends: [BODY[k], LECTURE] }] });
  const at = (body, frame) => ({ node: body, at: 25 * SEC, frame, place: [0, 0, 0], vel: null });
  /** The two sit from 8 s, with a part at 25 s that shows them as before and holds `entries`; the speaker ends it at 45 s. */
  const during = (entries, made = [listens(id(33), 1), listens(id(34), 2)], until = 45) => {
    const r = lecture({ until });
    r.rows[2].entries.push(...made);
    r.rows.splice(5, 0, part(25, r.rows[4].reading, entries));
    return r;
  };
  assert.equal(judgeConference(during([])).pass, true, 'a part with nothing of theirs changes nothing');
  // the listener's link removed and made again: the readings on both sides show it seated
  const again = [entry(25 * SEC, { unlinks: [id(34)] }), entry(25 * SEC, { links: [{ id: id(35), type: 'eden:listener', ends: [BODY[2], LECTURE] }] })];
  only(during(again), { stayed: 'not met' });
  assert.equal(judgeConference(during(again, undefined, 55.5)).pass, true, 'exactly 30 s from that part\'s end');
  only(during(again, undefined, 55), { stayed: 'not met' });
  // its place: out of the seat and back, with its link kept
  only(during([entry(25 * SEC, { poses: [at(BODY[2], `${GROUND}/`), at(BODY[2], `${BENCH}/1`)] })]), { stayed: 'not met' });
  assert.equal(judgeConference(during([entry(25 * SEC, { poses: [at(BODY[2], `${BENCH}/1`)] })])).pass, true, 'a place in its own seat is not leaving it');
  // the speaker out of the lectern's slot and back; another Soul's move or link is not theirs
  only(during([entry(25 * SEC, { poses: [at(BODY[0], `${GROUND}/`), at(BODY[0], `${LECTURE}/1`)] })]), { stayed: 'not met' });
  assert.equal(judgeConference(during([entry(25 * SEC, { unlinks: [id(36)], poses: [at(BODY[3], `${GROUND}/`)] })], [listens(id(33), 1), listens(id(34), 2), listens(id(36), 3)])).pass, true);
  // an unlink of a link nobody saw made may be theirs: that part is not shown, and no stay counts across it
  only(during([entry(25 * SEC, { unlinks: [id(99)] })]), { stayed: 'not shown' });
  // the speaker's own link removed and another made in one part: the first link's stay ends there
  const swapped = during([entry(25 * SEC, { unlinks: [LINK], events: [] }), ...takes(25 * SEC).map((e) => ({ ...e, links: e.links.map((l) => ({ ...l, id: id(32) })) }))]);
  assert.equal(judgeConference(swapped).pass, false);
  // it steps down and is linked again in one part, where the second listener sits: that reading is the second link's
  const relinked = lecture({ second: null });
  relinked.rows[5] = part(45, reading({ speaker: 0, listeners: [1, 2] }), [...stepsDown(45 * SEC), entry(45 * SEC, { links: [{ id: id(32), type: 'eden:speaker', ends: [BODY[0], LECTURE] }] })]);
  relinked.rows[6] = part(48, reading(), [entry(48 * SEC, { actor: { by: 'world' }, cause: { by: 'world' }, events: [], unlinks: [id(32)] })]);
  only(relinked, { together: 'not met', stayed: 'not met' });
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
  // what the program asks first, before it makes a folder or starts anything
  const asked = (given) => chosen((k, d) => (Object.hasOwn(given, k) ? given[k] : d));
  for (const name of ['toString', '__proto__', '']) assert.throws(() => asked({ case: name }), /no such case/);
  for (const seats of ['2', 'three', '']) assert.throws(() => asked({ case: 'conference', seats }), /3 seats or more/);
  assert.throws(() => asked({ case: 'conference', record: '60' }), /no --record/);
  assert.deepEqual([asked({}), asked({ seats: '1', record: '60' }), asked({ case: 'conference' }), asked({ case: 'conference', seats: '3' })], [CASES['rack-bay'], CASES['rack-bay'], CASES.conference, CASES.conference]);
  const main = readFileSync(join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers.mjs'), 'utf8').split('async function main(args, use, running) {')[1];
  assert.ok(main.indexOf('c = chosen(opt)') < main.indexOf('mkdirSync(') && main.indexOf('mkdirSync(') < main.indexOf('await startWorld('));
  // the program itself, with every part of it made to throw: it stops at the name, exits 2 and makes no folder
  const none = scratch('name-'), used = [], never = (k) => () => { used.push(k); throw new Error(k); };
  const use = (cases) => ({ cases, ...Object.fromEntries(['startWorld', 'stopWorld', 'streamViewer', 'closeViewers', 'pairSeat', 'spawn', 'templateFacts', 'fetch', 'exit', 'on', 'nap', 'now', 'write', 'rename', 'read'].map((k) => [k, never(k)])), print: never('print'), printError: () => {} });
  for (const [k, args] of [['--case', 'toString'], ['--case', '__proto__'], ['--case', ''], ['--case', 'conference', '--seats', '2']].entries()) assert.equal(await run([...args, '--dir', join(none, `${k}`)], use(CASES)), 2);
  assert.equal(await run(['--case', 'conference', '--dir', join(none, 'judge')], use({ conference: { ...CASES.conference, judge: undefined } })), 2);
  assert.deepEqual([used, readdirSync(none)], [[], []]);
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
  // the rehearsal's screen lecture (#5766) stands where it is, as Eden's lecture
  assert.deepEqual(placed(ops), placed(was).map(([d, ...rest]) => [d.replace('screen_lecture', 'hall_lecture'), ...rest]));
  assert.deepEqual(ops.filter((o) => o.op === 'place').map((o) => [o.name, o.def]), [['hall-lecture', 'core/hall_lecture@1'], ['conference-question', 'core/conference_question@1'], ['bench-1', 'core/bench@1'], ['bench-2', 'core/bench@1']]);
  const shipped = eden.batches.flatMap((b) => b.ops).filter((o) => o.op === 'define' && ['core-hall_lecture', 'core-conference_question'].includes(o.def.name));
  assert.deepEqual(ops.filter((o) => o.op === 'define'), shipped);
  assert.ok(!/audience|presentation|speaker|listener|rehears/i.test(JSON.stringify({ ...t, batches: [ops.filter((o) => o.op === 'place')] })), 'no name says who goes where');
  assert.throws(() => conferenceTemplate({ batches: [{ ops: [{ op: 'place', name: 'another-thing', def: 'core/bench@1' }] }] }), /no name for/);
});

test('its export is Eden\'s lecture, question stand and two benches, and nothing else is placed', async () => {
  // the exporter keeps its template's path as it is given: here from the repository, as `exportFacts` gives a whole one
  const dir = scratch('export-'), asked = [];
  const text = readFileSync(await conferenceFacts(dir, (template, out, map) => {
    asked.push(template, out, map);
    execFileSync(process.execPath, ['v2/tools/import-eden/export/export.ts', '--template', relative(REPO_ROOT, template), '--out', out, '--map', map], { cwd: REPO_ROOT, timeout: 180_000, stdio: ['ignore', 'ignore', 'pipe'] });
    return out;
  }), 'utf8'), facts = JSON.parse(text);
  assert.deepEqual(asked, [join(dir, 'conference.template.json'), join(dir, 'template.facts.json'), 'content/worlds/eden/map.json']);
  for (const f of [text, readFileSync(asked[0], 'utf8')]) assert.ok(![REPO_ROOT, homedir()].some((p) => f.includes(p)), 'a file of the test holds a real path');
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
  const took = () => rec.record.rows.splice(0).map((r) => (r.t === 'break' ? r.why : r.t === 'part' ? `${r.from}:${r.entries.length}` : 'poll'));
  play(1); rec.poll(); rec.message({ t: 'snapshot' }); rec.message({ t: 'error' });
  assert.deepEqual(took(), [], 'nothing before it begins');
  rec.begin();
  play(4); play(5); rec.poll();
  assert.deepEqual(took(), ['40:1', '50:1', 'poll']);
  const point = (generation, newest, at) => rec.message({ t: 'pointer', p: { generation, newest, newestTo: at, quietUntil: null, anchorWorld: at + 5 } });
  point('g1', 5, 100);
  play(6);
  point('g2', 1, 200);
  play(0); play(1);
  assert.deepEqual(took(), ['60:1', '0:1', '10:1'], 'the next generation is numbered from 0');
  play(0);
  assert.deepEqual(took(), ['a missing part', '0:1'], 'and one generation never is again');
  play(1);
  took();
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

test('a poll says what the pointer named and what was played of it, and after the end nothing more is kept', async () => {
  const entriesOf = await partReader(), v = view({ links: { [BODY[0]]: [OWN] } });
  const rec = conferenceRecorder({ name: 'conference', goal: GOAL, souls: [SOULS[0]], view: v, entriesOf });
  const play = (number) => { rec.played(file(number, [])); rec.message({ t: 'part', p: { number, from: 0, to: 1 } }); };
  const point = (p) => rec.message({ t: 'pointer', p: { generation: 'g1', newest: 3, newestTo: 50, quietUntil: null, anchorWorld: 60, ...p } });
  const polled = () => rec.poll().rows.at(-1).stream;
  rec.begin();
  assert.equal(polled(), null, 'no pointer yet');
  play(2);
  point({});
  assert.deepEqual(polled(), { generation: 'g1', newest: 3, world: 60, through: 50, asleep: false, played: null }, 'a part before any pointer is of no generation known');
  play(3);
  assert.equal(polled().played, 3);
  // the worker posts the pointer before its part: part 4 named, and never posted
  point({ newest: 4, newestTo: 70, anchorWorld: 80 });
  assert.deepEqual([polled().newest, polled().played], [4, 3]);
  play(4);
  point({ newest: 4, newestTo: 70, quietUntil: 95, anchorWorld: 100 });
  assert.deepEqual([polled().played, polled().world, polled().through], [4, 100, 95]);
  // another generation, a whole new copy, a pointer with no times, a sleeping world
  point({ generation: 'g2', newest: 4 });
  assert.deepEqual([polled().generation, polled().newest, polled().played], ['g2', 4, null]);
  play(0);
  rec.message({ t: 'snapshot' });
  assert.equal(polled().played, null);
  rec.message({ t: 'pointer', p: { asleep: true } });
  assert.deepEqual(polled(), { generation: null, newest: null, world: null, through: null, asleep: true, played: null });
  const kept = rec.record.rows.length;
  rec.end();
  play(1); rec.poll(); rec.message({ t: 'error' }); rec.message({ t: 'snapshot' }); rec.message(null);
  assert.equal(rec.record.rows.length, kept);
});

test('a saved record judged again gives the same verdict, whole', () => {
  const records = [lecture(), lecture({ set: { sets: [] } }), lecture({ second: null }), lecture({ down: stepsDown(45 * SEC, { actor: null }) }), lecture({ end: reading({ souls: { 1: { holds: 1 } } }) }),
    { case: 'conference', souls: SOULS, rows: [] }, { ...lecture(), rows: [{ t: 'break', why: 'error' }, ...lecture().rows] },
    { ...lecture(), rows: [part(0.5, reading(), [move('souls:step-aside', { 1: BODY[1], 2: id(40), 3: BODY[0], 4: [1, 2, 3], 5: [4, 5, 6] }, BODY[0]), entry(0, { events: [], poses: [placed(0, 0), placed(5, 900)] })]), ...lecture().rows] }];
  for (const r of records) assert.deepEqual(judgeConference(JSON.parse(JSON.stringify(r))), JSON.parse(JSON.stringify(judgeConference(r))));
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

// #5720: real parts, copied from the public stream of a fake-mind conference run on the test farm, kept as text
// (strangers-conference-parts.json says what they are). The first few follow each other; the rest are the run's first
// parts with a link, an unlink, a set, a pose and an event.
const realParts = () => Object.entries(read('tools/playtest/arena/new-engine/strangers-conference-parts.json').parts)
  .map(([n, b]) => ({ n: Number(n), bytes: Buffer.from(b, 'base64') })).sort((a, b) => a.n - b.n);
/** `bytes` as `stream/lz.rs` packs them, in one run of literals. */
const lz = (bytes) => { const varint = (n) => (n < 128 ? [n] : [(n & 127) | 128, ...varint(Math.floor(n / 128))]); return Uint8Array.from([...varint(bytes.length), ...varint(bytes.length), ...bytes, 0]); };

test('real parts of a real world are read by the judge whole: every entry, and no break', async () => {
  const entriesOf = await partReader(), parts = realParts(), v = view({ links: { [BODY[0]]: [OWN] } });
  assert.ok(parts.length >= 4);
  const kinds = new Set();
  for (const { n, bytes } of parts) {
    const rows = entriesOf(bytes), told = decode(bytes, { useMaps: true }).get(5);
    assert.equal(rows.length, Number(told), `part ${n}: the entries it says it holds`);
    for (const r of rows) for (const k of ['links', 'unlinks', 'sets', 'poses', 'events']) if (r[k].length) kinds.add(k);
  }
  assert.deepEqual([...kinds].sort(), ['events', 'links', 'poses', 'sets', 'unlinks']);
  // played in order, as the stream's worker plays them: the ones that follow each other in one record, each other alone
  const record = (list) => {
    const rec = conferenceRecorder({ name: 'conference', goal: GOAL, souls: [SOULS[0]], view: v, entriesOf });
    rec.begin();
    for (const { n, bytes } of list) { rec.played(bytes); rec.message({ t: 'part', p: { number: n, from: n, to: n } }); }
    return rec.record.rows;
  };
  const run = parts.filter(({ n }, i) => n === parts[0].n + i);
  const rows = [record(run), ...parts.slice(run.length).map((p) => record([p]))].flat();
  assert.deepEqual(rows.filter((r) => r.t === 'break'), []);
  assert.equal(rows.filter((r) => r.t === 'part').length, parts.length);
});

test('a part whose context travels packed (a format-2 generation) gives the same entries as one whose context is plain', async () => {
  const entriesOf = await partReader();
  for (const { n, bytes } of realParts()) {
    const m = decode(bytes, { useMaps: true });
    assert.ok(m.get(10) instanceof Uint8Array, `part ${n} has a plain context`);
    const packed = encode(new Map([...m].map(([k, x]) => [k, k === 10 ? encode(new Map([[1, 2], [2, lz(x)]])) : x])));
    assert.deepEqual(entriesOf(packed), entriesOf(bytes), `part ${n}`);
  }
});

// #5720: on the test farm a lane's folder is a link. The stream worker's `replica` resolves by the hook to the package's
// path as given; imported by its file URL, the same file is realpathed into a second copy, and a wrap of that copy's
// player saw no part (every part a break) and no link. Run in its own process: the hook is one per process.
test('behind a linked folder, both wraps are on the stream worker\'s own player: its parts are read and its links kept', () => {
  const at = join(REPO_ROOT, '.local', 'strangers-conference-link');
  mkdirSync(at, { recursive: true });
  const dir = mkdtempSync(join(at, 'pkg-'));
  mkdirSync(join(dir, 'real'));
  writeFileSync(join(dir, 'real', 'replica.js'), 'export class StreamPlayer { play() { return "{}"; } playDeferred() { return "{}"; } query() { return new Uint8Array([0x80]); } snapshot() { return new Uint8Array([0x80]); } }\nexport const OWN = { ...Object.getOwnPropertyDescriptors(StreamPlayer.prototype) };\n');
  symlinkSync('real', join(dir, 'link'));
  const bytes = Buffer.from(file(0, [log(5, 2, [[8, [said('souls:effect')]]])])).toString('hex');
  const child = `
    const [link, hex] = process.argv.slice(1);
    const { hookOnce, tapLinks } = await import(${JSON.stringify(join(REPO_ROOT, 'tools/playtest/observer/new-engine/stream.mjs'))});
    const { conferenceWatch } = await import(${JSON.stringify(join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-conference.mjs'))});
    hookOnce(link);
    globalThis.self = { postMessage() {} };
    const watch = await conferenceWatch({ nodes: new Map(), links: () => [], until: async () => true }, { pkg: link });
    await tapLinks(link);
    await watch.begin([]);
    const { StreamPlayer, OWN } = await import('replica');
    new StreamPlayer().play(Uint8Array.from(Buffer.from(hex, 'hex')));
    self.postMessage({ t: 'part', p: { number: 0, from: 0, to: 9 } });
    const rows = watch.look(false).record.rows;
    console.log(JSON.stringify({ rows: rows.map((r) => (r.t === 'break' ? r.why : r.t + ':' + r.entries.length)), links: StreamPlayer.prototype.query !== OWN.query.value }));`;
  const out = JSON.parse(execFileSync(process.execPath, ['--input-type=module', '-e', child, join(dir, 'link'), bytes], { cwd: REPO_ROOT, encoding: 'utf8' }));
  assert.deepEqual(out, { rows: ['part:1'], links: true });
});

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
  // #5709, the full hall's 239: sitting puts its place on the seat (465 mm up), and a walk that starts, stops or turns
  // between two records is not a jump; along the ground beyond its speeds, or up into a standing slot, still is
  const own = (...poses) => movesIn([act('souls:form-started', 0), at(...poses)]).counts.jumps;
  assert.equal(own(placed(0, 0), placed(SEC, 0, 465, { frame: 'b/2', sit: true })), 0, 'sat down');
  assert.equal(own(placed(0, 0, 465, { frame: 'b/2', sit: true }), placed(SEC, 0)), 0, 'stood up');
  assert.equal(own(placed(0, 0), placed(SEC, 0, 465, { frame: 'l/1' })), 1, 'up into a standing slot');
  assert.equal(own(placed(0, 0), placed(4 * SEC, 70, 0, { vel: [1.4 * SEC, 0, 0] })), 0, 'a walk that started between two records');
  assert.equal(own(placed(0, 0, 0, { vel: [1.4 * SEC, 0, 0] }), placed(SEC / 5, 100, 0, { vel: [-1.4 * SEC, 0, 0] })), 0, 'a turn');
  assert.equal(own(placed(0, 0), placed(SEC / 10, 3000)), 1, 'three metres in a tenth of a second at rest');
  assert.equal(own(placed(0, 0, 0, { vel: [1.4 * SEC, 0, 0] }), placed(SEC, 2000, 0, { vel: [1.4 * SEC, 0, 0] })), 1, 'farther than its speed');
  assert.equal(movesIn([at({ ...placed(0, 0), place: null })]).shown, false);
});

// ---- a whole run, with nothing real in it ----

/** The files of these runs, kept in memory: the errors below hold the real home folder, so nothing of a run's is written
 *  to a disk, even when a check is taken out. */
const kept = new Map();
const put = (f, s) => { kept.set(f, s); }, get = (f) => { if (!kept.has(f)) throw new Error('no such file'); return kept.get(f); };
const swap = (x, y) => { kept.set(y, get(x)); kept.delete(x); };

/** Runs `name` with a made-up world, stream, seats and clock: no process, world, seat or connection is made, and no
 *  signal is sent. `parts` replaces any of them; `c`, parts of the case. → what it printed, its exit and its files */
async function fakeRun(name, parts = {}, c = {}, args = []) {
  const dir = scratch('run-'), printed = [], handlers = {}, exits = [];
  let clock = 0;
  const seat = (label) => ({ label, soul: `s_${label}`, folder: join(dir, 'seats', label), home: join(dir, 'seats', label), stop: async () => ({ ok: true }) });
  const rows = lecture().rows;
  const use = {
    cases: { [name]: { ...CASES[name], facts: async () => 'facts', seat: () => ({ refusals: [] }), ...c,
      ...(name === 'conference' && !c.watch ? { watch: async () => ({ begin: async () => {}, look: () => ({ record: lecture() }) }) } : {}) } },
    startWorld: async () => ({ page: 'http://world.invalid/w/dev/', directory: 'http://directory.invalid' }), stopWorld: async () => ({ stopped: true }),
    streamViewer: async () => ({ nodes: new Map(), errors: [] }), closeViewers: () => {}, templateFacts: () => 'facts',
    pairSeat: async ({ label }) => seat(label), fetch: async () => ({ ok: true }),
    spawn: () => ({ stderr: { on: () => {} }, kill: () => {} }), write: put, rename: swap, read: get,
    print: (s) => printed.push(s), printError: (s) => printed.push(s), exit: (n) => exits.push(n), on: (k, f) => { handlers[k] = f; },
    nap: async (ms) => { clock += ms; }, now: () => clock, ...(typeof parts === 'function' ? parts({ handlers, rows, seat }) : parts),
  };
  const code = await run(['--case', name, '--dir', dir, ...args], use);
  const text = (f) => kept.get(join(dir, f)) ?? null;
  const json = (f) => JSON.parse(text(f) ?? 'null');
  const r = { code, exits, handlers, dir, printed };
  /** What there is now, after anything else the test does. */
  r.now = async () => {
    for (let k = 0; k < 20; k++) await new Promise((ok) => setImmediate(ok));
    return Object.assign(r, { text: printed.join('\n'), out: json('strangers.json'), record: json('conference-record.json'), files: ['strangers.json', 'conference-record.json'].map((f) => text(f) ?? '') });
  };
  return r.now();
}
// Words that are in nothing else, with each shape of a path and an address. Each is put together when the tests run, so
// this file holds none: the home folder of whoever runs them, a Linux and a macOS home that are made up, and local
// addresses. None may be printed, or be in either file a run keeps.
const at4 = [127, 0, 0, 1].join('.'), local = ['local', 'host'].join('');
const PLACES = [homedir(), ['', 'home', 'zqlinux', 'zqrun'].join('/'), ['', 'Users', 'zqmac', 'zqrun'].join('/'), ['ws:', '', `${at4}:7431`, 'zqsocket'].join('/'), `${at4}:7432`, `${local}:7433`];
const MADE_UP = [...PLACES, 'zqword'].join(' ');
const BAD = () => Object.assign(new Error(`${MADE_UP}/seat/.souls`), { stack: `Error: ${MADE_UP}\n    at zqplace (${PLACES.join('/x.mjs:1:2)\n    at (')}/x.mjs:1:2)` });
/** Fails if what a run printed, or either file it keeps, holds any of them, or any other path or address. */
function holdsNone(r) {
  for (const [k, s] of [r.text, ...r.files].entries()) {
    for (const p of [...PLACES, r.dir, REPO_ROOT, at4, `${local}:`]) assert.ok(!s.includes(p), `${['printed', 'the result', 'the record'][k]} holds a path or an address`);
    assert.ok(!/zq|\.souls|node:|file:|wss?:\/\/|https?:|\.invalid/.test(s), `${['printed', 'the result', 'the record'][k]}`);
  }
}
const throws = () => { throw BAD(); };

/** Fails unless a run that failed says so wherever it can: what it printed, the file it saved and its exit code. */
function noPass(r, { code = undefined, failed = undefined, stopped = undefined }) {
  assert.ok(!/PASS/.test(r.text), r.text);
  assert.ok(!/"pass": true/.test(r.files[0]), 'the saved file says pass');
  assert.deepEqual([r.out.final, r.out.failed, r.out.stopped], [true, failed, stopped]);
  if (r.out.verdict) assert.ok(r.out.verdict.pass === false && r.printed.some((s) => s.includes('verdict: stopped short: ')));
  if (code !== undefined) assert.equal(r.code, code);
  assert.ok((r.code === 1 || r.exits.length) && r.exits.every((n) => n === 1), 'the exit code is not 0');
}

test('the record keeps no text of the stream that is not a name: no path, address or error in any place there is text', async () => {
  for (const bad of [...PLACES, MADE_UP, `souls:${PLACES[4]}`, `${local}:7433`, 'zqa:zq b', 'ZQ:zq']) {
    const all = rowOf(log(5, 2, [[7, [new Map([[1, 5], [2, raw(31)], [3, bad], [4, [raw(21), raw(2)]]]), new Map([[1, 4], [2, raw(2)], [3, 28], [4, bad]])]], [8, [said(bad, [[1, bad]]), said('souls:step-aside', [[3, bad], [4, bad]])]]]));
    const r = readingOf(view({ links: { [BODY[0]]: [OWN, { type: bad, end: LECTURE }] }, body: { parent: page(90), slot: null, pos: [0, 0, 0] },
      more: [{ id: page(90), kind: bad, parent: page(1), slot: null, pos: [0, 0, 0], rot: [2 ** 30, 0, 0, 0] }, { id: page(91), kind: `${bad}_activity`, parent: page(1), crewMembers: [{ role: bad, body: page(21), soul: page(11) }] }] }), GOAL, [SOULS[0]]);
    const phase = view();
    phase.nodes.get(page(2)).fields[28] = bad;
    // the stream's errors, in each way they can come
    const rec = conferenceRecorder({ name: 'conference', goal: GOAL, souls: [SOULS[0]], view: view(), entriesOf: () => { throw new Error(bad); } });
    rec.begin();
    rec.played(new Uint8Array(1));
    for (const m of [{ t: 'error', message: bad }, { t: 'format', format: bad }, { t: 'part', p: { number: bad, from: 1, to: 2 } }, { t: 'part', get p() { throw new Error(bad); } }]) rec.message(m);
    assert.deepEqual(rec.record.rows.map((x) => x.why ?? x.t), ['error', 'error', 'a missing part', 'entries not read', 'part', 'a message not read']);
    const record = { ...rec.record, rows: [...rec.record.rows, { t: 'part', from: 1, to: 2, entries: [all], reading: r }, poll(1, r), poll(9, readingOf(phase, GOAL, [SOULS[0]]))] };
    const files = [JSON.stringify(judgeConference(record)), JSON.stringify(record)];
    holdsNone({ text: '', files, dir: REPO_ROOT });
    assert.ok(files[1].includes('other:name'));
  }
});

test('a conference run prints its file\'s name, and no path or error\'s words from anything that fails', async () => {
  const clean = holdsNone;
  const good = await fakeRun('conference');
  clean(good);
  assert.deepEqual([good.code, good.printed.at(-1), good.out.verdict.pass], [0, '3.0s out strangers.json', true]);
  // each part of a run that can fail before its verdict: the run says where, stops what it started, and is no pass
  for (const [parts, c, where] of [
    [{}, { facts: throws }, 'making the world'], [{ startWorld: throws }, {}, 'making the world'], [{ streamViewer: throws }, {}, 'reading the stream'],
    [{}, { watch: throws }, 'reading the stream'], [{ pairSeat: throws }, {}, 'pairing the seats'], [{ fetch: throws }, {}, 'pairing the seats'],
    [{}, { watch: async () => ({ begin: throws, look: () => ({ record: lecture() }) }) }, 'reading the lecture'], [{ spawn: throws }, {}, 'running the seats'],
    [{}, { key: throws }, 'running the seats'], [{}, { line: throws }, 'running the seats'],
  ]) {
    let stopped = 0;
    const r = await fakeRun('conference', { stopWorld: async () => { stopped++; return { stopped: true }; }, ...parts }, c);
    clean(r);
    assert.equal(r.out.failed, `while ${where}`);
    assert.equal(stopped, parts.startWorld || c.facts ? 0 : 1, where);
    assert.ok(r.printed.some((s) => s.endsWith(`failed: while ${where}`)));
    noPass(r, { code: 1, failed: `while ${where}` });
    // how far it got is saved too, from the time its stream is watched
    assert.equal('verdict' in r.out, !(parts.startWorld || c.facts || parts.streamViewer || c.watch === throws), where);
  }
  // the clean-up itself, after a whole run and after one that failed: one fixed line, and exit 1
  const fixed = 'strangers: the run ended on an error, which is not printed';
  for (const [parts, c] of [[{ stopWorld: throws }, {}], [{ closeViewers: throws }, {}], [{ pairSeat: async ({ label }) => ({ label, soul: 's', folder: 'f', home: 'h', stop: throws }) }, {}], [{}, { seat: throws }]]) {
    let stopped = 0;
    const r = await fakeRun('conference', { stopWorld: async () => { stopped++; return { stopped: true }; }, ...parts }, c);
    clean(r);
    assert.ok(r.printed.includes(fixed));
    assert.equal(stopped, parts.stopWorld ? 0 : 1, 'what comes after the step that failed is stopped too');
    noPass(r, { code: 1, failed: 'while cleaning up' });
    const twice = await fakeRun('conference', parts, { ...c, says: throws });
    clean(twice);
    noPass(twice, { code: 1, failed: 'while cleaning up' });
  }
  const says = await fakeRun('conference', {}, { says: throws });
  clean(says);
  noPass(says, { code: 1, failed: 'while printing the result' });
  // what a seat's program writes to its errors is only counted
  const loud = await fakeRun('conference', { spawn: () => ({ stderr: { on: (k, f) => f(Buffer.from(MADE_UP)) }, kill: () => {} }) });
  clean(loud);
  assert.ok(loud.printed.some((s) => s.endsWith(`ada: wrote ${Buffer.byteLength(MADE_UP)} bytes of errors`)));
  assert.deepEqual([loud.code, loud.out.verdict.pass], [0, true]);
  // the stream's own errors are counted too, and a folder that cannot be made
  const errs = await fakeRun('conference', { streamViewer: async () => ({ nodes: new Map(), errors: [MADE_UP, MADE_UP] }) }, { watch: async () => ({ begin: async () => {}, look: () => ({ record: lecture({ second: null }) }) }) });
  clean(errs);
  assert.equal(errs.out.viewerErrors, 2);
  const file_ = join(scratch('file-'), 'a-file');
  writeFileSync(file_, '');
  const printed = [], code = await run(['--case', 'conference', '--dir', join(file_, 'zqrun')], { cases: CASES, print: (s) => printed.push(s), printError: (s) => printed.push(s), now: () => 0 });
  assert.deepEqual([code, printed], [1, [fixed]]);
});

test('an error nothing caught, during a conference run, its clean-up or after it, prints one fixed line and stops the run', async () => {
  const fixed = 'strangers: the run ended on an error, which is not printed';
  for (const event of ['uncaughtException', 'unhandledRejection']) {
    // during the watch: what the run started is stopped, and the run is no pass, though its record is
    let stopped = 0;
    const mid = await fakeRun('conference', ({ handlers }) => { let naps = 0; return { stopWorld: async () => { stopped++; return { stopped: true }; }, nap: async () => { if (++naps === 1) handlers[event](BAD()); }, now: () => naps * 2000 }; },
      { watch: async () => { let k = 0; return { begin: async () => {}, look: (fresh) => ({ record: fresh && k++ === 0 ? lecture({ second: null }) : lecture() }) }; } });
    assert.equal(stopped, 1);
    noPass(mid, { code: 1, failed: 'while running the seats' });
    // after a run that passed, printed it and saved it: it is saved again as no pass, and the run says so
    const after = await fakeRun('conference');
    assert.deepEqual([after.code, after.out.verdict.pass], [0, true]);
    after.handlers[event](BAD());
    await after.now();
    assert.deepEqual([after.exits, after.out.failed, after.out.verdict.pass, after.out.final], [[1], 'while cleaning up', false, true]);
    assert.ok(after.printed.indexOf(FAILED_AFTER) > after.printed.findIndex((s) => s.includes('verdict: PASS')));
    const bad = await fakeRun('conference', { stopWorld: throws });
    bad.handlers[event](BAD());
    noPass(await bad.now(), { code: 1, failed: 'while cleaning up' });
    for (const r of [mid, after, bad]) {
      assert.ok(r.printed.includes(fixed));
      holdsNone(r);
    }
  }
  // a signal whose clean-up fails
  const again = await fakeRun('conference', ({ handlers }) => { let naps = 0; return { stopWorld: throws, nap: async () => { if (++naps === 1) handlers.SIGTERM('SIGTERM'); }, now: () => naps * 2000 }; },
    { watch: async () => ({ begin: async () => {}, look: () => ({ record: lecture({ second: null }) }) }) });
  noPass(again, { code: 1, stopped: 'SIGTERM', failed: 'while cleaning up' });
  holdsNone(again);
  assert.ok(again.printed.includes(fixed) && again.printed.some((s) => s.endsWith('SIGTERM: stopping')));
});

test('anything that fails after a lecture that passed makes it no pass: in what is printed, in the saved file and by the exit code', async () => {
  // each of these runs passes by its record, and only what fails is different; the first shows that
  const whole = await fakeRun('conference');
  assert.deepEqual([whole.code, whole.exits, whole.out.verdict.pass, whole.out.final, whole.out.failed, whole.out.stopped], [0, [], true, true, undefined, undefined]);
  assert.ok(whole.printed.some((s) => s.includes('verdict: PASS: ')));
  holdsNone(whole);

  // nothing saved before the clean-up ends says pass, or is final: a run that is cut off there has no result
  const early = [];
  await fakeRun('conference', { write: (f, s) => { early.push([f.endsWith('strangers.json'), s]); put(f, s); } });
  const saves = early.filter(([is]) => is).map(([, s]) => JSON.parse(s));
  assert.ok(saves.length >= 2 && saves.every((s) => !('verdict' in s) && !('final' in s)), 'its file is written early, with no verdict');
  assert.ok(early.filter(([is]) => is).every(([, s]) => !/"pass"/.test(s)), 'nor in its timeline');

  for (const parts of [{ closeViewers: throws }, { stopWorld: throws }]) {
    const r = await fakeRun('conference', parts);
    noPass(r, { code: 1, failed: 'while cleaning up' });
    holdsNone(r);
  }
  // a stop that fails by its answer: a world still there, or with no pid (it was made, and cannot be stopped); a seat's
  // client that did not end; and any other answer
  const seat = (answer) => ({ pairSeat: async ({ label }) => ({ label, soul: 's', folder: 'f', home: 'h', stop: async () => answer }) });
  for (const parts of [{ stopped: false }, { stopped: false, reason: 'no pid' }, {}, undefined, null, { stopped: 'true' }].map((x) => ({ stopWorld: async () => x }))
    .concat([{ ok: false, code: MADE_UP }, { ok: 'true' }, {}, null, undefined].map(seat))) {
    const r = await fakeRun('conference', parts);
    noPass(r, { code: 1, failed: 'while cleaning up' });
    holdsNone(r);
  }
  // a fault or a signal while the run is cleaning up, at each step of it
  for (const step of ['nap', 'closeViewers', 'stopWorld']) {
    for (const [event, given, expected] of [['uncaughtException', BAD(), { failed: 'while cleaning up' }], ['unhandledRejection', BAD(), { failed: 'while cleaning up' }],
      ['SIGTERM', 'SIGTERM', { stopped: 'SIGTERM' }], ['SIGINT', 'SIGINT', { stopped: 'SIGINT' }], ['SIGHUP', 'SIGHUP', { stopped: 'SIGHUP' }]]) {
      const r = await fakeRun('conference', ({ handlers }) => ({ [step]: async () => { handlers[event](given); return { stopped: true }; } }));
      noPass(r, { code: 1, ...expected });
      holdsNone(r);
      assert.deepEqual(r.exits, [1], 'and it ends once');
      assert.ok(!r.printed.includes(FAILED_AFTER), 'it failed before its result, not after');
    }
  }
  // a fault and two signals in one clean-up: every reason is kept, the first of each kind, and it still ends once
  const many = await fakeRun('conference', ({ handlers }) => ({ stopWorld: async () => { handlers.SIGTERM('SIGTERM'); handlers.uncaughtException(BAD()); handlers.SIGINT('SIGINT'); return { stopped: true }; } }));
  noPass(many, { code: 1, failed: 'while cleaning up', stopped: 'SIGTERM' });
  holdsNone(many);
  assert.deepEqual([many.exits, many.printed.includes(FAILED_AFTER)], [[1], false]);
  // a fault, and a signal, in the middle of the watch, which then judges a lecture that passed
  for (const [event, given, expected] of [['uncaughtException', BAD(), { failed: 'while running the seats' }], ['SIGTERM', 'SIGTERM', { stopped: 'SIGTERM' }]]) {
    const r = await fakeRun('conference', ({ handlers }) => { let naps = 0; return { nap: async () => { if (++naps === 1) handlers[event](given); }, now: () => naps * 2000 }; },
      { watch: async () => { let k = 0; return { begin: async () => {}, look: (fresh) => ({ record: fresh && k++ === 0 ? lecture({ second: null }) : lecture() }) }; } });
    noPass(r, { code: 1, ...expected });
    holdsNone(r);
    assert.deepEqual(judgeConference(r.record).pass, true, 'its record is a pass');
  }
  // a signal after the run has passed, printed it and saved it
  const late = await fakeRun('conference');
  late.handlers.SIGTERM('SIGTERM');
  await late.now();
  assert.deepEqual([late.exits, late.out.stopped, late.out.verdict.pass, late.out.final], [[1], 'SIGTERM', false, true]);
  assert.ok(late.printed.includes(FAILED_AFTER));
  holdsNone(late);
});

test('a last save that fails prints one fixed line and no verdict, is not exit 0, and leaves no file that says pass', async () => {
  const final = (f, s) => /"final": true/.test(s) && f.endsWith('strangers.json.new');
  const fails = {
    'its write': { write: (f, s) => { if (final(f, s)) throw BAD(); put(f, s); } },
    'half its write': { write: (f, s) => { if (final(f, s)) { put(f, s.slice(0, 40)); throw BAD(); } put(f, s); } },
    'its rename': { rename: throws },
  };
  for (const [what, parts] of Object.entries(fails)) {
    const r = await fakeRun('conference', parts);
    assert.equal(r.code, 1, what);
    assert.deepEqual([r.printed.at(-1), r.printed.filter((s) => /NO RESULT/.test(s)).length], [NOT_SAVED, 1], what);
    assert.ok(!/PASS|verdict/.test(r.text), what);
    assert.ok(!('verdict' in r.out) && !('final' in r.out) && !/"pass"/.test(r.files[0]), what);
    holdsNone(r);
  }
  assert.equal(NOT_SAVED, 'NO RESULT: the result wasn\'t saved');
  // saved as a pass, but what is there is not what was written or cannot be read back; a save that fails once; a record
  // that cannot be saved: the file is saved once more, as no pass
  let first = 0, once = 0;
  for (const parts of [{ read: throws }, { read: () => '{}' }, { read: (f) => { if (++first === 1) throw BAD(); return get(f); } },
    { rename: (x, y) => { if (++once === 1) throw BAD(); swap(x, y); } }, { write: (f, s) => { if (f.endsWith('conference-record.json')) throw BAD(); put(f, s); } }]) {
    const r = await fakeRun('conference', parts);
    assert.deepEqual([r.code, r.printed.at(-1), r.printed.filter((s) => /NO RESULT/.test(s)).length], [1, NOT_SAVED, 1]);
    assert.ok(!/PASS|verdict/.test(r.text));
    assert.deepEqual([r.out.final, r.out.failed, r.out.verdict.pass], [true, 'while saving the result', false]);
    assert.ok(!/"pass": true/.test(r.files[0]));
    holdsNone(r);
  }
  // an earlier save that fails, while the run watches and in its clean-up: the run goes on to its end, and is no pass
  for (const k of [1, 2]) {
    let n = 0;
    const r = await fakeRun('conference', { write: (f, s) => { if (f.endsWith('strangers.json') && ++n === k) throw BAD(); put(f, s); } });
    noPass(r, { code: 1, failed: k === 1 ? 'while running the seats' : 'while cleaning up' });
    holdsNone(r);
  }
  // the result was saved as a pass, then something failed, and it could not be saved again: only the exit code and what
  // is printed can say so, so a reader of the file must ask for exit code 0 too
  let saved = 0;
  const stuck = await fakeRun('conference', { write: (f, s) => { if (final(f, s) && ++saved >= 2) throw BAD(); put(f, s); } });
  stuck.handlers.uncaughtException(BAD());
  await stuck.now();
  assert.deepEqual([stuck.exits, stuck.printed.filter((s) => /NO RESULT/.test(s)), saved], [[1], [FAILED_AFTER, NOT_SAVED], 3]);
  holdsNone(stuck);
  // a run that cannot print: it still ends, as no pass
  const mute = await fakeRun('conference', { print: throws, printError: throws });
  noPass(mute, { code: 1, failed: 'while making the world' });
  for (const [event, given] of [['uncaughtException', BAD()], ['SIGTERM', 'SIGTERM']]) assert.doesNotThrow(() => mute.handlers[event](given));
  noPass(await mute.now(), { code: 1, failed: 'while making the world', stopped: 'SIGTERM' });
  const broken = await fakeRun('conference', { stopWorld: throws, printError: throws });
  noPass(broken, { code: 1, failed: 'while cleaning up' });
  const a = join(scratch('file-'), 'a-file');
  writeFileSync(a, '');
  assert.equal(await run(['--case', 'conference', '--dir', join(a, 'run')], { cases: CASES, print: throws, printError: throws, now: () => 0 }), 1);
  let lines = 0;
  const cut = await fakeRun('conference', ({ handlers }) => ({ print: (s) => { if (/verdict/.test(s)) { lines++; throw BAD(); } } }));
  assert.deepEqual([lines, cut.code, cut.out.failed, cut.out.verdict.pass], [1, 1, 'while printing the result', false]);
});

test('the record a run saves is the one its verdict was made from, whatever the stream does after', async () => {
  const entriesOf = await partReader(), v = view({ links: { [BODY[0]]: [OWN] } });
  let rec;
  const watch = async () => {
    rec = conferenceRecorder({ name: 'conference', goal: GOAL, souls: [SOULS[0]], view: v, entriesOf });
    let at = 0;
    const step = () => { at += SEC; rec.played(file(at / SEC, [])); rec.message({ t: 'pointer', p: { generation: 'g1', newest: at / SEC, newestTo: at, quietUntil: null, anchorWorld: at } }); rec.message({ t: 'part', p: { number: at / SEC, from: at - 1, to: at } }); };
    return { begin: async () => rec.begin(), step, look: (fresh) => { if (fresh) step(); else rec.end(); return { record: fresh ? rec.poll() : rec.record }; } };
  };
  let watching;
  // the stream goes on while the run stops its seats and its world: an error, a new copy and more parts
  const later = async () => { watching.step(); rec.message({ t: 'error' }); rec.message({ t: 'snapshot' }); watching.step(); return { stopped: true }; };
  const r = await fakeRun('conference', { stopWorld: later }, { watch: async () => (watching = await watch()) }, ['--minutes', '1', '--late', '2']);
  assert.ok(r.record.rows.length > 10);
  const { s, boundS, ...verdict } = r.out.verdict;
  assert.deepEqual([r.code, boundS, s >= boundS], [0, 62, true]);
  assert.deepEqual(JSON.parse(JSON.stringify(judgeConference(r.record))), verdict);
  assert.ok(r.record.rows.every((x) => x.t !== 'break'));
});

test('a rack run prints what it did: its world, its seats, its whole path, and an error\'s own words', async () => {
  const bay = { id: 'b.1', kind: 'mars:rack_bay@1', parent: 'g.0', slot: null };
  const built = new Map([['b.1', bay], ...[0, 1, 2, 3, 4, 5].map((s) => [`p.${s}`, { id: `p.${s}`, kind: 'mars:rack_beam@1', parent: 'b.1', slot: s }])]);
  const rack = (parts = {}) => fakeRun('rack-bay', { streamViewer: async () => ({ nodes: built, errors: [] }), ...parts }, { facts: undefined, seat: undefined }, ['--seats', '2']);
  const r = await rack();
  assert.deepEqual([r.code, r.printed], [0, ['0.0s world http://world.invalid/w/dev/', "0.0s ada: paired s_ada, owner's message sent", "0.0s bo: paired s_bo, owner's message sent",
    '0.0s ada: started, thinks 2-10 s', '0.0s stream: 6/6 filled, 0 crews, 0 holding', '0.0s verdict: PASS: 6/6 filled, 0 crews holding 0', `3.0s out ${join(r.dir, 'strangers.json')}`]]);
  assert.deepEqual(Object.keys(r.handlers).sort(), ['SIGHUP', 'SIGINT', 'SIGTERM']);
  assert.deepEqual(r.out.verdict, { found: true, filled: 6, of: 6, crews: [], held: 0, built: true, free: true, pass: true, s: 0, boundS: 1320 });
  assert.equal(r.record, null);
  const rackError = () => { throw Object.assign(new Error('a made-up rack error'), { stack: 'Error: a made-up rack error\n    at a made-up place' }); };
  const failed = await rack({ pairSeat: rackError });
  assert.deepEqual([failed.out.failed, failed.printed.at(-2)], ['a made-up rack error', '0.0s failed: a made-up rack error']);
  const cleanup = await rack({ stopWorld: rackError });
  assert.deepEqual([cleanup.code, cleanup.printed.at(-1)], [1, 'strangers: Error: a made-up rack error\n    at a made-up place']);
  for (const x of [{ stopped: false }, { stopped: false, reason: 'no pid' }, undefined]) {
    const s = await rack({ stopWorld: async () => x, pairSeat: async ({ label }) => ({ label, soul: `s_${label}`, folder: 'f', home: 'h', stop: async () => ({ ok: false }) }) });
    assert.deepEqual([s.code, s.out.failed, s.out.verdict.pass, s.printed.slice(0, -1)], [0, undefined, true, r.printed.slice(0, -1)]);
  }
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
  // a refusal of any other command is counted, with no word or code of it kept; every other row is not one
  const others = [{ words: ['pair', CODE], answer: { ok: false, code: CODE } }, { words: ['wait', '30'], answer: { phase: 'refused', code: 'role-taken' } }, { words: CODE, answer: { ok: false } }, { answer: { ok: false } },
    { words: ['pair', CODE], answer: { ok: true } }, { words: ['join', CODE], answer: { ok: false } }, { words: ['wait'] }, null, 7, CODE];
  assert.equal(otherRefusals(others), 4);
  assert.equal(otherRefusals(rows), rows.filter((r) => !['act', 'look', 'join', 'together'].includes(r.words[0])).length);
  assert.ok(!JSON.stringify(refusalsOf(others)).includes(CODE));
  for (const known of ['role-taken', 'together.too-far', 'already_linked', 'join-already-in', 'walk.stopped-short']) assert.ok(sourceWords().has(known), known);
  for (const s of SECRETS) assert.ok(!sourceWords().has(s));
});

test('a seat\'s file that is missing or cannot be read is "not shown", never an error, and keeps no more', () => {
  const dir = scratch('seat-'), file_ = join(dir, 'commands.jsonl'), row = JSON.stringify({ words: ['join', CUT], answer: { ok: false, code: 'role-taken', try: TOKEN } });
  assert.deepEqual(conferenceSeat(join(dir, 'none')), { refusals: 'not shown' });
  writeFileSync(file_, `${JSON.stringify({ words: ['pair', CODE], answer: { ok: false, code: CODE } })}\n${row}\n`);
  assert.deepEqual(conferenceSeat(dir), { refusals: [{ code: 'role-taken', try: null, next: null, times: 1 }], 'other refusals': 1 });
  writeFileSync(join(dir, 'commands.jsonl'), `${row}\n{"words":["join","${CUT}`);
  assert.deepEqual(conferenceSeat(dir), { refusals: [{ code: 'role-taken', try: null, next: null, times: 1 }], 'other refusals': 0, unread: 1 });
  assert.equal(CASES.conference.seat, conferenceSeat, 'never the shared summary');
});
