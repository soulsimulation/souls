import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {FORMAT, parseEntry, validateEntry} from './format.mjs';

const pair = [[-100, 0, 0], [100, 0, 0]];
const entryWith = (value, role = 'grip') => ({
  format: FORMAT, kind: 'test:contacts', owner: 'thing',
  geometry: {bounds_mm: [100, 100, 100]},
  points: {hold: {role, at_mm: [0, 0, 0], hand_offsets_mm: value}},
});
const refused = (value, role = 'grip') => {
  const errors = validateEntry(entryWith(value, role));
  assert.ok(errors.some(e => e.path === 'points.hold.hand_offsets_mm' && e.reason.includes('centered')),
    JSON.stringify(errors));
};

for (const name of ['rack_upright', 'rack_upright_12ft', 'rack_upright_6m']) {
  test(`approved ${name} entry accepts its authored hand contacts`, () => {
    const source = readFileSync(new URL(`../../content/kinds/construction/${name}.json`, import.meta.url), 'utf8');
    const {entry, errors} = parseEntry(source);
    assert.deepEqual(errors, []);
    assert.ok(Object.values(entry.points).some(p => p.hand_offsets_mm !== undefined));
    assert.deepEqual(validateEntry(entry), []);
  });
}

test('hand offsets accept centered integer vectors on every axis', () => {
  for (const value of [pair, [[0, 0, 0], [0, 0, 0]], [[-1, 2, -3], [1, -2, 3]]]) {
    assert.deepEqual(validateEntry(entryWith(value)), []);
  }
});

test('omitted hand offsets and unknown point keys retain existing behavior', () => {
  const omitted = entryWith(pair);
  delete omitted.points.hold.hand_offsets_mm;
  assert.deepEqual(validateEntry(omitted), []);
  omitted.points.hold.unrecognized = pair;
  assert.ok(validateEntry(omitted).some(e => e.path === 'points.hold.unrecognized'));
});

test('hand offsets reject malformed pair counts, vector shapes and value types', () => {
  for (const value of [null, 0, 'pair', {}, [], [pair[0]], [...pair, pair[0]],
    [null, pair[1]], ['vector', pair[1]], [[-100, 0], pair[1]], [[-100, 0, 0, 0], pair[1]],
    [[-100, 0, 0], [100, 0]], [[-100, 0, 0], [100, 0, 0, 0]],
    [['-100', 0, 0], pair[1]], [[false, 0, 0], [0, 0, 0]], [[-0.5, 0, 0], [0.5, 0, 0]]]) {
    refused(value);
  }
});

test('hand offsets reject an uncentered pair on any axis', () => {
  for (let axis = 0; axis < 3; axis++) {
    const value = structuredClone(pair);
    value[1][axis]++;
    refused(value);
  }
});

test('hand offsets are grip-only, including when the point role is omitted', () => {
  for (const role of ['stand', 'contact', 'outlet', 'joint', undefined]) {
    const entry = entryWith(pair, role);
    if (role === undefined) delete entry.points.hold.role;
    assert.ok(validateEntry(entry).some(e => e.path === 'points.hold.hand_offsets_mm' && e.reason.includes('grip')));
  }
});

test('hand offsets preserve JS safe integers and refuse signed micrometre overflow', () => {
  // The inherited JS safe-integer domain is narrower than native i64 millimetres / 1000.
  const safe = Number.MAX_SAFE_INTEGER;
  assert.deepEqual(validateEntry(entryWith([[-safe, safe, 0], [safe, -safe, 0]])), []);
  const unsafe = safe + 1;
  assert.ok(validateEntry(entryWith([[-unsafe, 0, 0], [unsafe, 0, 0]]))
    .some(e => e.path === 'points.hold.hand_offsets_mm.0.0'));
  const overflow = Number(9_223_372_036_854_776n);
  refused([[-overflow, 0, 0], [overflow, 0, 0]]);
  refused([[overflow, 0, 0], [-overflow, 0, 0]]);
});
