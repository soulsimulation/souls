import assert from 'node:assert/strict';
import test from 'node:test';
import {sendBuildAct} from './build-request.mjs';

test('proposal and join cross the public CLI once with their exact numbered parameters', async () => {
  for (const request of [
    {op: 'act', verb: 'activity:propose', target: 'plan-fixture', params: {'1': 'kind-fixture', '2': ['frame-a', 'beam-b'], '3': 4}},
    {op: 'act', verb: 'activity:join', target: 'activity-fixture', params: {}},
  ]) {
    const calls = [], done = {ok: true, phase: 'done', sequence: 17, receipt: {answers: [{kind: 'done'}]}};
    const result = await sendBuildAct({cli: async (...args) => { calls.push(args); return done; }}, request);
    assert.equal(result, done);
    assert.deepEqual(calls, [['act', '--request-json', JSON.stringify(request)]]);
    assert.deepEqual(JSON.parse(calls[0][2]), request);
  }
});

test('unfinished and refused CLI results stop setup without another command', async () => {
  for (const answer of [
    undefined, {ok: true}, {ok: true, phase: 'accepted'},
    {ok: true, phase: 'running', stillRunning: true},
    {ok: true, phase: 'done', stillRunning: true},
    {ok: true, phase: 'refused', reason: 'activity.full'},
    {ok: false, code: 'activity.full'},
  ]) {
    const calls = [];
    await assert.rejects(sendBuildAct({cli: async (...args) => { calls.push(args); return answer; }},
      {op: 'act', verb: 'activity:join', target: 'activity-fixture', params: {}}), /intent not completed/);
    assert.equal(calls.length, 1);
  }
});
