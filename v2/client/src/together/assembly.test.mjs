// E303 (#5433): a big assembly near in a few plain lines, on a made copy of the two-bay plan (`mars:deck_row_2`, 26
// places) at three stages of its build: what `look`'s `to_join` says, the holder's line, and `look <assembly id>`.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { assemblyLook, holderLines, leaveStatus, wantedNear } from './assembly.mjs';
import { TO_JOIN_MOST, toJoinLines } from './join.mjs';
import { slotsCard } from './members.mjs';

const ROOT = join(import.meta.dirname, '../../../../content/kinds/construction');
const kinds = Object.fromEntries(['deck_row_2', 'rack_upright_12ft', 'deck_beam', 'two_by_four', 'plywood_sheet', 'stair_flight']
  .map((f) => JSON.parse(readFileSync(join(ROOT, `${f}.json`), 'utf8'))).map((e) => [e.kind, e]));
const plan = kinds['mars:deck_row_2'], names = Object.keys(plan.slots);
const id = (n) => `${'cd'.repeat(16)}-${n}`;
const [ground, me, bo, cy, row] = [1, 2, 3, 4, 5].map(id);
const mine = [me, id(102)];
const KIND = { frame: 'mars:rack_upright_12ft', beam: 'mars:deck_beam', joist: 'mars:two_by_four', sheet: 'mars:plywood_sheet', stair: 'mars:stair_flight' };
const kindOfPlace = (p) => plan.slots[p].kinds[0];

/**
 * A made copy of the plan placed 8 m from this Soul: `filled` its filled places (each a part in it), `braced` the
 * places the world states braced (undefined: not stated), `loose` [[kind word, x, z], ...] loose parts on the ground,
 * `crews` [{goal place, members}] crews on the ground bringing a part, `held` [place, members]: a crew holding the part
 * in that place. Its waits are what the world's rule gives for this plan: a standing place waits on nothing (its crew
 * holds it), any other on the empty places its joins name.
 */
function made({ filled = [], braced, loose = [], crews = [], held = null }) {
  const rows = new Map(), slots = new Map();
  const add = (r) => rows.set(r.id, r);
  add({ id: ground, kind: 'eden:ground', name: 'ground', parent: null });
  add({ id: me, kind: 'souls:body', name: 'Me', soul: id(102), parent: ground, pos: [0, 0, 0] });
  add({ id: bo, kind: 'souls:body', name: 'Bo', soul: id(103), parent: ground, pos: [1e6, 0, 0] });
  add({ id: cy, kind: 'souls:body', name: 'Cy', soul: id(104), parent: ground, pos: [-1e6, 0, 0] });
  const asm = { id: row, kind: 'mars:deck_row_2', name: 'deck row', parent: ground, pos: [0, 0, 8e6] };
  const empty = names.filter((p) => !filled.includes(p));
  const waits = new Map(empty.map((p) => [names.indexOf(p) + 1, kindOfPlace(p) === KIND.frame ? []
    : (plan.slots[p].joins ?? []).map((j) => j.to).filter((t) => empty.includes(t)).map((t) => names.indexOf(t) + 1)]));
  Object.defineProperty(asm, 'waits', { value: waits });
  if (braced) Object.defineProperty(asm, 'braced', { value: new Set(braced.map((p) => names.indexOf(p) + 1)) });
  add(asm);
  filled.forEach((p, k) => { add({ id: id(100 + k + 100), kind: kindOfPlace(p), name: `${p} part`, parent: row, pos: [0, 0, 0] }); slots.set(id(200 + k), names.indexOf(p) + 1); });
  loose.forEach(([w, x, z], k) => add({ id: id(300 + k), kind: KIND[w], name: `${w} ${k + 1}`, parent: ground, pos: [x * 1e6, 0, z * 1e6] }));
  crews.forEach(({ goal, members }, k) => {
    const c = { id: id(400 + k), kind: 'mars:carry_activity', name: `carry ${k + 1}`, parent: ground, pos: [0, 0, 3e6], members };
    add(Object.defineProperty(c, 'goal', { value: { bay: row, slot: names.indexOf(goal) + 1 } }));
  });
  if (held) {
    const part = [...rows.values()].find((r) => r.parent === row && slots.get(r.id) === names.indexOf(held[0]) + 1);
    add({ id: id(500), kind: 'mars:carry_activity', name: 'carry held', parent: part.id, members: held[1] });
  }
  const metres = (k) => { const r = rows.get(k); return r?.pos && r.parent === ground ? Math.hypot(r.pos[0], r.pos[2]) / 1e6 : undefined; };
  const slotOf = (k) => slots.get(k) ?? null;
  const card = slotsCard(rows, asm, plan, slotOf, (k) => kinds[k]);
  const wanted = wantedNear(rows, [{ row: asm, entry: plan, card }], { metres, entryOf: (r) => kinds[r?.kind], kinds });
  return { rows, slotOf, metres, lines: toJoinLines([], wanted, { nameOf: (k) => rows.get(k)?.name ?? k }), wanted };
}
const front = { role: 'mars:front', body: me, soul: id(102) }, back = { role: 'mars:back', body: bo, soul: id(103) };
const ofKind = (rows, w) => [...rows.values()].filter((r) => r.kind === KIND[w] && r.parent === ground).map((r) => r.id);

