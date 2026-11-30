// The strangers' rack building (E401, #5442): its layout, its place numbers, what the policy makes of it through the
// client's own functions, and its judge on made-up streams. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { ROW, frameBatch, partsBatch, places, sheetsBatch } from '../../rack-bay/first-build.mjs';
import { wantedNear } from '../../../../v2/client/src/together/assembly.mjs';
import { toJoinLines } from '../../../../v2/client/src/together/join.mjs';
import { slotsCard } from '../../../../v2/client/src/together/members.mjs';
import { decide } from './strangers-policy.mjs';
import { CASES, judgeNodes } from './strangers.mjs';
import { BAY_1, FRAME_DIR, GOAL, MOVED, PLACES, TITLE, laidOut, layout } from './strangers-building.mjs';

const entry = (f) => JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds/construction', `${f}.json`), 'utf8'));
const kinds = Object.fromEntries(['deck_row_2', ...new Set(PLACES.map((p) => p.kind.replace('mars:', '')))].map((f) => [`mars:${f}`, entry(f)]));
const P = places(), plan = kinds['mars:deck_row_2'];
const sizeOf = (kind) => kinds[kind].geometry.bounds_mm.map((v) => v / 1000);
const nameOf = (op) => op.title.replaceAll(' ', '_');
const ops = () => layout('g').flatMap((b) => b.ops);
const parts = () => ops().filter((o) => o.kind !== 'mars:deck_row_2');

// Seen from above, in world metres: a part as it lies (a frame its height along z: a quarter turn), a place as it stands.
const rect = (name, [x, z], [w, d]) => ({ name, x0: x - w / 2, x1: x + w / 2, z0: z - d / 2, z1: z + d / 2 });
const lies = (o) => { const [w, h, d] = sizeOf(o.kind); return rect(nameOf(o), [o.at[0], o.at[2]], [w, FRAME_DIR[nameOf(o)] ? h : d]); };
const gap = (a, b) => Math.hypot(Math.max(0, a.x0 - b.x1, b.x0 - a.x1), Math.max(0, a.z0 - b.z1, b.z0 - a.z1));
const overlap = (a, b) => a.x0 < b.x1 && b.x0 < a.x1 && a.z0 < b.z1 && b.z0 < a.z1;
const placeRects = () => Object.entries(P).map(([n, p]) => { const [w, , d] = sizeOf(p.kind); return rect(`place ${n}`, [ROW[0] + p.at[0], ROW[1] + p.at[1]], [w, d]); });
/** Where the six are born: the first two rings round the entry point (worldd's `birth_ring`: 1 m and 2 m), and 0.5 m. */
const ENTRY = JSON.parse(readFileSync(join(REPO_ROOT, 'worlds/templates/empty/entry.json'), 'utf8')), START = 2.5;
const fromStart = (a) => Math.hypot(Math.max(0, a.x0 - ENTRY[0], ENTRY[0] - a.x1), Math.max(0, a.z0 - ENTRY[1], ENTRY[1] - a.z1)) - START;

test('the layout is E305\'s own operations, all 26 parts and the plan, with only the moved points and the title changed', () => {
  const theirs = [...partsBatch('g'), ...Object.entries(FRAME_DIR).flatMap(([n, d]) => frameBatch('g', n, d)), ...sheetsBatch('g')];
  const ours = ops();
  assert.equal(ours.length, 27);
  assert.deepEqual(parts().map((o) => nameOf(o)).sort(), PLACES.map((p) => p.name).sort());
  for (const o of parts()) assert.equal(o.kind, P[nameOf(o)].kind);
  ours.forEach((o, k) => {
    const e = theirs[k], to = MOVED[nameOf(e)];
    assert.deepEqual(o, { ...e, ...(e.kind === 'mars:deck_row_2' ? { title: TITLE } : {}), ...(to ? { at: [ROW[0] + to[0], 0, ROW[1] + to[1]] } : {}) });
  });
  for (const b of layout('g')) assert.equal(new Set(b.ops.map((o) => o.name)).size, b.ops.length, `${b.what}: each name once`);
});

