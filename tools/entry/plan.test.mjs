// Tests for the plan generator and the plan entries (End goal E301, #5431; design E101, #5415). Each test is one
// acceptance item of the issue.
import test from 'node:test';
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import * as P from './plan.mjs';
import {joinErrors, validateEntry} from './format.mjs';
import {layoutStock} from '../playtest/rack-bay/layout-stock.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const kinds = P.libraryKinds();
const entry = k => kinds.get(k) ?? assert.fail(`no entry ${k}`);
const of = (plan, kind) => Object.entries(plan.slots).filter(([, s]) => s.kinds[0] === kind).map(([n]) => n);

test('E301.1: the generator writes mars:deck_row_2 and mars:deck_row_3 from numbers, as the library holds them', () => {
  for (const [file, text] of P.library()) assert.equal(readFileSync(root + file, 'utf8'), text, `${file} is as plan.mjs writes it`);
  const row = entry('mars:deck_row_2'), names = Object.keys(row.slots);
  assert.equal(names.length, 26);
  assert.deepEqual(['frame', 'beam', 'joist', 'sheet', 'flight'].map(p => of(row, P.PARTS[p]).length), [3, 8, 10, 4, 1]);
  // Raise the middle before its near neighbour; brace bay 1 before the final frame arrives.
  assert.deepEqual(names.slice(0, 11), ['frame_2', 'frame_1',
    'beam_1_low_l', 'beam_1_low_r', 'beam_1_high_l', 'beam_1_high_r',
    'frame_3', 'beam_2_low_l', 'beam_2_low_r', 'beam_2_high_l', 'beam_2_high_r']);
  const rank = n => ['joist', 'sheet', 'flight'].findIndex(p => row.slots[n].kinds[0] === P.PARTS[p]);
  assert.deepEqual(names.slice(11).map(rank), [...names.slice(11).map(rank)].sort((a, b) => a - b));
  // each bay's deck at 1.8 m: its high beams, the joists on them, the sheets on the joists
  for (const n of of(row, P.PARTS.beam).filter(n => n.includes('_high_'))) assert.equal(row.slots[n].at_mm[1], 1800, n);
  // a beam joins its two frames: the middle frame's back seats for bay 1, its front seats for bay 2
  assert.deepEqual(row.slots.beam_1_high_l.joins, [{to: 'frame_1', own: 'end_l', its: 'seat_front_l_1'}, {to: 'frame_2', own: 'end_r', its: 'seat_back_l_1'}]);
  assert.deepEqual(row.slots.beam_2_low_r.joins, [{to: 'frame_2', own: 'end_l', its: 'seat_front_r_0'}, {to: 'frame_3', own: 'end_r', its: 'seat_back_r_0'}]);
  for (const n of of(row, P.PARTS.beam)) {
    const b = Number(n.split('_')[1]);
    assert.deepEqual(row.slots[n].joins.map(j => j.to), [`frame_${b}`, `frame_${b + 1}`], n);
  }
  const middle = of(row, P.PARTS.beam).flatMap(n => row.slots[n].joins.filter(j => j.to === 'frame_2').map(j => [n.split('_')[1], j.its.split('_')[1]]));
  assert.deepEqual(new Set(middle.map(x => x.join(':'))), new Set(['1:back', '2:front']));
  // a joist to its bay's two high beams, a sheet to the three joists under it, the flight to the one beam it hooks
  for (const n of of(row, P.PARTS.joist)) assert.deepEqual(row.slots[n].joins, [{to: `beam_${n.split('_')[1]}_high_l`}, {to: `beam_${n.split('_')[1]}_high_r`}], n);
  assert.deepEqual(row.slots.sheet_1_1.joins.map(j => j.to), ['joist_1_1', 'joist_1_2', 'joist_1_3']);
  assert.deepEqual(row.slots.sheet_2_2.joins.map(j => j.to), ['joist_2_3', 'joist_2_4', 'joist_2_5']);
  for (const n of of(row, P.PARTS.sheet)) assert.equal(row.slots[n].joins.length, 3, n);
  assert.deepEqual(row.slots.stair.joins, [{to: 'beam_1_high_l'}]);
  // three bays the same way: frames shared, four of them
  const three = entry('mars:deck_row_3');
  assert.deepEqual(['frame', 'beam', 'joist', 'sheet', 'flight'].map(p => of(three, P.PARTS[p]).length), [4, 12, 15, 6, 1]);
  assert.deepEqual(three.slots.beam_3_low_l.joins.map(j => [j.to, j.its]), [['frame_3', 'seat_front_l_0'], ['frame_4', 'seat_back_l_0']]);
  // from numbers: a stair on the far side of bay 2 turns to face the deck; a deck where the frame has no seats is refused
  const other = P.deckRow({bays: 2, stair: {bay: 2, side: 'r'}, kinds});
  assert.equal(other.slots.stair.turn_mdeg, 180000);
  assert.ok(other.slots.stair.at_mm[0] > 0 && other.slots.stair.at_mm[2] > 0);
  assert.equal(P.deckRow({bays: 1, stair: null, kinds}).slots.stair, undefined);
  assert.throws(() => P.deckRow({bays: 2, deckMm: 1500, kinds}), /seats beams at 500, 1800 mm/);
});

