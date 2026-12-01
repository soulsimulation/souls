// The world-log reader (#5442) on made-up logs, written as the engine writes them, with fake codes, links and tokens
// in every place a log holds text or bytes. Its known answers and deliberate mistakes. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { encode } from '../../../../apps/web/src/v2-engine/source/profile.ts';
import { namesInSource } from '../../rack-bay/raise-check.mjs';
import { EVENTS, WORDS, crc32c, inTheWay, keptWords, readWorldLog, records, short } from './world-log.mjs';

const codes = namesInSource(), utf8 = (t) => new TextEncoder().encode(t);
const u32 = (n) => { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, n, true); return b; };
const join8 = (...parts) => Uint8Array.from(parts.flatMap((p) => [...p]));
/** A log of these records (values), as sim's `log/record.rs` writes one. */
function log(values) {
  const head = join8(utf8('souls-lg'), u32(1), u32(0), u32(1), u32(0), u32(0)), salt = crc32c(head);
  let out = join8(head, u32(salt)), prev = salt;
  for (const v of values) {
    const bytes = v instanceof Uint8Array ? v : encode(v), crc = crc32c(u32(salt), u32(bytes.length), u32(prev), bytes);
    out = join8(out, u32(bytes.length), u32(prev), u32(crc), bytes);
    prev = crc;
  }
  return out;
}
const m = (o) => new Map(Object.entries(o).map(([a, b]) => [Number(a), b]));
const id = (scope, n) => [new Uint8Array(16).fill(scope), n];
const inputs = (tick, list) => m({ 0: 'souls:input', 1: tick, 2: list });
const intent = (n, verb, more = {}) => m({ 1: 4, 2: id(0x77, n), 3: id(0x8f, 0), 4: verb, ...more });
const presence = (here, away, all = 0) => m({ 1: 6, 2: here, 3: away, 4: all });
const soulActor = (n) => m({ 1: 1, 2: id(0xe1, n) });
const refusal = (actor, code, detail, more = {}) => m({ 1: actor, 2: 5, 3: 2, 4: code, 5: 9, ...(detail ? { 8: utf8(detail) } : {}), ...more });
const row = (answer, more = {}) => m({ 1: utf8('a key'), 2: 5, 4: encode(m({ 1: 9, 2: answer })), ...more });
const part = (tick, rows, more = {}) => m({ 1: utf8('h'), 2: [], ...(rows ? { 3: rows } : {}), 5: tick, ...more });
// none of these is real
const FAKE = ['QK7-29PX', 'fakecode-wxyz', '482913', 'https://example.invalid/pair?code=QK7-29PX', `token_${'f0'.repeat(20)}`, 'Bearer zzz.yyy.xxx', 'someone@example.invalid', '/somewhere/private/home', 'Ada Lovelace', 'Please help build'];
const HELD = 'rack_upright_12ft cd:750 would stand held by 1 of the 2 it needs; each brace needs 2 levels, it is joined at 0 on left and 0 on right; next: take it down together first (part:unseat), or leave once another Soul holds it';

test('CRC-32C is the engine\'s: its published check value, and in pieces as in one', () => {
  assert.equal(crc32c(utf8('123456789')), 0xe3069283);
  assert.equal(crc32c(utf8('1234'), utf8('56789')), 0xe3069283);
});

