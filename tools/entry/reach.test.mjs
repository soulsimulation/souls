// #8405: the entry check's reach rule is the world's (sim slots/hand_places.rs): a hand place no stand point or seat
// reaches is flagged, and so is a kind with put or take forms that names none; every kind in content/kinds passes.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { checkText, KINDS_DIR } from './check.mjs';
import { ARM, fromShoulder, handSlots, reachFindings, rustConst, seatFindings, SHOULDER_HIGH, SHOULDER_LOW, STANDARD_BUILD, STANDARD_REACH, standardBuild } from './reach.mjs';

const repo = new URL('../../', import.meta.url);
const read = (f) => readFileSync(new URL(f, repo), 'utf8');
const sawhorse = () => JSON.parse(read('content/kinds/furniture/sawhorse.json'));

test('#8405: the numbers are read from the Rust sources where the world defines them, never copied', () => {
  const rust = (file, name) => Number(new RegExp(`pub const ${name}: i64 = ([0-9_]+);`).exec(read(file))[1].replaceAll('_', ''));
  const hands = 'v2/crates/sim/src/slots/hand_places.rs', slots = 'v2/crates/sim/src/slots/mod.rs';
  assert.deepEqual([ARM, SHOULDER_HIGH, SHOULDER_LOW, STANDARD_REACH], [rust(hands, 'ARM'), rust(hands, 'SHOULDER_HIGH'), rust(hands, 'SHOULDER_LOW'), rust(slots, 'STANDARD_REACH')]);
  assert.deepEqual(STANDARD_BUILD, { height_mm: 1750, hover_mm: 0 }, 'the check judges the standard build, unscaled');
  // a change in the source is the check's change: the reader takes the number there
  assert.equal(rustConst('hand_places.rs', 'ARM', read(hands).replace(/pub const ARM: i64 = [0-9_]+;/, 'pub const ARM: i64 = 1_000_000;')), 1_000_000);
  assert.throws(() => rustConst('hand_places.rs', 'ARM', read(hands).replace(/pub const ARM: i64/, 'pub const ARM_MOST: i64')), /no `pub const ARM: i64` in v2\/crates\/sim\/src\/slots\/hand_places.rs/);
  assert.throws(() => standardBuild('nothing'), /no STANDARD_BUILD/);
});

test('#8405: the distance from the shoulder is the Rust one: across the floor, outside the shoulder\'s span, above the standing reach', () => {
  assert.equal(fromShoulder([0, 0, 750_000], [0, 871_000, 0]), 750_000, 'within the span: across only');
  assert.equal(fromShoulder([0, 0, 0], [0, 0, 0]), SHOULDER_LOW, 'on the floor at the feet: down to the crouched shoulder');
  assert.equal(fromShoulder([0, 0, 0], [0, 2_160_000, 0]), ARM + 100_000, 'above the standing reach: an arm and as much again');
  assert.equal(fromShoulder([-625_000, 0, 750_000], [0, 871_000, 0]), 976_281);
});

