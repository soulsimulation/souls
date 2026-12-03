// #5442's raise check, its readers' known answers: what is kept of a Soul's answer (made-up answers with fake codes,
// links and tokens everywhere), the stream's events and samples, and world 1's rule. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { FRAME_SLOT, commandsIn, factsIn, frameFacts, heldAt, keep, namesInSource, notAtHands, raised, slotMm, unexplained } from './raise-check.mjs';

const id = (n) => `${'ab'.repeat(16)}-${n}`, known = (x) => [id(1), id(2), id(3)].includes(x);
const codes = namesInSource();
// none of these is real
const FAKE = ['QK7-29PX', 'fakecode-wxyz', '482913', 'https://example.invalid/pair?code=QK7-29PX', `token_${'f0'.repeat(20)}`, `${'cd'.repeat(16)}-77`, 'Bearer zzz.yyy.xxx', 'someone@example.invalid', '/somewhere/private/home'];

test('codes are the source\'s own names, and a made-up one is not', () => {
  for (const c of ['part.grip-out-of-reach', 'raise.not-at-slot', 'support.holders', 'walk.no-ground-there', 'in-a-crew', 'done.as-near-as-the-crowd-allows', 'souls:raised', 'souls:held']) assert.ok(codes.has(c), c);
  for (const f of FAKE) assert.ok(!codes.has(f), f);
});

test('nothing made up is kept, whatever field or key of an answer it is in, whole or among real words', () => {
  const real = 'next: part raise';
  for (const f of FAKE) {
    const all = [f, `${real} ${f}`, `\`carry leave ${f}\``, `\`carry leave ${id(1)} ${f}\``, `${f} \`walk ${f}\` next: ${f}`, `would stand 12 mm from its grip ${f}`];
    for (const text of all) {
      const deep = { [f]: f, a: [text, { [f]: text }] };
      const a = { ok: false, code: f, reason: f, phase: f, crew: f, body: f, away_m: f, next: text, try: { act: f, name: f, command: text, why: text }, detail: text, soul: f, approve_url: f, [f]: f,
        receipt: { [f]: f, token: f, try: { act: `walk:${f}` }, answers: [{ reason: f, detail: text, [f]: f }] }, to_join: [text, deep], work: [deep], places: deep, events: [deep], raw: text };
      for (const answer of [a, { ...a, ok: true }, text, [a], null]) {
        const kept = JSON.stringify(keep(answer, { codes, known }));
        assert.ok(!kept.includes(f), `${f} was kept: ${kept}`);
      }
    }
  }
  assert.equal(keep({ ok: false, code: FAKE[0] }, { codes, known }).code, 'other');
});

test('an id is kept only when the public stream has it', () => {
  const a = { ok: true, crew: id(1), body: id(9), next: `\`carry leave ${id(1)}\` or \`carry leave ${id(9)}\`` };
  const k = keep(a, { codes, known });
  assert.deepEqual([k.ok, k.crew, k.body, k.commands, k.named], [true, id(1), undefined, [`carry leave ${id(1)}`], [id(1)]]);
});

test('a refusal\'s exact command, words and numbers are kept', () => {
  const held = keep({ ok: false, phase: 'refused', code: 'support.holders', detail: `rack_upright_12ft frame 1 (${id(2)}) would stand held by 1 of the 2 it needs; each brace needs 2 levels, it is joined at 0 on left and 0 on right; next: take it down together first (part:unseat), or leave once another Soul holds it` }, { codes, known });
  assert.deepEqual([held.ok, held.code, held.commands, held.phrases.length, held.numbers, held.named, held.unreadNext], [false, 'support.holders', [], 1, { held_by_of: [1, 2], joined_left_right: [0, 0] }, [id(2)], undefined]);
  const reach = keep({ ok: false, code: 'part.grip-out-of-reach', detail: `Ada (${id(3)}) would stand 2184 mm from its grip, -20 mm below it; at most 700 mm and 2060 mm` }, { codes, known });
  assert.deepEqual([reach.numbers.grip_mm_below_most, reach.named], [[2184, -20, 700, 2060], [id(3)]]);
  assert.deepEqual(commandsIn(`next: part raise carry_activity 8 (${id(1)}) frame 1 (${id(2)}) deck row (${id(3)}) frame_1, or part lower`, known), [`part raise ${id(1)} ${id(2)} ${id(3)} frame_1`]);
  assert.deepEqual(commandsIn(`next: carry to ${id(1)} -3.5,21.7 or 3,4`, known), [`carry to ${id(1)} -3.5,21.7`]);
  assert.deepEqual(keep({ ok: false, code: 'in-a-crew', try: { act: `walk:${id(1)}` } }, { codes, known }).commands, [`act walk:${id(1)}`]);
  assert.equal(keep({ ok: false, code: 'in-a-crew', detail: 'x; next: something else entirely' }, { codes, known }).unreadNext, true);
  // deliberate mistakes: too few words, a word of its own in a quoted command, a command that isn't listed
  for (const t of [`part raise ${id(1)}`, '`carry leave <crew id>`', `\`part put ${id(1)} ${id(2)} nowhere\``, `carry offer ${id(1)}`]) assert.deepEqual(commandsIn(t, known), [], t);
});