test('known answers: each refusal\'s tick, Soul, act, code and the engine\'s own words; a receipt is no refusal', () => {
  const got = readWorldLog(log([
    inputs(100, [presence([id(0xe1, 1), id(0xe1, 2)], []), m({ 1: 1, 2: 5 })]), part(100, null),
    inputs(120, [intent(1, 'activity:leave'), intent(2, 'eden:walk')]),
    part(120, [row(refusal(soulActor(2), 'support.holders', HELD), { 3: id(0x77, 1) })]),
    part(140, [row(refusal(soulActor(1), 'in-a-crew', 'bf:4; try: activity:leave bf:4 (its load is set down where it is)'))]),
    part(150, [row(m({ 1: soulActor(1), 2: 6, 3: 1, 4: id(0x77, 2), 5: [4] }), { 3: id(0x77, 2) }), row(refusal(soulActor(1), 'souls:crew-held-up', '8f:2 is 528 mm off its place (at 1,2 m; place 3,4); 8f:2 would walk into cd:9, seated in cd:3; still held; next: carry to bf:4 5,6, then on'), { 3: id(0x77, 2) })]),
    part(150, [row(refusal(m({ 1: 2, 2: id(0xcc, 1) }), 'edit.would-bury', 'x')), row(refusal(m({ 1: 3 }), 'edit.stale', null))]),
  ]), { codes });
  assert.deepEqual([got.read, got.seconds, got.leftBytes, got.notSouls], [true, 2.5, 0, 2]);
  assert.deepEqual(got.refusals, [
    { tick: 120, s: 1, soul: 'e1e1e1e1:2', act: 'activity:leave', code: 'support.holders', words: ['would stand held by 1 of the 2 it needs', 'it is joined at 0 on left and 0 on right', 'take it down together first (part:unseat), or leave once another Soul holds it'] },
    { tick: 140, s: 2, soul: 'e1e1e1e1:1', act: 'not in the log', code: 'in-a-crew', words: [] },
    { tick: 150, s: 2.5, soul: 'e1e1e1e1:1', act: 'eden:walk', code: 'souls:crew-held-up', words: ['is 528 mm off its place', 'would walk into', '; still held; next: carry to'], way: { who: '8f:2', part: 'cd:9', seated_in: 'cd:3', crew: null, aside: null } },
  ]);
  assert.deepEqual(got.byCode, { 'support.holders': 1, 'in-a-crew': 1, 'souls:crew-held-up': 1 });
  assert.match(got.note, /the client's next and try are not in the world's log/);
  assert.equal(short(`${'e1'.repeat(16)}-12`), 'e1e1e1e1:12');
  assert.notEqual(short(`e1${'00'.repeat(15)}-0`), short(`e1${'11'.repeat(15)}-0`), 'two Souls whose ids begin alike are still told apart');
});

test('nothing made up is kept, whatever field of an input, a row, an answer or a part it is in', () => {
  for (const f of FAKE) {
    const b = utf8(f), everywhere = { 20: f, 21: b, 22: [f, b], 23: m({ 1: f, 2: b }) };
    for (const detail of [f, `${f} would stand held by 1 of the 2 it needs`, `would walk into ${f}, seated in ${f}`, `next: stand at (1, 2) mm ${f}`, `x; next: ${f}`]) {
      const values = [
        inputs(1, [intent(1, f, { 5: m({ 21: id(1, 1) }), ...everywhere }), m({ 1: 2, 2: id(1, 1), 3: f }), m({ 1: 3, 2: id(1, 1), 3: id(1, 1), 4: 5, 5: m({ 1: f, 2: b }) }), presence([id(0xe1, 1)], [f, b])]),
        part(2, [row(refusal(soulActor(1), f, detail, { 6: [f, b], 7: f, ...everywhere }), { 1: b, 3: id(0x77, 1), 5: m({ 1: f, 2: b, ...everywhere }), ...everywhere }),
          row(refusal(m({ 1: 1, 2: [b, 3], ...everywhere }), 'in-a-crew', detail)), row(refusal(m({ 1: 1, 2: f }), f, detail))], { 1: b, 2: [m({ 1: f, 8: [m({ 1: f, 2: everywhere[23] })] })], ...everywhere }),
      ];
      const got = readWorldLog(log(values), { codes });
      assert.equal(got.read, true);
      assert.equal(got.refusals.length, 1, 'one has a Soul of its own');
      const kept = JSON.stringify(got);
      assert.ok(!kept.includes(f) && !kept.includes(Buffer.from(b).toString('hex')), `${f} was kept: ${kept}`);
      assert.deepEqual([got.refusals[0].act, got.refusals[0].code], ['other', 'other']);
    }
    // a whole log that says it, or a broken one, gives a fixed reason only
    for (const bytes of [b, log([b]), log([f]), log([part(1, [row(f)])]), log([part(1, [m({ 4: b })])]), log([part(1, [m({ 4: f })])]), log([inputs(1, f)])]) {
      const got = readWorldLog(bytes, { codes });
      assert.deepEqual([got.read, JSON.stringify(got).includes(f)], [false, false], f);
    }
  }
});

