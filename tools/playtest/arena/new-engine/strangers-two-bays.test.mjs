// The strangers' two-bay case (E401, #5442): its layout and the room to take each part, its judge on made-up streams,
// its settings, its late seat and its end reasons, and that the first case is as it was. Each check is also given
// deliberate mistakes it must catch. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { ROW, frameBatch, partsBatch, places, sheetsBatch } from '../../rack-bay/first-build.mjs';
import { END_CLEAR, RAISE_SIDE, gripSpot, loadOf } from '../../../../v2/client/src/carry/carry.mjs';
import { CASES, SMOKE, THINK, boundOf, farthest, faultWords, judgeNodes, neverPass, passFaults, seatEnd, settings } from './strangers.mjs';
import { BAY_1, FRAME_DIR, GOAL, GOAL_26, MOVED, MOVED_TWO_BAYS, PLACES, TITLE, layout, slotMm, wholeBuilding } from './strangers-building.mjs';

const P = places(), ONE = 2 ** 30;
const entry = (kind) => JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/construction', `${kind.replace('mars:', '')}.json`), 'utf8'));
const E = Object.fromEntries([...new Set(PLACES.map((p) => p.kind))].map((k) => [k, entry(k)]));
const nameOf = (op) => op.title.replaceAll(' ', '_'), sizeOf = (n) => E[P[n].kind].geometry.bounds_mm.map((v) => v / 1000);
const pointsOf = (ops) => Object.fromEntries(ops.filter((o) => o.kind !== 'mars:deck_row_2').map((o) => [nameOf(o), [o.at[0], o.at[2]]]));
const E305 = () => [...partsBatch('g'), ...Object.entries(FRAME_DIR).flatMap(([n, d]) => frameBatch('g', n, d)), ...sheetsBatch('g')];
const OURS = () => layout('g', MOVED_TWO_BAYS).flatMap((b) => b.ops);

// Seen from above, metres: [x0, x1, z0, z1]
const rect = ([x, z], [w, d]) => [x - w / 2, x + w / 2, z - d / 2, z + d / 2];
const lies = (n, at) => { const [w, h, d] = sizeOf(n); return rect(at, [w, FRAME_DIR[n] ? h : d]); };
const gap = (a, b) => Math.hypot(Math.max(0, a[0] - b[1], b[0] - a[1]), Math.max(0, a[2] - b[3], b[2] - a[3]));
const overlap = (a, b) => a[0] < b[1] && b[0] < a[1] && a[2] < b[3] && b[2] < a[3];
const dot = ([x, z]) => [x, x, z, z];
const PLAN = Object.fromEntries(Object.keys(P).map((n) => { const [w, , d] = sizeOf(n); return [n, rect([ROW[0] + P[n].at[0], ROW[1] + P[n].at[1]], [w, d])]; }));
/** Eight are born on the first two rings round the entry point (worldd's `birth_ring`: 12 points each at 1 m and 2 m.
 *  Points are 0.52 m apart on the first, so at least every third can be taken, and 1.04 m on the second), and 0.5 m more. */
const ENTRY = JSON.parse(readFileSync(join(REPO_ROOT, 'worlds/templates/empty/entry.json'), 'utf8')), START = 2.5;

// The engine's numbers, read from its source, so a change there fails here
const src = (f) => readFileSync(join(REPO_ROOT, 'v2/crates', f), 'utf8');
const constant = (f, name) => Number(new RegExp(`const ${name}: \\w+ = ([\\d_]+);`).exec(src(f))[1].replaceAll('_', ''));
const REACH = constant('sim/src/activity/carry/mod.rs', 'GRIP_REACH') / 1e6, GRASP = constant('worldd/src/assembly.rs', 'GRASP') / 1e6;
const LOW = constant('sim/src/ground/mod.rs', 'BODY_LOW'), ROOM = END_CLEAR / 1e6;
/** A lying part blocks a body when it is 220 mm high or more: only the stair does (a frame lies on its 76 mm). */
const blocks = (n) => !FRAME_DIR[n] && E[P[n].kind].geometry.bounds_mm[1] >= LOW;

