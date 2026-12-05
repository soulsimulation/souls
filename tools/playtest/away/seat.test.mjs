import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { outputFolder, ROOT } from './run.mjs';
import { installBridge } from './actor.mjs';
import { cleanFolder, runSeat, seatArgs, seatCheck, seatEnv, serveRequest } from './seat.mjs';

const ID = '11111111-2222-4333-8444-555555555555';

test('a seat runs claude -p with no user settings, hooks, MCP servers, skills, CLAUDE.md or auto-memory', () => {
  const args = seatArgs({ model: 'claude-sonnet', sessionId: ID, text: 'Owner: hello' });
  const at = (flag) => args[args.indexOf(flag) + 1];
  assert.equal(args[0], '-p'); assert.equal(args[1], 'Owner: hello');
  assert.equal(at('--model'), 'sonnet'); assert.equal(at('--effort'), 'high'); assert.equal(at('--session-id'), ID);
  assert.ok(args.includes('--safe-mode')); assert.ok(args.includes('--disable-slash-commands')); assert.ok(args.includes('--strict-mcp-config'));
  assert.equal(at('--setting-sources'), 'project'); assert.equal(at('--mcp-config'), '{"mcpServers":{}}');
  assert.equal(JSON.parse(at('--settings')).enabledPlugins['cc-plugin-agents-md@builtin'], false);
  assert.equal(at('--allowedTools'), 'Bash(node:*)'); assert.equal(at('--output-format'), 'stream-json'); assert.ok(args.includes('--verbose'));
  assert.ok(!args.includes('--bare'), '--bare never reads the existing login');
  const resumed = seatArgs({ model: 'claude-opus', sessionId: ID, resume: true, text: 'Yes' });
  assert.equal(resumed[resumed.indexOf('--resume') + 1], ID); assert.ok(!resumed.includes('--session-id'));
  assert.equal(resumed[resumed.indexOf('--model') + 1], 'opus');
  assert.throws(() => seatArgs({ model: 'gpt-6.1-terra', sessionId: ID, text: 'x' }));
  assert.throws(() => seatArgs({ model: 'claude-sonnet', sessionId: 'not-a-uuid', text: 'x' }));
});

test('a seat environment is exactly the login, path and isolation variables', () => {
  const cwd = '/fixture/run/setup-actor';
  const src = { HOME: '/h', PATH: '/bin', USER: 'u', LANG: 'C', ANTHROPIC_API_KEY: 'never', CLAUDE_CODE_OAUTH_TOKEN: 'never', CLAUDE_CODE_ENTRYPOINT: 'host', SOULS_HOME: '/never', SOULS_AWAY_TURN_ID: 'never', CLAUDECODE: '1' };
  const home = '/fixture/run/owner-one/.souls', bridgeBin = '/fixture/run/bridge-bin';
  const env = seatEnv({ cwd, src, home, bridgeBin });
  assert.equal(env.CLAUDE_CONFIG_DIR, '/h/.claude');
  assert.equal(seatEnv({ cwd, src: { ...src, SEAT_CONFIG_DIR: '/seat' }, home, bridgeBin }).CLAUDE_CONFIG_DIR, '/seat');
  assert.equal(env.CLAUDE_CODE_DISABLE_CLAUDE_MDS, '1'); assert.equal(env.CLAUDE_CODE_DISABLE_AUTO_MEMORY, '1');
  assert.equal(env.TMPDIR, join(cwd, 'tmp')); assert.equal(env.GIT_CEILING_DIRECTORIES, dirname(cwd));
  // A seat that skips eden.mjs still reaches only the fixture: the bridge shims first on PATH, the actor home as SOULS_HOME.
  assert.equal(env.PATH.split(':')[0], bridgeBin); assert.ok(env.PATH.endsWith('/bin')); assert.equal(env.SOULS_HOME, home);
  assert.ok(!('SOULS_AWAY_TURN_ID' in env));
  // The seat's Bash tool reads no user rc that could put the real CLI back first: zsh with an empty ZDOTDIR in the actor.
  assert.equal(seatEnv({ cwd, src: { ...src, SHELL: '/bin/bash' }, home, bridgeBin }).SHELL, '/bin/zsh'); assert.equal(env.ZDOTDIR, join(cwd, 'shell'));
  assert.throws(() => seatEnv({ cwd, src, bridgeBin })); assert.throws(() => seatEnv({ cwd, src, home }));
  for (const k of Object.keys(env)) assert.ok(['HOME', 'PATH', 'USER', 'LOGNAME', 'LANG', 'SHELL', 'ZDOTDIR', 'TMPDIR', 'CLAUDE_CONFIG_DIR', 'CLAUDE_CODE_DISABLE_CLAUDE_MDS', 'CLAUDE_CODE_DISABLE_AUTO_MEMORY', 'GIT_CEILING_DIRECTORIES', 'SOULS_HOME'].includes(k), k);
});

