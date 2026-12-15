import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { layoutStock } from './layout-stock.mjs';

const read = path => JSON.parse(readFileSync(new URL(`../../../content/kinds/${path}.json`, import.meta.url)));
const deck = read('construction/deck_single');
const shade = read('carpentry/shade_site');
const sites = [
  [deck, 'frame_2 frame_1 beam_1_high_l beam_1_high_r beam_1_low_l beam_1_low_r joist_1_1 joist_1_2 joist_1_3 joist_1_4 joist_1_5 sheet_1_1 sheet_1_2'],
  [shade, 'bent_a bent_b rail_l rail_r cloth'],
];

// Native projection and pickup stations at the creator's zero yaw, in mm.
// The laid frame's whole-mm post boxes extend an extra half-mm on either side.
const fixtures = [
  ['construction/rack_upright_12ft', [3658, 1220], [[1860, 0], [-1860, 0]]],
  ['construction/deck_beam', [51, 2743], [[-450, 850], [450, -850]]],
  ['construction/two_by_four', [1829, 38], [[1082, 0], [-1082, 0]]],
  ['construction/plywood_sheet', [1829, 1219], [[1264, 0], [-1264, 0]]],
  ['carpentry/timber_bent', [1800, 100], [[1250, 0], [-1250, 0]]],
  ['carpentry/timber_rail', [100, 3100], [[0, 1890], [0, -1890]]],
  ['carpentry/shade_cloth', [1900, 2800], [[0, 1740], [0, -1740], [-1400, -700], [1400, -250]]],
];
const parts = new Map(fixtures.map(([path, size, stations]) => {
  const entry = read(path);
  return [entry.kind, { entry, size, stations }];
}));
const startingPeopleMm = [
  [-3000, -5000], [-3500, -4134], [-4500, -4134], [-5000, -5000], [-4500, -5866], [-10000, -7500],
];

function freeze(value) {
  if (value && typeof value === 'object') {
    Object.values(value).forEach(freeze);
    Object.freeze(value);
  }
  return value;
}

function options(overrides) {
  return freeze({
    kindEntries: new Map([...parts].map(([kind, { entry }]) => [kind, freeze(structuredClone(entry))])),
    startingPeopleMm,
    ...overrides,
  });
}

const box = (x, z, [w, d]) => [x - w / 2, z - d / 2, x + w / 2, z + d / 2];
const clear = (a, b, gap = 0) =>
  a[2] + gap <= b[0] || b[2] + gap <= a[0] || a[3] + gap <= b[1] || b[3] + gap <= a[1];
const local = ({ atMm: [x, y, z], ...row }, [dx, , dz]) => ({ ...row, atMm: [x - dx, y, z - dz] });

test('shipped frame lays while the timber bent remains upright', () => {
  const frame = parts.get('mars:rack_upright_12ft').entry;
  const bent = parts.get('mars:timber_bent').entry;
  assert.deepEqual(frame.points.foot.at_mm, [0, 0, 0]);
  assert.deepEqual(frame.geometry.bounds_mm, [1219, 3658, 76]);
  assert.deepEqual(frame.geometry.solids_mm.map(([x, , hx]) => Math.abs(x) + hx), [610, 610, 534]);
  assert.equal(bent.points.foot, undefined);
  assert.deepEqual(bent.geometry.bounds_mm, [1800, 1900, 100]);
  assert.deepEqual(bent.geometry.solids_mm.map(s => s.slice(5)), [[0, 1800], [0, 1800]]);
});

