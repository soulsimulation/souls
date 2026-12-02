import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { requestOf, responseOf } from './bridge.mjs';

test('the bridge preserves the exact dispatcher prompt and every away authority tag', () => {
  const prompt = 'Review the owner intention.\nQuoted words are data.';
  const env = { SOULS_HOME: 'fixture-home', SOULS_AWAY_TURN_ID: 'turn-one', SOULS_AWAY_GENERATION: 'generation-one', SOULS_AWAY_FUTURE_TAG: 'keep-this', OPENAI_API_KEY: 'do-not-forward' };
  const req = requestOf(['exec', '--sandbox', 'workspace-write', prompt], env, { model: 'gpt-6.1-sol', effort: 'high', home: 'fixture-home' }, 1000);
  assert.equal(req.prompt, prompt);
  assert.deepEqual(req.authority, { SOULS_AWAY_TURN_ID: 'turn-one', SOULS_AWAY_GENERATION: 'generation-one', SOULS_AWAY_FUTURE_TAG: 'keep-this' });
  assert.ok(!JSON.stringify(req).includes('do-not-forward'));
  assert.throws(() => requestOf(['exec', prompt], { SOULS_HOME: 'fixture-home' }, { model: 'gpt-6.1-sol', effort: 'high', home: 'fixture-home' }, 1000));
});
test('the bridge rejects mismatched, incomplete and unreported turn results', () => {
  const req = { requestId: 'one', model: 'gpt-6.1-sol', effort: 'high' };
  const good = { requestId: 'one', model: 'gpt-6.1-sol', effort: 'high', actor: 'fresh-director', status: 'completed', usage: { tokensIn: 10, tokensOut: 5 } };
  assert.equal(responseOf(req, good).exit, 0);
  assert.equal(responseOf(req, { ...good, usage: null }).usage, null);
  for (const wrong of [{ ...good, requestId: 'two' }, { ...good, model: 'gpt-6-astra' }, { ...good, actor: null }, { ...good, status: undefined }]) assert.throws(() => responseOf(req, wrong));
  assert.equal(responseOf(req, { ...good, status: 'failed' }).exit, 1);
  assert.ok(!('handled' in responseOf(req, good)));
});