test('#8405: the old sawhorse (one stand point at the middle) is flagged at both end places; today\'s passes', () => {
  const old = { ...sawhorse(), points: { side: { role: 'stand', at_mm: [0, 0, 750], yaw_mdeg: 180000 } } };
  assert.deepEqual(handSlots(old).map((h) => [h.form, h.slot]), [['put_on', 'top'], ['take_off', 'top']]);
  const found = reachFindings(old);
  assert.equal(found.length, 2);
  assert.match(found[0].reason, /slot top's place 1 at \[-625, 871, 0\] mm is 976 mm from the shoulder at its nearest stand point side; a hand reaches 950 mm/);
  assert.match(found[1].reason, /place 3 at \[625, 871, 0\]/);
  const row = checkText(JSON.stringify(old));
  assert.deepEqual(row.findings.filter((f) => f.rule === 'reach').map((f) => f.path), ['slots.top', 'slots.top']);
  assert.deepEqual(reachFindings(sawhorse()), []);
});

test('#8405: a kind with put or take forms and no stand point or seat is flagged; one with neither is not judged', () => {
  const none = { ...sawhorse(), points: {}, slots: { top: { ...sawhorse().slots.top, stand: undefined } } };
  const [f] = reachFindings(none);
  assert.match(f.reason, /put_on, take_off put or take at slot top, and the kind names no stand point or seat/);
  const { forms: _, ...still } = none;
  assert.deepEqual(reachFindings(still), [], 'no put or take: nothing to reach');
});

test('#8405: every kind in content/kinds passes the reach rules (hands and seats)', () => {
  const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(d, e.name)) : e.name.endsWith('.json') ? [join(d, e.name)] : []));
  const files = walk(KINDS_DIR);
  assert.ok(files.length > 100);
  const bad = files.flatMap((f) => checkText(readFileSync(f, 'utf8')).findings.filter((x) => x.rule === 'reach').map((x) => `${f}: ${x.reason}`));
  assert.deepEqual(bad, []);
});

test('#8405: a seat or bed over the standing reach is flagged, by its lowest hold when it has a line of holds', () => {
  const bunk = (upper) => ({ kind: 'test:bunk', slots: { lower: { admits: 'body', posture: 'lie', at_mm: [0, 450, 0] }, upper: { admits: 'body', posture: 'lie', ...upper } } });
  assert.deepEqual(seatFindings(bunk({ at_mm: [0, 1800, 0] })), [], 'a berth within the standing reach');
  assert.deepEqual(seatFindings(bunk({ at_mm: [0, STANDARD_REACH / 1000, 0] })), [], 'at the reach is within it');
  const [high] = seatFindings(bunk({ at_mm: [0, 2300, 0] }));
  assert.equal(high.path, 'slots.upper.at_mm');
  assert.match(high.reason, /slot upper admits a body, and it is 2300 mm above the floor: over the standing reach, 2060 mm, so the world refuses it place-out-of-reach/);
  assert.deepEqual(seatFindings(bunk({ at_mm: [0, 2300, 0], holds_mm: [[400, 300, 0], [400, 900, 0], [400, 1500, 0], [400, 2100, 0]] })), [], 'climbed from a hold 300 mm up');
  const [held] = seatFindings(bunk({ at_mm: [0, 3000, 0], holds_mm: [[400, 2100, 0], [400, 2600, 0]] }));
  assert.equal(held.path, 'slots.upper.holds_mm');
  assert.match(held.reason, /its lowest hold is 2100 mm above the floor/);
  const perched = (y) => checkText(JSON.stringify({ ...sawhorse(), geometry: { bounds_mm: [1976, 2600, 876] }, slots: { ...sawhorse().slots, perch: { admits: 'body', posture: 'sit', most: 1, at_mm: [0, y, 0] } } }));
  const row = perched(2500);
  assert.deepEqual(row.findings.filter((f) => f.rule === 'reach').map((f) => f.path), ['slots.perch.at_mm'], 'the entry check names it');
  assert.deepEqual(perched(1800).findings, [], 'and passes the same kind with its perch within reach');
});

test('#8405: a seat a ride moves is boarded at its stop, so its declared point is not judged; a one-stop ride\'s seat is', () => {
  const wheel = { kind: 'test:wheel', slots: { g1: { admits: 'body', at_mm: [0, 1500, 0] }, g2: { admits: 'body', at_mm: [0, 9000, 0] } } };
  assert.deepEqual(seatFindings({ ...wheel, ride: { seats: ['g1', 'g2'], stops: ['boarding', 'alighting'] } }), []);
  assert.deepEqual(seatFindings({ ...wheel, ride: { seats: ['g1', 'g2'], stops: ['door', 'door'] } }).map((f) => f.path), ['slots.g2.at_mm']);
  assert.deepEqual(seatFindings(wheel).map((f) => f.path), ['slots.g2.at_mm']);
});
