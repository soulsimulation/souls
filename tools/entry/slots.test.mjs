// Tests for slots and named points (Soul Actions SA-D3, #2855). Each test is one acceptance item of the issue.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import * as F from './format.mjs';
import {marksOf, shapeInMetres, defOf} from './look.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const load = p => { const {entry, errors} = F.parseEntry(readFileSync(root + p, 'utf8')); assert.deepEqual(errors, []); return entry; };
const cases = JSON.parse(readFileSync(new URL('./cases/slots.json', import.meta.url), 'utf8'));
const copy = v => structuredClone(v);
const refused = (entry, path, word) => {
  const errors = F.validateEntry(entry);
  assert.ok(errors.some(e => e.path === path && (!word || e.reason.includes(word))), `expected a refusal at ${path}, got ${JSON.stringify(errors)}`);
};

test('A1: the kettle declares grip, spout, button and stand, in whole millimetres, and the look gate marks each', () => {
  const kettle = load('content/kinds/kitchen/kettle.json');
  assert.deepEqual(F.validateEntry(kettle), []);
  const roles = Object.fromEntries(Object.entries(kettle.points).map(([n, p]) => [n, p.role]));
  assert.deepEqual(roles, {grip: 'grip', button: 'contact', spout: 'outlet', stand: 'stand'});
  const marks = marksOf(kettle);
  assert.deepEqual(marks.map(m => m.name).sort(), ['button', 'grip', 'spout', 'stand']);
  assert.deepEqual(marks.find(m => m.name === 'spout').at, [0.268, 0.196, 0]);
  // the shape is whole numbers (the format took it), and is drawn in metres and radians
  const def = defOf(kettle);
  assert.equal(def.make.args.shapes[0].profile[1][0], 0.084);
  assert.ok(Math.abs(def.make.args.shapes[5].roll + 52 * Math.PI / 180) < 1e-12);
  assert.throws(() => shapeInMetres({kind: 'box', wobble: 3}), /"wobble"/);
});

test('A1: a float in a shape is refused by the format like a float anywhere', () => {
  const kettle = load('content/kinds/kitchen/kettle.json');
  const f = copy(kettle); f.looks.shape.round = 0.006;
  refused(f, 'looks.shape.round', 'floating-point');
});

test('A2: a point or slot outside the bounds by more than the margin is refused; at the margin it is accepted', () => {
  const kettle = load('content/kinds/kitchen/kettle.json');
  const [w, h] = kettle.geometry.bounds_mm;
  const ok = copy(kettle); ok.points.grip.at_mm = [w / 2 + F.POINT_MARGIN_MM, h + F.POINT_MARGIN_MM, 0];
  assert.deepEqual(F.validateEntry(ok), []);
  const far = copy(kettle); far.points.grip.at_mm = [w / 2 + F.POINT_MARGIN_MM + 1, 150, 0];
  refused(far, 'points.grip.at_mm', 'x = ');
  const up = copy(kettle); up.points.spout.at_mm = [268, h + F.POINT_MARGIN_MM + 1, 0];
  refused(up, 'points.spout.at_mm', 'y = ');
  const stand = copy(kettle); stand.points.stand.at_mm = [0, 0, 100 + F.STAND_MARGIN_MM + 1];
  refused(stand, 'points.stand.at_mm', 'z = ');
  const slot = load('content/kinds/kitchen/saucer.json'); slot.slots.cup.at_mm = [0, 15, 400];
  refused(slot, 'slots.cup.at_mm', 'z = ');
  const bare = copy(kettle); delete bare.geometry;
  refused(bare, 'geometry.bounds_mm', 'bounds');
});

