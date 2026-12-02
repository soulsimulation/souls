// #5789: a listener posts, marks and withdraws its question from its seat. A form that walks to the stand (a walk_to,
// or a move at one of its points, which the world gives an approach walk) first stands a seated body up (sim
// `forms/mod.rs` `rises_elsewhere`), and that rise took the listener out of the lecture and its seat.
import { strict as assert } from 'node:assert';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const stand = JSON.parse(readFileSync(new URL('../../../content/kinds/conference/conference_question.json', import.meta.url), 'utf8'));

test('the question forms are done from where the Soul is: no walk, no move at the stand', () => {
  for (const name of ['post_question', 'mark_answered', 'withdraw_question']) {
    const steps = stand.forms[name].steps ?? [];
    assert.deepEqual(steps.filter((s) => s.step === 'walk_to' || s.step === 'rise' || (s.step === 'move' && s.at)), [], `${name} moves the body`);
  }
  assert.match(stand.text.howto_question, /keep your seat/);
});

test('a second question is refused by what it collides with: the author\'s own link, or another Soul\'s pending question', () => {
  const needs = stand.forms.post_question.needs;
  assert.deepEqual(needs[0], { need: 'unlinked', link: 'asker', end: 'actor', says: 'question_yours' });
  assert.deepEqual(needs[1], { need: 'state', field: 'pending', is: false, says: 'question_pending' });
  assert.match(stand.text.question_pending, /Another Soul's question/);
});