/** Where the client sends the two who take a part from where it lies: its front and its back. */
function takers(n, at) {
  const load = loadOf(E[P[n].kind]);
  if (FRAME_DIR[n]) return load.places.map((v) => [at[0], at[1] + FRAME_DIR[n] * v / 1e6]);   // its length lies along z
  return ['front', 'back'].map((end) => gripSpot({ pos: [at[0] * 1e6, 0, at[1] * 1e6], rot: [ONE, 0, 0, 0] }, load, end, null, null, true).map((v) => v / 1e6));
}
/** Beside a frame that can be raised from where it lies (1 and 3): either side of its foot and top, and the line between. */
function raisers(n, at) {
  if (!['frame_1', 'frame_3'].includes(n)) return [];
  const [w] = sizeOf(n), r = lies(n, at), beside = w / 2 + RAISE_SIDE / 1e6;
  return [-1, 1].map((s) => [at[0] + s * beside, at[0] + s * beside, r[2], r[3]]);
}

/** What is wrong with a layout (name → its middle), each as words. */
function faults(at) {
  const out = [], names = Object.keys(at);
  if (names.length !== 26) out.push(`${names.length} parts`);
  for (const [i, n] of names.entries()) {
    const r = lies(n, at[n]);
    for (const m of names.slice(i + 1)) if (overlap(r, lies(m, at[m]))) out.push(`${n} on ${m}`);
    for (const [p, s] of Object.entries(PLAN)) if (overlap(r, s)) out.push(`${n} on place ${p}`);
    if (gap(r, dot(ENTRY)) <= START) out.push(`${n} at the start`);
    // the take's own rules: ground under each taker, its hold in reach, the part's middle between them
    const two = takers(n, at[n]), half = (two[0][0] - two[1][0] || two[0][1] - two[1][1]) / 2, grips = Object.values(E[P[n].kind].points).filter((p) => p.role === 'grip');
    const axis = loadOf(E[P[n].kind]).axis, mid = axis === 1 ? sizeOf(n)[1] / 2 : 0, reach = Math.max(...grips.map((g) => g.at_mm[axis] / 1000 - mid));
    if (Math.abs(Math.abs(half) - reach) > REACH) out.push(`${n}'s takers can't reach`);
    if (Math.hypot((two[0][0] + two[1][0]) / 2 - at[n][0], (two[0][1] + two[1][1]) / 2 - at[n][1]) > GRASP) out.push(`${n} isn't between its takers`);
    for (const m of names.filter((x) => blocks(x))) {
      if (m !== n && two.some((t) => gap(dot(t), lies(m, at[m])) < ROOM)) out.push(`${m} blocks ${n}'s takers`);
      if (raisers(n, at[n]).some((l) => gap(l, lies(m, at[m])) < ROOM)) out.push(`${m} blocks ${n}'s raise`);
    }
    // a moved part is also clear of every carrier's body, and its own carriers of every other part
    for (const m of names.filter((x) => x !== n && MOVED_TWO_BAYS[n])) {
      if (two.some((t) => gap(dot(t), lies(m, at[m])) < ROOM)) out.push(`${n}'s takers on ${m}`);
      if (takers(m, at[m]).some((t) => gap(dot(t), r) < ROOM) || raisers(m, at[m]).some((l) => gap(l, r) < ROOM)) out.push(`${n} under ${m}'s crew`);
    }
  }
  return out;
}

test('all 26 parts are E305\'s own operations, but for the title and the seven moved points', () => {
  const theirs = E305(), ours = OURS();
  assert.equal(ours.length, 27);
  ours.forEach((o, k) => {
    const to = MOVED_TWO_BAYS[nameOf(theirs[k])];
    assert.deepEqual(o, { ...theirs[k], ...(k === 0 ? { title: TITLE } : {}), ...(to ? { at: [ROW[0] + to[0], 0, ROW[1] + to[1]] } : {}) });
  });
  assert.deepEqual(Object.keys(pointsOf(ours)).sort(), PLACES.map((p) => p.name).sort());
  assert.equal(ours[0].kind, 'mars:deck_row_2');
});

