import test from 'node:test';
import assert from 'node:assert/strict';
import { angleDiff, bearing, compassWords, expectFor, namesIn, validateExpect, EXPECT_KINDS } from '../expect-oracles.mjs';

const T0 = Date.parse('2026-10-26T10:00:00Z');
const at = (s) => new Date(T0 + s * 1000).toISOString();
const SRC = 'test fixture';

test('compass helpers speak the world frame: north is -z, east is +x', () => {
  assert.equal(Math.round(bearing([0, 0], [0, -10])), 0);
  assert.equal(Math.round(bearing([0, 0], [10, 0])), 90);
  assert.equal(Math.round(bearing([0, 0], [0, 10])), 180);
  assert.equal(Math.round(bearing([0, 0], [-10, 0])), 270);
  assert.equal(angleDiff(350, 10), 20);
  assert.deepEqual(compassWords('Head north-east, then northeast again, then south.').map((w) => w.deg), [45, 45, 180]);
  assert.deepEqual(namesIn('There are Benches and a café terrace nearby.', ['bench', 'cafe terrace', 'pond']), ['bench', 'cafe terrace']);
  assert.deepEqual(namesIn('a cellophane', ['cello']), []);
});

test('expectFor: the k-th pack with the same seat and text gets the k-th script entry', () => {
  const script = [{ seat: 'pip', text: 'what is near here?', expect: { kind: 'near', n: 1 } }, { seat: 'quin', text: 'what is near here?', expect: { kind: 'near', n: 9 } }, { seat: 'pip', text: 'what is near here?', expect: { kind: 'near', n: 2 } }];
  const evidence = [{ requestId: 'b', seat: 'pip', text: 'what is near here?', sentAt: at(50) }, { requestId: 'a', seat: 'pip', text: 'what is near here?', sentAt: at(5) }];
  const run = { scenario: { director: { script } }, evidence };
  assert.equal(expectFor(run, evidence[1]).n, 1); assert.equal(expectFor(run, evidence[0]).n, 2);
  assert.equal(expectFor(run, { requestId: 'z', seat: 'pip', text: 'other' }), null);
  assert.equal(expectFor(null, evidence[0]), null);
});

test('validateExpect names every problem; an invalid expect reports unknown, never pass', () => {
  const errs = validateExpect({ kind: 'go', targets: [{ names: [], pos: [1] , radiusM: 0 }], view: 'x' });
  for (const re of [/names/, /pos/, /radiusM/, /view/, /source/]) assert.ok(errs.some((e) => re.test(e)), String(re));
  assert.ok(validateExpect({ kind: 'teleport', source: SRC }).some((e) => /kind/.test(e)));
  assert.ok(validateExpect({ kind: 'near', source: SRC }).some((e) => /answer.anyOf/.test(e)));
  assert.deepEqual(validateExpect({ kind: 'near', source: SRC, answer: { anyOf: ['x'] } }), []);
});

test('a scripted replay keeps each request\'s expect (k-th occurrence), and adds none where there was none', async () => {
  const { replayToScenario } = await import('../report.mjs');
  const script = [{ seat: 'sol', text: 'go to the pond', expect: { kind: 'go', n: 1 } }, { seat: 'sol', text: 'wave' }, { seat: 'sol', text: 'go to the pond', expect: { kind: 'go', n: 2 } }];
  const replay = { run: 'x', seed: 1, scenario: { name: 'w', director: { mode: 'scripted', script } }, requests: [
    { seat: 'sol', channel: 'chat', text: 'go to the pond', sendOffsetSec: 20 }, { seat: 'sol', channel: 'chat', text: 'wave', sendOffsetSec: 40 }, { seat: 'sol', channel: 'chat', text: 'go to the pond', sendOffsetSec: 60 }] };
  const out = replayToScenario(replay).director.script;
  assert.deepEqual(out.map((e) => e.expect?.n ?? null), [1, null, 2]);
  assert.equal('expect' in out[1], false);
});