test('#5658: a held-up crew\'s refusal: ids are taken only in the engine\'s short form and in their places in its sentence; a name there keeps nothing', () => {
  const said = (who, part, holder, crew, at = '1.500,-2.250') => utf8(`${who} would walk into ${part}, seated in ${holder}; still held; next: carry to ${crew} ${at} or 3.000,4.000, then on`);
  assert.deepEqual(inTheWay(said('8f:2', 'cd:9', 'cd:3', 'bf:4')), { who: '8f:2', part: 'cd:9', seated_in: 'cd:3', crew: 'bf:4', aside: '1.500,-2.250' });
  // the words cut before the crew: the first three are still read, the rest are not
  assert.deepEqual(inTheWay(utf8('8f:2 would walk into cd:9, seated in cd:3; still held; next: carry to bf')), { who: '8f:2', part: 'cd:9', seated_in: 'cd:3', crew: null, aside: null });
  for (const f of FAKE) {
    for (const d of [said(f, 'cd:9', 'cd:3', 'bf:4'), said('8f:2', f, 'cd:3', 'bf:4'), said('8f:2', 'cd:9', f, 'bf:4'), said(f, f, f, f, f)]) assert.equal(inTheWay(d), null, f);
    for (const d of [said('8f:2', 'cd:9', 'cd:3', f), said('8f:2', 'cd:9', 'cd:3', 'bf:4', f)]) {
      const got = inTheWay(d);
      assert.deepEqual([got.crew, got.aside], [null, null], f);
      assert.ok(!JSON.stringify(got).includes(f));
    }
    const got = readWorldLog(log([inputs(1, [intent(1, 'eden:walk')]), part(2, [row(refusal(soulActor(1), 'souls:crew-held-up', `${f} would walk into ${f}, seated in ${f}; still held; next: carry to ${f} ${f}, then on`), { 3: id(0x77, 1) })])]), { codes });
    assert.equal(got.refusals[0].way, null);
    assert.ok(!JSON.stringify(got).includes(f), f);
  }
  assert.equal(inTheWay('text, not bytes'), null);
});

test('#5658: the world\'s records listed one by one: only the fixed names, each with its time, its node, who acted, its order\'s verb and its fields as ids, numbers or names in the source', () => {
  const effect = (node, name, fields, { actor = m({ 1: 3 }), cause = m({ 1: 3 }), changes = [], more = {} } = {}) => m({ 1: 7, 2: 123, 3: cause, 4: actor, 5: m({ 1: 1 }), 6: node, 7: changes, 8: [m({ 1: name, 2: fields, ...more })], ...more });
  const crew = id(0xbf, 81), load = id(0xcd, 18), body = id(0x8f, 4), soul = soulActor(3);
  for (const f of FAKE) {
    const b = utf8(f), junk = { 20: f, 21: b, 22: [f, b], 23: m({ 1: f, 2: b }) };
    const got = readWorldLog(log([
      inputs(100, [intent(1, 'activity:join'), intent(2, f)]),
      part(100, null, { 2: [
        effect(crew, 'souls:activity-joined', m({ 9: f, 10: b }), { actor: soul, cause: m({ 1: 1, 2: id(0x77, 1) }), changes: [m({ 1: 4, 2: id(0x55, 1), 3: f, 4: [body, crew] }), m({ 1: 5, 2: crew, 3: 7, 4: [f, b] })], more: junk }),
        effect(crew, f, m({ 1: crew, 2: load })),
      ] }),
      part(160, null, { 2: [
        effect(crew, 'souls:carry-track', m({ 1: crew, 2: load, 3: 'souls:set-down', 4: 5, 5: 6, 6: f }), { actor: soul, cause: m({ 1: 1, 2: id(0x77, 2) }) }),
        m({ 1: f, 2: [effect(m({ 1: f }), 'souls:landed-on', m({ 1: crew }))], 3: [m({ 1: b, 9: [effect(crew, 'souls:landed-on', m({ 1: crew, 2: load, 3: body, 4: 276_000, 5: utf8('raise'), 6: b, 7: [f], ...junk }), { more: junk })] })] }),
      ] }),
    ]), { codes });
    assert.equal(got.read, true);
    assert.ok(!JSON.stringify(got).includes(f) && !JSON.stringify(got).includes(Buffer.from(b).toString('hex')), `${f} was kept`);
    assert.deepEqual(got.events, [
      { tick: 100, s: 0, name: 'souls:activity-joined', node: 'bfbfbfbf:81', by: 'e1e1e1e1:3', order: 'activity:join', f: { 9: 'other', 10: 'other' }, body: '8f8f8f8f:4' },
      { tick: 160, s: 3, name: 'souls:carry-track', node: 'bfbfbfbf:81', by: 'e1e1e1e1:3', order: 'other', f: { 1: 'bfbfbfbf:81', 2: 'cdcdcdcd:18', 3: 'souls:set-down', 4: 5, 5: 6, 6: 'other' } },
      { tick: 160, s: 3, name: 'souls:landed-on', node: 'bfbfbfbf:81', by: 'world', order: 'no order recorded', f: { 1: 'bfbfbfbf:81', 2: 'cdcdcdcd:18', 3: '8f8f8f8f:4', 4: 276000, 5: 'raise', 6: 'other', 7: 'other', 20: 'other', 21: 'other', 22: 'other', 23: 'other' } },
    ]);
  }
  assert.ok(EVENTS.every((n) => /^souls:[a-z-]+$/.test(n)));
});

