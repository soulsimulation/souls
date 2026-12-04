// #5890: Away with a custom harness. The template is checked by name; a turn runs the owner's program with its prompt
// as one argument, its one allowed command and its MCP server, in the same cleaned environment, and is stopped at the
// same turn limit. No OS job: `away on` is given a stand-in install.
import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { awayCommand } from './away.mjs';
import { fillTemplate, parseTemplate, resolveProgram } from './custom.mjs';
import { runAgent } from './runner.mjs';
import { readState } from './state.mjs';

const root = fileURLToPath(new URL('../../../../.local/5890/', import.meta.url)); mkdirSync(root, { recursive: true });
const dir = (t) => { const d = mkdtempSync(join(root, 'custom-')); t.after(() => rmSync(d, { recursive: true, force: true })); return d; };
/** A stand-in agent program: writes its arguments and the environment it was given, then sleeps `SLEEP` ms. */
function program(d, sleepMs = 0) {
  const file = join(d, 'my-agent');
  writeFileSync(file, `#!/usr/bin/env node\nprocess.getBuiltinModule('node:fs').writeFileSync(${JSON.stringify(join(d, 'ran.json'))}, JSON.stringify({ argv: process.argv.slice(2), env: process.env }));\nsetTimeout(() => {}, ${sleepMs});\n`);
  chmodSync(file, 0o755);
  return file;
}

test('a template is refused by name: no prompt, no allowed way to the Souls, a shell, an unknown placeholder', () => {
  assert.deepEqual(parseTemplate('agent run --prompt {prompt} --allow {cli}'), { program: 'agent', args: ['run', '--prompt', '{prompt}', '--allow', '{cli}'] });
  assert.equal(parseTemplate('agent --mcp-config {mcp} -p {prompt}').program, 'agent');
  for (const [tpl, code] of [['agent', 'away-template'], ['agent --allow {cli}', 'away-template-prompt'], ['agent {prompt}', 'away-template-allowed'],
    ['bash -c {prompt} {cli}', 'away-template-shell'], ['/usr/bin/env agent {prompt} {cli}', 'away-template-shell'], ['agent {prompt} {cli} {token}', 'away-template'], ['{cli} {prompt}', 'away-template']]) {
    assert.throws(() => parseTemplate(tpl), { code }, tpl);
  }
  assert.throws(() => resolveProgram('./agent', { PATH: '' }), { code: 'away-harness-missing' });
  assert.deepEqual(fillTemplate(['--p={prompt}', '{cli}'], { prompt: 'two words', cli: 'node "x"' }), ['--p=two words', 'node "x"']);
});

test('away on --harness custom keeps the program and template; claude or codex next time drops the template', async (t) => {
  const d = dir(t), home = join(d, '.souls'), file = program(d);
  const options = { home, souls: [], env: { PATH: d }, script: '/client/souls.mjs', install: async () => ({ platform: 'linux', id: 'x' }), resolveHarness: () => '/bin/claude' };
  const on = await awayCommand(['on', '--harness', 'custom', 'my-agent exec {prompt} --tools {cli}'], options);
  assert.equal(on.ok, true); assert.equal(on.harness, 'custom');
  assert.deepEqual([readState(home).harness, readState(home).command, readState(home).template], ['custom', file, ['exec', '{prompt}', '--tools', '{cli}']]);
  await assert.rejects(awayCommand(['on', '--harness', 'custom', 'my-agent {prompt}'], options), { code: 'away-template-allowed' });
  await awayCommand(['on', '--harness', 'claude'], options);
  assert.deepEqual([readState(home).harness, readState(home).template], ['claude', undefined]);
});

test('a custom turn gets its prompt as one argument, its one command, its MCP server and the cleaned environment', async (t) => {
  const d = dir(t), home = join(d, '.souls'), file = program(d);
  mkdirSync(join(home, 'away'), { recursive: true });
  writeFileSync(join(home, 'away', 'state.json'), JSON.stringify({ enabled: true, generation: 'g-1', path: d }));
  const turn = { turnId: 't-1', generation: 'g-1', souls: [{ soul: 's_a', pending: [{ wakeId: 'w-1' }] }], signal: new AbortController().signal };
  const result = await runAgent({ home, script: '/client/souls.mjs', command: file, harness: 'custom', template: ['--prompt', '{prompt}', '--allow', '{cli}', '--mcp', '{mcp}'], turn, env: { PATH: d, SECRET_TOKEN: 'never' } });
  assert.equal(result.ok, true);
  const ran = JSON.parse(readFileSync(join(d, 'ran.json'), 'utf8'));
  assert.equal(ran.argv.length, 6); assert.match(ran.argv[1], /^Serve this owner's Souls in one turn\..*"w-1"/s);
  assert.equal(ran.argv[3], 'node "/client/souls.mjs"');
  const mcp = JSON.parse(ran.argv[5]).mcpServers.souls;
  assert.deepEqual([mcp.args, mcp.env], [['/client/souls.mjs', 'mcp'], { SOULS_HOME: home, SOULS_AWAY_TURN_ID: 't-1', SOULS_AWAY_GENERATION: 'g-1' }]);
  assert.equal(ran.env.SECRET_TOKEN, undefined, 'the same cleaned environment as claude and codex');
  assert.deepEqual([ran.env.SOULS_AWAY_TURN_ID, ran.env.SOULS_HOME], ['t-1', home]);
});

test('a custom turn is stopped at the same turn time limit', async (t) => {
  const d = dir(t), home = join(d, '.souls'), file = program(d, 60_000);
  mkdirSync(join(home, 'away'), { recursive: true });
  writeFileSync(join(home, 'away', 'state.json'), JSON.stringify({ enabled: true, generation: 'g-1', path: d }));
  const turn = { turnId: 't-2', generation: 'g-1', souls: [], signal: new AbortController().signal };
  const result = await runAgent({ home, script: '/client/souls.mjs', command: file, harness: 'custom', template: ['{prompt}', '{cli}'], turn, env: { PATH: d }, limitMs: 300 });
  assert.deepEqual([result.ok, result.code], [false, 'away-turn-time-limit']);
});
