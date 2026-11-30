// What a run's end reports (#5442), on made-up streams: known answers and deliberate mistakes. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { namesInSource } from '../../rack-bay/raise-check.mjs';
import { slotMm } from './strangers-building.mjs';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import * as runEnd from './run-end.mjs';

const { CANNOT_TELL, NEAR, endOfRun, follow, tapPlayer } = runEnd;

const codes = namesInSource(), ONE = 2 ** 30, NONE = [ONE, 0, 0, 0];
const SOULS = [0, 1, 2, 3].map((k) => ({ label: 'abcd'[k], soul: `soul-${'ef'.repeat(16)}-${k}` }));
const body = (k, x, z, more = {}) => ({ id: `b.${k}`, kind: 'souls:body@1', parent: 'g.0', slot: null, soul: SOULS[k].soul, pos: [x * 1e6, 0, z * 1e6], rot: NONE, ...more });
const crew = (more = {}) => ({ id: 'c.1', kind: 'mars:carry_activity@1', parent: 'f.1', slot: null, pos: [0, 0, 0], rot: NONE, crewMembers: [{ body: 'b.0' }, { body: 'b.1' }], carryField: 'valid',
  carryGrips: { crew: 'c.1', load: 'f.1', phase: 'souls:held', holds: [[0, 609_500], [1, -609_500]].map(([k, x]) => ({ body: `b.${k}`, handsUm: [[x, 1_050_000, 0], [x, 1_350_000, 0]] })) }, ...more });
/** frame_1 held in its place by a and b; c and d somewhere else. */
const world = (more = []) => new Map([{ id: 'g.0', kind: 'eden:ground', parent: 'z.0' }, { id: 's.1', kind: 'mars:deck_row_2@3', parent: 'g.0', slot: null, pos: [4e6, 0, 8.5e6], rot: NONE },
  { id: 'f.1', kind: 'mars:rack_upright_12ft@1', parent: 's.1', slot: 1, pos: [0, 0, 0], rot: NONE }, crew(), body(0, 4.9595, 5.604), body(1, 3.0405, 5.604), body(2, 0, 0), body(3, 1, 0), ...more].map((n) => [n.id, n]));
const played = () => { const f = follow(codes); f.take(0, []); return f; };
const end = (nodes, followed = played()) => endOfRun(nodes, { souls: SOULS, followed, slotMm });

test('a Soul in a crew or holding something is "way out not tested"; nobody is called stuck or free', () => {
  const e = end(world());
  assert.deepEqual(e.souls.slice(0, 2).map((s) => [s.way, s.inCrews, s.holds[0].part, s.holds[0].mm]), [['way out not tested', ['c.1'], 'f.1', 350], ['way out not tested', ['c.1'], 'f.1', 350]]);
  assert.match(e.souls[2].way, /^in no crew or other activity and holding nothing here; no way out was tested$/);
  // in an empty crew, in any other activity, or with a thing in its hands
  for (const more of [crew({ id: 'c.2', parent: 'g.0', crewMembers: [{ body: 'b.2' }], carryGrips: undefined }), { id: 't.1', kind: 'mars:talk_activity@1', parent: 'g.0', crewMembers: [{ body: 'b.2' }] }, { id: 'x.1', kind: 'mars:cup@1', parent: 'b.2', slot: 1 }]) {
    const x = end(world([more]));
    assert.equal(x.souls[2].way, 'way out not tested', more.id);
    assert.ok(!/stuck|\bfree\b/.test(JSON.stringify({ souls: x.souls, held: x.held })), 'no one is called stuck or free');
  }
});