for (const [entry, authored] of sites) {
  test(`${entry.kind} stages complete, disjoint and accessible stock in authored order`, () => {
    const plan = freeze(entry);
    const opts = options();
    const origin = freeze([65000, 0, -24000]);
    const original = structuredClone([plan, opts]);
    const result = layoutStock(plan, origin, opts);
    assert.equal(result.ok, true, JSON.stringify(result));
    const relative = result.rows.map(row => local(row, origin));
    assert.deepEqual(relative.map(r => r.place), authored.split(' '));
    const [width, , depth] = plan.geometry.bounds_mm;
    const outline = box(0, 0, [width, depth]);
    const people = startingPeopleMm.map(([x, z]) => box(x, z, [682, 682]));
    const stock = [];
    const stations = [];
    for (const { place, kind, atMm, yawMdeg } of relative) {
      assert.deepEqual(plan.slots[place].kinds, [kind]);
      assert.equal(atMm.length, 3);
      const [x, y, z] = atMm;
      assert.equal(y, 0, place);
      assert.ok([x, z, yawMdeg].every(Number.isSafeInteger), place);
      const yawIndex = [0, 90000, 180000, 270000].indexOf(yawMdeg);
      assert.ok(yawIndex >= 0, place);
      const fixture = parts.get(kind);
      const size = yawIndex % 2 === 0 ? fixture.size : [...fixture.size].reverse();
      const envelope = box(x, z, size);
      assert.ok(envelope.every(edge => Math.abs(edge) <= 9000), place);
      assert.ok([outline, ...stock, ...people].every(other => clear(envelope, other, 100)), place);
      stock.push(envelope);
      stations.push(fixture.stations.map(([a, b]) => {
        const [dx, dz] = [[a, b], [b, -a], [-a, -b], [-b, a]][yawIndex];
        return box(x + dx, z + dz, [682, 682]);
      }));
    }
    for (const [row, feet] of stations.entries()) for (const station of feet) {
      assert.ok([outline, ...people, ...stock.filter((_, i) => i !== row)].every(other => clear(station, other)),
        `pickup space at ${relative[row].place}`);
    }
    for (const axis of [0, 1]) {
      const required = 2 * Math.max(...[outline, ...stock].flatMap(b => [Math.abs(b[axis]), Math.abs(b[axis + 2])]));
      assert.equal(result.footprintMm[axis], required);
    }
    assert.deepEqual(layoutStock(plan, origin, opts), result);
    for (const dx of [[0, 0, 0], [-31001, 0, 27003]]) {
      const translated = layoutStock(plan, freeze(dx), opts);
      assert.equal(translated.ok, true);
      assert.deepEqual(translated.footprintMm, result.footprintMm);
      assert.deepEqual(translated.rows.map(row => local(row, dx)), relative);
    }
    assert.deepEqual([plan, opts], original);
  });
}

test('reserved approach space can force stock to a different location', () => {
  const { bent_a } = shade.slots;
  const plan = { ...shade, slots: { bent_a } };
  const origin = [0, 0, 0];
  const baseline = layoutStock(plan, origin, options());
  assert.equal(baseline.ok, true);
  const { atMm: [x, , z], yawMdeg } = baseline.rows[0];
  const [sx, sz] = [[1250, 0], [0, -1250], [-1250, 0], [0, 1250]][yawMdeg / 90000];
  const opts = options({ reservedMm: [box(x + sx, z + sz, [2, 2])] });
  const changed = layoutStock(plan, origin, opts);
  assert.equal(changed.ok, true);
  assert.notDeepEqual(changed.rows, baseline.rows);
});

test('deterministic named refusal emits no partial stock', () => {
  const origin = [0, 0, 0];
  const ambiguous = structuredClone(shade);
  ambiguous.slots.bent_a.kinds.push('mars:timber_rail');
  const missing = options().kindEntries;
  missing.delete('mars:shade_cloth');
  const malformed = options().kindEntries;
  const badBent = structuredClone(malformed.get('mars:timber_bent'));
  badBent.geometry.bounds_mm[0] = 0;
  malformed.set(badBent.kind, badBent);
  const noncardinal = structuredClone(shade);
  noncardinal.slots.bent_a.yaw_mdeg = 15000;
  for (const [plan, opts, place, category] of [
    [ambiguous, options(), 'bent_a', 'unsupported'],
    [noncardinal, options(), 'bent_a', 'unsupported'],
    [shade, options({ kindEntries: missing }), 'cloth', 'geometry'],
    [shade, options({ kindEntries: malformed }), 'bent_a', 'geometry'],
    [shade, options({ windowMm: [-1000, -1600, 1000, 1600] }), 'bent_a', 'no-fit'],
  ]) {
    const result = layoutStock(plan, origin, opts);
    assert.equal(result.ok, false);
    assert.equal(result.place, place);
    assert.equal(result.category, category);
    assert.match(result.reason, /\S/);
    assert.equal(result.rows, undefined);
    assert.equal(result.footprintMm, undefined);
    assert.deepEqual(layoutStock(plan, origin, opts), result);
  }
  assert.equal(layoutStock(shade, [0, 1, 0], options()).category, 'input');
});

