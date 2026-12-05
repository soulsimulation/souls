// #3699 (A1): a creator's `about` sets a place's title and aliases as words the world keeps for everyone; a Soul's
// copy names the place by them once the words come beside its record (key 27), and `find` matches the aliases.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { encode } from '../history/day.mjs';
import { rememberPublicNames, rememberPublicWords, rowsOf } from '../brief/copy.mjs';
import { find } from '../find/find.mjs';
import { aboutOps, requestOf } from './souls-god.mjs';

test('about makes set operations: title and aliases as words, --set as today, --clear', () => {
  assert.deepEqual(aboutOps(['aa-3', '--title', 'The Old Mill', '--alias', 'mill', '--alias', 'grain house']), [
    { op: 'set', node: 'aa-3', field: 4, value: { words: 'The Old Mill' } },
    { op: 'set', node: 'aa-3', field: 101, value: { words: 'mill\ngrain house' } },
  ]);
  assert.deepEqual(aboutOps(['aa-3', '--set', '{"title":"Mill","aliases":[]}']), [
    { op: 'set', node: 'aa-3', field: 4, value: { words: 'Mill' } },
    { op: 'set', node: 'aa-3', field: 101, value: false },
  ]);
  assert.deepEqual(aboutOps(['aa-3', '--clear']).map((o) => [o.field, o.value]), [[4, false], [101, false], [106, false]]);
  assert.deepEqual(requestOf(['about', 'aa-3', '--alias', 'mill']).req, { op: 'edit', ops: [{ op: 'set', node: 'aa-3', field: 101, value: { words: 'mill' } }] });
  assert.equal(requestOf(['check', 'about', 'aa-3', '--title', 'Mill']).req.op, 'check');
  // K17 (#6068): a description on any node, field 106, alone or with the rest; empty clears it
  assert.deepEqual(aboutOps(['aa-3', '--what', ' Where the grain was ground. ']), [{ op: 'set', node: 'aa-3', field: 106, value: { words: 'Where the grain was ground.' } }]);
  assert.deepEqual(aboutOps(['aa-3', '--set', '{"title":"Mill","what":"Old."}']).map((o) => [o.field, o.value]), [[4, { words: 'Mill' }], [106, { words: 'Old.' }]]);
  assert.deepEqual(aboutOps(['aa-3', '--what', '']).map((o) => o.value), [false]);
  for (const bad of [['aa-3'], ['aa-3', '--title', 'a\nb'], ['aa-3', '--clear', '--title', 'x'], ['aa-3', '--set', '{"tour":"x"}'], ['aa-3', '--what', 'x'.repeat(2001)], ['aa-3', '--set', '{"what":7}'], ['--title', 'x']]) {
    assert.throws(() => aboutOps(bad), (e) => e.code === 'usage');
  }
});

const scope = Buffer.from('scope');
const digest = (s) => createHash('sha256').update(s).digest();
function place(counter, fields) {
  const raw = encode(new Map([[1, [scope, counter]], [2, 'eden:place'], [5, new Map([[1, 1]])], [6, new Map(fields)], [10, []]]));
  return { raw, hash: `1220${digest(raw).toString('hex')}` };
}
const held = (all) => ({ roots: () => JSON.stringify(Object.fromEntries([...all.keys()].map((h, i) => [i, h]))), record: (h) => all.get(h) });
const ref = (n) => new Map([[21, [scope, n]]]);

