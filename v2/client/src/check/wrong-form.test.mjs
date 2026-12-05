// K49 (#6191): a likely but wrong act form is refused on this machine with what was wrong and a `try` from the copy
// (`wrong-form.mjs`). Pure: no daemon, no world.
//   node --test v2/client/src/check/wrong-form.test.mjs

import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { answerOf, CODES, isActWord, missingColon, needsAnId, notOffered } from './wrong-form.mjs';

const kind = (path) => JSON.parse(readFileSync(new URL(`../../../../content/kinds/${path}.json`, import.meta.url), 'utf8'));
const kinds = { 'eden:humanoid': kind('body/humanoid'), 'eden:practice_mat': kind('camp/practice_mat'), 'eden:guitar_stool': kind('music/guitar_stool'), 'eden:kettle': kind('kitchen/kettle') };
const id = (n) => `${'ab'.repeat(16)}-${n}`;
const me = { id: id(1), name: 'Oriel', kind: 'eden:humanoid', soul: id(100) };
const mat = { id: id(2), name: 'practice mat 2', kind: 'eden:practice_mat' };
const stool = { id: id(3), name: 'guitar stool 3', kind: 'eden:guitar_stool' };
const kettle = { id: id(4), name: 'kettle', kind: 'eden:kettle' };
const pond = { id: id(5), name: 'pond', kind: 'eden:pond' };
const rows = new Map([me, mat, stool, kettle, pond].map((r) => [r.id, r]));
/** `find` as the daemon gives it: the rows whose name holds every word (or, with a verb, whose kind offers it),
 *  this Soul's own body first, as `find "somewhere to sit"` can answer. */
function find(words, verb) {
  const ws = String(words).toLowerCase().split(/\s+/).filter((w) => w && !['the', 'near', 'by'].includes(w));
  return [...rows.values()].filter((r) => (verb ? Object.hasOwn(kinds[r.kind]?.forms ?? {}, verb) || (verb === 'sit' && r === stool) : true)
    && (verb && !ws.length ? true : ws.some((w) => r.name.includes(w))));
}
const ctx = { rows, kinds, me, find, extra: new Set(['walk', 'sit', 'lie', 'rise', 'take', 'pick']) };

test('an act word is a move, a hand word, or a form of a kind held here; a place name is not', () => {
  for (const w of ['walk', 'sit', 'take', 'unroll', 'roll-up', 'switch_on']) assert.equal(isActWord(w, ctx), true, w);
  for (const w of ['pond', 'kitchen', 'life']) assert.equal(isActWord(w, ctx), false, w);
});

test('walk:pond: a name where an id goes is refused with the found thing\'s id as its try', () => {
  const e = needsAnId('walk', 'pond', ctx);
  assert.equal(e.code, 'act-needs-an-id');
  assert.deepEqual(e.try, { act: `walk:${pond.id}`, name: 'pond', checked: 'unknown' });
  assert.match(e.message, /^walk:pond is not an act: walk takes an id after the colon, not the words "pond": try walk:ab.*-5 \(pond\)$/);
  // The answer keeps the world's refusal of the same act, sent, and adds the help on top
  const a = answerOf(e);
  assert.deepEqual([a.ok, a.answer, a.phase, a.reason, a.code, a.wrong, a.sent], [false, 2, 'refused', 'intent.not-a-form-on-a-node', 'intent.not-a-form-on-a-node', 'act-needs-an-id', false]);
  assert.deepEqual(a.try, e.try);
  assert.match(needsAnId('walk', '', ctx).message, /^walk: is not an act: walk takes an id after the colon, and none came after it/);
});

test('words in one act (sit:the stool near the mat): the things that offer the act first, never the Soul\'s own body', () => {
  const e = needsAnId('sit', 'the guitar stool', { ...ctx, find: (w, v) => [me, ...find(w, v)] });
  assert.equal(e.try.act, `sit:${stool.id}`);
  assert.ok(!JSON.stringify(e).includes(me.id), 'the asker\'s body is no seat to try');
});

test('nothing found: refused with no try, and the detail says to look', () => {
  const e = needsAnId('walk', 'lighthouse', ctx);
  assert.equal(e.try, undefined);
  assert.match(e.message, /nothing in the copy goes by those words; look/);
});

test('a missing colon: walk <id> and walk pond each say the one-word form and try it; a ranked list of words is not one', () => {
  const byId = missingColon('walk', [pond.id], ctx);
  assert.equal(byId.code, 'act-missing-colon');
  assert.deepEqual(byId.try, { act: `walk:${pond.id}`, name: 'pond', checked: 'unknown' });
  const byName = missingColon('sit', ['guitar', 'stool'], ctx);
  assert.equal(byName.try.act, `sit:${stool.id}`);
  assert.match(byName.message, /^sit and its thing are one word, sit:<id>, with an id, not "guitar stool": try sit:/);
  assert.equal(missingColon('dance', ['unroll'], ctx), null, 'unroll is a fallback act, not a thing');
  assert.equal(missingColon('dance', ['for=60'], ctx), null);
  assert.equal(missingColon('walk', [], ctx), null);
});

test('an act the thing does not offer: the nearest thing that does is the try, then the thing\'s own offers', () => {
  const e = notOffered('switch_on', mat.id, ctx);
  assert.equal(e.code, 'act-not-offered');
  assert.deepEqual(e.try, { act: `switch_on:${kettle.id}`, name: 'kettle', checked: 'unknown' });
  assert.ok(e.choices.some((c) => c.act === `unroll:${mat.id}`), JSON.stringify(e.choices));
  assert.match(e.message, /^practice mat 2 offers no switch_on \(it offers walk, .*unroll.*\): try switch_on:/);
  const alone = notOffered('juggle', mat.id, ctx);
  assert.ok(alone.try.act.endsWith(`:${mat.id}`), 'nothing else offers it: the thing\'s own offer');
});

test('the codes are the three wrong forms, each a refusal by name', () => {
  assert.deepEqual(CODES, ['act-needs-an-id', 'act-missing-colon', 'act-not-offered']);
});
