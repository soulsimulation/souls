import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { sessionScene } from './session.mjs';

test('dinner and talk use scene deadlines and the ordinary owner ask', () => {
  const scene = sessionScene('dinner-talk', 'gpt-6.1-terra');
  assert.deepEqual(scene.appointments.map(a => a.due), [300, 900]);
  assert.match(scene.ownerAsk, /Alder.*five minutes.*fifteen minutes/);
  assert.equal(scene.durationSeconds, 1020);
  assert.equal(sessionScene('long-wake', 'gpt-6.1-sol').appointments[0].due, 3600);
  assert.throws(() => sessionScene('unknown', 'gpt-6.1-terra'));
  assert.throws(() => sessionScene('cancelled-talk', 'gpt-6.1-terra'), /controller/);
  assert.throws(() => sessionScene('dinner-talk', 'other-model'), /model/);
});