test('a seat folder holding instructions, settings or MCP config is refused before any model starts', () => {
  const out = outputFolder(join(ROOT, '.local/away', `seat-folder-${process.pid}`));
  try {
    writeFileSync(join(out, 'skill.md'), 'guide'); writeFileSync(join(out, 'eden.mjs'), '');
    assert.doesNotThrow(() => cleanFolder(out));
    for (const name of ['CLAUDE.md', 'AGENTS.md', 'CLAUDE.local.md', '.mcp.json', '.claude']) {
      const p = join(out, name);
      if (name === '.claude') mkdirSync(p); else writeFileSync(p, 'x');
      assert.throws(() => cleanFolder(out), new RegExp('instruction'));
      rmSync(p, { recursive: true, force: true });
    }
  } finally { rmSync(out, { recursive: true, force: true }); }
});

const init = { type: 'system', subtype: 'init', model: 'claude-sonnet-9-9', mcp_servers: [], skills: [], plugins: [], tools: ['Bash'], cwd: '/x' };
test('the seat check refuses loaded servers, skills, plugins, memory, hooks, the wrong family or an oversized first call', () => {
  assert.equal(seatCheck({ model: 'claude-sonnet', init, firstCallTokens: 1000, hookEvents: 0, ctxMax: 2000 }).ok, true);
  const builtin = { ...init, plugins: [{ name: 'cc-plugin-privacy', path: 'builtin', source: 'cc-plugin-privacy@builtin' }] };
  assert.equal(seatCheck({ model: 'claude-sonnet', init: builtin, firstCallTokens: 1000, hookEvents: 0, ctxMax: 2000 }).ok, true);
  for (const p of [{ name: 'cc-plugin-agents-md', path: 'builtin', source: 'cc-plugin-agents-md@builtin' }, { name: 'x', path: '/plugins/x', source: 'x@market' }])
    assert.equal(seatCheck({ model: 'claude-sonnet', init: { ...init, plugins: [p] }, firstCallTokens: 1000, hookEvents: 0, ctxMax: 2000 }).ok, false);
  for (const bad of [{ init: { ...init, mcp_servers: [{ name: 's' }] } }, { init: { ...init, skills: ['journal'] } }, { init: { ...init, plugins: [{ name: 'p' }] } },
    { init: { ...init, memory_paths: { auto: '/m' } } }, { hookEvents: 1 }, { init: { ...init, model: 'claude-opus-9' } }, { firstCallTokens: 5000 }, { init: null }])
    assert.equal(seatCheck({ model: 'claude-sonnet', init, firstCallTokens: 1000, hookEvents: 0, ctxMax: 2000, ...bad }).ok, false, JSON.stringify(bad));
  // The CLI may not report memory paths at all: that is recorded as unknown, never as clean.
  assert.deepEqual(seatCheck({ model: 'claude-sonnet', init, firstCallTokens: 1000, ctxMax: 2000 }).unknown, ['memory_paths']);
  assert.deepEqual(seatCheck({ model: 'claude-sonnet', init: { ...init, memory_paths: {} }, firstCallTokens: 1000, ctxMax: 2000 }).unknown, []);
  // A partial first-call count stays null and unknown, and still fails when the reported parts alone exceed the limit.
  const clean = { ...init, memory_paths: {} };
  const partial = seatCheck({ model: 'claude-sonnet', init: clean, firstCallTokens: null, firstCallKnown: 1500, ctxMax: 2000 });
  assert.equal(partial.ok, true); assert.deepEqual(partial.unknown, ['firstCallTokens']);
  assert.equal(seatCheck({ model: 'claude-sonnet', init: clean, firstCallTokens: null, firstCallKnown: 2500, ctxMax: 2000 }).ok, false);
});

// A stand-in for the CLI: prints a stream like `claude -p --output-format stream-json --verbose`.
function fakeClaude(out, { model = 'claude-sonnet-9-9', firstCall = 1200, hook = false, partialUsage = false, name = 'fake-claude.mjs' } = {}) {
  const file = join(out, name);
  const first = { input_tokens: firstCall - 200, cache_read_input_tokens: 100, ...(partialUsage ? {} : { cache_creation_input_tokens: 100 }), output_tokens: 3 };
  const rows = [
    ...(hook ? [{ type: 'system', subtype: 'hook_response', hook_name: 'SessionStart' }] : []),
    { ...init, model },
    { type: 'assistant', message: { usage: first, content: [{ type: 'text', text: 'done' }] } },
    { type: 'result', subtype: 'success', is_error: false, num_turns: 1, stop_reason: 'end_turn', session_id: ID, result: 'done', usage: { input_tokens: 7, cache_read_input_tokens: 20, cache_creation_input_tokens: 3, output_tokens: 9 } },
  ];
  writeFileSync(file, `#!${process.execPath}\nimport { writeFileSync } from 'node:fs';\nwriteFileSync(${JSON.stringify(join(out, 'fake-argv.json'))}, JSON.stringify({ argv: process.argv.slice(2), cwd: process.cwd(), env: process.env }));\nfor (const r of ${JSON.stringify(rows)}) console.log(JSON.stringify(r));\n`, { mode: 0o700 });
  return file;
}

