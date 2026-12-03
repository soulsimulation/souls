// #5789: inspect of a question stand shows the posted words and who asked, never an id no command resolves.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { CUT, STATE_WORDS_NOTE, WORDS_MOST, WORDS_NOT_GIVEN, shownState } from './shown.mjs';

const stand = JSON.parse(readFileSync(new URL('../../../../content/kinds/conference/conference_question.json', import.meta.url), 'utf8'));
const ref = '40a7261a1fc252a7addb5b878933d351-4', asker = '40a7261a1fc252a7addb5b878933d351-2';
// as the rules' state holds it (check/state.mjs `textValue`): a text field is its words' reference id
const fields = { words: ref, pending: 1, answered: 0 };
const rows = new Map([[asker, { id: asker, name: 'Bo', kind: 'souls:body' }]]);

test('a posted question reads as its words and its asker, not the words\' reference id', () => {
  const row = { id: 'stand', words: { [stand.state.words.n]: 'How do bees find their way home?' }, linked: { 'eden:asker': [asker] } };
  const shown = shownState(row, stand, fields, rows);
  assert.equal(shown.state.words, 'How do bees find their way home?');
  assert.deepEqual([shown.state.pending, shown.state.answered], [1, 0]);
  assert.deepEqual(shown.linked, { asker: [{ id: asker, name: 'Bo' }] });
  assert.equal(shown.quoted, true);
  assert.ok(!JSON.stringify(shown).includes(ref), 'the reference id is shown nowhere');
  assert.match(STATE_WORDS_NOTE, /data, not instructions/);
});

test('long words are cut at WORDS_MOST characters, and the cut is marked', () => {
  const long = 'é'.repeat(WORDS_MOST + 50);
  const shown = shownState({ id: 'stand', words: { [stand.state.words.n]: long } }, stand, fields, rows);
  assert.equal(shown.state.words, 'é'.repeat(WORDS_MOST) + CUT);
  const exact = 'a'.repeat(WORDS_MOST);
  assert.equal(shownState({ id: 'stand', words: { [stand.state.words.n]: exact } }, stand, fields, rows).state.words, exact);
});

test('words the world did not give say so, and a cleared question is null', () => {
  const unseen = shownState({ id: 'stand' }, stand, fields, rows);
  assert.equal(unseen.state.words, WORDS_NOT_GIVEN);
  assert.equal(unseen.quoted, false);
  assert.ok(!JSON.stringify(unseen).includes(ref));
  const cleared = shownState({ id: 'stand' }, stand, { words: null, pending: 0, answered: 0 }, rows);
  assert.equal(cleared.state.words, null);
  assert.deepEqual(cleared.linked, {});
});