test('every part can be taken from where it lies, and lies on no part, place or start', () => {
  assert.deepEqual([REACH, GRASP, LOW, ROOM], [0.7, 1.5, 220, 0.34]);
  assert.deepEqual(Object.keys(P).filter(blocks), ['stair']);
  assert.deepEqual(faults(pointsOf(OURS())), []);
});

test('only those seven can\'t lie where E305 lays them, each on a place of the plan; frame_2 would also lie on frame_1', () => {
  const at = pointsOf(E305()), found = faults(at).filter((f) => / on |at the start|blocks|can't|isn't/.test(f) && !/takers on|under/.test(f));
  const onPlace = [...new Set(found.filter((f) => f.includes(' on place ')).map((f) => f.split(' on ')[0]))];
  assert.deepEqual(onPlace.sort(), Object.keys(MOVED_TWO_BAYS).sort());
  assert.ok(found.includes('frame_1 on frame_2'));
  assert.deepEqual(found.filter((f) => !f.split(' on ').some((n) => MOVED_TWO_BAYS[n])), [], 'nothing is wrong with the other 19');
  // each is at the nearest point: E305's own, for each in turn, is refused
  for (const n of Object.keys(MOVED_TWO_BAYS)) assert.ok(faults({ ...pointsOf(OURS()), [n]: at[n] }).some((f) => f.includes(n)), n);
});