test('E301.2: the rack bay and the deck bay keep their places and gain their joins; the shade site gains its joins', () => {
  const was = {
    'mars:rack_bay': {upright_a: [0, 0, -1448], upright_b: [0, 0, 1448], beam_high_l: [-572, 863, 0], beam_high_r: [572, 863, 0], beam_low_l: [-572, 254, 0], beam_low_r: [572, 254, 0]},
    'mars:deck_bay': {upright_a: [0, 0, -1448], upright_b: [0, 0, 1448], beam_low_l: [-572, 500, 0], beam_low_r: [572, 500, 0], beam_high_l: [-572, 1800, 0], beam_high_r: [572, 1800, 0],
      j1: [0, 1902, -1172], j2: [0, 1902, -572], j3: [0, 1902, -2], j4: [0, 1902, 578], j5: [0, 1902, 1178], s1: [0, 1991, -612], s2: [0, 1991, 607], stair: [-2164, 0, -717]},
  };
  for (const [k, places] of Object.entries(was)) assert.deepEqual(Object.fromEntries(Object.entries(entry(k).slots).map(([n, s]) => [n, s.at_mm])), places, k);
  const rack = entry('mars:rack_bay').slots, deck = entry('mars:deck_bay').slots, site = entry('mars:shade_site').slots;
  assert.deepEqual(rack.beam_high_l.joins, [{to: 'upright_a', own: 'end_l', its: 'seat_front_l_4'}, {to: 'upright_b', own: 'end_r', its: 'seat_back_l_4'}]);
  assert.deepEqual(rack.beam_low_r.joins, [{to: 'upright_a', own: 'end_l', its: 'seat_front_r_0'}, {to: 'upright_b', own: 'end_r', its: 'seat_back_r_0'}]);
  assert.deepEqual(deck.beam_high_r.joins, [{to: 'upright_a', own: 'end_l', its: 'seat_front_r_1'}, {to: 'upright_b', own: 'end_r', its: 'seat_back_r_1'}]);
  assert.deepEqual(deck.j3.joins, [{to: 'beam_high_l'}, {to: 'beam_high_r'}]);
  assert.deepEqual([deck.s1, deck.s2].map(s => s.joins.map(j => j.to)), [['j1', 'j2', 'j3'], ['j3', 'j4', 'j5']]);
  assert.deepEqual(deck.stair.joins, [{to: 'beam_high_l'}]);
  assert.deepEqual(site.rail_l.joins, [{to: 'bent_a', own: 'end_l', its: 'seat_front_l'}, {to: 'bent_b', own: 'end_r', its: 'seat_back_l'}]);
  assert.deepEqual(site.cloth.joins, [{to: 'rail_l'}, {to: 'rail_r'}]);
  // the stair declares its turn, and the flight faces the deck: its top (its own +x, where it hooks), turned, is nearer
  // the deck's middle than its foot
  for (const plan of ['mars:deck_bay', 'mars:deck_row_2', 'mars:deck_row_3']) {
    const s = entry(plan).slots.stair, sign = Math.cos(s.turn_mdeg * Math.PI / 180000), hook = entry(P.PARTS.flight).points.hook.at_mm[0];
    assert.ok(Number.isSafeInteger(s.turn_mdeg), plan);
    assert.ok(Math.abs(s.at_mm[0] + sign * hook) < Math.abs(s.at_mm[0] - sign * hook), `${plan}: the flight rises toward the deck`);
  }
});

test('E301.1, E301.2: every join that names two points names two that meet: within 100 mm of each other in place', () => {
  const at = (s, pt) => {
    const turn = s.turn_mdeg ?? 0, c = Math.round(Math.cos(turn * Math.PI / 180000)), n = Math.round(Math.sin(turn * Math.PI / 180000));
    return [s.at_mm[0] + c * pt.at_mm[0] + n * pt.at_mm[2], s.at_mm[1] + pt.at_mm[1], s.at_mm[2] - n * pt.at_mm[0] + c * pt.at_mm[2]];
  };
  let pairs = 0;
  for (const k of ['mars:rack_bay', 'mars:deck_bay', 'mars:deck_row_2', 'mars:deck_row_3', 'mars:shade_site']) {
    const slots = entry(k).slots;
    for (const [n, s] of Object.entries(slots)) for (const j of s.joins ?? []) {
      if (!j.own || !j.its) continue;
      const a = at(s, entry(s.kinds[0]).points[j.own]), b = at(slots[j.to], entry(slots[j.to].kinds[0]).points[j.its]);
      assert.ok(a.every((v, i) => Math.abs(v - b[i]) <= 100), `${k} ${n} ${j.own} -> ${j.to} ${j.its}: ${a} vs ${b}`);
      pairs++;
    }
  }
  assert.equal(pairs, 8 + 8 + 16 + 24 + 4);
});

