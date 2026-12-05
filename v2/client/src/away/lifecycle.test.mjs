import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync, existsSync, readFileSync } from 'node:fs';
import { delimiter, dirname, join, resolve } from 'node:path';
import { EventEmitter } from 'node:events';
import { PassThrough } from 'node:stream';
import { once } from 'node:events';
import { dispatch, setMode, awayStatus } from './dispatcher.mjs';
import { awayCommand, awayServesOthers } from './away.mjs';
import { runAgent, taggedRequest } from './runner.mjs';
import { holdPresence } from './presence.mjs';
import { logWake, readLog, droppedLogRows } from './log.mjs';
import { readState, writeState } from './state.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
function home(t) { const h = mkdtempSync(join(root, 'lifecycle-')); t.after(() => rmSync(h, { recursive: true, force: true })); return h; }
function fixture(t) {
  const h = home(t), souls = ['s_a'], pending = [{ wakeId: 'w_a', kind: 'wake', reason: 'appointment', happenedAt: 0 }];
  let owner = false;
  const ask = async (_, req) => req.do === 'snapshot' ? { ok: true, ownerPresent: owner, pending } : req.do === 'claim' ? { ok: true, pending: pending.filter((w) => req.wakeIds.includes(w.wakeId)) } : { ok: true };
  return { home: h, souls, ask, monitor: false, present: () => { owner = true; } };
}
test('three spawned agents that exit unsuccessfully stop even owner-message retries', async (t) => {
  const f = fixture(t); await setMode(f, true);
  const script = join(f.home, 'failed-agent.mjs'); writeFileSync(script, 'process.exit(1);');
  const ask = async (s, req) => {
    const answer = await f.ask(s, req);
    if (answer.pending) answer.pending = answer.pending.map((w) => ({ ...w, kind: 'message' }));
    return answer;
  };
  let launches = 0;
  const run = (turn) => {
    launches++;
    return runAgent({ home: f.home, script: 'unused', command: { file: process.execPath, prefix: [script] }, harness: 'claude', turn });
  };
  for (let attempt = 1; attempt <= 3; attempt++) {
    assert.equal((await dispatch({ ...f, ask, run })).ok, false);
    assert.equal(readState(f.home).failedStarts, attempt);
  }
  assert.equal((await dispatch({ ...f, ask, run })).reason, 'three-failed-starts');
  assert.equal(launches, 3);
  const status = await awayStatus({ ...f, ask });
  assert.equal(status.restingReason, 'three-failed-starts');
  assert.equal(status.budget.deliveredLastHour, 0);
  const rows = readLog(f.home);
  assert.equal(rows.filter((r) => r.event === 'started').length, 3);
  assert.equal(rows.filter((r) => r.event === 'failed' && r.outcome === 'agent-turn-failed').length, 3);
  assert.equal(rows.at(-1).event, 'resting');
});
test('a successful subprocess resets consecutive agent failures', async (t) => {
  const f = fixture(t); await setMode(f, true);
  writeState(f.home, { ...readState(f.home), failedStarts: 2 });
  const script = join(f.home, 'successful-agent.mjs'); writeFileSync(script, 'process.exit(0);');
  await dispatch({ ...f, run: (turn) => runAgent({ home: f.home, script: 'unused', command: { file: process.execPath, prefix: [script] }, harness: 'claude', turn }) });
  assert.equal(readState(f.home).failedStarts, 0);
  assert.equal(readState(f.home).restingReason, null);
});
test('owner budget is shared across staggered Souls, persists across on/off; messages bypass it', async (t) => {
  const f = fixture(t); let time = 1000; const o = { ...f, now: () => time, run: async () => ({ ok: true }) }; await setMode(o, true);
  for (let i = 0; i < 4; i++) { time += 1000; assert.equal((await dispatch(o)).reason, 'completed'); }
  const blocked = await dispatch({ ...o, run: () => assert.fail('fifth wake turn') });
  assert.equal(blocked.reason, 'wake-budget-exhausted'); assert.equal((await awayStatus(o)).budget.deliveredLastHour, 4);
  await setMode(o, false); await setMode(o, true);
  assert.equal((await dispatch({ ...o, run: () => assert.fail('budget reset') })).reason, 'wake-budget-exhausted');
  const ask = async (s, r) => { const a = await f.ask(s, r); if (r.do === 'snapshot' || r.do === 'claim') a.pending = r.do === 'snapshot' ? [...a.pending, { wakeId: 'm_owner', kind: 'message', reason: 'owner asks' }] : [{ wakeId: 'm_owner', kind: 'message', reason: 'owner asks' }]; return a; };
  await dispatch({ ...o, ask, run: async (turn) => { assert.equal(turn.souls[0].pending[0].kind, 'message'); return { ok: true }; } });
});
test('returning owner aborts a running child; off removes job despite unavailable daemon', async (t) => {
  const f = fixture(t); await setMode(f, true);
  writeState(f.home, { ...readState(f.home), failedStarts: 2 });
  const script = join(f.home, 'standin.mjs'); writeFileSync(script, 'setInterval(() => {}, 1000);');
  const { spawn } = await import('node:child_process');
  const running = dispatch({ ...f, monitor: true, pollMs: 10, run: async (turn) => runAgent({ home: f.home, script: 'unused', command: process.execPath,
    harness: 'claude', turn, spawnAgent: (command, _args, opts) => spawn(command, [script], opts) }) });
  const until = Date.now() + 2000; while (!existsSync(join(f.home, 'away', 'child.json'))) { assert.ok(Date.now() < until); await new Promise((r) => setTimeout(r, 5)); }
  f.present(); assert.equal((await running).reason, 'owner returned');
  assert.equal(readState(f.home).failedStarts, 2);
  assert.equal(readState(f.home).restingReason, null);
  assert.equal(readLog(f.home).at(-1).event, 'cancelled');
  assert.equal(existsSync(join(f.home, 'away', 'child.json')), false);
  let removed = false;
  const result = await awayCommand(['off'], { ...f, ask: async () => { throw Object.assign(new Error('offline'), { code: 'offline' }); }, remove: async () => { removed = true; return { removed: true }; } });
  assert.equal(removed, true); assert.equal(result.ok, false); assert.equal(result.enabled, false);
});
test('presence hold renews while live and releases at EOF', async () => {
  const input = new PassThrough(), calls = []; let held;
  const ready = new Promise((r) => { held = r; });
  const promise = holdPresence({ input, renewMs: 5, leaseMs: 30, ask: async (r) => { calls.push(r); return { ok: true }; }, output: held });
  await ready; await new Promise((r) => setTimeout(r, 18)); input.end(); await promise;
  assert.equal(calls[0].do, 'claim'); assert.ok(calls.some((r) => r.do === 'renew')); assert.equal(calls.at(-1).do, 'release');
});
test('ownership tags cover all request kinds and fail closed on incomplete ownership', () => {
  for (const op of ['act', 'look', 'pending', 'ack', 'carry', 'receipt', 'now']) assert.deepEqual(taggedRequest({ op }, { SOULS_AWAY_TURN_ID: 't', SOULS_AWAY_GENERATION: 'g' }).away, { turnId: 't', generation: 'g' });
  assert.throws(() => taggedRequest({ op: 'act' }, { SOULS_AWAY_TURN_ID: 't' }), /ownership/);
});
test('review log bounds history and reports rotation without losing intention and turn identifiers', (t) => {
  const h = home(t);
  for (let i = 0; i < 1003; i++) logWake(h, { wakeId: `w_${i}`, intentionId: 'i', reason: 'owner appointment', happenedAt: 0 }, 'queued', { soul: 's_a', turnId: 't', now: i });
  const rows = readLog(h); assert.equal(rows.length, 1000); assert.equal(droppedLogRows(h), 3); assert.equal(rows[0].wakeId, 'w_3'); assert.equal(rows[0].intentionId, 'i'); assert.equal(rows[0].turnId, 't');
});
test('off kills a launched stand-in and waits for dispatcher ownership to end', async (t) => {
  const f = fixture(t); await setMode(f, true);
  const script = join(f.home, 'standin.mjs'); writeFileSync(script, 'setInterval(() => {}, 1000);');
  const { spawn } = await import('node:child_process');
  const running = dispatch({ ...f, monitor: true, pollMs: 10, run: async (turn) => runAgent({ home: f.home, script: 'unused', command: process.execPath,
    harness: 'claude', turn, spawnAgent: (command, _args, opts) => spawn(command, [script], opts) }) });
  const until = Date.now() + 2000;
  while (!existsSync(join(f.home, 'away', 'child.json'))) { assert.ok(Date.now() < until); await new Promise((r) => setTimeout(r, 5)); }
  const result = await awayCommand(['off'], { ...f, remove: async () => ({ removed: true }) });
  assert.equal(result.ok, true); assert.equal(result.removed, true); assert.equal(existsSync(join(f.home, 'away', 'turn.lock')), false);
  assert.match((await running).reason, /off/);
  assert.equal(readState(f.home).failedStarts, 0);
  assert.equal(readState(f.home).restingReason, null);
  assert.equal(readLog(f.home).at(-1).event, 'cancelled');
});
test('#5923: away status shows the job and its file, last and next turn, budget left, presence and bell; off says what it removed; others served are named', async (t) => {
  const f = fixture(t); let time = 10_000_000;
  const ask = async (_, req) => req.do === 'snapshot' ? { ok: true, ownerPresent: true, pending: [], bell: { url: 'https://agent.example/bell', state: 'registered', say: 'Registered. It rings https://agent.example/bell when a word is kept while this computer is away.' } } : { ok: true };
  const o = { ...f, ask, now: () => time, jobLoaded: async () => true };
  const off = await awayStatus(o);
  assert.deepEqual(off.job, { installed: false, platform: null, loaded: false });
  assert.equal(off.runs.say, 'none: away is off.');
  assert.match(off.summary[0], /^Away is the fallback \(recipe F\) for when your agent app is closed/); // K30
  assert.equal(off.summary[1], 'Installed: nothing. away on installs one job.');
  await setMode(o, true);
  writeState(f.home, { ...readState(f.home), job: { id: 'game.soul.away.x', platform: 'darwin', file: join(f.home, 'LaunchAgents', 'game.soul.away.x.plist') }, delivered: [time - 1000] });
  logWake(f.home, { wakeId: 'w_1', reason: 'appointment', happenedAt: 0 }, 'started', { soul: 's_a', turnId: 't1', now: time - 1000 });
  logWake(f.home, { wakeId: 'w_1', reason: 'appointment', happenedAt: 0 }, 'completed', { soul: 's_a', turnId: 't1', outcome: 'checked the stall', now: time - 500 });
  const on = await awayStatus(o);
  assert.deepEqual(on.job, { installed: true, id: 'game.soul.away.x', platform: 'darwin', scheduler: 'launchd', file: join(f.home, 'LaunchAgents', 'game.soul.away.x.plist'), loaded: true });
  assert.deepEqual({ hourLeft: on.budget.hourLeft, dayLeft: on.budget.dayLeft }, { hourLeft: 3, dayLeft: 23 });
  assert.deepEqual(on.runs, { last: new Date(time - 1000).toISOString(), lastOutcome: 'completed: checked the stall', next: null, say: 'the job checks each minute and starts a turn only when work waits.' });
  assert.match(on.summary[1], /^Installed: the launchd job game\.soul\.away\.x at .*game\.soul\.away\.x\.plist, loaded\.$/);
  assert.equal(on.summary[4], 'Budget left: 3 of 4 wake turns this hour, 23 of 24 today; owner messages are outside it.');
  assert.equal(on.summary[5], 'Cost cap: none set (away cost <tokens a day> sets one).');
  assert.equal(on.summary[6], 's_a: owner present, so no away turn starts; bell on: Registered. It rings https://agent.example/bell when a word is kept while this computer is away.');
  // The hour's budget spent: the next wake turn waits until the oldest of the hour's four is an hour old.
  writeState(f.home, { ...readState(f.home), delivered: [4, 3, 2, 1].map((k) => time - k * 1000) });
  assert.equal((await awayStatus(o)).runs.next, new Date(time - 4000 + 3_600_000).toISOString());
  // Retire and quit name the other Souls the job still serves; none, or away off, says nothing.
  assert.deepEqual(awayServesOthers(f.home, 's_a', ['s_a', 's_b']).servesOthers, ['s_b']);
  assert.equal(awayServesOthers(f.home, 's_a', ['s_a']), null);
  const result = await awayCommand(['off'], { ...o, remove: async () => ({ ok: true, removed: true, id: 'game.soul.away.x', platform: 'darwin', files: ['/example/game.soul.away.x.plist', '/example/launch.sh'] }) });
  assert.deepEqual(result.removedJob, { id: 'game.soul.away.x', platform: 'darwin' });
  assert.deepEqual(result.removedFiles, ['/example/game.soul.away.x.plist', '/example/launch.sh']);
  assert.match(result.say, /Removed: the job game\.soul\.away\.x from this computer's scheduler, and \/example\/game\.soul\.away\.x\.plist, \/example\/launch\.sh\.$/);
  assert.equal(awayServesOthers(f.home, 's_a', ['s_a', 's_b']), null, 'away off: nothing to say');
});
test('independent dispatcher processes share an atomic owner lock', async (t) => {
  const h = home(t); await setMode({ home: h, souls: [], ask: async () => ({ ok: true }) }, true);
  const { pathToFileURL } = await import('node:url'), { spawn } = await import('node:child_process');
  const module = new URL('./dispatcher.mjs', import.meta.url).href;
  const code = `import { dispatch } from ${JSON.stringify(module)};
const result = await dispatch({ home: process.env.SOULS_HOME, souls: ['s_a'], monitor:false,
ask: async (_,r) => r.do==='snapshot' ? {ok:true,pending:[{wakeId:'w',kind:'wake',reason:'due'}]} : r.do==='claim' ? {ok:true,pending:[{wakeId:'w',kind:'wake',reason:'due'}]} : {ok:true},
run: async () => { console.log('started'); await new Promise(r=>process.stdin.once('data',r)); return {ok:true}; } });
console.log(JSON.stringify(result));`;
  const script = join(h, 'dispatch.mjs'); writeFileSync(script, code);
  const start = () => spawn(process.execPath, [script], { env: { PATH: process.env.PATH, SOULS_HOME: h }, stdio: ['pipe', 'pipe', 'pipe'] });
  const first = start(); t.after(() => first.kill());
  await new Promise((ok) => first.stdout.once('data', ok));
  const second = start(); let out = ''; second.stdout.on('data', (s) => { out += s; });
  await once(second, 'exit'); assert.equal(JSON.parse(out).reason, 'turn-running');
  first.stdin.end('release\n'); await once(first, 'exit');
});
test('queue disappearance alone never completes a review; authoritative confirmation carries actual evidence', async (t) => {
  const f = fixture(t); await setMode(f, true); let released = false, evidence = false;
  const ask = async (s, req) => {
    if (req.do === 'release') { released = true; return { ok: true }; }
    const a = await f.ask(s, req);
    if (req.do === 'snapshot' && released) return { ok: true, pending: [], outcomes: evidence ? [{ wakeId: 'w_a', turnId: evidence,
      event: 'completed', outcome: 'checked appointment and walked there', action: { sequence: 7, verbs: ['walk'] }, receipt: { sequence: 7, phase: 'accepted' } }] : [] };
    return a;
  };
  await dispatch({ ...f, ask, run: async () => ({ ok: true }) });
  assert.equal(readLog(f.home).some((r) => r.event === 'completed'), false);
  assert.match(readLog(f.home).at(-1).outcome, /unknown|verified/);
  released = false;
  await dispatch({ ...f, ask, run: async (turn) => { evidence = turn.turnId; return { ok: true }; } });
  const row = readLog(f.home).at(-1); assert.equal(row.event, 'completed'); assert.equal(row.receipt.phase, 'accepted'); assert.deepEqual(row.action.verbs, ['walk']);
});
test('a scheduler-launched turn finds node and the owner PATH saved at away on, not the scheduler minimal PATH', async (t) => {
  const f = fixture(t);
  const on = await awayCommand(['on', '--harness', 'codex'], { ...f, script: 'cli.mjs', env: { PATH: '/owner/tools:/usr/bin' }, resolveHarness: () => '/owner/tools/codex', install: async () => ({ platform: 'darwin' }) });
  assert.equal(on.ok, true);
  let seen;
  const spawnAgent = (_file, _args, opts) => { seen = opts.env; const c = new EventEmitter(); setImmediate(() => { c.emit('spawn'); c.emit('exit', 0); }); return c; };
  const state = readState(f.home), turn = { turnId: 't_path', generation: state.generation, souls: [], signal: new AbortController().signal };
  // launchd and systemd user jobs start with a minimal PATH: an npm `#!/usr/bin/env node` harness and the turn's `node` commands need more.
  assert.equal((await runAgent({ home: f.home, script: 'cli.mjs', command: state.command, harness: 'codex', turn, env: { PATH: '/usr/bin:/bin:/usr/sbin:/sbin' }, spawnAgent })).ok, true);
  const dirs = seen.PATH.split(delimiter);
  assert.equal(dirs[0], dirname(process.execPath));
  assert.ok(dirs.includes('/owner/tools'));
  assert.equal(new Set(dirs).size, dirs.length);
});
test('a turn past its time limit is stopped and counts as a failed start', async (t) => {
  const f = fixture(t); await setMode(f, true);
  const script = join(f.home, 'stuck-agent.mjs'); writeFileSync(script, 'setTimeout(() => {}, 60_000);');
  const result = await dispatch({ ...f, run: (turn) => runAgent({ home: f.home, script: 'unused', command: { file: process.execPath, prefix: [script] }, harness: 'claude', turn, limitMs: 200 }) });
  assert.equal(result.ok, false); assert.equal(result.code, 'away-turn-time-limit');
  assert.equal(readState(f.home).failedStarts, 1);
  assert.equal(readLog(f.home).at(-1).outcome, 'away-turn-time-limit');
  assert.equal(existsSync(join(f.home, 'away', 'child.json')), false);
});
test('#5887: a turn\'s tokens, as Claude or Codex reports them, land on its end rows and in status per turn and per away hour', async (t) => {
  const { tokensOf, harnessArgs } = await import('./runner.mjs');
  assert.ok(harnessArgs('claude', 'p', 's').join(' ').includes('--output-format json'));
  assert.ok(harnessArgs('codex', 'p', 's').includes('--json'));
  // Claude's one result line (cache counted apart from input) and Codex's events (cached input inside input).
  const claude = JSON.stringify({ type: 'result', result: 'words never kept', total_cost_usd: 0.0123, usage: { input_tokens: 10, cache_read_input_tokens: 2000, cache_creation_input_tokens: 300, output_tokens: 90 } });
  assert.deepEqual(tokensOf([claude]), { input: 10, cached: 2000, cacheWrite: 300, output: 90, total: 2400, costUsd: 0.0123 });
  const codex = [JSON.stringify({ type: 'thread.started' }), JSON.stringify({ type: 'turn.completed', usage: { input_tokens: 5000, cached_input_tokens: 4000, output_tokens: 200 } })];
  assert.deepEqual(tokensOf(codex), { input: 5000, cached: 4000, output: 200, cacheWrite: 0, total: 5200 });
  assert.deepEqual(tokensOf([JSON.stringify({ msg: { type: 'token_count', info: { total_token_usage: { input_tokens: 7, cached_input_tokens: 0, output_tokens: 3 } } } })]).total, 10);
  assert.equal(tokensOf(['not json', '{"type":"result"}']), null);
  // A real harness process: it writes Claude's result as its last line, with no trailing newline.
  const f = fixture(t); let time = Date.parse('2026-12-04T06:00:00Z'); await setMode({ ...f, now: () => time }, true);
  const script = join(f.home, 'claude-agent.mjs'); writeFileSync(script, `process.stdout.write('{"type":"system"}\\n' + ${JSON.stringify(claude)});`);
  time += 30 * 60_000;
  await dispatch({ ...f, now: () => time, run: (turn) => runAgent({ home: f.home, script: 'unused', command: { file: process.execPath, prefix: [script] }, harness: 'claude', turn }) });
  const ended = readLog(f.home).filter((r) => r.event === 'completed' || r.event === 'failed');
  assert.equal(ended.length, 1); assert.equal(ended[0].tokens.total, 2400); assert.equal(JSON.stringify(readLog(f.home)).includes('words never kept'), false);
  // A second turn whose harness said nothing: counted as unreported, not as zero.
  writeFileSync(script, 'process.exit(0);');
  time += 5 * 60_000;
  await dispatch({ ...f, now: () => time, run: (turn) => runAgent({ home: f.home, script: 'unused', command: { file: process.execPath, prefix: [script] }, harness: 'claude', turn }) });
  const status = await awayStatus({ ...f, now: () => time, jobLoaded: async () => true });
  assert.deepEqual(status.tokens, { turns: 2, unreported: 1, perTurn: 2400, perAwayHour: 2400, lastHour: 2400, last24h: 2400, costUsd24h: 0.0123 });
  assert.ok(status.lines.some((l) => l.includes('turn tokens 2400')));
});
test('a Claude turn may run only this client, never node -e', async () => {
  const { harnessArgs, soulsCommand } = await import('./runner.mjs');
  const script = '/example/souls home/souls.mjs', args = harnessArgs('claude', 'prompt', script);
  const rules = args.filter((_, i) => args[i - 1] === '--allowedTools');
  assert.deepEqual(rules, [`Bash(${soulsCommand(script)}:*)`]);
  // A Bash rule `Bash(<prefix>:*)` allows a command that starts with its prefix.
  const allowed = (command) => rules.some((r) => command.startsWith(r.slice(5, -3)));
  assert.equal(allowed(`${soulsCommand(script)} look --soul s_a`), true);
  for (const command of ['node -e "process.exit(0)"', 'node /tmp/other.mjs', 'node --eval 1']) assert.equal(allowed(command), false, command);
});