// Facts only: no advice word, and every line ends in its exact command (no placeholder, no choice).
function plain(lines) {
  for (const l of lines) {
    assert.doesNotMatch(l, /\b(should|next)\b/i, l);
    assert.match(l, /: `(look|carry open|carry leave) [^`<>|]+`$/, l);
  }
}

test('E303.1, E303.2, E303.3: early in the build, a count line and the places nearest a loose part; the holder of an unbraced frame', () => {
  const loose = [['frame', 5, 0], ['beam', 3, 0], ['beam', 4, 0], ['beam', 9, 0], ['beam', 2, 2], ['joist', 1, 1], ['sheet', 6, 0], ['stair', 7, 0]];
  const { rows, lines, slotOf, metres } = made({ filled: ['frame_1', 'frame_2'], braced: [], loose,
    crews: [{ goal: 'beam_1_low_l', members: [{ role: 'mars:front', body: cy, soul: id(104) }] }], held: ['frame_2', [front, back]] });
  const [frame] = ofKind(rows, 'frame'), [b3, b4, , b2] = ofKind(rows, 'beam');
  // frame_3 stands held by its crew and beam_1's three others join two filled frames: 4 can be filled now; Cy's crew
  // brings beam_1_low_l. Each place gets its own loose part, nearest first; joists, sheets and the stair wait on beams.
  assert.deepEqual(lines, [
    `deck row (${row}, 8 m): 2 of 26 places filled, 1 being brought, 4 more can be filled now: \`look ${row}\``,
    `beam_1_low_r of deck row: a deck beam, 2 hands, a loose one 2.8 m away (${b2}): \`carry open ${b2} --to ${row} beam_1_low_r\``,
    `beam_1_high_l of deck row: a deck beam, 2 hands, a loose one 3 m away (${b3}): \`carry open ${b3} --to ${row} beam_1_high_l\``,
    `beam_1_high_r of deck row: a deck beam, 2 hands, a loose one 4 m away (${b4}): \`carry open ${b4} --to ${row} beam_1_high_r\``,
  ]);
  assert.ok(lines.length <= TO_JOIN_MOST, 'within the line budget');
  plain(lines);
  // Past the budget, frame_3 is listed after the beams nearer than its loose frame; the beam 9 m away goes last.
  assert.deepEqual(made({ filled: ['frame_1', 'frame_2'], braced: [], loose }).wanted[0].places.map((p) => [p.slot, p.part.id]),
    [['beam_1_low_l', b2], ['beam_1_low_r', b3], ['beam_1_high_l', b4], ['frame_3', frame], ['beam_1_high_r', ofKind(rows, 'beam')[2]]]);
  // E303.3: this Soul holds frame_2 with Bo; the world states it is not braced.
  const held = holderLines(rows, rows.get(id(500)), { slotOf, kinds, mine, metres });
  assert.deepEqual(held, [
    `deck row (${row}, 8 m): 2 of 26 places filled, 1 being brought, 4 more can be filled now: \`look ${row}\``,
    `you hold frame_2 of deck row (${row}) with Bo: not braced: it stands only while held: \`look ${row}\``,
  ]);
  plain(held);
  // Where the world does not state F_BRACED, nothing is said of it.
  const unstated = made({ filled: ['frame_1', 'frame_2'], held: ['frame_2', [front, back]] });
  assert.equal(holderLines(unstated.rows, unstated.rows.get(id(500)), { slotOf: unstated.slotOf, kinds, mine }), null);
});

