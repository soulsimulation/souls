// #8405: the entry check's reach rule is the world's (sim slots/hand_places.rs): a hand place no stand point or seat
// reaches is flagged, and so is a kind with put or take forms that names none; every kind in content/kinds passes.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { checkText, KINDS_DIR } from './check.mjs';
import { ARM, fromShoulder, handSlots, reachFindings, SHOULDER_HIGH, SHOULDER_LOW, STANDARD_REACH } from './reach.mjs';

const repo = new URL('../../', import.meta.url);
const read = (f) => readFileSync(new URL(f, repo), 'utf8');
const sawhorse = () => JSON.parse(read('content/kinds/furniture/sawhorse.json'));

test('#8405: the constants are the Rust ones: a change there fails here until the mirror follows', () => {
  const rust = (file, name) => {
    const m = new RegExp(`pub const ${name}: i64 = ([0-9_]+);`).exec(read(file));
    assert.ok(m, `${name} in ${file}`);
    return Number(m[1].replaceAll('_', ''));
  };
  const hands = 'v2/crates/sim/src/slots/hand_places.rs', slots = 'v2/crates/sim/src/slots/mod.rs';
  assert.equal(rust(hands, 'ARM'), ARM);
  assert.equal(rust(hands, 'SHOULDER_HIGH'), SHOULDER_HIGH);
  assert.equal(rust(hands, 'SHOULDER_LOW'), SHOULDER_LOW);
  assert.equal(rust(slots, 'STANDARD_REACH'), STANDARD_REACH);
  assert.match(read(slots), /pub const STANDARD_BUILD: Build = Build \{\s*size: Size::Standard,\s*height_mm: 1_750,\s*hover_mm: 0,/, 'the check judges the standard 1.75 m build');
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

test('#8405: every kind in content/kinds passes the reach rule', () => {
  const walk = (d) => readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(d, e.name)) : e.name.endsWith('.json') ? [join(d, e.name)] : []));
  const files = walk(KINDS_DIR);
  assert.ok(files.length > 100);
  const bad = files.flatMap((f) => checkText(readFileSync(f, 'utf8')).findings.filter((x) => x.rule === 'reach').map((x) => `${f}: ${x.reason}`));
  assert.deepEqual(bad, []);
});