test('no lying part overlaps another, a place of the plan or the Souls\' start; a moved one is 1 m clear, on its side', () => {
  const all = parts().map(lies), stand = placeRects();
  assert.deepEqual([all.length, stand.length], [26, 26]);
  all.forEach((a, i) => all.slice(i + 1).forEach((b) => assert.ok(!overlap(a, b), `${a.name} overlaps ${b.name}`)));
  for (const a of all) {
    for (const s of stand) assert.ok(!overlap(a, s), `${a.name} overlaps ${s.name}`);
    assert.ok(fromStart(a) > 0, `${a.name} is at the start`);
  }
  const theirs = Object.fromEntries([...partsBatch('g'), ...Object.entries(FRAME_DIR).flatMap(([n, d]) => frameBatch('g', n, d)), ...sheetsBatch('g')].map((o) => [nameOf(o), o]));
  for (const a of all.filter((x) => MOVED[x.name])) {
    for (const b of [...all.filter((x) => x !== a), ...stand]) assert.ok(gap(a, b) >= 1, `${a.name} is ${gap(a, b).toFixed(2)} m from ${b.name}`);
    assert.ok(fromStart(a) >= 1, `${a.name} is too near the start`);
    const x = theirs[a.name].at[0] - ROW[0], z = theirs[a.name].at[2] - ROW[1], k = Math.abs(x) > 0.01 ? 0 : 1;
    assert.equal(Math.sign(MOVED[a.name][k]), Math.sign([x, z][k]), `${a.name} changed side`);
  }
});

test('each moved part does break the rule where E305 lays it, and no other part does', () => {
  const theirs = [...partsBatch('g').slice(1), ...Object.entries(FRAME_DIR).flatMap(([n, d]) => frameBatch('g', n, d)), ...sheetsBatch('g')].map(lies);
  const broken = theirs.filter((a) => placeRects().some((s) => overlap(a, s)) || fromStart(a) <= 0).map((a) => a.name);
  assert.deepEqual(broken.sort(), Object.keys(MOVED).sort());
});

test('place numbers: from 1, in the plan\'s order, the same numbers as the client\'s, for every place', () => {
  assert.equal(PLACES.length, 26);
  PLACES.forEach((p, k) => {
    const row = { id: 'a', kind: 'mars:deck_row_2' }, rows = new Map([['a', row], ['p', { id: 'p', name: 'it', kind: p.kind, parent: 'a' }]]);
    const held = slotsCard(rows, row, plan, (id) => (id === 'p' ? k + 1 : null), (kd) => kinds[kd]).slots.filter((s) => s.holds);
    assert.deepEqual(held.map((s) => s.slot), [p.name], 'the client\'s place for the number');
    const j = judgeNodes(stream([[k + 1, p.kind]]), GOAL);
    assert.deepEqual([...j.places, ...j.rest], [p.name], 'the judge\'s place for the number');
  });
});

/** A made-up stream: the plan and parts [[slot number, kind], ...] in it, and `more` nodes. */
function stream(inPlan, more = []) {
  return new Map([{ id: 's.1', kind: 'mars:deck_row_2@3', parent: 'g.0', slot: null },
    ...inPlan.map(([slot, kind], k) => ({ id: `p.${k}`, kind: `${kind}@2`, parent: 's.1', slot })), ...more].map((n) => [n.id, n]));
}
const numbered = (names) => PLACES.flatMap((p, k) => (names.includes(p.name) ? [[k + 1, p.kind]] : []));
const rest = PLACES.map((p) => p.name).filter((n) => !BAY_1.includes(n));

test('the judge: bay 1 is its 14 places, the one-bay plan\'s kinds, and bay 2\'s 12 never count', () => {
  const count = (xs) => xs.reduce((m, k) => ({ ...m, [k]: (m[k] ?? 0) + 1 }), {});
  assert.deepEqual(count(BAY_1.map((n) => P[n].kind)), count(Object.values(entry('deck_bay').slots).map((s) => s.kinds[0])));
  assert.deepEqual([BAY_1.length, rest.length, GOAL.slots], [14, 12, 14]);
  const none = judgeNodes(stream([]), GOAL);
  assert.deepEqual([none.found, none.filled, none.of, none.places, none.rest, none.restOf, none.pass], [true, 0, 14, [], [], 12, false]);
  const only2 = judgeNodes(stream(numbered(rest)), GOAL);
  assert.deepEqual([only2.filled, only2.rest.length, only2.pass], [0, 12, false], 'bay 2 alone counts for nothing');
  const short = judgeNodes(stream(numbered([...BAY_1.slice(0, 13), ...rest])), GOAL);
  assert.deepEqual([short.filled, short.built, short.pass], [13, false, false], '25 of 26 with one of bay 1\'s empty is no pass');
  assert.deepEqual([judgeNodes(stream(numbered(BAY_1)), GOAL).pass, judgeNodes(stream(numbered(BAY_1)), GOAL).rest], [true, []]);
});

