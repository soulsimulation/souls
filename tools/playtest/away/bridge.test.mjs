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
test('Terra requests and responses retain actual Terra identity', () => {
  const config = { model: 'gpt-6.1-terra', effort: 'high', home: 'fixture-home' };
  const req = requestOf(['exec', 'Actual dispatcher prompt'], { SOULS_HOME: config.home, SOULS_AWAY_TURN_ID: 'one', SOULS_AWAY_GENERATION: 'one' }, config);
  assert.equal(req.model, 'gpt-6.1-terra');
  const response = { requestId: req.requestId, model: req.model, effort: req.effort, actor: 'real-terra', status: 'completed' };
  assert.equal(responseOf(req, response).exit, 0);
  assert.throws(() => responseOf(req, { ...response, model: 'gpt-6.1-sol' }));
});
test('historical documented headless transport is explicit and never invents dispatcher authority', () => {
  const config = { model: 'gpt-6.1-sol', effort: 'high', home: 'fixture-home', source: 'historical-schedule-headless', revision: '2c4724fa623c66bab1fec3be06980fb4dfb80a7f' };
  const req = requestOf(['exec', 'Actual public help prompt'], { SOULS_HOME: 'fixture-home' }, config, 1000);
  assert.equal(req.source, 'historical-schedule-headless');
  assert.deepEqual(req.authority, {});
  assert.throws(() => requestOf(['exec', 'Actual public help prompt'], { SOULS_HOME: 'fixture-home' }, { ...config, revision: 'candidate' }, 1000));
  assert.throws(() => requestOf(['exec', 'Actual public help prompt'], { SOULS_HOME: 'fixture-home', SOULS_AWAY_TURN_ID: 'not-baseline' }, config, 1000));
});
test('Claude seats: both model ids, the dispatcher claude -p form and the harness actually used are recorded', () => {
  const env = { SOULS_HOME: 'fixture-home', SOULS_AWAY_TURN_ID: 'turn', SOULS_AWAY_GENERATION: 'gen' };
  for (const model of ['claude-sonnet', 'claude-opus']) {
    const config = { model, effort: 'high', home: 'fixture-home' };
    const req = requestOf(['-p', 'Actual dispatcher prompt', '--allowedTools', 'Bash(node:*)'], env, config, 1000);
    assert.equal(req.model, model); assert.equal(req.prompt, 'Actual dispatcher prompt'); assert.equal(req.harness, 'claude');
    assert.equal(requestOf(['exec', '--skip-git-repo-check', 'Actual dispatcher prompt'], env, config, 1000).harness, 'codex');
    for (const bad of [['-p', '', '--allowedTools', 'Bash(node:*)'], ['-p', 'x'], ['-p', 'x', '--allowedTools', 'Bash(*)'], ['-p', 'x', '--allowedTools', 'Bash(node:*)', '--model', 'haiku']])
      assert.throws(() => requestOf(bad, env, config, 1000));
  }
  assert.throws(() => requestOf(['-p', 'x', '--allowedTools', 'Bash(node:*)'], env, { model: 'claude-haiku', effort: 'high', home: 'fixture-home' }, 1000));
});
test('a Claude result keeps the exact model id, its own start and end and its token counts, else null', () => {
  const req = { requestId: 'one', model: 'claude-sonnet', effort: 'high' };
  const good = { requestId: 'one', model: 'claude-sonnet', effort: 'high', actor: 'session-uuid', status: 'completed', modelId: 'claude-sonnet-x', startedAt: 10, endedAt: 20,
    usage: { tokensIn: 30, tokensOut: 4, input: 5, cacheRead: 20, cacheCreation: 5, output: 4 } };
  const r = responseOf(req, good);
  assert.equal(r.modelId, 'claude-sonnet-x'); assert.equal(r.startedAt, 10); assert.equal(r.endedAt, 20);
  assert.deepEqual(r.usage, good.usage);
  const bare = responseOf(req, { ...good, modelId: undefined, startedAt: undefined, endedAt: undefined, usage: undefined });
  assert.equal(bare.modelId, null); assert.equal(bare.startedAt, null); assert.equal(bare.usage, null);
});