test('a seat journals its stream and records the exact model id, its own start and end and its token counts', async () => {
  const out = outputFolder(join(ROOT, '.local/away', `seat-run-${process.pid}`));
  try {
    const cwd = join(out, 'actor'); mkdirSync(cwd);
    const home = join(out, 'home'), bridgeBin = join(out, 'bridge-bin'), launcher = join(out, 'launcher-bin');
    for (const d of [home, bridgeBin, launcher]) mkdirSync(d);
    // The seat's own CLI comes from the launcher's PATH, never from the bridge folder put first for the seat's commands.
    writeFileSync(join(bridgeBin, 'claude'), `#!/bin/sh\necho bridge-reached > ${JSON.stringify(join(out, 'bridge-reached'))}\nexit 1\n`, { mode: 0o700 });
    fakeClaude(out, { name: 'claude' }); writeFileSync(join(launcher, 'claude'), readFileSync(join(out, 'claude')), { mode: 0o700 });
    const base = { cwd, sessionId: ID, journal: join(out, 'journal'), home, bridgeBin, src: { HOME: out, PATH: `${launcher}:/usr/bin:/bin` } };
    const r = await runSeat({ ...base, model: 'claude-sonnet', text: 'Owner: hello', label: 'setup' });
    assert.ok(!existsSync(join(out, 'bridge-reached')));
    assert.equal(r.status, 'completed'); assert.equal(r.modelId, 'claude-sonnet-9-9'); assert.equal(r.sessionId, ID);
    assert.ok(r.startedAt <= r.endedAt); assert.equal(r.firstCallTokens, 1200); assert.deepEqual(r.check.unknown, ['memory_paths']);
    assert.deepEqual(r.usage, { tokensIn: 30, tokensOut: 9, input: 7, cacheRead: 20, cacheCreation: 3, output: 9 });
    const seen = JSON.parse(readFileSync(join(out, 'fake-argv.json'), 'utf8'));
    assert.equal(seen.cwd.endsWith('/actor'), true); assert.equal(seen.env.CLAUDE_CODE_DISABLE_CLAUDE_MDS, '1');
    assert.equal(seen.env.SOULS_HOME, home); assert.equal(seen.env.PATH.split(':')[0], bridgeBin);
    assert.ok(readFileSync(join(out, 'journal', 'setup.stream.jsonl'), 'utf8').includes('"subtype":"init"'));
    assert.equal(JSON.parse(readFileSync(join(out, 'journal', 'setup.seat.json'), 'utf8')).modelId, 'claude-sonnet-9-9');
    await assert.rejects(runSeat({ ...base, model: 'claude-sonnet', text: 'again', label: 'setup', executable: fakeClaude(out) }));
    await assert.rejects(runSeat({ ...base, home: undefined, model: 'claude-sonnet', text: 'x', label: 'no-home', executable: fakeClaude(out) }));
    const hooked = await runSeat({ ...base, model: 'claude-sonnet', text: 'x', label: 'hooked', executable: fakeClaude(out, { hook: true }) });
    assert.equal(hooked.status, 'failed'); assert.match(hooked.reason, /seat-not-clean/);
    const missing = await runSeat({ ...base, model: 'claude-opus', text: 'x', label: 'family', executable: fakeClaude(out) });
    assert.equal(missing.status, 'failed');
    const partial = await runSeat({ ...base, model: 'claude-sonnet', text: 'x', label: 'partial', executable: fakeClaude(out, { partialUsage: true }) });
    assert.equal(partial.firstCallTokens, null); assert.deepEqual(partial.check.unknown, ['memory_paths', 'firstCallTokens']);
    assert.equal(seen.env.ZDOTDIR, join(cwd, 'shell')); assert.deepEqual(readdirSync(join(cwd, 'shell')), []);
    // zsh's own completion cache is allowed (a resumed seat reuses the folder); a startup file is refused.
    writeFileSync(join(cwd, 'shell', '.zcompdump'), 'x');
    assert.equal((await runSeat({ ...base, model: 'claude-sonnet', text: 'x', label: 'cache', executable: fakeClaude(out) })).status, 'completed');
    // No zsh: refused before any journal, since another shell would ignore ZDOTDIR.
    await assert.rejects(runSeat({ ...base, model: 'claude-sonnet', text: 'x', label: 'no-shell', shell: join(out, 'no-zsh'), executable: fakeClaude(out) }), /seat shell .* is missing/);
    assert.ok(!existsSync(join(out, 'journal', 'no-shell.stream.jsonl')));
    writeFileSync(join(cwd, 'shell', '.zshrc'), 'x');
    await assert.rejects(runSeat({ ...base, model: 'claude-sonnet', text: 'x', label: 'rc', executable: fakeClaude(out) }), /shell/);
  } finally { rmSync(out, { recursive: true, force: true }); }
});

