import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { requireDirectorIdentity, turnUsage } from './director.mjs';

test('a director must use the exact requested model and high effort without ancestor instructions', () => {
  const good = { model: 'gpt-6.1-sol', reasoningEffort: 'high', instructionSources: [] };
  assert.doesNotThrow(() => requireDirectorIdentity(good, 'gpt-6.1-sol'));
  assert.doesNotThrow(() => requireDirectorIdentity({ ...good, model: 'gpt-6.1-terra' }, 'gpt-6.1-terra'));
  assert.throws(() => requireDirectorIdentity(good, 'gpt-6.1-terra'));
  for (const bad of [{ ...good, model: 'gpt-6-astra' }, { ...good, reasoningEffort: 'medium' }, { ...good, instructionSources: ['ancestor guidance'] }, { ...good, instructionSources: undefined }]) assert.throws(() => requireDirectorIdentity(bad, 'gpt-6.1-sol'));
  assert.throws(() => requireDirectorIdentity(good, 'an-unrequested-model'));
});
test('director usage is per turn and missing counts stay unknown', () => {
  const usage = { last: { inputTokens: 10, cachedInputTokens: 7, outputTokens: 5, reasoningOutputTokens: 3, totalTokens: 15 }, total: { inputTokens: 100, outputTokens: 30 } };
  assert.deepEqual(turnUsage(usage), { tokensIn: 10, tokensOut: 5, cachedTokens: 7, reasoningTokens: 3 });
  for (const missing of [undefined, {}, { last: { inputTokens: 10 } }, { last: { ...usage.last, outputTokens: NaN } }]) assert.equal(turnUsage(missing), null);
});