test('authored station fields must be well-formed even when the kind uses default stations', () => {
  for (const [field, value] of [
    ['member_stand_mm', null],
    ['member_across_mm', []],
    ['member_across_mm', { type: 'int', unit: 'metres', default: 1 }],
    ['member_raise_foot_mm', { type: 'int', unit: 'mm', default: 0.5 }],
    ['member_stand_mm', { type: 'int', unit: 'mm', default: 0 }],
  ]) {
    const opts = options();
    const kind = 'mars:timber_bent';
    const entry = structuredClone(opts.kindEntries.get(kind));
    entry.state[field] = value;
    opts.kindEntries.set(kind, entry);
    const result = layoutStock(shade, [0, 0, 0], opts);
    assert.equal(result.category, 'unsupported', field);
    assert.equal(result.place, 'bent_a');
    assert.equal(result.rows, undefined);
  }
});

test('standing stock needs end grips on opposite sides of its long-axis midpoint', () => {
  const kind = 'mars:timber_bent';
  for (const [low, high] of [[300, 800], [950, 1850]]) {
    const opts = options();
    const entry = structuredClone(opts.kindEntries.get(kind));
    entry.points.grip_low.at_mm[1] = low;
    entry.points.grip_high.at_mm[1] = high;
    opts.kindEntries.set(kind, entry);
    const result = layoutStock(shade, [0, 0, 0], opts);
    assert.equal(result.category, 'unsupported');
    assert.equal(result.place, 'bent_a');
    assert.equal(result.rows, undefined);
  }
});

test('all pickup stations keep the standard body diameter in two dimensions', () => {
  const kind = 'mars:timber_rail';
  const plan = { ...shade, slots: { rail_l: shade.slots.rail_l } };
  const layout = (span, across, crew) => {
    const opts = options();
    const entry = structuredClone(opts.kindEntries.get(kind));
    entry.state.member_stand_mm = { type: 'int', unit: 'mm', default: span };
    entry.state.member_across_mm = { type: 'int', unit: 'mm', default: across };
    entry.state.carry_crew.default = crew;
    opts.kindEntries.set(kind, entry);
    return layoutStock(plan, [0, 0, 0], opts);
  };

  // The first has a 2 mm end gap. The second brings each end within 100 mm of a side carrier.
  for (const result of [layout(1, 0, 2), layout(600, -500, 4)]) {
    assert.equal(result.category, 'unsupported');
    assert.equal(result.place, 'rail_l');
    assert.equal(result.rows, undefined);
  }
  // End centres differ by 448 mm along and 336 mm across, exactly 560 mm apart.
  assert.equal(layout(224, 168, 2).ok, true);
});

test('a second support can approach on its own lay axis clear of the earlier raise', () => {
  const kind = 'mars:rack_upright_12ft';
  const fixture = parts.get(kind);
  const [length, width] = fixture.size;
  const foot = fixture.entry.state.member_raise_foot_mm.default;
  const clearance = 100;
  const walkRoom = 341;
  const [firstX, firstZ] = [-1600, 1100];
  const [secondX, secondZ] = [1600, -1100];
  const holderSide = width / 2 + 420;
  const holders = [firstX - holderSide, firstX + holderSide].map(x =>
    box(x, firstZ, [2 * walkRoom, 2 * walkRoom]));
  const earlierRaise = [
    firstX - holderSide - walkRoom,
    firstZ - foot - length - walkRoom,
    firstX + holderSide + walkRoom,
    firstZ + walkRoom,
  ];
  const outline = box(0, 0, [5000, 3000]);

  for (const turn of [0, 90000]) {
    const rotate = ([x, z]) => turn === 0 ? [x, z] : [z, -x];
    const unrotate = ([x, z]) => turn === 0 ? [x, z] : [-z, x];
    const rotateBox = ([left, near, right, far]) => {
      const [a, b] = rotate([left, near]);
      const [c, d] = rotate([right, far]);
      return [Math.min(a, c), Math.min(b, d), Math.max(a, c), Math.max(b, d)];
    };
    const slot = (x, z) => {
      const [a, b] = rotate([x, z]);
      return { admits: 'thing', kinds: [kind], most: 1, at_mm: [a, 0, b], turn_mdeg: turn };
    };
    const names = turn === 0 ? ['support_first', 'support_second'] : ['earlier', 'later'];
    const plan = {
      kind: 'mars:axis_fixture',
      geometry: { bounds_mm: turn === 0 ? [5000, 4000, 3000] : [3000, 4000, 5000] },
      slots: { [names[0]]: slot(firstX, firstZ), [names[1]]: slot(secondX, secondZ) },
    };
    const origin = turn === 0 ? [0, 0, 0] : [-31001, 0, 27003];
    const result = layoutStock(plan, origin, {
      kindEntries: new Map([[kind, fixture.entry]]),
      clearanceMm: clearance,
      reservedMm: holders.map(rotateBox),
    });
    assert.equal(result.ok, true, JSON.stringify(result));
    assert.deepEqual(result.rows.map(row => row.place), names);
    const [x, y, z] = local(result.rows[1], origin).atMm;
    const [across, along] = unrotate([x, z]);
    assert.equal(y, 0);
    assert.equal(result.rows[1].yawMdeg, turn + 90000);
    assert.equal(across, secondX, 'the stock centre stays on the lay axis');
    const stock = box(across, along, [width, length]);
    const lay = box(secondX, secondZ - foot - length / 2, [width, length]);
    assert.ok(stock[1] < lay[1] && stock[3] > lay[1], 'the stock extends its own lay at the open end');
    assert.ok(clear(stock, outline, clearance));
    const swept = [lay[0], stock[1], lay[2], lay[3]];
    assert.ok(clear(swept, earlierRaise, clearance));
    for (const holder of holders) assert.ok(clear(swept, holder, clearance));
  }
});