test('A3: a slot that admits a cup refuses a kettle (cases)', () => {
  for (const c of cases.admits) {
    const r = F.admits(load(c.entry), c.slot, c.offered);
    assert.equal(r.ok, c.ok, JSON.stringify(c));
    if (c.reason_has) assert.ok(r.reason.includes(c.reason_has), r.reason);
  }
  const saucer = load('content/kinds/kitchen/saucer.json');
  const bad = copy(saucer); bad.slots.cup.kinds = ['cup'];
  refused(bad, 'slots.cup.kinds', 'namespace:name');
  const body = load('content/kinds/seating/bench.json'); body.slots.left.kinds = ['eden:cup'];
  refused(body, 'slots.left.kinds', 'thing slot');
});

test('A4: a copy of a row of theatre seats names its row and its ends', () => {
  const seats = load('content/kinds/seating/theatre_seats.json');
  assert.deepEqual(F.validateEntry(seats), []);
  const rows = F.rowsOf(seats);
  for (const c of cases.rows) assert.deepEqual(rows[c.row], {slots: c.slots, first: c.first, last: c.last});
  // an end left unnamed, a middle seat naming one, and a repeated place are refused, naming the slot
  const a = copy(seats); delete a.slots.front_3.end;
  refused(a, 'slots.front_3.end', 'last');
  const b = copy(seats); b.slots.front_2.end = 'first';
  refused(b, 'slots.front_2.end', 'middle');
  const c = copy(seats); c.slots.back_2.place = 3;
  refused(c, 'slots.back_2.place', 'twice');
  const d = copy(seats); delete d.slots.back_1.row;
  refused(d, 'slots.back_1.place', 'row');
});

test('#6479: a body slot of several places names its arrangement; one the format does not know is refused', () => {
  const floor = load('content/kinds/hall/audience_floor.json');
  assert.deepEqual(F.validateEntry(floor), []);
  assert.deepEqual(floor.slots.in_the_audience.arrange, {shape: 'rows', apart_mm: 800, row_mm: 1000, facing: 'stage'});
  const ring = copy(floor); ring.slots.in_the_audience.arrange.shape = 'ring';
  refused(ring, 'slots.in_the_audience.arrange.shape', 'rows');
  const partner = copy(floor); partner.slots.in_the_audience.arrange.facing = 'partner';
  refused(partner, 'slots.in_the_audience.arrange.facing', 'pairs');
  const pairs = copy(floor); pairs.slots.in_the_audience.arrange = {shape: 'pairs', facing: 'partner'};
  assert.deepEqual(F.validateEntry(pairs), []);
  const nowhere = copy(floor); nowhere.slots.in_the_audience.arrange.facing = 'the_bar';
  refused(nowhere, 'slots.in_the_audience.arrange.facing', 'point');
  const zero = copy(floor); zero.slots.in_the_audience.arrange.row_mm = 0;
  refused(zero, 'slots.in_the_audience.arrange.row_mm', 'above zero');
  const one = copy(floor); one.slots.on_the_stage.arrange = {shape: 'line'};
  refused(one, 'slots.on_the_stage.arrange', 'several');
  const extra = copy(floor); extra.slots.in_the_audience.arrange.per_row = 8;
  refused(extra, 'slots.in_the_audience.arrange.per_row');
});

test('#6479: a facing names a point of the entry itself, never an inherited name', () => {
  const floor = load('content/kinds/hall/audience_floor.json');
  const inherited = copy(floor); inherited.slots.in_the_audience.arrange.facing = 'constructor';
  refused(inherited, 'slots.in_the_audience.arrange.facing', 'point');
});

test('#7373: a body slot may be reached by a line of holds, rising from the floor to its point at most 600 mm a step', () => {
  const bunk = load('content/kinds/rest/bunk.json');
  const ok = copy(bunk); ok.slots.upper.holds_mm = [[805, 300, 450], [805, 700, 450], [805, 1100, 450]];
  assert.deepEqual(F.validateEntry(ok), []);
  for (const holds of [[], [[805, 700, 450]], [[805, 300, 450], [805, 300, 460], [805, 900, 450]], [[805, 300, 450], [805, 700, 450]], [[805, 300.5, 450]]]) {
    const bad = copy(bunk); bad.slots.upper.holds_mm = holds;
    refused(bad, 'slots.upper.holds_mm', 'line of holds');
  }
  const thing = copy(bunk); const [name] = Object.keys(thing.slots).filter(n => thing.slots[n].admits === 'thing');
  if (name) { thing.slots[name].holds_mm = [[0, 300, 0]]; refused(thing, `slots.${name}.holds_mm`, "a body's slot only"); }
});

