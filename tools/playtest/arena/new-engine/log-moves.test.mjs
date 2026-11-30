// The moves reader on made-up logs (#5442): known answers and deliberate mistakes. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { encode } from '../../../../apps/web/src/v2-engine/source/profile.ts';
import { namesInSource } from '../../rack-bay/raise-check.mjs';
import { KNOWN, asKnown, gapReader, readMoves } from './log-moves.mjs';
import { crc32c } from './world-log.mjs';

const codes = namesInSource(), utf8 = (t) => new TextEncoder().encode(t);
const u32 = (n) => { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, n, true); return b; };
const join8 = (...parts) => Uint8Array.from(parts.flatMap((p) => [...p]));
/** A log of these records, as sim's `log/record.rs` writes one. */
function log(values) {
  const head = join8(utf8('souls-lg'), u32(1), u32(0), u32(1), u32(0), u32(0)), salt = crc32c(head);
  let out = join8(head, u32(salt)), prev = salt;
  for (const v of values) {
    const bytes = encode(v), crc = crc32c(u32(salt), u32(bytes.length), u32(prev), bytes);
    out = join8(out, u32(bytes.length), u32(prev), u32(crc), bytes);
    prev = crc;
  }
  return out;
}
const m = (o) => new Map(Object.entries(o).map(([a, b]) => [Number(a), b]));
const id = (n) => [new Uint8Array(16).fill(0xab), n], k = (n) => `${'ab'.repeat(16)}.${n}`;
const pose = (parent, at = [0, 0, 0]) => m({ 1: [id(parent)], 2: at, 3: [1, 0, 0, 0], 4: m({ 1: 1 }) });
const member = (n) => ['mars:front', id(n), id(90 + n), id(80 + n), id(70 + n)];
const entry = (at, node, more) => m({ 2: at, 6: id(node), ...more });
const changes = (at, ...list) => entry(at, 8, { 7: list });
const members = (...list) => m({ 1: 4, 2: id(8), 3: 4, 4: list.map(member) });
const grips = (at, phase, ...bodies) => entry(at, 8, { 8: [m({ 1: 'souls:carry-grips', 2: m({ 1: id(8), 2: id(2), 3: phase, 4: at, 6: bodies.map((n) => m({ 1: id(n), 2: 'point:foot', 3: [0, 0, 0], 4: [[0, 0, 0], [0, 1, 0]] })) }) })] });
const aside = (at, n, node = n) => entry(at, node, { 8: [m({ 1: 'souls:step-aside', 2: m({ 1: id(1), 2: id(1), 3: id(n), 4: [1, 0, 2], 5: [3, 0, 4] }) })] });
const tick = (n, list = [], rows = []) => m({ 1: utf8('h'), 2: list, 4: rows.map(([b, at]) => [id(b), pose(1, at)]), 5: n });
const WATCH = { bodies: [k(5), k(6)], crew: k(8), part: k(2) };
/** The part is made on the ground, then taken into the crew, which 5 and 6 hold. */
const START = [tick(100, [changes(1, m({ 1: 1, 2: id(2), 3: 'mars:post@1', 4: pose(1), 5: m({ 1: 1 }), 6: new Map() }), members(5, 6))], [[5, [10, 0, 20]], [6, [30, 0, 40]]]),
  tick(101, [entry(2, 2, { 9: m({ 1: 1, 2: id(50), 3: id(2), 4: new Uint8Array(16), 5: id(1), 6: pose(8) }) }), grips(2, 'souls:carry', 5, 6)])];
const read = (values, each) => readMoves(log(values), codes, WATCH, each);

test('a log\'s moves, crew, holds, part and places, with input records passed by', () => {
  const got = read([m({ 0: 'souls:input', 1: 100, 2: [] }), ...START, tick(102, [aside(3, 5)], [[5, [11, 0, 21]]])]);
  assert.deepEqual([got.read, got.parts, got.leftBytes, got.gone], [true, 3, 0, []]);
  assert.deepEqual(got.moves.map((x) => [x.moved, x.holdingAPart, x.holding]), [[k(5), true, [{ crew: k(8), part: k(2), phase: 'souls:carry' }]]]);
  assert.deepEqual(got.end[k(5)], { place: [11, 0, 21], row: true, member: true, partIn: k(8), holds: [{ crew: k(8), part: k(2), phase: 'souls:carry' }] });
  assert.deepEqual([got.end[k(6)].place, got.end[k(6)].row], [[30, 0, 40], false]);
  // put back on the ground by a change of parent, or removed
  assert.equal(read([...START, tick(102, [changes(3, m({ 1: 3, 2: id(2), 3: [id(8)], 4: pose(1) }))])]).end[k(5)].partIn, k(1));
  assert.equal(read([...START, tick(102, [changes(3, m({ 1: 2, 2: id(2) }))])]).end[k(5)].partIn, 'removed');
});

