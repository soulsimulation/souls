import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { prepareSession, sessionScene } from './session.mjs';

test('dinner and talk use scene deadlines and the ordinary owner ask', () => {
  const scene = sessionScene('dinner-talk', 'gpt-6.1-terra');
  assert.deepEqual(scene.appointments.map(a => a.due), [300, 900]);
  assert.match(scene.ownerAsk, /Alder.*five minutes.*fifteen minutes/);
  assert.equal(scene.durationSeconds, 1020);
  assert.equal(sessionScene('long-wake', 'gpt-6.1-sol').appointments[0].due, 3600);
  assert.throws(() => sessionScene('unknown', 'gpt-6.1-terra'));
  assert.throws(() => sessionScene('cancelled-talk', 'gpt-6.1-terra'), /controller/);
  assert.throws(() => sessionScene('dinner-talk', 'other-model'), /model/);
  assert.equal(sessionScene('spoken-away', 'gpt-6.1-terra', true).timeline[1].at, 180);
  assert.equal(sessionScene('five-souls', 'gpt-6.1-terra').id, 'five-souls');
  const comparison = sessionScene('direct-versus-review', 'gpt-6.1-terra', true);
  assert.match(comparison.ownerAsks['direct-act'], /Schedule the trip directly/);
  assert.match(comparison.ownerAsks['wake-review'], /check whether the talk is still happening/);
});

test('closed-lid preparation refuses before reading a manifest or creating output', async () => {
  await assert.rejects(prepareSession({ manifest: 'must-not-be-read', out: 'must-not-be-created', scene: 'closed-lid', controller: true }), { code: 'away-offline-unsupported' });
});

test('controlled outage is explicit and requires its candidate inbox configuration', async () => {
  const options = { manifest: 'must-not-be-read', out: 'must-not-be-created', controller: true, controlledOutage: true };
  await assert.rejects(prepareSession({ ...options, scene: 'closed-lid' }), /explicit candidate kept inbox/);
  await assert.rejects(prepareSession({ ...options, scene: 'long-wake', keptInbox: true }), /closed-lid catalog scene/);
});

test('multi-directors opt-in rejects incompatible scenes and population before fixture access', async () => {
  const options = {manifest:'must-not-be-read',out:'must-not-be-created',multiDirectors:true};
  await assert.rejects(prepareSession({...options,scene:'five-souls',souls:8}), /Multi-director/);
  await assert.rejects(prepareSession({...options,scene:'dinner-talk',souls:21}), /Multi-director/);
});