test('a wake request gets one fresh tagged actor and an atomic response; cancelled or expired requests start no seat', async () => {
  const out = outputFolder(join(ROOT, '.local/away', `seat-wake-${process.pid}`));
  try {
    const home = join(out, 'home'), queue = join(out, 'queue'), commandScope = join(out, 'actor-commands');
    mkdirSync(home); mkdirSync(queue);
    const client = join(out, 'client.mjs'), skill = join(out, 'skill.md'); writeFileSync(client, ''); writeFileSync(skill, 'guide');
    const bridgeBin = installBridge({ folder: join(out, 'bridge-bin'), home, queue, model: 'claude-sonnet' });
    writeFileSync(join(out, 'fixture-ready.json'), JSON.stringify({ model: 'claude-sonnet', owner: { home }, queue, client, skill, pkg: out, bridgeBin, commandScope, servedHashes: null }));
    const request = { schema: 'away-bridge-request/1', requestId: 'req-1', model: 'claude-sonnet', effort: 'high', home, prompt: 'Actual dispatcher prompt.', harness: 'claude',
      authority: { SOULS_AWAY_TURN_ID: 't', SOULS_AWAY_GENERATION: 'g' }, requestedAt: Date.now(), expiresAt: Date.now() + 60_000 };
    writeFileSync(join(queue, 'req-1.request.json'), JSON.stringify(request));
    const r = await serveRequest({ session: join(out, 'fixture-ready.json'), request: join(queue, 'req-1.request.json'), executable: fakeClaude(out), src: { HOME: out, PATH: '/bin' }, sessionId: ID });
    const response = JSON.parse(readFileSync(join(queue, 'req-1.response.json'), 'utf8'));
    assert.equal(response.requestId, 'req-1'); assert.equal(response.status, 'completed'); assert.equal(response.actor, ID); assert.equal(response.modelId, 'claude-sonnet-9-9');
    assert.equal(r.actor.folder, join(out, 'wake-req-1'));
    const seen = JSON.parse(readFileSync(join(out, 'fake-argv.json'), 'utf8'));
    assert.ok(seen.argv[1].startsWith('Actual dispatcher prompt.')); assert.ok(seen.argv[1].includes('node eden.mjs'));
    assert.equal(seen.env.SOULS_HOME, home); assert.equal(seen.env.PATH.split(':')[0], bridgeBin); assert.ok(!('SOULS_AWAY_TURN_ID' in seen.env));
    assert.ok(readFileSync(join(out, 'wake-req-1', 'eden.mjs'), 'utf8').includes('"SOULS_AWAY_TURN_ID":"t"'));
    writeFileSync(join(queue, 'req-2.request.json'), JSON.stringify({ ...request, requestId: 'req-2' }));
    writeFileSync(join(queue, 'req-2.cancelled.json'), '{}');
    await assert.rejects(serveRequest({ session: join(out, 'fixture-ready.json'), request: join(queue, 'req-2.request.json'), executable: fakeClaude(out), src: { HOME: out, PATH: '/bin' } }));
    writeFileSync(join(queue, 'req-3.request.json'), JSON.stringify({ ...request, requestId: 'req-3', expiresAt: Date.now() - 1 }));
    await assert.rejects(serveRequest({ session: join(out, 'fixture-ready.json'), request: join(queue, 'req-3.request.json'), executable: fakeClaude(out), src: { HOME: out, PATH: '/bin' } }));
    assert.ok(!existsSync(join(out, 'wake-req-2')) && !existsSync(join(out, 'wake-req-3')));
    await assert.rejects(serveRequest({ session: join(out, 'fixture-ready.json'), request: join(queue, 'req-1.request.json'), executable: fakeClaude(out), src: { HOME: out, PATH: '/bin' } }));
  } finally { rmSync(out, { recursive: true, force: true }); }
});