test('E301.3: each joint point of the standing kinds names its brace, its post; the 12 ft frame needs two levels', () => {
  for (const k of ['mars:rack_upright', 'mars:rack_upright_12ft', 'mars:timber_bent']) {
    const points = Object.entries(entry(k).points).filter(([, p]) => p.role === 'joint');
    assert.ok(points.length >= 4, k);
    for (const [n, p] of points) assert.equal(p.brace, p.at_mm[0] < 0 ? 'left' : 'right', `${k} ${n}`);
  }
  assert.equal(entry('mars:rack_upright_12ft').state.brace_levels.default, 2);
  assert.equal(entry('mars:rack_upright').state.brace_levels, undefined);
  assert.equal(entry('mars:timber_bent').state.brace_levels, undefined);
});

test('E301.5: each plan draws a flat mark where each standing part\'s foot goes, and an outline', () => {
  for (const k of ['mars:rack_bay', 'mars:deck_bay', 'mars:deck_row_2', 'mars:deck_row_3']) {
    const plan = entry(k), shape = plan.looks.shape;
    assert.deepEqual(shape, P.groundMarks(plan, kinds), `${k}: written by the generator`);
    const feet = shape.shapes.filter(s => s.tint === 'foot'), lines = shape.shapes.filter(s => s.tint === 'line');
    const standing = Object.values(plan.slots).filter(s => P.stands(kinds.get(s.kinds[0])));
    assert.equal(feet.length, standing.length, k);
    standing.forEach((s, i) => assert.deepEqual([feet[i].at[0], feet[i].at[2]], [s.at_mm[0], s.at_mm[2]], k));
    assert.equal(lines.length, 4, k);
    for (const s of shape.shapes) assert.ok(s.kind === 'box' && s.at[1] * 2 === s.size[1] && s.size[1] <= 10, `${k}: flat on the ground`);
  }
});

test('joined rows use the published build child and preserve every legacy place and stock pose', () => {
  const build = entry('mars:deck_single').children.build;
  assert.deepEqual(build, {kind: 'mars:carry_activity', most: 1});
  assert.deepEqual(entry('mars:shade_site').children.build, build);
  for (const [bays, stair] of [
    [2, {bay: 1, side: 'l'}],
    [2, null],
    [3, {bay: 1, side: 'l'}],
    [3, {bay: 3, side: 'r'}],
  ]) {
    const options = {bays, stair, kinds};
    const legacy = P.deckRow(options);
    const joinedKind = `test:deck_row_${bays}`;
    const joined = P.deckRow({...options, joined: true, kind: joinedKind});
    const {kind, children, ...layout} = joined;
    assert.equal(kind, joinedKind);
    assert.deepEqual(children, {build});
    // Serialized equality also covers slot and join ordering.
    assert.equal(P.write(layout), P.write({...legacy, kind: undefined}));
    assert.deepEqual(validateEntry(joined), []);
    assert.deepEqual(joinErrors(joined, kinds), []);
    const origin = [65000, 0, -24000];
    const stock = layoutStock(joined, origin, {kindEntries: kinds});
    assert.equal(stock.ok, true, JSON.stringify(stock));
    assert.deepEqual(stock, layoutStock(legacy, origin, {kindEntries: kinds}));
  }
});

test('joined generation requires a creator namespace and refuses incompatible geometry', () => {
  const options = {bays: 2, joined: true, kinds};
  assert.throws(() => P.deckRow(options), /require an explicit kind/);
  for (const kind of ['mars:unpublished_row', 'souls:unpublished_row', 'eden:unpublished_row']) {
    assert.throws(() => P.deckRow({...options, kind}), /reserved or in the library/);
  }
  assert.throws(() => P.deckRow({...options, kind: 'invalid'}), /namespace:name/);
  assert.throws(() => P.deckRow({...options, kind: 'test:row', deckMm: 1500}), /seats beams at 500, 1800 mm/);
});

test('joined generation requires the published assembly activity source', () => {
  const library = new Map(kinds);
  const options = {bays: 2, joined: true, kind: 'test:row', kinds: library};
  library.delete('mars:carry');
  assert.throws(() => P.deckRow(options), /no entry for mars:carry/);

  const source = structuredClone(entry('mars:carry'));
  library.set('mars:carry', source);
  source.kind = 'mars:other';
  assert.throws(() => P.deckRow(options), /must publish mars:carry_activity/);
  source.kind = 'mars:carry';
  const {front} = source.roles;
  source.roles = {front, lasts_s: 10, now: {floor: 'front'}};
  assert.throws(() => P.deckRow(options), /at least two activity roles/);
  source.roles = entry('mars:carry').roles;
  source.state.member_steps.default = 'moves';
  assert.throws(() => P.deckRow(options), /member_steps.default assembly/);
});

test('the command prints legacy bytes by default and accepts a custom kind for a joined row', () => {
  const run = (...args) => execFileSync(process.execPath, [fileURLToPath(new URL('./plan.mjs', import.meta.url)), ...args], {encoding: 'utf8'});
  assert.equal(run('--bays', '2'), readFileSync(root + P.ROWS[0].file, 'utf8'));
  assert.equal(run('--bays', '2', '--joined', '--kind', 'test:joined_row'),
    P.write(P.deckRow({bays: 2, joined: true, kind: 'test:joined_row', kinds})));
});
