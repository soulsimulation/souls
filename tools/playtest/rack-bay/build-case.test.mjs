import assert from 'node:assert/strict';
import test from 'node:test';
import {joinBuild, judgeBuild} from './build-case.mjs';

test('each Soul sends one join and the harness sends no per-step commands', async () => {
  const calls = [], seats = ['a', 'b', 'c'].map(name => ({name, command: async (...args) => {
    calls.push([name, ...args]); return {ok: true};
  }}));
  await joinBuild(seats, 'build-fixture');
  assert.deepEqual(calls, seats.map(s => [s.name, 'join', 'build-fixture']));
});

test('only missing places, unsupported parts, stuck Souls and a load resting on a Soul fail the build', () => {
  const complete = {places: ['frame', 'beam'], filled: ['frame', 'beam'], unsupported: [], stuck: [], landedOn: [], closeness: [{distanceMm: 80}]};
  assert.deepEqual(judgeBuild(complete), {pass: true, faults: [], filled: 2, of: 2, closeness: complete.closeness});
  for (const [field, value, reason] of [
    ['filled', ['frame'], 'place-unfilled'],
    ['unsupported', ['beam'], 'unsupported-part'],
    ['stuck', ['body-a'], 'soul-stuck'],
    ['landedOn', [{part: 'beam', body: 'body-a'}], 'part-on-soul'],
  ]) {
    const result = judgeBuild({...complete, [field]: value});
    assert.equal(result.pass, false);
    assert.ok(result.faults.some(f => f.reason === reason));
  }
});

test('a refused join stops setup without retrying or driving the Soul', async () => {
  let calls = 0;
  await assert.rejects(joinBuild([{command: async () => { calls++; return {ok: false, code: 'activity.full'}; }}], 'build-fixture'), /activity.full/);
  assert.equal(calls, 1);
});
