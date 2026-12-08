// K09b (#6093): every row carries its state as facts, and `find` searches it.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { find } from './find.mjs';
import { stateDefsOf, stateOf, stateWordsOf } from './state.mjs';

const everyone = { rule: 'everyone' };
const kinds = {
  'eden:bench': { slots: { left: { admits: 'body', posture: 'sit', most: 1 }, right: { admits: 'body', posture: 'sit', most: 1 } } },
  'eden:piano': { state: { music: { n: 28, type: 'enum', values: ['silent', 'calm', 'happy'], default: 'silent', audience: everyone } } },
  'eden:campfire': { state: { lit: { n: 28, type: 'bool', default: false, audience: everyone } } },
  'eden:field_gate': { state: { open: { n: 28, type: 'bool', default: false, audience: everyone } } },
  'eden:radio': { state: { station: { n: 28, type: 'enum', values: ['quiet_piano', 'dance_band'], default: 'quiet_piano', audience: everyone },
    secret: { n: 29, type: 'bool', default: true, audience: { rule: 'linked', link: 'owner' } }, volume: { n: 30, type: 'int', default: 3, audience: everyone } } },
  'eden:cup': {},
};
/** A row as `rowsOf` gives it: its record's fields and the bodies in it are not enumerable, as there. */
const row = (id, name, kind, { fields, seated, parent = null, scale = 'thing', ...rest } = {}) => {
  const r = { id, name, kind, scale, parent, path: [], ...rest };
  Object.defineProperty(r, 'fields', { value: new Map(Object.entries(fields ?? {}).map(([k, v]) => [Number(k), v])) });
  if (seated) Object.defineProperty(r, 'seated', { value: seated });
  return r;
};
const all = [
  row('b1', 'bench', 'eden:bench'),
  row('b2', 'bench', 'eden:bench', { seated: 2 }),
  row('b3', 'garden bench', 'eden:bench', { seated: 1 }),
  row('p1', 'hall piano', 'eden:piano'),
  row('p2', 'cafe piano', 'eden:piano', { fields: { 28: 'eden:happy' } }),
  row('f1', 'campfire', 'eden:campfire', { fields: { 28: 1 } }), // a bool as replica holds it, 0 or 1
  row('f2', 'old campfire', 'eden:campfire'),
  row('g1', 'field gate', 'eden:field_gate'),
  row('r1', 'kitchen radio', 'eden:radio'),
  row('me', 'Oriel', 'souls:body', { scale: 'soul', soul: 'soul-1' }),
  row('c1', 'cup', 'eden:cup', { parent: 'me' }),
  row('c2', 'cup', 'eden:cup'),
];
const rows = new Map(all.map((r) => [r.id, r]));
const ids = (f) => f.found.map((x) => x.id);

test('a row\'s state: its entry\'s bool and enum fields everyone sees, free places, who holds it, as facts', () => {
  const of = (id) => stateOf(rows.get(id), stateDefsOf(kinds[rows.get(id).kind]), rows);
  assert.deepEqual(of('b1'), { free: { free: 2, of: 2 } });
  assert.deepEqual(of('b2'), { free: { free: 0, of: 2 } });
  assert.deepEqual(of('p1'), { music: 'silent' }, 'a field never written is its default');
  assert.deepEqual(of('p2'), { music: 'happy' }, 'an enum held as a name, read by its local part');
  assert.deepEqual(of('f1'), { lit: true });
  assert.deepEqual(of('r1'), { station: 'quiet_piano' }, 'not a field only linked bodies see, not a count');
  assert.deepEqual(of('c1'), { heldBy: { id: 'me', name: 'Oriel' } });
  assert.deepEqual(of('c2'), {});
  assert.deepEqual(stateWordsOf(of('b2')), [{ word: 'taken', said: 'taken (all 2 places)' }]);
  assert.deepEqual(stateWordsOf(of('g1')), [{ word: 'closed', said: 'closed (open: no)' }], 'open, on and locked read their opposite when false');
  assert.deepEqual(stateWordsOf(of('f2')), [], 'any other false bool reads nothing');
});

test('find matches on state ("a free bench"), and each result says the fact it matched', async () => {
  for (const r of [all, rows]) {
    const free = find(r, 'a free bench', { kinds });
    assert.deepEqual(ids(free), ['b1', 'b3'], 'not the bench whose places are taken');
    assert.deepEqual(free.found[0].why, ['state: free (2 of 2 places)', 'name: bench']);
    assert.deepEqual(free.found[1].why, ['state: free (1 of 2 places)', 'name: bench']);
    assert.deepEqual(ids(find(r, 'a silent piano', { kinds })), ['p1']);
    assert.deepEqual(find(r, 'lit campfire', { kinds }).found.map((x) => [x.id, x.why]), [['f1', ['state: lit', 'name: campfire']]]);
    assert.deepEqual(find(r, 'closed gate', { kinds }).found[0].why, ['state: closed (open: no)', 'name: gate']);
    if (r instanceof Map) {
      assert.deepEqual(find(r, 'held cup', { kinds }).found.map((x) => [x.id, x.why]), [['c1', ['state: held by Oriel', 'name: cup']]]);
      await new Promise(setImmediate);
    }
    assert.deepEqual(ids(find(r, 'bench', { kinds })), ['b1', 'b2', 'b3'], 'a state not asked for keeps nothing out');
  }
});

test('--state filters exactly, alone or with words', () => {
  const by = (words, state) => ids(find(rows, words, { kinds, state })).sort();
  assert.deepEqual(by('', 'free'), ['b1', 'b3']);
  assert.deepEqual(by('', 'taken'), ['b2']);
  assert.deepEqual(by('garden', 'free'), ['b3']);
  assert.deepEqual(by('', 'quiet_piano'), ['r1'], 'an enum\'s whole value');
  assert.deepEqual(by('', 'quiet piano'), ['r1'], 'said with a space');
  assert.deepEqual(by('', 'quiet'), [], 'exactly: not a part of a value');
  assert.deepEqual(by('', 'held'), ['c1']);
  assert.deepEqual(find(rows, 'piano', { kinds, state: 'silent' }).found[0].why, ['name: piano', 'state: silent (music) (--state)']);
});

test('a row whose state changed is indexed again by what changed, not rebuilt', () => {
  const before = new Map(rows);
  assert.deepEqual(ids(find(before, 'taken bench', { kinds })), ['b2']);
  // a body rises from b2: the copy gives a new row for b2 alone
  const after = new Map(before);
  after.set('b2', row('b2', 'bench', 'eden:bench', { seated: 1 }));
  assert.deepEqual(ids(find(after, 'taken bench', { kinds })), []);
  assert.deepEqual(ids(find(after, 'free bench', { kinds })), ['b1', 'b2', 'b3']);
});