const u8 = (n) => [new Uint8Array(16).fill(0xab), n], k = (n) => `${'ab'.repeat(16)}.${n}`, text = (t) => new TextEncoder().encode(t);
const m = (o) => new Map(Object.entries(o).map(([a, b]) => [Number(a), b]));
const event = (at, node, name, fields) => m({ 2: at, 6: node, 8: [m({ 1: name, 2: m(fields) })] });
const sample = (at, node, pos) => m({ 2: at, 7: [m({ 1: 7, 2: m({ 1: node, 2: at, 5: m({ 1: [u8(0)], 2: pos, 3: [1, 0, 0, 0] }) }) })] });

test('the stream\'s events: who was moved is field 3, a step-aside that disagrees stops the reader, other words are left', () => {
  const aside = { 1: u8(1), 2: u8(9), 3: u8(5), 4: [1, 0, 2], 5: [3n, 0n, 4n] };
  const { events } = factsIn([event(10, u8(5), 'souls:step-aside', aside), event(11, u8(7), 'souls:move-ended', { 1: u8(5), 2: text('done.as-near-as-the-crowd-allows'), 3: [1, 0, 2], 7: 814, 11: u8(6) }),
    event(12, u8(7), 'souls:move-ended', { 1: u8(5), 2: text('QK7-29PX'), 8: text('done') }), event(13, u8(7), 'souls:said', { 1: text('done') })], codes);
  assert.equal(events.length, 3);
  assert.deepEqual(events[0].fields, { 1: k(1), 2: k(9), 3: k(5), 4: [1, 0, 2], 5: [3, 0, 4] });
  assert.deepEqual(events[1].fields, { 1: k(5), 2: 'done.as-near-as-the-crowd-allows', 3: [1, 0, 2], 7: 814, 11: k(6) });
  assert.equal(events[2].fields[2], undefined);
  assert.throws(() => factsIn([event(10, u8(1), 'souls:step-aside', aside)], codes), /field 3/);
});

test('what a moved Soul was holding is the latest grips before its move, never after', () => {
  const grips = (at, phase) => event(at, u8(8), 'souls:carry-grips', { 1: u8(8), 2: u8(2), 3: phase, 4: at, 6: [m({ 1: u8(5) })] });
  const { events } = factsIn([grips(5, 'souls:held'), event(6, u8(5), 'souls:step-aside', { 1: u8(1), 3: u8(5) }), grips(7, 'souls:released'), event(8, u8(5), 'souls:step-aside', { 1: u8(1), 3: u8(5) })], codes);
  assert.deepEqual(heldAt(events, 1, k(5)), [{ crew: k(8), part: k(2), phase: 'souls:held' }]);
  assert.deepEqual(heldAt(events, 3, k(5)), []);
  assert.deepEqual(heldAt(events, 1, k(6)), []);
});

test('a move outside its own walk and outside its crew\'s raise is "reason not known"', () => {
  const s = 1_000_000;
  const got = factsIn([event(1 * s, u8(7), 'souls:move-started', { 1: u8(5) }), sample(1 * s, u8(5), [0, 0, 0]), sample(2 * s, u8(5), [500_000, 0, 0]), event(2 * s, u8(7), 'souls:move-ended', { 1: u8(5) }),
    sample(5 * s, u8(5), [500_400, 0, 0]), sample(6 * s, u8(5), [800_000, 0, 0]),
    event(10 * s, u8(8), 'souls:carry-track', { 1: u8(8), 2: u8(2), 3: 'souls:raise' }), sample(10 * s, u8(5), [800_000, 0, 0]), sample(11 * s, u8(5), [1_200_000, 0, 0]), event(11 * s, u8(8), 'souls:carry-track', { 1: u8(8), 2: u8(2), 3: 'souls:raised' }),
    sample(14 * s, u8(5), [1_200_000, 0, 90_000])], codes);
  assert.equal(got.samples.length, 7);
  assert.deepEqual(unexplained(k(5), got.samples, got.events, () => [k(8)]), [{ at: 6 * s, mm: 299.6 }, { at: 14 * s, mm: 90 }]);
  assert.equal(unexplained(k(5), got.samples, got.events, () => []).length, 3, 'a raise it has no part in explains nothing');
});