test('a reversed approach uses the opposite open end and honours a blocked approach', () => {
  const slot = { ...deck.slots.frame_1, at_mm: [0, 0, 1448], approach_mdeg: 180000 };
  const plan = { ...deck, slots: { support: slot } };
  const start = [0, 0, 0];
  const open = layoutStock(plan, start, options());
  assert.equal(open.ok, true);
  const [row] = open.rows;
  assert.equal(row.yawMdeg, 270000);
  assert.equal(row.atMm[0], 0);
  assert.ok(row.atMm[2] > slot.at_mm[2]);

  const barrier = [-400, 2000, 400, 9000];
  const fallback = layoutStock(plan, start, options({ reservedMm: [barrier] }));
  assert.equal(fallback.ok, true);
  const [{ atMm: [x, , z], yawMdeg }] = fallback.rows;
  const { size } = parts.get(slot.kinds[0]);
  const envelope = box(x, z, yawMdeg % 180000 === 0 ? size : [...size].reverse());
  assert.ok(clear(envelope, barrier, 100));
  assert.notEqual(x, 0);
});

test('interchangeable spans start parallel between raised supports, on either axis', () => {
  const origin = [17223, 0, -41116];
  for (const turn of [0, 90000]) {
    const plan = structuredClone(deck);
    if (turn) {
      const [w, h, d] = plan.geometry.bounds_mm;
      plan.geometry.bounds_mm = [d, h, w];
      for (const slot of Object.values(plan.slots)) {
        const [x, y, z] = slot.at_mm;
        slot.at_mm = [z, y, -x];
        slot.turn_mdeg = (slot.turn_mdeg ?? slot.yaw_mdeg ?? 0) + turn;
      }
    }
    const result = layoutStock(plan, origin, options({ startingPeopleMm: [] }));
    assert.equal(result.ok, true, JSON.stringify(result));
    const spans = result.rows.filter(row => row.kind === 'mars:deck_beam');
    assert.equal(spans.length, 4);
    for (const row of spans) {
      const { atMm, yawMdeg } = local(row, origin);
      assert.equal(yawMdeg, turn);
      assert.equal(atMm[turn ? 0 : 2], 0);
    }
  }
});

test('a reserved side approach keeps the ordinary stock search available', () => {
  const plan = structuredClone(deck);
  plan.slots = Object.fromEntries(Object.entries(plan.slots).slice(0, 3));
  const barriers = [[2000, -100, 9000, 100], [-9000, -100, -2000, 100]];
  const blocked = layoutStock(plan, [0, 0, 0], options({ reservedMm: barriers }));
  assert.equal(blocked.ok, true, JSON.stringify(blocked));
  const { atMm: [x, , z], yawMdeg, kind } = blocked.rows[2];
  const { size } = parts.get(kind);
  const stock = box(x, z, yawMdeg % 180000 ? [...size].reverse() : size);
  for (const obstacle of barriers) assert.ok(clear(stock, obstacle, 100));
  assert.ok(z !== 0 || yawMdeg !== 0);
});