test('a Soul whose client ended, or whom the world took out of its crew, is never counted as out', () => {
  const ended = endOfRun(world(), { souls: SOULS, followed: played(), slotMm, ended: ['c'] }).souls;
  assert.deepEqual(ended.slice(2).map((s) => [s.way.slice(0, 18), s.clientEnded, s.takenOutByTheWorld]), [['way out not tested', true, false], ['in no crew or othe', false, false]]);
  const f = played(); f.gone.push({ at: 1, crew: 'c.1', body: 'b.3' });
  assert.deepEqual(end(world(), f).souls.slice(2).map((s) => [s.way === 'way out not tested', s.takenOutByTheWorld]), [[false, false], [true, true]]);
  const broken = moves('not an entry');
  assert.equal(end(world(), broken).souls[2].takenOutByTheWorld, 'not read');
  assert.equal(moves(m({ 2: 1, 6: id(8), 8: [m({ 1: 'souls:member-gone', 2: m({ 1: id(8) }) })] })).fault !== null, true, 'one that names nobody stops the reader');
});

test('every part still held is listed with its hold\'s real distance, or "not read"', () => {
  const one = (nodes) => end(nodes).held;
  assert.deepEqual(one(world()).map((h) => [h.part, h.counted, h.kept, h.holds.map((x) => x.mm)]), [['f.1', 2, 0, [350, 350]]]);
  assert.deepEqual(one(world([body(0, 5.9395, 5.604)]))[0].holds.map((x) => x.mm), [1330, 350], 'one who walked off is still counted');
  const kept = one(world([crew({ crewMembers: [{ body: 'b.0' }], fields: { 5: 1 } })]))[0];
  assert.deepEqual([kept.counted, kept.holds.map((x) => x.mm)], [2, [350, null]]);
  assert.match(kept.holds[1].why, /^not read: a kept share has no body/);
  assert.match(one(world([crew({ carryGrips: undefined, carryField: 'invalid' })]))[0].holds[0].why, /^not read/);
  // a load left in an empty crew's slot, and a thing in a Soul's hands
  const left = one(world([crew({ parent: 'g.0', crewMembers: [], carryGrips: undefined }), { id: 'x.1', kind: 'mars:deck_beam@1', parent: 'c.1', slot: 1 }, { id: 'x.2', kind: 'mars:cup@1', parent: 'b.3', slot: 1 }]));
  assert.deepEqual(left.map((h) => h.part).sort(), ['x.1', 'x.2']);
  assert.ok(left.every((h) => /^not read/.test(h.why ?? h.holds[0].why)));
});

test('Souls under 300 mm apart are listed, on one ground only; one that can\'t be placed is "not read"', () => {
  assert.equal(NEAR, 300_000);
  const near = (...more) => end(world(more)).under300mm;
  assert.deepEqual(near(), { pairs: [] });
  assert.deepEqual(near(body(3, 0.2999, 0)).pairs, [{ souls: ['c', 'd'], mm: 299.9 }]);
  assert.deepEqual(near(body(3, 0.3, 0)).pairs, [], 'exactly 300 mm isn\'t under it');
  assert.deepEqual(near({ id: 'g.1', kind: 'eden:ground', parent: 'z.0' }, body(3, 0, 0, { parent: 'g.1' })).pairs, []);
  assert.deepEqual(near(body(3, 0, 0, { parent: 'nowhere' })), { pairs: [], notRead: ['d'] });
  const gone = world(); gone.delete('b.3');
  assert.match(end(gone).souls[3].way, /^not read: 0 bodies/);
  assert.deepEqual(end(gone).under300mm.notRead, ['d']);
  assert.match(end(world([body(3, 0, 0, { soul: null })])).souls[3].way, /^not read: 0 bodies/);
  assert.match(end(world([{ ...body(3, 5, 5), id: 'b.9' }])).souls[3].way, /^not read: 2 bodies/);
});

