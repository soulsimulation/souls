// The v2 entries runner (tools/entry/v2/, 0.135 E8), driven through its transport: an argument that names a body, a
// Soul or the runner's own thing key reaches the form, and a list field is written to and read back from the tree.
// It runs the built runner (`cargo build --release --manifest-path ../tools/entry/v2/Cargo.toml --target-dir target`
// from v2/, as tools/entry/v2.mjs builds it); a checkout where it is not built has no world to drive, and says so.
import test from 'node:test';
import assert from 'node:assert/strict';
import {existsSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import v2Transport, {named} from './v2.mjs';
import {REASONS} from '../../packages/form-rules/src/rules.ts';
import {loadCases, loadKinds} from '../../packages/form-rules/src/load.ts';

const BIN = fileURLToPath(new URL('../../v2/target/release/entry-v2', import.meta.url));
const unbuilt = existsSync(BIN) ? false : 'tools/entry/v2 is not built here (no Rust toolchain on this leg)';
const all = loadKinds();
const caseNamed = name => loadCases().find(([, c]) => c.name === name)[1];

test("#6657: the world's kebab-case refusal is the rules' snake-case reason, by one rule; its code stays the world's", () => {
  for (const r of [...REASONS, 'not_permitted']) {
    const world = r.replaceAll('_', '-');
    assert.deepEqual(named({verdict: 'no', reason: world, code: world}), {verdict: 'no', reason: r, code: world});
  }
  assert.deepEqual(named({verdict: 'yes'}), {verdict: 'yes'});
});

async function world(kinds) {
  const t = v2Transport({build: 'no'});
  await t.start(kinds.map(k => ({kind: k, entry: all[k]})));
  return t;
}

test('an argument naming a body the case names reaches the form (bicycle_steer_toward_a_thing)', {skip: unbuilt}, async () => {
  const t = await world(['eden:bicycle']);
  try {
    const c = caseNamed('bicycle_steer_toward_a_thing');
    const id = await t.place('eden:bicycle');
    const got = await t.act(id, 'steer', c.act.args, {case: c, ids: {t1: id}});
    assert.notEqual(got.code, 'arg-missing', JSON.stringify(got));
    assert.equal(got.verdict, 'yes', JSON.stringify(got));
  } finally { await t.stop(); }
});

test("an argument naming a thing by the runner's own key reaches the form", {skip: unbuilt}, async () => {
  const t = await world(['eden:bicycle']);
  try {
    const c = caseNamed('bicycle_steer_toward_a_thing');
    const id = await t.place('eden:bicycle'), other = await t.place('eden:bicycle');
    // the case names the other bicycle by the runner's key and does not map it in ids
    const nodes = {...c.state.nodes, room: {loose: [...c.state.nodes.room.loose, other]}, [other]: {kind: 'eden:bicycle'}};
    const got = await t.act(id, 'steer', {toward: other}, {case: {act: {...c.act, args: {toward: other}}, state: {...c.state, nodes}}, ids: {t1: id}});
    assert.notEqual(got.code, 'arg-missing', JSON.stringify(got));
    assert.equal(got.verdict, 'yes', JSON.stringify(got));
  } finally { await t.stop(); }
});

test("a bench's sit takes its seat through the world's places, and the case's cleared body stands again (0.135 E9)", {skip: unbuilt}, async () => {
  const t = await world(['eden:bench']);
  try {
    const c = caseNamed('sit_free_seat');
    const id = await t.place('eden:bench');
    const got = await t.act(id, 'sit', c.act.args, {case: c, ids: {s1: id}});
    assert.notEqual(got.code, 'place-unknown', JSON.stringify(got));
    assert.equal(got.verdict, 'yes', JSON.stringify(got));
    assert.equal(got.receipt, 'completed', JSON.stringify(got));
    // the body is cleared out of the seat with the case, so the bench is free for the next one
    await t.reset();
    const again = await t.act(id, 'sit', c.act.args, {case: c, ids: {s1: id}});
    assert.equal(again.receipt, 'completed', JSON.stringify(again));
  } finally { await t.stop(); }
});

test('a list field is written to the tree and read back from it, enums in records by their bare names', {skip: unbuilt}, async () => {
  const t = await world(['eden:chess_table', 'eden:signup_sheet']);
  try {
    const board = await t.place('eden:chess_table');
    assert.deepEqual((await t.fields(board)).pieces, []);
    const pieces = [{square: 4, piece: 6}, {square: 60, piece: 14}];
    await t.set(board, {pieces});
    assert.deepEqual((await t.fields(board)).pieces, pieces);
    const sheet = await t.place('eden:signup_sheet');
    const notes = [{id: 1, kind: 'question'}, {id: 2, kind: 'note'}];
    await t.set(sheet, {notes});
    assert.deepEqual((await t.fields(sheet)).notes, notes);
    // a record the field cannot hold is not written, and the read is the tree's, not the case's copy
    await t.set(sheet, {notes: [{id: 3}]});
    assert.deepEqual((await t.fields(sheet)).notes, notes);
  } finally { await t.stop(); }
});