const ONE = 2 ** 30, H = 759_250_125;
/** A made-up stream of the plan at (4, 8.5) m and frame_1: standing held in its place, or as `o` says. */
function world({ frame = {}, crew = {}, bodies = [[5.0295, 5.604], [2.9705, 5.604]] } = {}) {
  const hold = (body, x) => ({ body, handsUm: [[x, 1_050_000, 0], [x, 1_350_000, 0]] });
  return new Map([{ id: 'g.0', kind: 'eden:ground', parent: 'z.0' },
    { id: 's.1', kind: 'mars:deck_row_2@3', parent: 'g.0', slot: null, pos: [4e6, 0, 8.5e6], rot: [ONE, 0, 0, 0] },
    { id: 'f.1', kind: 'mars:rack_upright_12ft@1', parent: 's.1', slot: FRAME_SLOT, pos: [0, 0, 0], rot: [ONE, 0, 0, 0], ...frame },
    { id: 'c.1', kind: 'mars:carry_activity@1', parent: 'f.1', slot: null, pos: [0, 0, 0], rot: [ONE, 0, 0, 0], crewMembers: [{ body: 'b.1' }, { body: 'b.2' }], carryField: 'valid',
      carryGrips: { load: 'f.1', phase: 'souls:held', holds: [hold('b.1', 609_500), hold('b.2', -609_500)] }, ...crew },
    ...bodies.map(([x, z], i) => ({ id: `b.${i + 1}`, kind: 'souls:body@1', parent: 'g.0', slot: null, pos: [x * 1e6, 0, z * 1e6], rot: [ONE, 0, 0, 0] })),
  ].map((n) => [n.id, n]));
}
const facts = (o) => frameFacts(world(o), () => [{ type: 'souls:member', end: 'x' }]);

test('world 1\'s rule: standing in its place, at its place, two counted; the distances are judged apart from the count', () => {
  const f = facts();
  assert.deepEqual([raised(f), f.at, f.up, f.offPlaceMm, f.joins, f.holders[0].members.map((x) => x.mm), notAtHands(f)], [true, [4e6, 0, 5.604e6], 1, 0, 0, [420, 420], []]);
  assert.equal(frameFacts(world(), () => [{ type: 'mars:joint', end: 'x' }, { type: 'souls:member', end: 'y' }]).joins, 1);
  assert.deepEqual(slotMm('mars:deck_row_2', FRAME_SLOT), [0, 0, -2896]);
  // lying as E305 lays it: its foot 60 mm from its place, its top toward −z
  const lying = facts({ frame: { parent: 'g.0', slot: null, pos: [4e6, 38_000, 5.544e6], rot: [H / Math.SQRT2, H / Math.SQRT2, H / Math.SQRT2, -H / Math.SQRT2].map(Math.round) }, crew: { parent: 'g.0' } });
  assert.deepEqual([lying.offPlaceMm, lying.onGround, raised(lying)], [60, true, false]);
  // deliberate mistakes, each caught
  assert.equal(raised(facts({ frame: { slot: 1 } })), false, 'another place');
  assert.equal(raised(facts({ frame: { parent: 'g.0', slot: null, pos: [4e6, 0, 5.604e6] } })), false, 'at its place, not in it');
  assert.equal(raised(facts({ frame: { pos: [0, 0, 3000] } })), false, '3 mm off');
  assert.equal(raised(facts({ frame: { rot: [H, H, 0, 0] } })), false, 'in it, lying');
  assert.equal(raised(facts({ crew: { crewMembers: [{ body: 'b.1' }] } })), false, 'one holder');
  assert.equal(raised(facts({ crew: { crewMembers: [{ body: 'b.1' }], fields: { 5: 1 } } })), false, 'one holder and a kept share');
  const off = facts({ bodies: [[5.0295 + 1, 5.604], [2.9705, 5.604]] });
  assert.deepEqual([raised(off), notAtHands(off).map((x) => x.mm)], [true, [1420]], 'counted, but not at its hands');
  assert.equal(notAtHands(facts({ crew: { carryGrips: undefined, carryField: 'absent' } })).length, 2, 'not read is never holding');
});