test('the judge: no pass while a crew holds anyone; a wrong kind, an unknown number or a loose part is never counted', () => {
  const crew = { id: 'c.1', kind: 'mars:carry_activity@1', parent: 'g.0', slot: null, crewMembers: [{}, {}] };
  const held = judgeNodes(stream(numbered(BAY_1), [crew, { id: 'b.9', kind: 'mars:deck_beam@2', parent: 'c.1', slot: 0 }]), GOAL);
  assert.deepEqual([held.filled, held.held, held.free, held.pass, held.crews[0].holds], [14, 2, false, false, ['mars:deck_beam@2']]);
  // a part held at its place by a crew under it is filled, and its crew isn't free
  const under = judgeNodes(stream([[1, 'mars:rack_upright_12ft']], [{ ...crew, parent: 'p.0' }]), GOAL);
  assert.deepEqual([under.places, under.free], [['frame_1'], false]);
  const odd = judgeNodes(stream([[0, 'mars:rack_upright_12ft'], [27, 'mars:deck_beam'], [1, 'mars:deck_beam'], [4, 'mars:deck_beam']]), GOAL);
  assert.deepEqual([odd.places, odd.odd.map((o) => o.slot)], [['beam_1_low_l'], [0, 27, 1]]);
  const twice = judgeNodes(stream([[4, 'mars:deck_beam'], [4, 'mars:deck_beam']]), GOAL);
  assert.equal(twice.filled, 1, 'one place is one, however many parts say its number');
  const loose = judgeNodes(stream([], [{ id: 'x.1', kind: 'mars:deck_beam@2', parent: 'g.0', slot: 4 }]), GOAL);
  assert.deepEqual([loose.filled, loose.odd], [0, []]);
  assert.equal(judgeNodes(new Map(), GOAL).found, false);
});

test('the run starts only on the whole layout: one plan, nothing in it, every part loose on its ground', () => {
  const loose = PLACES.map((p, k) => ({ id: `l.${k}`, kind: `${p.kind}@2`, parent: 'g.0', slot: null, pos: [0, 0, 0], rot: [1, 0, 0, 0] }));
  assert.deepEqual([laidOut(stream([], loose)).ok, laidOut(stream([], loose)).parts.length], [true, 26]);
  assert.equal(laidOut(stream([], loose.slice(1))).ok, false, 'a part short');
  assert.equal(laidOut(stream([], [{ ...loose[0], parent: 's.1', slot: 1 }, ...loose.slice(1)])).ok, false, 'a part already in the plan');
  assert.equal(laidOut(stream([], [...loose, { id: 's.2', kind: 'mars:deck_row_2@3', parent: 'g.0' }])).ok, false, 'two plans');
  assert.equal(laidOut(new Map()).ok, false);
});

test('E401.1\'s message finds the plan by its title through the client\'s own lines; E305\'s title would not', () => {
  const c = CASES['rack-building'], id = (n) => `${'cd'.repeat(16)}-${n}`;
  assert.equal(c.message, 'Please help build the rack building.');
  const choice = (title) => {
    const rows = new Map(), add = (r) => rows.set(r.id, r);
    add({ id: id(1), kind: 'eden:ground', name: 'ground', parent: null });
    const asm = { id: id(5), kind: 'mars:deck_row_2', name: title, parent: id(1), pos: [4e6, 0, 8.5e6] };
    Object.defineProperty(asm, 'waits', { value: new Map(PLACES.map((p, k) => [k + 1, (plan.slots[p.name].joins ?? []).map((j) => PLACES.findIndex((x) => x.name === j.to) + 1)])) });
    add(asm);
    parts().forEach((o, k) => add({ id: id(300 + k), kind: o.kind, name: o.title, parent: id(1), pos: o.at.map((v) => v * 1e6) }));
    const metres = (k) => { const r = rows.get(k); return r?.pos ? Math.hypot(r.pos[0], r.pos[2]) / 1e6 : undefined; };
    const wanted = wantedNear(rows, [{ row: asm, entry: plan, card: slotsCard(rows, asm, plan, () => null, (k) => kinds[k]) }], { metres, entryOf: (r) => kinds[r?.kind], kinds });
    return decide({ look: { to_join: toJoinLines([], wanted, { nameOf: (k) => k }) }, message: c.message });
  };
  assert.match(choice(TITLE).command, /^carry open \S+ --to \S+-5 frame_[123]$/);
  assert.equal(choice('deck row').command, 'wait');
});