test('the engine\'s words: each is in its source, and only its words and numbers are kept', () => {
  const read = (dir) => readdirSync(dir, { withFileTypes: true }).map((e) => (e.isDirectory() ? read(join(dir, e.name)) : e.name.endsWith('.rs') ? readFileSync(join(dir, e.name), 'utf8') : '')).join('\n');
  const source = ['sim/src/structure', 'worldd/src'].map((d) => read(join(REPO_ROOT, 'v2/crates', d))).join('\n').replace(/\\\n\s*/g, '');
  for (const w of WORDS) {
    // each run of fixed words between its numbers (a brace's name, left or right, is the kind's own word)
    for (const piece of w.source.replaceAll('\\(', '(').replaceAll('\\)', ')').replaceAll('\\.', '.').split(/(?:-\?)?\\d\+/)) {
      const fixed = piece.trim().replace(/ x=$/, '');
      if (fixed.length > 6 && !/ ?on (left|right)/.test(fixed)) assert.ok(source.includes(fixed), `not the engine's words: ${fixed}`);
    }
    assert.ok(!/\.\*|\.\+|\\w|\\S/.test(w.source), `${w.source} could match other text`);
  }
  assert.deepEqual(keptWords(utf8(HELD)).length, 3);
  assert.deepEqual(keptWords(utf8('8f:4 would stand 2184 mm from its grip, -20 mm below it; at most 700 mm and 2060 mm; admitted with the crew\'s node at x=-5 z=7 mm')),
    ['would stand 2184 mm from its grip, -20 mm below it; at most 700 mm and 2060 mm', 'admitted with the crew\'s node at x=-5 z=7 mm']);
  assert.deepEqual(keptWords('text, not bytes'), []);
  assert.deepEqual(keptWords(undefined), []);
});

test('whose clients came and went: each change once, and a whole word makes away everyone it doesn\'t name', () => {
  const a = id(0xe1, 1), b = id(0xe1, 2);
  const { presence: got } = readWorldLog(log([inputs(0, [presence([a, b], [], 1)]), part(0, null), inputs(100, [presence([], [a])]), inputs(120, [presence([], [a])]), inputs(900, [presence([a], [])]), inputs(1000, [presence([a], [], 1)]), part(1000, null)]), { codes });
  assert.deepEqual(got.map((x) => [x.s, x.soul, x.here]), [[0, 'e1e1e1e1:1', true], [0, 'e1e1e1e1:2', true], [5, 'e1e1e1e1:1', false], [45, 'e1e1e1e1:1', true], [50, 'e1e1e1e1:2', false]]);
});

test('a log is read whole and checked, or not at all; a torn end is said', () => {
  const values = [inputs(1, []), part(1, [row(refusal(soulActor(1), 'in-a-crew', null))]), part(2, [row(refusal(soulActor(1), 'role-taken', null))])];
  const whole = log(values), read = (bytes) => readWorldLog(bytes, { codes });
  assert.deepEqual([...records(whole)].length, 3);
  assert.equal(read(whole).refusals.length, 2);
  const torn = read(whole.subarray(0, whole.length - 3));
  assert.deepEqual([torn.read, torn.refusals.length, torn.leftBytes > 0], [true, 1, true]);
  const broken = (at) => { const b = whole.slice(); b[at] ^= 1; return read(b); };
  assert.match(broken(0).why, /header is not a log's/);
  assert.match(broken(16).why, /header doesn't check/);
  assert.match(broken(50).why, /doesn't read from its start/);
  // a cut log: its header, then a hole, then later records
  const cut = whole.slice(); cut.fill(0, 32, 60);
  assert.match(read(cut).why, /the world may have cut it/);
  // a record taken out: the next one isn't chained to the one before, so nothing after it is read
  const first = 32 + 12 + encode(values[0]).length, second = first + 12 + encode(values[1]).length;
  const without = read(join8(whole.subarray(0, first), whole.subarray(second)));
  assert.deepEqual([without.read, without.refusals.length, without.leftBytes > 0], [true, 0, true]);
  assert.match(read(new Uint8Array()).why, /^not read/);
  assert.equal(read(log([])).refusals.length, 0);
  // a refusal's act is never guessed: its id must be one the inputs gave a verb
  const other = read(log([inputs(1, [intent(4, 'part:put')]), part(1, [row(refusal(soulActor(1), 'in-a-crew', null), { 3: id(0x77, 5) })])]));
  assert.equal(other.refusals[0].act, 'not in the log');
});