test('E303.1, E303.3: in the middle, a braced frame\'s holder is told so; no loose part is named twice; look <id> prints every place', () => {
  const frames = ['frame_1', 'frame_2', 'frame_3'], beams = names.filter((p) => p.startsWith('beam_'));
  const filled = [...frames, ...beams, 'joist_1_1', 'joist_1_2', 'joist_1_3', 'joist_1_4', 'joist_1_5'];
  const loose = [['joist', 2, 0], ['joist', 3, 0], ['sheet', 6, 0], ['stair', 1, 0]];
  const { rows, lines, slotOf, metres } = made({ filled, braced: frames, loose,
    crews: [{ goal: 'stair', members: [{ role: 'mars:front', body: cy, soul: id(104) }] }], held: ['frame_3', [front, back]] });
  const [j1, j2] = ofKind(rows, 'joist'), [sheet] = ofKind(rows, 'sheet');
  // Bay 2's five joists and bay 1's two sheets can be filled now; the stair's place is being brought, so the loose flight is
  // offered for none. Two joists go to two places.
  assert.deepEqual(lines, [
    `deck row (${row}, 8 m): 16 of 26 places filled, 1 being brought, 7 more can be filled now: \`look ${row}\``,
    `joist_2_1 of deck row: a two by four, 2 hands, a loose one 2 m away (${j1}): \`carry open ${j1} --to ${row} joist_2_1\``,
    `joist_2_2 of deck row: a two by four, 2 hands, a loose one 3 m away (${j2}): \`carry open ${j2} --to ${row} joist_2_2\``,
    `sheet_1_1 of deck row: a plywood sheet, 2 hands, a loose one 6 m away (${sheet}): \`carry open ${sheet} --to ${row} sheet_1_1\``,
  ]);
  plain(lines);
  const held = holderLines(rows, rows.get(id(500)), { slotOf, kinds, mine, metres });
  assert.equal(held[1], `you hold frame_3 of deck row (${row}) with Bo: braced: it stands without its holders: \`carry leave ${id(500)}\``);
  plain(held);
  // `look <assembly id>`: every place, in the plan's order.
  const all = assemblyLook(rows, rows.get(row), plan, { slotOf, kinds });
  assert.equal(all.places.length, 26);
  assert.equal(all.filled, '16 of 26 places filled');
  assert.equal(all.status, undefined);
  assert.deepEqual(all.places.map(line => line.split(':')[0]), names, 'the authored order');
  assert.equal(all.places.find(line => line.startsWith('frame_1:')), `frame_1: frame_1 part (${id(200)}), braced: it stands without its holders`);
  assert.equal(all.places.find(line => line.startsWith('beam_1_low_l:')), `beam_1_low_l: beam_1_low_l part (${id(203)})`, 'a beam rests: nothing said of braces');
  assert.equal(all.places[16], 'joist_2_1: a two by four, 2 hands, can be filled now');
  assert.equal(all.places[24], 'sheet_2_2: a plywood sheet, 2 hands, waits on joist_2_3, joist_2_4, joist_2_5');
  assert.equal(all.places[25], `stair: a stair flight, 2 hands, can be filled now; being brought by Cy's crew (${id(400)})`);
});

test('E303.3: late, full occupancy names every part without claiming completion', () => {
  const frames = ['frame_1', 'frame_2', 'frame_3'];
  const { rows, lines, slotOf } = made({ filled: names, braced: frames, loose: [['beam', 2, 0]] });
  assert.deepEqual(lines, [`deck row (${row}, 8 m): 26 of 26 places filled: \`look ${row}\``]);
  plain(lines);
  const all = assemblyLook(rows, rows.get(row), plan, { slotOf, kinds });
  assert.equal(all.status, undefined, 'occupancy alone does not prove completion');
  assert.equal(all.filled, '26 of 26 places filled');
  assert.equal(all.places.length, 26);
  assert.ok(all.places.every((l, k) => l.startsWith(`${names[k]}: ${names[k]} part (`)), 'each place by what fills it');
  // A frame the world does not list braced is said to stand only while held.
  const one = made({ filled: names, braced: ['frame_1', 'frame_2'] });
  assert.equal(assemblyLook(one.rows, one.rows.get(row), plan, { slotOf: one.slotOf, kinds }).places.find(line => line.startsWith('frame_3:')), `frame_3: frame_3 part (${id(200 + names.indexOf('frame_3'))}), not braced: it stands only while held`);
});

test('E303.1: two assemblies near: each count line fits the budget; a part in another assembly or in hands is not loose', () => {
  const early = made({ filled: ['frame_1', 'frame_2'], braced: [], loose: [['beam', 3, 0], ['beam', 4, 0], ['beam', 5, 0]] });
  const built = { ...made({ filled: names, braced: [] }).wanted[0], bay: { id: id(700), name: 'deck row 2' } };
  const lines = toJoinLines([], [...early.wanted, built], { nameOf: (k) => k });
  assert.equal(lines.length, TO_JOIN_MOST);
  assert.match(lines[0], /2 of 26 places filled/);
  assert.match(lines.at(-1), /^deck row 2 .*26 of 26 places filled/);
  const [b3, b4] = ofKind(early.rows, 'beam');
  early.rows.get(b3).parent = me;
  early.rows.set(id(600), Object.defineProperty({ id: id(600), kind: 'mars:rack_bay', name: 'other bay', parent: ground }, 'waits', { value: new Map() }));
  early.rows.get(b4).parent = id(600);
  const card = slotsCard(early.rows, early.rows.get(row), plan, early.slotOf, (k) => kinds[k]);
  const named = wantedNear(early.rows, [{ row: early.rows.get(row), entry: plan, card }], { metres: early.metres, entryOf: (r) => kinds[r?.kind], kinds })[0].places.map((p) => p.part.id);
  assert.ok(named.length === 1 && !named.includes(b3) && !named.includes(b4), 'held or seated elsewhere: not loose');
});


test('#5896: pending safe Leave remains engaged until its actual completion receipt', () => {
  for (const receipt of [undefined, { answers: [] }, { answers: [{ answer: 'accepted' }] }]) {
    const status = leaveStatus(receipt);
    assert.equal(status.pendingLeave, true);
    assert.match(status.next, /remain engaged/);
    assert.doesNotMatch(status.next, /you are free|leave completed/);
  }
  assert.deepEqual(leaveStatus({ answers: [{ answer: 'accepted' }, { answer: 'receipt' }] }),
    { pendingLeave: false, next: 'leave completed: `look`' });
  assert.deepEqual(leaveStatus({ answers: [{ answer: 'refused' }] }), { pendingLeave: false });
});
