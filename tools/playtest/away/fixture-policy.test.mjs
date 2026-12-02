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
