import test from 'node:test';
import assert from 'node:assert/strict';
import {runFollowScene} from './follow-case.mjs';
test('focused follow uses ordinary offer and accept then commands only the leader', async () => {
  const calls = [], seats = Object.fromEntries(['leader', 'follower', 'stranger'].map(name => [name, {info: () => ({body: name}), cli: async (...args) => {calls.push([name, ...args]); return {ok: true};}}]));
  const result = await runFollowScene({seats, begin: async () => calls.push(['begin']), wait: async () => {}, observe: async () => ({proved: true})});
  const start = calls.findIndex(c => c[0] === 'begin');
  assert.deepEqual(calls.slice(0, start), [['leader', 'walk', '3,0', '--wait'], ['stranger', 'walk', '3,2', '--wait'], ['follower', 'together', 'offer', 'follow', 'leader'], ['leader', 'together', 'accept', 'follow']]);
  assert.deepEqual(calls.slice(start + 1).map(c => c[0]), ['leader', 'leader']);
  assert.equal(result.samples.length, 3);
});
test('refused follow setup never starts recording or leader motion', async () => {
  let began = false;
  const seat = {cli: async () => ({ok: true, phase: 'refused'})};
  await assert.rejects(runFollowScene({seats: {leader: seat}, begin: async () => {began = true;}}), /refused/);
  assert.equal(began, false);
});