test('what can\'t be read is "not read", never "no moves"', () => {
  assert.equal(read([...START, tick(102, [aside(3, 5, 1)])]).read, false, 'a move whose body isn\'t its entry\'s own');
  assert.equal(read([...START, tick(102, [changes(3, m({ 1: 3, 2: id(2), 3: [id(8)], 4: m({ 1: 5 }) }))])]).read, false, 'a parent that can\'t be read');
  assert.equal(read([...START, m({ 1: utf8('h'), 2: ['no entry'], 5: 102 })]).read, false);
  const cut = log(START); cut.fill(0, 32, 60);
  const got = readMoves(cut, codes, WATCH);
  assert.deepEqual([got.read, got.moves], [false, undefined]);
  for (const bad of [read([...START, tick(102, [aside(3, 5, 1)])]), got]) assert.match(bad.why, /^not read/);
});

/** A gap from tick 110 to 130 in a log with these later ticks. */
const gapOf = (...later) => { const g = gapReader(k(5), 110, 130), got = read([...START, ...later], g.each); assert.equal(got.read, true); return g; };
const all = (span, n) => assert.deepEqual([span.records, span.same, span.firstDifferent], [n, { member: n, holds: n, partIn: n, place: n }, {}]);

test('the gap counts records read, against the last one before it: never ticks with no record', () => {
  const g = gapOf(tick(109), tick(110), tick(115, [], [[6, [1, 1, 1]]]), tick(129), tick(130), tick(329), tick(330));
  assert.deepEqual([g.before.tick, g.before.place, g.before.member, g.before.partIn], [109, [10, 0, 20], true, k(8)]);
  all(g.away, 3);
  all(g.after10s, 2);
  assert.equal(g.away.bodyRows, 0);
  assert.deepEqual(gapOf(tick(131)).away.records, 0, 'no record read in the gap is 0 readings, not "the same"');
});

test('each change in the gap is caught by its own field, with when it first came', () => {
  const different = (...list) => gapOf(...list, tick(128)).away;
  for (const [field, value] of [['member', tick(120, [changes(3, members(6))])], ['holds', tick(120, [grips(3, 'souls:released', 5, 6)])], ['partIn', tick(120, [changes(3, m({ 1: 3, 2: id(2), 3: [id(8)], 4: pose(1) }))])], ['place', tick(120, [], [[5, [10, 0, 21]]])]]) {
    const x = different(tick(112), value);
    assert.ok(x.firstDifferent[field], field);
    assert.equal(x.firstDifferent[field].secondsAfterItWent, 0.5);
    assert.equal(x.same[field], 1, 'only the record before the change is the same');
  }
  assert.equal(different(tick(120, [], [[5, [10, 0, 20]]])).bodyRows, 1, 'a row with the same place is still counted as a row');
  const back = different(tick(112, [], [[5, [9, 0, 9]]]), tick(114, [], [[5, [10, 0, 20]]]));
  assert.deepEqual([back.same.place, back.firstDifferent.place.now], [2, [9, 0, 9]], 'one that came back is still reported');
});

test('a thing not known before the gap is "not read", never the same', () => {
  const g = gapReader(k(7), 110, 130);
  readMoves(log([...START, tick(120)]), codes, { ...WATCH, bodies: [k(7)], crew: k(9), part: k(3) }, g.each);
  assert.deepEqual([g.away.records, g.away.same], [1, { member: 'not read', holds: 'not read', partIn: 'not read', place: 'not read' }]);
  const none = gapReader(k(5), 90, 130);
  readMoves(log([...START, tick(120)]), codes, WATCH, none.each);
  assert.deepEqual([none.before, none.away.same.place], [null, 'not read'], 'no record before it');
});

test('the raise check\'s known answers, and each deliberate mistake against them', () => {
  const [A, B] = ['8f5a1d0180f1e961c27b2d9d9264a1f5.0', '8f5a1d0180f1e961c27b2d9d9264a1f5.2'];
  const good = (w) => { const s = (place) => ({ place, row: false, member: w.member, partIn: w.partIn, holds: w.holds }); return { read: true, leftBytes: 0, moves: [], gone: [], end: { [A]: s(w.a), [B]: s(w.b) } }; };
  for (const w of Object.values(KNOWN)) {
    assert.equal(asKnown(good(w), w), true);
    for (const f of [(g) => { g.read = false; }, (g) => { g.leftBytes = 1; }, (g) => { g.moves = [{}]; }, (g) => { g.gone = [{}]; }, (g) => { g.end[A].place = [1, 2, 3]; }, (g) => { g.end[B].place = null; }, (g) => { g.end[A].partIn = null; },
      (g) => { g.end[B].holds = [{ crew: 'x' }]; }, (g) => { g.end[A].member = !w.member; }, (g) => { delete g.end[B]; }, (g) => { g.end = null; }]) {
      const g = good(w); f(g);
      assert.equal(asKnown(g, w), false, String(f));
    }
  }
  assert.notDeepEqual(KNOWN[1], KNOWN[2]);
});