test('a title minted after pairing names the row; its aliases reach find', () => {
  // Named at import: a public name's hash, with its bytes beside the record (key 26).
  const before = place(1, [[4, digest('West Lake')]]), all = new Map([[before.hash, before.raw]]), copy = held(all);
  rememberPublicNames(copy, encode(new Map([[22, [before.raw]], [26, [[digest('West Lake'), Buffer.from('West Lake')]]]])));
  assert.equal(rowsOf(copy).get('73636f7065-1').name, 'West Lake');
  // The creator's about: the record now holds references, and the sync answer that brings it carries their words.
  const after = place(1, [[4, ref(7)], [101, ref(8)]]);
  all.clear(); all.set(after.hash, after.raw);
  assert.equal(rowsOf(copy).get('73636f7065-1').name, 'place 1', 'no words yet: the plain name');
  rememberPublicWords(copy, encode(new Map([[22, [after.raw]], [27, [[[scope, 7], Buffer.from('The Old Mill')], [[scope, 8], Buffer.from('mill\ngrain house')]]]])));
  const row = rowsOf(copy).get('73636f7065-1');
  assert.equal(row.name, 'The Old Mill');
  assert.deepEqual(row.aliases, ['mill', 'grain house']);
  assert.equal(find(rowsOf(copy).values(), 'old mill').found[0]?.id, row.id);
  assert.equal(find(rowsOf(copy).values(), 'grain house').found[0]?.id, row.id);
  assert.equal(find(rowsOf(copy).values(), 'west lake').found.length, 0);
});

test('K17: a description (field 106) is the row\'s `what`, on any node; find matches its words below names and aliases', () => {
  // A cottage described by its creator, and a bench named "Cottage" with no description
  const desc = 'A stone cottage with a thatched roof, where the miller lived.';
  const cottage = place(1, [[4, ref(7)], [106, ref(8)]]), bench = place(2, [[4, ref(9)], [101, ref(10)]]);
  const all = new Map([[cottage.hash, cottage.raw], [bench.hash, bench.raw]]), copy = held(all);
  rememberPublicWords(copy, encode(new Map([[22, [cottage.raw, bench.raw]], [27, [[[scope, 7], Buffer.from('Mill House')], [[scope, 8], Buffer.from(desc)], [[scope, 9], Buffer.from('Bench')], [[scope, 10], Buffer.from('miller seat')]]]])));
  const rows = rowsOf(copy);
  assert.equal(rows.get('73636f7065-1').what, desc);
  assert.equal(rows.get('73636f7065-2').what, undefined, 'no description: no `what`');
  // words only its description holds find it
  assert.deepEqual(find(rows, 'thatched roof').found.map((r) => r.id), ['73636f7065-1']);
  assert.deepEqual(find(rows, 'stone cottage').found.map((r) => r.id), ['73636f7065-1']);
  // a word both hold: the alias (the bench's "miller seat") ranks above the description ("the miller lived")
  assert.deepEqual(find(rows, 'miller').found.map((r) => r.id), ['73636f7065-2', '73636f7065-1']);
});

test('K17: a body\'s own line (field 31) is its `what`; a description longer than 2,000 bytes is cut on a character', async () => {
  const { WHAT_MOST } = await import('../brief/copy.mjs');
  const body = (counter, fields) => {
    const raw = encode(new Map([[1, [scope, counter]], [2, 'souls:body'], [5, new Map([[1, 1]])], [6, new Map(fields)], [10, []]]));
    return { raw, hash: `1220${digest(raw).toString('hex')}` };
  };
  const ada = body(3, [[30, ref(11)], [31, ref(12)]]), long = place(4, [[106, ref(13)]]);
  const copy = held(new Map([[ada.hash, ada.raw], [long.hash, long.raw]]));
  const big = 'é'.repeat(1500); // 3,000 bytes
  rememberPublicWords(copy, encode(new Map([[22, [ada.raw, long.raw]], [27, [[[scope, 11], Buffer.from('Ada')], [[scope, 12], Buffer.from('A painter from the coast.')], [[scope, 13], Buffer.from(big)]]]])));
  const rows = rowsOf(copy);
  assert.equal(rows.get('73636f7065-3').what, 'A painter from the coast.');
  const cut = rows.get('73636f7065-4').what;
  assert.equal(cut, 'é'.repeat(WHAT_MOST / 2));
  assert.ok(Buffer.byteLength(cut) <= WHAT_MOST);
});