test('#7525: a line may name grips the hands hold, clear of the line the feet take', () => {
  const bunk = load('content/kinds/rest/bunk.json');
  const rungs = [[805, 300, 450], [805, 700, 450], [805, 1100, 450]];
  // the upper berth's guard rail, 300 mm over the mattress along its open edge
  const ok = copy(bunk); ok.slots.upper.holds_mm = rungs; ok.slots.upper.grips_mm = [[450, 1730, 250]];
  assert.deepEqual(F.validateEntry(ok), []);
  // on a rung, between rungs, beside the berth, on the step from the stand point, above and past the bounds, not whole mm
  for (const grips of [[[805, 1100, 450]], [[805, 900, 450]], [[80, 1430, 0]], [[805, 100, 550]], [[450, 2300, 250]], [[450, 1730, 1006]], [[350, 1730.5, 150]]]) {
    const bad = copy(bunk); bad.slots.upper.holds_mm = rungs; bad.slots.upper.grips_mm = grips;
    refused(bad, 'slots.upper.grips_mm', 'the line the feet take');
  }
  // along the berth's far edge: no rung it is held from within an arm's reach across
  const far = copy(bunk); far.slots.upper.holds_mm = rungs; far.slots.upper.grips_mm = [[0, 1730, -400]];
  refused(far, 'slots.upper.grips_mm', 'out of reach');
  const none = copy(bunk); none.slots.upper.grips_mm = [[350, 1730, 150]];
  refused(none, 'slots.upper.grips_mm', "a line of holds' grips only");
  // the limits are the engine's own (replica::kinds::defined)
  const rust = readFileSync(new URL('../../v2/crates/replica/src/kinds/defined.rs', import.meta.url), 'utf8');
  const constant = (name) => rust.match(new RegExp(`pub const ${name}: [^=]+= ([^;]+);`))?.[1];
  assert.equal(constant('GRIP_CLEAR_MM'), String(F.GRIP_CLEAR_MM));
  assert.equal(constant('GRIP_REACH_MM'), String(F.GRIP_REACH_MM));
  assert.equal(constant('GRIP_BAND_MM'), `(${F.GRIP_BAND_MM.join(', ')})`);
});

test('#7748: a thing slot of several names a place for each; one point for several is refused kind.slot-one-point', () => {
  const line = load('content/kinds/fibre/laundry_line.json');
  assert.deepEqual(F.validateEntry(line), []);
  assert.equal(new Set(line.slots.line.places_mm.map(p => p.join())).size, line.slots.line.most);
  const shelf = load('content/kinds/storage/shop_shelving.json');
  assert.deepEqual(F.validateEntry(shelf), []);
  assert.equal(new Set(shelf.slots.shelf_2.places_mm.map(p => p.join())).size, 8);
  const one = copy(line); delete one.slots.line.places_mm;
  refused(one, 'slots.line.places_mm', 'kind.slot-one-point');
  const short = copy(shelf); short.slots.shelf_2.places_mm = short.slots.shelf_2.places_mm.slice(1);
  refused(short, 'slots.shelf_2.places_mm', 'kind.slot-places');
  const same = copy(shelf); same.slots.shelf_2.places_mm[1] = same.slots.shelf_2.places_mm[0];
  refused(same, 'slots.shelf_2.places_mm', 'kind.slot-places');
  const bodies = copy(line); bodies.slots.line.hang = 'yes';
  refused(bodies, 'slots.line.hang');
  const unsized = copy(line); delete unsized.slots.line.fits_mm;
  refused(unsized, 'slots.line.hang');
});
