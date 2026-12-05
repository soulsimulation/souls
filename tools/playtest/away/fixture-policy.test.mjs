import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import * as session from './session.mjs';

test('dinner and talk require the same public calendar prelude in either product arm', () => {
  const dinner = session.sessionScene('dinner-talk', 'gpt-6.1-terra');
  assert.equal(session.calendarMinutes(dinner), 15);
  assert.equal(session.calendarMinutes(session.sessionScene('cancelled-talk', 'gpt-6.1-terra', true)), 15);
  assert.equal(session.calendarMinutes(session.sessionScene('direct-versus-review', 'gpt-6.1-terra', true)), 5);
  assert.equal(session.calendarMinutes(session.sessionScene('five-souls', 'gpt-6.1-terra')), null);
});

test('session rejects invalid capacity before accessing its output or artifacts', async () => {
  await assert.rejects(session.prepareSession({ souls: 7 }), { code: 'away-soul-count' });
});

test('sessions accept the Claude seat ids and refuse an unlisted model', () => {
  for (const model of ['claude-sonnet', 'claude-opus']) assert.equal(session.sessionScene('dinner-talk', model).id, 'dinner-talk');
  assert.throws(() => session.sessionScene('dinner-talk', 'claude-haiku'));
  assert.throws(() => session.sessionScene('dinner-talk', 'sonnet'));
});