test('the layout check catches each deliberate mistake', () => {
  const at = pointsOf(OURS()), move = (n, to) => faults({ ...at, [n]: to });
  assert.ok(move('joist_1_1', at.joist_1_2).some((f) => f.includes('joist_1_1 on joist_1_2')), 'a part on a part');
  assert.ok(move('sheet_2_1', [4, 9.336]).some((f) => f.includes('sheet_2_1 on place')), 'a part on a place');
  assert.ok(move('beam_1_low_l', [1, 1]).includes('beam_1_low_l at the start'), 'a part where Souls are born');
  assert.ok(move('stair', [8.7 - 1.2545 - 1.25 - 0.1, 5.88]).some((f) => /^stair blocks joist_1_1's takers$/.test(f)), 'the stair where a taker stands');
  assert.ok(move('stair', [2.97 - 1.25 - 0.2, 4.2]).includes('stair blocks frame_1\'s raise'), 'the stair beside a frame\'s raise');
  assert.ok(move('sheet_1_1', [5.8, 3.5]).some((f) => /sheet_1_1 (on frame_2|under)/.test(f)), 'a moved part under a crew');
  const { sheet_1_1: _gone, ...short } = at;
  assert.ok(faults(short).includes('25 parts'), 'a part short');
});

const SOULS = Array.from({ length: 8 }, (_, k) => `soul-${'ef'.repeat(16)}-${k}`);
const BODIES = (n) => Array.from({ length: n }, (_, k) => ({ id: `b.${k}`, kind: 'souls:body@1', parent: 'g.0', slot: null, soul: SOULS[k], pos: [0, 0, 0], rot: [ONE, 0, 0, 0] }));
const LAID = PLACES.map((_, k) => `p.${k + 1}`);
/** A made-up stream: 8 bodies, the plan, the named places' own parts in it, and `more` (which may replace any). */
function stream(filled, more = [], bodies = 8) {
  return new Map([{ id: 'g.0', kind: 'eden:ground', parent: 'z.0' }, { id: 's.1', kind: 'mars:deck_row_2@3', parent: 'g.0', slot: null, pos: [4e6, 0, 8.5e6], rot: [ONE, 0, 0, 0] },
    ...PLACES.flatMap((p, k) => (filled.includes(p.name) ? [{ id: LAID[k], kind: `${p.kind}@2`, parent: 's.1', slot: k + 1, pos: [0, 0, 0], rot: [ONE, 0, 0, 0] }] : [])), ...BODIES(bodies), ...more].map((n) => [n.id, n]));
}
const ALL = PLACES.map((p) => p.name);
const judged = (nodes, souls = SOULS) => wholeBuilding(judgeNodes(nodes, GOAL_26), nodes, { souls, laid: LAID });

test('the pass is all 26 places; bay 1 is its own line, and never the pass', () => {
  const full = judged(stream(ALL));
  assert.deepEqual([full.filled, full.of, full.bay1, full.bay2, full.souls, full.built, full.free, full.pass], [26, 26, { filled: 14, of: 14 }, { filled: 12, of: 12 }, { seen: 8, of: 8 }, true, true, true]);
  const bay1 = judged(stream(BAY_1));
  assert.deepEqual([bay1.bay1.filled, bay1.bay2.filled, bay1.filled, bay1.built, bay1.pass], [14, 0, 14, false, false], 'bay 1 full, bay 2 not');
  assert.equal(judgeNodes(stream(BAY_1), GOAL).pass, true, 'which the first case counts as its pass');
  for (const missing of ALL) assert.equal(judged(stream(ALL.filter((n) => n !== missing))).pass, false, `25 of 26, without ${missing}`);
  assert.deepEqual([judged(stream([])).filled, judged(new Map()).pass, judged(new Map()).found], [0, false, false]);
});

test('everything placed is no pass while a Soul is held, something is held, or a Soul isn\'t seen', () => {
  const crew = { id: 'c.1', kind: 'mars:carry_activity@1', parent: 'p.1', slot: null, pos: [0, 0, 0], rot: [ONE, 0, 0, 0], crewMembers: [{ body: 'b.0' }, { body: 'b.1' }] };
  const no = (what, j) => { assert.deepEqual([j.filled, j.built, j.free, j.pass], [26, true, false, false], what); return j; };
  const held = no('two Souls still hold a frame', judged(stream(ALL, [crew])));
  assert.deepEqual([held.holders[0].counted, held.holders[0].members.map((m) => m.mm)], [2, [null, null]]);
  assert.match(held.holders[0].members[0].why, /^not read/);
  no('one Soul in a crew that holds nothing', judged(stream(ALL, [{ ...crew, parent: 'g.0', crewMembers: [{ body: 'b.0' }] }])));
  no('a Soul in any other activity', judged(stream(ALL, [{ ...crew, kind: 'mars:talk_activity@1', parent: 'g.0' }])));
  assert.deepEqual(no('a kept share and no member', judged(stream(ALL, [{ ...crew, crewMembers: [], fields: { 5: 1 } }]))).kept, ['c.1']);
  assert.deepEqual(no('a load left in an empty crew', judged(stream(ALL, [{ ...crew, parent: 'g.0', crewMembers: [] }, { id: 'x.1', kind: 'mars:crate@1', parent: 'c.1', slot: 1 }]))).carried, ['x.1']);
  assert.deepEqual(no('a thing in a Soul\'s hands', judged(stream(ALL, [{ id: 'x.1', kind: 'mars:cup@1', parent: 'b.3', slot: 1 }]))).inHands, ['x.1']);
  assert.deepEqual(no('a Soul the stream doesn\'t show', judged(stream(ALL, [], 7))).souls, { seen: 7, of: 8 });
  const body = stream(ALL).get('b.7');
  assert.equal(no('another Soul\'s body in its place', judged(stream(ALL, [{ ...body, soul: 'soul-someone-else' }]))).souls.seen, 7);
  assert.equal(no('one Soul\'s body twice', judged(stream(ALL, [{ ...body, soul: SOULS[0] }]))).souls.seen, 7);
  assert.equal(no('a body with no Soul said', judged(stream(ALL, [{ ...body, soul: null }]))).souls.seen, 7);
  no('no Souls at all', judged(stream(ALL), []));
});

test('fake ids, wrong kinds and unknown numbers never count', () => {
  const fake = (more) => { const j = judged(stream(ALL, more)); assert.deepEqual([j.built, j.pass], [false, false]); return j; };
  const beam = PLACES.findIndex((p) => p.name === 'beam_2_high_r') + 1, one = stream(ALL).get(LAID[beam - 1]);
  // the right kind in the right place, but not a part the creator laid
  const j = judged(new Map([...stream(ALL.filter((n) => n !== 'beam_2_high_r')), ['q.9', { ...one, id: 'q.9' }]]));
  assert.deepEqual([j.filled, j.places.includes('beam_2_high_r'), j.fake, j.bay2.filled, j.pass], [25, false, ['q.9'], 11, false]);
  assert.deepEqual(fake([{ ...one, id: 'q.9' }]).fake, ['q.9'], 'one more in a place that is filled');
  assert.equal(fake([{ ...one, kind: 'mars:rack_upright_12ft@1' }]).filled, 25, 'a laid part changed to another kind');
  assert.deepEqual(fake([{ ...one, slot: 27 }]).odd.map((o) => o.slot), [27], 'a number the plan doesn\'t have');
  assert.equal(fake([{ ...one, slot: 1 }]).filled, 25, 'a beam in a frame\'s place');
  assert.equal(fake([{ ...one, parent: 'g.0' }]).filled, 25, 'loose, with its number still on it');
  // a crew with a member the stream doesn't have still holds someone, and that one's distance isn't read
  const ghost = judged(stream(ALL, [{ id: 'c.1', kind: 'mars:carry_activity@1', parent: 'p.1', slot: null, crewMembers: [{ body: 'zz.9' }], carryGrips: { load: 'p.1', phase: 'souls:held', holds: [{ body: 'zz.9', handsUm: [[0, 0, 0], [0, 0, 0]] }] } }]));
  assert.deepEqual([ghost.pass, ghost.holders[0].members[0].mm], [false, null]);
  assert.match(ghost.holders[0].members[0].why, /body's place/);
  const none = wholeBuilding(judgeNodes(stream(ALL), GOAL_26), stream(ALL), { souls: SOULS, laid: [] });
  assert.deepEqual([none.filled, none.fake.length, none.pass], [0, 26, false], 'no list of laid parts counts nothing');
});

test('a counted holder far from its hands is reported, and the farthest each was is kept', () => {
  const at = (x) => { const nodes = stream(['frame_1'], [{ id: 'c.1', kind: 'mars:carry_activity@1', parent: 'p.1', slot: null, crewMembers: [{ body: 'b.0' }, { body: 'b.1' }],
    carryGrips: { load: 'p.1', phase: 'souls:held', holds: [{ body: 'b.0', handsUm: [[609_500, 1_050_000, 0], [609_500, 1_350_000, 0]] }] } }]); nodes.get('b.0').pos = [x * 1e6, 0, 5.604e6]; return judged(nodes).holders; };
  assert.deepEqual(slotMm('mars:deck_row_2', 1), [0, 0, -2896]);
  assert.equal(slotMm('mars:deck_row_2', 27), null);
  assert.deepEqual([at(4.9595)[0].counted, at(4.9595)[0].members[0].mm, at(5.9395)[0].counted, at(5.9395)[0].members[0].mm], [2, 350, 2, 1330]);
  const far = {};
  for (const [x, s] of [[4.9595, 10], [5.9395, 20], [5, 30]]) farthest(far, at(x), s);
  assert.deepEqual(far['c.1 b.0'], { part: 'p.1', mm: 1330, s: 20, notRead: 0 });
  assert.deepEqual(far['c.1 b.1'], { part: 'p.1', mm: null, s: null, notRead: 3 }, 'never 0 mm for one that was never read');
});

test('a carried part\'s holders have their own farthest record, kept apart from a standing part\'s', () => {
  const holders = (mm, how) => [{ crew: 'c.1', part: 'p.1', how, counted: 1, kept: 0, members: [{ body: 'b.0', mm }] }];
  const standing = {}, carried = {};
  for (const [mm, how, s] of [[350, 'standing', 1], [660, 'carried', 2], [900, 'carried', 3], [null, 'carried', 4]]) {
    farthest(standing, holders(mm, how), s);
    farthest(carried, holders(mm, how), s, 'carried');
  }
  assert.deepEqual(standing, { 'c.1 b.0': { part: 'p.1', mm: 350, s: 1, notRead: 0 } });
  assert.deepEqual(carried, { 'c.1 b.0': { part: 'p.1', mm: 900, s: 3, notRead: 1 } });
});

test('settings: 8 seats, at least 6, 60 minutes each and one late; the pass time is said', () => {
  const of = (...a) => settings(['--case', 'rack-building-two-bays', ...a]);
  const s = of();
  assert.deepEqual([s.n, s.minutes, s.late, s.seed, s.pass_s, s.c.message], [8, 60, 120, 1, 3700, 'Please help build the rack building.']);
  assert.deepEqual([of('--seats', '6').n, of('--seats', '7', '--late', '300').pass_s, of('--late', '30').pass_s], [6, 3700, 3630]);
  // the first seats' clients end at 3600 s; the world takes an away Soul out of its crew 120 s later
  assert.ok(s.pass_s < s.minutes * 60 + 120);
  for (const bad of [['--seats', '5'], ['--seats', '9'], ['--seats', '6.5'], ['--seats', 'x'], ['--minutes', '20'], ['--minutes', '61'], ['--late', '0'], ['--late', '3600'], ['--late', 'x']]) assert.ok(of(...bad).refused, bad.join(' '));
  assert.match(settings(['--case', 'none']).refused, /^no case none/);
  assert.equal(CASES['rack-building-two-bays'].message, CASES['rack-building'].message);
});

test('the late seat has its own full 60 minutes, from when it really starts', () => {
  const run = { whole: true, start: 1_000_000, late: 120, minutes: 60 };
  const lateAt = run.start + 121_900;   // the harness looks every 2 s
  assert.ok(boundOf({ ...run, lateAt }) >= lateAt + 3_600_000 + 30_000);
  assert.ok(boundOf({ ...run, lateAt: null }) >= run.start + 3_720_000, 'before it starts, its time is already kept');
  assert.ok(boundOf({ ...run, whole: false, lateAt }) < lateAt + 3_600_000, 'the first case\'s end would cut it short');
});

test('a Soul the world took out of its crew, a seat that stopped early or moves that weren\'t read can never be a pass', () => {
  const faults = (followed = {}, seatEnds = {}) => passFaults({ followed: { fault: null, gone: [], ...followed }, seatEnds });
  assert.deepEqual(faults(), []);
  assert.deepEqual(faults({}, { a: { why: 'its time ended' } }), []);
  assert.match(faults({ gone: [{ body: 'b.1' }] })[0], /took a Soul out/);
  assert.match(faults({ fault: 'a gap' })[0], /could not all be read/);
  for (const why of ['stopped early: exit code 0', 'stopped after its time: exit code 1', 'did not start', 'ended by the harness']) assert.equal(faults({}, { a: { why: 'its time ended' }, b: { why } }).length, 1, why);
});

test('no pass while a seat is cut off, nor ever after a harness fault in the disconnect', () => {
  const none = { followed: { fault: null, gone: [] }, seatEnds: {} }, events = (fault, away) => ({ fault: () => fault, away: () => away });
  assert.deepEqual(passFaults({ ...none, events: events(null, false) }), []);
  assert.deepEqual(passFaults({ ...none, events: events(null, true) }), ['a seat is cut off']);
  assert.deepEqual(passFaults({ ...none, events: events('harness fault: x', false) }), ['harness fault: x']);
});

test('a smoke run can never pass, whatever it shows; its length and events are its own, and the real case\'s are not changed', () => {
  const s = settings(['--case', 'SMOKE-two-bays', '--seed', '1']), real = settings(['--case', 'rack-building-two-bays', '--seed', '1']);
  assert.deepEqual([s.n, s.minutes, s.late, s.pass_s, s.c.smoke, real.c.smoke], [8, 6, 60, null, true, undefined]);
  assert.deepEqual([s.c.stage, s.c.message, s.c.goal, s.c.whole], [real.c.stage, real.c.message, real.c.goal, real.c.whole]);
  for (const bad of [['--seats', '7'], ['--minutes', '7'], ['--minutes', '60'], ['--late', '120'], ['--seed', '0']]) assert.ok(settings(['--case', 'SMOKE-two-bays', ...bad]).refused, bad.join(' '));
  for (let seed = 1; seed <= 200; seed++) {
    const { plan: { interruption: i, disconnect: d } } = settings(['--case', 'SMOKE-two-bays', '--seed', String(seed)]);
    assert.ok([i.at_s, d.at_s].every((t) => t >= 90 && t <= 240) && d.for_s >= 30 && d.for_s <= 80 && d.at_s + d.for_s + 10 < 360 && d.at_s > s.late + 20, `seed ${seed}`);
  }
  assert.equal(SMOKE, 'SMOKE: NOT A RESULT');
  assert.deepEqual(passFaults({ followed: { fault: null, gone: [] }, seatEnds: {}, smoke: true }), [SMOKE]);
  const full = judged(stream(ALL));
  assert.equal(full.pass, true);
  assert.deepEqual([neverPass(full).pass, neverPass(full).met, neverPass(full).filled], [false, true, 26]);
});

test('a whole run\'s fault keeps only this harness\'s own words, never an address, an answer or a log', () => {
  const e = (message) => faultWords(new Error(message));
  assert.equal(e('the world did not start'), 'the world did not start');
  assert.equal(e('bo: its pairing failed'), 'bo: its pairing failed');
  assert.equal(e('the stream does not show the layout: http://127.0.0.1:1/?code=QK7'), 'the stream does not show the layout');
  assert.equal(e('the creator\'s edit (QK7-29PX) was refused'), 'the creator\'s edit');
  for (const bad of ['fetch failed ws://127.0.0.1:1 token_f0f0', 'QK7-29PX', '']) assert.match(e(bad), /^an error, its words not kept \(line not known\)$/);
  assert.match(faultWords(null), /^an error/);
});

test('each end is reported as itself', () => {
  const end = (o) => seatEnd({ ranS: 3600.4, minutes: 60, ...o });
  assert.equal(end({ code: 0 }), 'its time ended');
  assert.equal(end({ code: 0, ranS: 900 }), 'stopped early: exit code 0', 'a clean exit too soon isn\'t its time ending');
  assert.equal(end({ code: 1, ranS: 900 }), 'stopped early: exit code 1');
  assert.equal(end({ signal: 'SIGKILL', ranS: 900 }), 'stopped early: signal SIGKILL');
  assert.equal(end({ code: 1 }), 'stopped after its time: exit code 1');
  assert.equal(end({ signal: 'SIGSEGV' }), 'stopped after its time: signal SIGSEGV');
  assert.equal(end({ signal: 'SIGTERM', byHarness: true, ranS: 900 }), 'ended by the harness');
  assert.equal(end({ error: true, ranS: 0 }), 'did not start');
});

test('the first case keeps its own layout, judge, seats, minutes and end', () => {
  const c = CASES['rack-building'], s = settings(['--case', 'rack-building']);
  assert.deepEqual([s.n, s.minutes, s.late, s.seed, 'pass_s' in s, c.whole, c.goal], [4, 20, 120, 1, false, undefined, GOAL]);
  assert.deepEqual([settings([]).name, settings([]).n, settings(['--seats', '6', '--case', 'rack-building']).n], ['rack-bay', 4, 6]);
  assert.deepEqual([GOAL.slots, GOAL.first.size, GOAL_26.slots], [14, 14, 26]);
  assert.equal(boundOf({ start: 5000, late: 120, minutes: 20 }), 5000 + 1_320_000);
  assert.deepEqual(pointsOf(layout('g').flatMap((b) => b.ops)).frame_2, [ROW[0] + 2.3, ROW[1] - 5.7]);
  assert.deepEqual(MOVED, { frame_2: [2.3, -5.7], beam_1_low_l: [-4.5, -1.4], beam_1_high_l: [-5.6, -1.4], sheet_1_1: [4.9, -4.3], sheet_1_2: [-6.2, -4.4], sheet_2_1: [2.6, 4.5], sheet_2_2: [-2.6, 4.6] });
  assert.equal(THINK.length, 6);
});