const id = (n) => [new Uint8Array(16).fill(0xab), n], k = (n) => `${'ab'.repeat(16)}.${n}`;
const m = (o) => new Map(Object.entries(o).map(([a, b]) => [Number(a), b]));
const member = (n) => ['mars:front', id(n), id(90 + n), id(80 + n), id(70 + n)];
const grips = (at, phase, bodies) => m({ 2: at, 6: id(8), 8: [m({ 1: 'souls:carry-grips', 2: m({ 1: id(8), 2: id(2), 3: phase, 4: at, 6: bodies.map((n) => m({ 1: id(n), 2: 'point:foot', 3: [0, 0, 0], 4: [[0, 0, 0], [0, 1, 0]] })) }) })] });
const members = (at, list) => m({ 2: at, 6: id(8), 7: [m({ 1: 4, 2: id(8), 3: 4, 4: list.map(member) })] });
const aside = (at, n, node = n) => m({ 2: at, 6: id(node), 8: [m({ 1: 'souls:step-aside', 2: m({ 1: id(1), 2: id(1), 3: id(n), 4: [1, 0, 2], 5: [3, 0, 4] }) })] });
const moves = (...entries) => { const f = follow(codes); f.take(7, entries); return f; };

test('each named move says whether that Soul, never the walker, was holding a part just before it', () => {
  const f = moves(aside(1, 5), members(2, [5, 6]), grips(3, 'souls:held', [5, 6]), aside(4, 5), aside(5, 1), members(6, [6]), aside(7, 5), grips(8, 'souls:released', [6]), aside(9, 6));
  assert.equal(f.fault, null);
  assert.deepEqual(f.moves.map((x) => [x.at, x.moved, x.for, x.holdingAPart]), [[1, k(5), k(1), false], [4, k(5), k(1), true], [5, k(1), k(1), false], [7, k(5), k(1), false], [9, k(6), k(1), false]]);
  assert.deepEqual([f.moves[1].holding, f.moves[1].from, f.moves[1].to], [[{ crew: k(8), part: k(2), phase: 'souls:held' }], [1, 0, 2], [3, 0, 4]]);
  // in one part or over several, the same; a crew that is gone holds nothing; a crew made with its members counts
  const over = follow(codes);
  [grips(3, 'souls:held', [5]), aside(4, 5), m({ 2: 5, 6: id(8), 7: [m({ 1: 2, 2: id(8) })] }), aside(6, 5)].forEach((e, n) => over.take(n, [e]));
  assert.deepEqual(over.moves.map((x) => x.holdingAPart), [true, false]);
  const made = moves(m({ 2: 1, 6: id(8), 7: [m({ 1: 1, 2: id(8), 3: 'mars:carry_activity@1', 6: m({ 4: [member(6)] }) })] }), grips(2, 'souls:held', [5, 6]), aside(3, 5), aside(4, 6));
  assert.deepEqual(made.moves.map((x) => x.holdingAPart), [false, true], 'only a member holds');
  assert.deepEqual(moves(m({ 2: 1, 6: id(8), 8: [m({ 1: 'souls:member-gone', 2: m({ 1: id(8), 2: id(5) }) })] })).gone, [{ at: 1, crew: k(8), body: k(5) }]);
});

test('a move that can\'t be trusted stops the reader, and everything is then "not read"', () => {
  const worldMoves = (f) => end(world(), f).worldMoves;
  assert.deepEqual([worldMoves(moves(aside(1, 5))).read, worldMoves(moves(aside(1, 5))).moves.length, worldMoves(moves()).partsRead], [true, 1, 1]);
  const wrong = moves(aside(1, 5), aside(2, 5, 1), aside(3, 5));
  assert.deepEqual([worldMoves(wrong).read, worldMoves(wrong).seenBefore.length], [false, 1]);
  assert.match(worldMoves(wrong).why, /part 7 of the stream could not be read/);
  const gap = follow(codes); gap.take(4, []); gap.take(6, [aside(1, 5)]); gap.take(7, [aside(2, 5)]);
  assert.match(worldMoves(gap).why, /part 5 of the stream was expected, and part 6 came/);
  assert.equal(gap.moves.length, 0);
  assert.equal(worldMoves(moves('not an entry')).read, false);
  assert.match(worldMoves(follow(codes)).why, /no part of the stream was played/, 'nothing played isn\'t "no moves"');
});

test('the stream starts a new generation every 240 parts, numbered from 0: a checked crossing is read on, with nothing lost', () => {
  // engine: `GENERATION_PARTS`; the page's worker drains the old generation and checks its digest, then calls `cross`
  const parts = Number(/GENERATION_PARTS: u64 = (\d+)/.exec(readFileSync(join(REPO_ROOT, 'v2/crates/worldd/src/view_out/mod.rs'), 'utf8'))[1]);
  assert.equal(parts, 240);
  const f = follow(codes);
  for (let n = 0; n < parts; n++) f.take(n, n === 3 ? [grips(3, 'souls:held', [5])] : []);
  f.crossed?.();
  f.take(0, [aside(4, 5)]);
  f.take(1, []);
  assert.equal(f.fault, null);
  assert.deepEqual(f.moves.map((x) => [x.moved, x.holdingAPart]), [[k(5), true]], 'what was held before the crossing is still known after it');
  const read = end(world(), f).worldMoves;
  assert.deepEqual([read.read, read.partsRead, read.crossings], [true, 242, 1]);
});

test('a start from 0 with no checked crossing, or a part missing after one, is still "not read"', () => {
  const run = (...steps) => { const f = follow(codes); for (const s of steps) if (s === 'cross') f.crossed?.(); else f.take(s, []); return f.fault; };
  assert.match(run(238, 239, 0), /part 240 of the stream was expected, and part 0 came/, 'as when a viewer starts again from a new baseline');
  assert.match(run(239, 'cross', 1), /part 0 of the stream was expected, and part 1 came/);
  assert.match(run(239, 'cross', 240), /part 0 of the stream was expected, and part 240 came/);
  assert.match(run(4, 6), /part 5 of the stream was expected, and part 6 came/);
  assert.match(run(4, 4), /part 5 of the stream was expected, and part 4 came/);
  assert.equal(run(239, 'cross', 0, 1, 'cross', 0), null, 'several crossings');
  const broken = moves('not an entry'), why = broken.fault;
  broken.crossed?.(); broken.take(0, []);
  assert.equal(broken.fault, why, 'a crossing never clears a fault');
});

test('only a crossing the replica itself accepted is told to the reader', () => {
  class Player { play() { return '{"number":0}'; } playDeferred() { return '{"number":1}'; } cross(ok) { if (!ok) throw new Error('refused'); return 'crossed'; } }
  const seen = [], f = { take: (n, list) => seen.push([n, list]), crossed: () => seen.push('crossed'), fault: null };
  tapPlayer?.(Player, f, (bytes) => bytes);
  const p = new Player();
  assert.equal(p.play(['a']), '{"number":0}');
  assert.equal(p.cross(true), 'crossed');
  assert.throws(() => p.cross(false), /refused/);
  p.playDeferred(['b']);
  assert.deepEqual(seen, [[0, ['a']], 'crossed', [1, ['b']]]);
});

test('a reading is of its own moment: what happens after it is never added to it', () => {
  const f = follow(codes), gone = m({ 2: 3, 6: id(8), 8: [m({ 1: 'souls:member-gone', 2: m({ 1: id(8), 2: id(5) }) })] });
  f.take(0, [aside(1, 5)]);
  const before = end(world(), f);
  f.take(1, [aside(2, 5), gone]);
  const after = end(world(), f);
  assert.deepEqual([before, after].map((e) => [e.worldMoves.moves.length, e.worldMoves.memberGone.length]), [[1, 0], [2, 1]]);
});

test('what it can\'t tell is always said, a quiet stream from a still world among it', () => {
  assert.deepEqual(end(world()).cannotTell, CANNOT_TELL);
  for (const re of [/quiet stream from a still world/, /could get out/, /physically holds/, /no named event/, /next and try are not/, /between readings/]) assert.ok(CANNOT_TELL.some((t) => re.test(t)), String(re));
});
