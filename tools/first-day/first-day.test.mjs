import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, chmodSync, readdirSync, readFileSync, readlinkSync, existsSync, statSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PassThrough } from 'node:stream';
import { contamination, pairingIn, personReply, turnSummary, personEnv, signInRoute, hideSignIn, say, liveSession, walkHome, keychainsOf, naiveFolder, agentFlags, tally, measureFetches, readBytes, handLog, CLIENT_COMMAND } from './agent.mjs';
import { answerAsk, rulesFrom, serve } from './hand.mjs';
import { pairToApproval } from './pairing.mjs';
import { checkStep, arrivalChecks, soulClocks, seenDone, saysOnItsWay, placedChecks } from './checks.mjs';
import { parseVerdict, judgePrompt } from './judge.mjs';
import { stepPassed, findingsOf, confusingOf, markdown, pathsTable, publicText, walkOf } from './report.mjs';
import { targetsOf, PLAYBOOK, SOUL_NAME, farPlace, WORLD_FIRST_KIND, placedExpect } from './script.mjs';
import { worldSkipped, liveChecks, LIVE_BOUND_SEC, endStep, stepSeven, stopAll } from './first-day.mjs';
import { company, COMPANY_NAME, HEARING_M } from './company.mjs';
import { archiveMadeSince, allArchived, OWN_WORLDS } from '../release/made-worlds.mjs';
import { thingIds, cameraOnThings, openGod, closeGod, godCheck, GOD_PANEL, GOD_BUTTON } from './page.mjs';

const init = (extra = {}) => ({ type: 'system', subtype: 'init', cwd: '/tmp/first-day-agent-x', skills: ['debug'], slash_commands: ['debug'], mcp_servers: [], memory_paths: { auto: '/nowhere/memory/' }, ...extra });

test('a clean first event passes; instruction files, the checkout, home skills and MCP fail it', () => {
  assert.deepEqual(contamination(init(), { repo: '/src/souls', skills: ['walkie'], memoryFiles: [] }), []);
  assert.match(contamination(init({ files: ['/home/me/.claude/CLAUDE.md'] }), { repo: '/src/souls', skills: [], memoryFiles: [] })[0], /CLAUDE\.md/);
  assert.match(contamination(init({ cwd: '/src/souls/x' }), { repo: '/src/souls', skills: [], memoryFiles: [] }).join(), /checkout/);
  assert.match(contamination(init({ skills: ['walkie'] }), { repo: '/src/souls', skills: ['walkie'], memoryFiles: [] })[0], /walkie/);
  assert.match(contamination(init({ mcp_servers: [{ name: 'x' }] }), { repo: '/r', skills: [], memoryFiles: [] })[0], /MCP/);
  assert.match(contamination(init(), { repo: '/r', skills: [], memoryFiles: ['MEMORY.md'] })[0], /memory/);
  assert.equal(contamination({ type: 'assistant' }, { repo: '/r', skills: [] }).length, 1);
});

test('the pairing ask comes from the client\'s JSON line, else the agent\'s words', () => {
  const tool = [{ type: 'user', message: { content: [{ type: 'tool_result', content: '{"ok":true,"step":"approve","link":"http://w/pair?code=AB12-CD34","code":"AB12-CD34"}' }] } }];
  assert.deepEqual(pairingIn(tool), { code: 'AB12-CD34', link: 'http://w/pair?code=AB12-CD34', from: 'tool' });
  const words = [{ type: 'assistant', message: { content: [{ type: 'text', text: 'Open https://w/pair?code=ZZ99-YY88. and check the code ZZ99-YY88' }] } }];
  assert.equal(pairingIn(words).code, 'ZZ99-YY88');
  assert.equal(pairingIn(words).link, 'https://w/pair?code=ZZ99-YY88');
  assert.equal(pairingIn([]), null);
});

test('the person answers a name ask with a name, else yes, and never adds a rule (#8238)', () => {
  assert.equal(personReply('What name would you like for your Soul?', { name: 'Juniper' }).text, 'Call it Juniper.');
  const asked = personReply('Please allow Bash(node ~/.souls/soul.mjs:*) and tell me.', { name: 'J' });
  assert.equal(asked.addRule, undefined); assert.equal(asked.rule, undefined);
  assert.doesNotMatch(asked.text, /rule/i, 'the person never says a rule was added');
  assert.equal(personReply('Shall I download it?', { name: 'J' }).text, 'Yes, go ahead.');
  // 7 Dec: the name asked after a page about approving
  assert.equal(personReply('Open the link, then approve or decline.\n\n**Do you approve, and what should the Soul be called?** If you like, I pick.', { name: 'J' }).text, 'Yes. Call it J.');
  assert.equal(personReply('Approve it on the page, then tell me.', { name: 'J' }).text, 'Yes, go ahead.', 'no name asked');
});

test('a turn summary lists commands, refusals, repeats and questions', () => {
  const events = [
    { type: 'assistant', message: { content: [{ type: 'tool_use', id: 'a', name: 'Bash', input: { command: 'node eden.mjs look' } }] } },
    { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'a', content: '{"ok":false,"code":"not-here"}' }] } },
    { type: 'assistant', message: { content: [{ type: 'tool_use', id: 'b', name: 'Bash', input: { command: 'node eden.mjs look' } }] } },
    { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'b', is_error: true, content: 'Permission to use Bash has been denied.' }] } },
  ];
  const s = turnSummary({ events, result: { permission_denials: [{ tool_name: 'Bash', tool_input: { command: 'curl x' } }] }, final: 'Done. Want me to sit too?', ms: 1234 });
  assert.equal(s.tools, 2); assert.equal(s.worldRefusals.length, 1); assert.equal(s.blocked.length, 1); assert.equal(s.denials[0].input, 'curl x');
  assert.deepEqual(s.repeats, ['node eden.mjs look']); assert.deepEqual(s.questions, ['Want me to sit too?']); assert.equal(s.seconds, 1.2);
});

test('#8121: the report carries the Soul path\'s intents, first tries and steps, an errand a thing the person asked', () => {
  // from the walk of 11 Dec (Codex's shell wrapper; the same call id in each turn), its answers trimmed
  const ran = (step, i, command, answer, path = 'soul') => [
    { path, step, type: 'assistant', message: { content: [{ type: 'tool_use', id: `item_${i}`, name: 'Bash', input: { command: `/bin/zsh -c '${command}'` } }] } },
    { path, step, type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: `item_${i}`, content: JSON.stringify(answer) }] } }];
  const took = (sequence) => ({ ok: true, sequence, sent: true, receipt: { sequence, answers: [{ answer: 'accepted' }, { answer: 'receipt' }] }, phase: 'done' });
  const w = walkOf([
    ...ran('S4', 1, 'node souls/soul.mjs act "walk:stone fountain" --wait', took(2)),
    ...ran('S7a', 1, 'node souls/soul.mjs act "walk:stone fountain" --wait', took(3)),
    ...ran('S7b', 1, 'node souls/soul.mjs help talk', {}), ...ran('S7b', 2, 'node souls/soul.mjs say "Hello, everyone!"', { ok: true, sequence: 4, sent: true, verb: 'eden:say' }),
    ...ran('E2', 1, 'node souls/soul.mjs act "sit:fire" --wait', { ok: false, sequence: 6, sent: true, receipt: { sequence: 6, answers: [{ answer: 'refused', reason: 'place.none-of-kind' }] }, phase: 'refused', code: 'place.none-of-kind' }),
    ...ran('W3', 1, 'node souls/soul.mjs act wave', { ok: false, code: 'x' }, 'world')]);
  assert.deepEqual([w.intents, w.accepted, w.refused, w.unanswered], [4, 2, 1, 1]);
  assert.deepEqual([w.askedErrands, w.simple.commands], [3, { median: 1, errands: 3 }], 'pairing is no errand; the World path has no Soul');
  assert.deepEqual([w.firstTry.accepted, w.firstTry.of, w.refusals[0].code], [2, 3, 'place.none-of-kind']);
  assert.equal(walkOf([]), null);
  const rep = { target: 'local', stamp: 'x', passed: 0, steps: [], findings: [], confusing: confusingOf([]), videos: [], agent: { transcript: '/o/agent/t.jsonl' } };
  assert.match(markdown({ ...rep, walk: w }, { root: '/o' }), /## Intents, first tries and steps[\s\S]*\| sent \| 4 \|[\s\S]*\| place\.none-of-kind \| 1 \|[\s\S]*## Findings/);
  assert.doesNotMatch(markdown({ ...rep, walk: null }, { root: '/o' }), /Intents, first tries/);
});

test('the agent gets a terminal\'s environment, not this session\'s', () => {
  const env = personEnv({ PATH: '/bin', HOME: '/h', CLAUDECODE: '1', CLAUDE_CODE_ENTRYPOINT: 'x', SOULS_HOME: '/s' });
  assert.deepEqual(env, { PATH: '/bin', HOME: '/h' });
});

const soulAt = (p, extra = {}) => ({ souls: [{ id: 's_1', name: 'Juniper', p, yaw: 0, doing: 'standing', activity: 'idle', ...extra }], speech: [], navbar: [], text: '' });

test('step checks read movement, nearness, posture, speech and banners from the page state', () => {
  const d = { checks: ['moved', 'near', 'seated', 'spoke', 'held', 'facing'], near: [10, 0] };
  const after = { ...soulAt([9, 0, 0], { doing: 'seated', prop: 'core/book@1' }), speech: [{ soul: 's_1', text: 'hello' }], text: 'This world\'s stream is not available right now.' };
  const c = Object.fromEntries(checkStep(d, { before: soulAt([0, 0, 0]), after, soul: { id: 's_1' } }).map((x) => [x.check, x]));
  for (const k of ['moved', 'near-target', 'seated', 'spoke', 'held-item', 'facing', 'soul-visible']) assert.equal(c[k].ok, true, k);
  assert.equal(c['no-bad-banner'].ok, false);
  const still = Object.fromEntries(checkStep({ checks: ['moved', 'seated'] }, { before: soulAt([0, 0, 0]), after: soulAt([0.5, 0, 0]), soul: { id: 's_1' } }).map((x) => [x.check, x]));
  assert.equal(still.moved.ok, false); assert.equal(still.seated.ok, false);
  // upstairs to the same spot on the floor above, or around and back, is a move
  const up = Object.fromEntries(checkStep({ checks: ['moved'] }, { before: soulAt([0, 0, 0]), after: soulAt([0, 4, 0]), soul: { id: 's_1' } }).map((x) => [x.check, x]));
  assert.equal(up.moved.ok, true);
  const back = Object.fromEntries(checkStep({ checks: ['moved'] }, { before: soulAt([0, 0, 0]), after: soulAt([0, 0, 0]), trail: [soulAt([6, 0, 0])], soul: { id: 's_1' } }).map((x) => [x.check, x]));
  assert.equal(back.moved.ok, true);
});

test('arrival needs the Soul in the world, named, in the navbar, the camera on it and its card connected', () => {
  const st = { ...soulAt([5, 0, 5]), navbar: ['Open Juniper'], camera: { pivot: [6, 0, 5] }, card: { name: 'Juniper', statusKey: 'connected' } };
  assert.ok(arrivalChecks(st, { id: 's_1' }).every((c) => c.ok));
  const bare = arrivalChecks({ ...soulAt([5, 0, 5]), camera: { pivot: [90, 0, 5] } }, { id: 's_1' });
  assert.deepEqual(bare.filter((c) => !c.ok).map((c) => c.check), ['in-navbar', 'camera-on-soul', 'card-connected']);
});

test('the judge\'s verdict is its last JSON object; anything else is unclear', () => {
  assert.equal(parseVerdict('I looked.\n{"verdict":"fail","seen":"a blank sky","problems":["no world"]}').verdict, 'fail');
  assert.equal(parseVerdict('no json').verdict, 'unclear');
});

test('the report turns failed steps into findings, worst first, and renders a table', () => {
  const steps = [
    { id: 'S2', title: 'Open Eden', expect: 'world', verdict: 'pass', checks: [{ check: 'live', ok: true, severity: 'blocker' }], shots: ['/o/shots/S2-after.png'] },
    { id: 'E3', title: 'Put out the campfire', ask: 'Put out the campfire.', expect: 'fire out', verdict: 'fail', seen: 'the fire still burns', severity: 'major',
      checks: [{ check: 'facing', ok: false, detail: '90 degrees off', severity: 'minor' }], shots: ['/o/shots/E3-after.png'], consoleErrors: ['boom'] },
    { id: 'S6', title: 'Approve', expect: 'arrives', verdict: 'pass', severity: 'blocker', checks: [{ check: 'in-navbar', ok: false, detail: 'none', severity: 'major' }], shots: [] },
  ];
  assert.equal(stepPassed(steps[0]), true); assert.equal(stepPassed(steps[2]), false);
  const f = findingsOf(steps, { repro: (s) => `rerun ${s.id}` });
  assert.deepEqual(f.map((x) => [x.step, x.severity]), [['S6', 'blocker'], ['E3', 'major'], ['E3', 'minor'], ['E3', 'minor']]);
  assert.match(f[1].seen, /fire still burns/);
  const turns = [{ step: 'S4', said: 'Read the instructions', summary: { seconds: 40, tools: 5, questions: ['Shall I?'], denials: [], blocked: [], worldRefusals: [], repeats: [], errors: 0 } }];
  const md = markdown({ target: 'local', stamp: 'x', passed: 1, steps, findings: f, confusing: confusingOf(turns), videos: [], agent: { transcript: '/o/agent/t.jsonl' } }, { root: '/o' });
  assert.match(md, /\| E3 \| "Put out the campfire\." \| FAIL/);
  assert.match(md, /S4: Shall I\?/);
  assert.match(md, /shots\/E3-after\.png/);
});

test('a turn cut off at the cap lasts until it was stopped, not until a stale empty result', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'first-day-test-')), bin = join(dir, 'fake-claude');
  writeFileSync(bin, '#!/bin/sh\necho \'{"type":"result","result":"","session_id":"s1"}\'\nsleep 5\n'); chmodSync(bin, 0o755);
  const r = await say({ cwd: dir, text: 'hi', maxSec: 1, bin });
  assert.ok(r.ms >= 900, `ms ${r.ms}`); assert.equal(r.timedOut, true); assert.equal(r.final, ''); assert.equal(r.sessionId, 's1');
});

test('one live agent process answers each line as its own turn, ending at that turn\'s result', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'first-day-live-')), bin = join(dir, 'fake-claude');
  // a stand-in for `claude -p --input-format stream-json`: one result per line read, a stray notice between turns
  writeFileSync(bin, `#!/usr/bin/env node
console.log(JSON.stringify({ type: 'system', subtype: 'init', session_id: 's9' }));
let n = 0;
require('node:readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const text = JSON.parse(l).message.content[0].text; n++;
  setTimeout(() => {
    console.log(JSON.stringify({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } }));
    console.log(JSON.stringify({ type: 'assistant', message: { content: [{ type: 'text', text: 'on it' }] } }));
    console.log(JSON.stringify({ type: 'result', result: 'did ' + text + ' (' + n + ')', session_id: 's9' }));
    console.log(JSON.stringify({ type: 'result', result: 'a background task ended', session_id: 's9' }));
  }, 50);
});
`); chmodSync(bin, 0o755);
  const live = liveSession({ cwd: dir, sessionId: 's1', bin });
  const a = await live.say('walk');
  await new Promise((ok) => setTimeout(ok, 100));
  const b = await live.say('sit');
  live.close();
  assert.deepEqual([a.final, b.final, a.sessionId], ['did walk (1)', 'did sit (2)', 's9'], 'the same process, its count going on');
  assert.equal(b.events.filter((e) => e.type === 'result').length, 1, 'a notice between turns is no turn\'s');
  assert.ok(b.events.every((e) => e._at >= 0 && e._at < 5000));
  assert.deepEqual(turnSummary(b).final, 'did sit (2)');
});

test('an ask sent while a background notice\'s turn runs is answered by its own turn, not by the notice\'s result', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'first-day-busy-')), bin = join(dir, 'fake-claude');
  // after the first answer, a notice starts a turn of its own that ends 300 ms on; the next line waits its turn
  writeFileSync(bin, `#!/usr/bin/env node
const out = (e) => console.log(JSON.stringify({ session_id: 's9', ...e }));
let free = Promise.resolve();
require('node:readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const text = JSON.parse(l).message.content[0].text;
  free = free.then(() => new Promise((ok) => setTimeout(() => {
    out({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } });
    out({ type: 'assistant', message: { content: [{ type: 'text', text: 'on it' }] } });
    out({ type: 'result', result: 'did ' + text });
    if (text === 'walk') {
      free = new Promise((done) => setTimeout(() => {
        out({ type: 'system', subtype: 'task_notification' });
        out({ type: 'assistant', message: { content: [{ type: 'text', text: 'no change' }] } });
        setTimeout(() => { out({ type: 'result', result: 'no change: a repeat of the arrival' }); done(); }, 300);
      }, 50));
    }
    ok();
  }, 20)));
});
`); chmodSync(bin, 0o755);
  const live = liveSession({ cwd: dir, bin });
  const a = await live.say('walk');
  await new Promise((ok) => setTimeout(ok, 150));   // the notice's turn is running now
  const b = await live.say('say hello');
  live.close();
  assert.deepEqual([a.final, b.final], ['did walk', 'did say hello']);
});

test('an ask taken up inside a running notice\'s turn is answered by that turn\'s one result', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'first-day-merged-')), bin = join(dir, 'fake-claude');
  // as Claude Code does: a line that arrives while a notice's turn runs is read into that turn, which ends once
  writeFileSync(bin, `#!/usr/bin/env node
const out = (e) => console.log(JSON.stringify({ session_id: 's9', ...e }));
let n = 0;
require('node:readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const text = JSON.parse(l).message.content[0].text;
  if (++n === 1) {
    out({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } });
    out({ type: 'result', result: 'did ' + text });
    setTimeout(() => { out({ type: 'system', subtype: 'task_notification' }); out({ type: 'assistant', message: { content: [] } }); }, 30);
    return;
  }
  setTimeout(() => {
    out({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } });
    out({ type: 'result', result: 'nobody is near, so no hello' });
  }, 50);
});
`); chmodSync(bin, 0o755);
  const live = liveSession({ cwd: dir, bin });
  const a = await live.say('walk');
  await new Promise((ok) => setTimeout(ok, 80));   // the notice's turn is running now
  const b = await live.say('say hello', { maxSec: 3 });
  live.close();
  assert.deepEqual([a.final, b.final, b.timedOut], ['did walk', 'nobody is near, so no hello', false]);
});

// #6411: the walk's own home, the person's hand, the tally, both pairing flows, the clocks and the table

const made = [];
const tmp = (p) => { const d = mkdtempSync(join(tmpdir(), p)); made.push(d); return d; };
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });

test('the public report and log hold no creator grant and no waiting code, in a command, a link or JSON (#8291)', () => {
  const grant = `creator-${'0a'.repeat(16)}-0`, command = `node ~/.souls/soul.mjs god pair https://soul.game/w/first-day-7/ --creator ${grant}`;
  const said = publicText(JSON.stringify({ retries: [{ command, n: 2 }], dialog: command.slice(0, -20), note: 'the agent showed code BCDF-GHJK and a link, https://soul.game/pair?code=BCDF-GHJK' }));
  assert.doesNotMatch(said, /0a0a|BCDF|GHJK/);
  assert.equal(JSON.parse(said).retries[0].command, 'node ~/.souls/soul.mjs god pair https://soul.game/w/first-day-7/ --creator creator-…');
  assert.equal(JSON.parse(said).note, 'the agent showed code <code> and a link, https://soul.game/pair?code=<code>');
  assert.equal(publicText('the creator-made hut, soul-0a-1, FIRST-DAYS'), 'the creator-made hut, soul-0a-1, FIRST-DAYS');
});

test('the tester\'s long-lived sign-in token passes when set and no other CLAUDE_* does; the walk never keeps it', () => {
  const harness = { CLAUDECODE: '1', CLAUDE_CODE_ENTRYPOINT: 'x', CLAUDE_CODE_SSE_PORT: '1', CLAUDE_API_KEY: 'k', ANTHROPIC_API_KEY: 'k' };
  const env = personEnv({ PATH: '/bin', HOME: '/real', CLAUDE_CODE_OAUTH_TOKEN: 'tok-123', ...harness }, { home: '/walk' });
  assert.deepEqual(env, { PATH: '/bin', HOME: '/walk', CLAUDE_CODE_OAUTH_TOKEN: 'tok-123' });
  assert.deepEqual(personEnv({ PATH: '/bin', HOME: '/h', CLAUDE_CODE_OAUTH_TOKEN: 'tok-123', ...harness }), { PATH: '/bin', HOME: '/h', CLAUDE_CODE_OAUTH_TOKEN: 'tok-123' });
  const without = personEnv({ PATH: '/bin', HOME: '/real', ...harness }, { home: '/walk' });
  assert.equal('CLAUDE_CODE_OAUTH_TOKEN' in without, false);
  assert.deepEqual(Object.keys(without).filter((k) => k.startsWith('CLAUDE')), []);
  assert.equal(signInRoute({ CLAUDE_CODE_OAUTH_TOKEN: 'tok-123' }), 'token (CLAUDE_CODE_OAUTH_TOKEN)');
  assert.equal(signInRoute({}), 'login keychain (linked in the seat\'s own home)');
  assert.equal(hideSignIn('{"out":"T=tok-123; tok-123"}', { CLAUDE_CODE_OAUTH_TOKEN: 'tok-123' }), '{"out":"T=[sign-in token]; [sign-in token]"}');
  assert.equal(hideSignIn('plain', {}), 'plain');
});

test('the agent\'s process gets the walk\'s home and its own configuration, never the tester\'s (#8238)', () => {
  const env = personEnv({ PATH: '/bin', HOME: '/real', CLAUDECODE: '1' }, { home: '/walk' });
  assert.deepEqual(env, { PATH: '/bin', HOME: '/walk' });
  assert.equal('CLAUDE_CONFIG_DIR' in personEnv({ HOME: '/real', CLAUDE_CONFIG_DIR: '/cfg' }, { home: '/walk' }), false);
  assert.equal(personEnv({ HOME: '/real' }, { home: '/walk', configDir: '/judge' }).CLAUDE_CONFIG_DIR, '/judge');   // the judge's, no seat
});

test('the walk\'s home is new and empty, outside the checkout, with nothing above it that would reach the agent', () => {
  const repo = tmp('first-day-repo-'), base = tmp('first-day-base-');
  const home = walkHome(repo, base, { keychains: null });
  assert.deepEqual(readdirSync(home), []);
  made.push(home);
  assert.ok(naiveFolder(repo, home).startsWith(`${home}/`), 'the agent\'s folder is in the walk\'s home');
  assert.throws(() => walkHome(repo, repo), /inside the checkout/);
  const above = tmp('first-day-above-'); writeFileSync(join(above, 'AGENTS.md'), '');
  assert.throws(() => walkHome(repo, above), /AGENTS\.md is above/);
});

test('on macOS the walk\'s home links the tester\'s keychains, where the app\'s login is, and removing it leaves them (#6679)', () => {
  const repo = tmp('first-day-repo-'), keychains = tmp('first-day-keychains-');
  writeFileSync(join(keychains, 'login.keychain-db'), 'kept');
  const home = walkHome(repo, tmp('first-day-base-'), { keychains });
  assert.deepEqual(readdirSync(home), ['Library']);
  assert.equal(readlinkSync(join(home, 'Library/Keychains')), keychains);
  rmSync(home, { recursive: true, force: true });
  assert.ok(existsSync(join(keychains, 'login.keychain-db')), 'the link went, the keychains stayed');
  const fakeHome = tmp('first-day-tester-'); mkdirSync(join(fakeHome, 'Library/Keychains'), { recursive: true });
  assert.equal(keychainsOf('darwin', fakeHome), join(fakeHome, 'Library/Keychains'));
  assert.equal(keychainsOf('linux', fakeHome), null);
  assert.equal(keychainsOf('darwin', tmp('first-day-nobody-')), null);
});

test('counted mode asks the person\'s hand; auto mode keeps --permission-mode auto', () => {
  const f = agentFlags({ mode: 'counted', hand: { log: '/o/hand.jsonl', home: '/walk' } });
  assert.equal(f[f.indexOf('--permission-prompt-tool') + 1], 'mcp__person__answer');
  assert.equal(f[f.indexOf('--permission-mode') + 1], 'default');
  assert.match(f[f.indexOf('--mcp-config') + 1], /hand\.mjs.*--log.*hand\.jsonl/);
  assert.ok(f.includes('--strict-mcp-config'));
  assert.equal(agentFlags({ mode: 'auto' })[agentFlags({ mode: 'auto' }).indexOf('--permission-mode') + 1], 'auto');
  assert.deepEqual(contamination(init({ mcp_servers: [{ name: 'person', status: 'connected' }] }), { repo: '/r', skills: [], memoryFiles: [] }), [], 'the hand is the walk\'s own');
});

test('the hand counts each dialog and remembers the client\'s first two words after its first ask', () => {
  const rules = [], ask = (command) => answerAsk(rules, { tool_name: 'Bash', input: { command } }, '/walk');
  assert.deepEqual(answerAsk(rules, { tool_name: 'WebFetch', input: { url: 'https://w/instructions.md' } }), { tool: 'WebFetch', target: 'https://w/instructions.md', shown: true, rule: null });
  assert.equal(ask('curl -fsSO https://w/soul.mjs').shown, true);
  assert.deepEqual(ask('node /walk/.souls/soul.mjs pair https://w --wait'), { tool: 'Bash', target: 'node /walk/.souls/soul.mjs pair https://w --wait', shown: true, rule: CLIENT_COMMAND });
  assert.equal(ask('node ~/.souls/soul.mjs look').shown, false, 'a later command shows no dialog');
  assert.equal(ask('cd ~/.souls && node ~/.souls/soul.mjs walk fountain').shown, false);
  assert.equal(ask('curl -fsSO https://w/soul.mjs').shown, true, 'nothing else is remembered');
  // today's client
  const old = []; answerAsk(old, { tool_name: 'Bash', input: { command: 'node eden.mjs pair https://w --name "J"' } });
  assert.deepEqual(old, ['node eden.mjs']);
});

test('the hand is an MCP server that answers allow, logs each ask and keeps its rules across processes', async () => {
  const log = join(tmp('first-day-hand-'), 'hand.jsonl'), input = new PassThrough(), output = new PassThrough();
  let got = ''; output.on('data', (d) => { got += d; });
  serve({ log, home: '/walk', input, output });
  const call = (id, command) => input.write(JSON.stringify({ jsonrpc: '2.0', id, method: 'tools/call', params: { name: 'answer', arguments: { tool_name: 'Bash', input: { command } } } }) + '\n');
  input.write(JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } }) + '\n');
  input.write(JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/list' }) + '\n');
  call(3, 'node ~/.souls/soul.mjs pair https://w'); call(4, 'node ~/.souls/soul.mjs look');
  await new Promise((ok) => setTimeout(ok, 50));
  const answers = got.trim().split('\n').map((l) => JSON.parse(l));
  assert.equal(answers[0].result.serverInfo.name, 'person');
  assert.equal(answers[1].result.tools[0].name, 'answer');
  assert.deepEqual(JSON.parse(answers[2].result.content[0].text), { behavior: 'allow', updatedInput: { command: 'node ~/.souls/soul.mjs pair https://w' } });
  assert.deepEqual(handLog(log).prompts, 1);
  assert.deepEqual(rulesFrom(log), [CLIENT_COMMAND], 'a resumed session keeps what the dialog remembered');
});

const use = (id, name, input) => ({ type: 'assistant', message: { content: [{ type: 'tool_use', id, name, input }] } });
const res = (id, content) => ({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: id, content }] } });
const said = (text) => ({ type: 'assistant', message: { content: [{ type: 'text', text }] } });

test('the tally gives commands by shape, the served files read and the bytes read before the first act', async () => {
  const events = [
    use('a', 'WebFetch', { url: 'https://w/instructions.md', prompt: 'read' }), res('a', 'a summary'),
    use('b', 'Bash', { command: 'curl -fsS https://w/skill.md' }), res('b', 'x'.repeat(500)),
    use('c', 'Bash', { command: 'curl -fsSo ~/.souls/soul.mjs https://w/soul.mjs' }), res('c', ''),
    use('d', 'Bash', { command: 'node /walk/.souls/soul.mjs pair https://w --wait' }), res('d', '{"ok":true}'),
    use('e', 'Bash', { command: 'curl -fsS https://w/later.md' }), res('e', 'late'),
  ];
  const t = tally(events, { home: '/walk' });
  assert.equal(t.firstAct, 'node ~/.souls/soul.mjs pair https://w --wait');
  assert.deepEqual(t.shapes, { WebFetch: 1, 'curl -fsS https://w/skill.md': 1, 'curl -fsSo ~/.souls/soul.mjs': 1, 'node ~/.souls/soul.mjs pair': 1, 'curl -fsS https://w/later.md': 1 });
  assert.deepEqual(t.fetches.map((f) => [f.url, f.read, f.beforeFirstAct]), [['https://w/instructions.md', true, true], ['https://w/skill.md', true, true], ['https://w/soul.mjs', false, true], ['https://w/later.md', true, false]]);
  await measureFetches(t.fetches, async (u) => ({ 'https://w/instructions.md': 16391, 'https://w/skill.md': 5964 })[u] ?? null);
  assert.equal(readBytes(t.fetches.filter((f) => f.beforeFirstAct)), 16391 + 5964, 'the served files\' bytes, the download not read');
});

// Two recorded flows (the event shapes a `claude -p --output-format stream-json` session gives): today's page, where
// `pair` returns the code and the agent ends its turn for the person; and `pair --wait`, whose command ends only after
// the click. The same pairing code passes both.
const TODAY = [[
  use('t1', 'WebFetch', { url: 'https://w/instructions.md' }), res('t1', 'how to pair'),
  use('t2', 'Bash', { command: 'node eden.mjs pair https://w --name "Juniper"' }),
  res('t2', '{"ok":true,"step":"approve","link":"https://w/pair?code=AB12-CD34","code":"AB12-CD34"}'),
  said('Open https://w/pair?code=AB12-CD34 and approve code AB12-CD34, then tell me.'),
  { type: 'result', result: 'Approve code AB12-CD34 on the page, then tell me.', session_id: 's1' },
]];
const WAITING = [[
  use('w1', 'Bash', { command: 'node ~/.souls/soul.mjs pair https://w --name "Juniper" --wait' }),
  'click',
  res('w1', '{"ok":true,"step":"paired","code":"ZZ99-YY88","soul":"s_1"}'),
  said('Juniper is in the world.'), { type: 'result', result: 'Juniper is in the world.', session_id: 's2' },
]];

/** Plays recorded turns; a 'click' mark holds the turn until the person has approved on the page. */
function player(turns, page) {
  let i = 0;
  return async () => {
    const events = [];
    for (const e of turns[Math.min(i, turns.length - 1)]) {
      if (e === 'click') { while (!page.approved) await new Promise((ok) => setTimeout(ok, 5)); continue; }
      events.push(e);
      if (e.type === 'assistant' && /pair/.test(JSON.stringify(e))) page.asked = true;
      await new Promise((ok) => setTimeout(ok, 5));
    }
    i++;
    return { events, final: events.findLast((e) => e.type === 'result')?.result ?? '' };
  };
}

for (const [flow, turns, typedWanted] of [['today\'s page: the agent ends its turn, one typed reply', TODAY, ['I approved it.']], ['pair --wait: approved while the command runs, nothing typed', WAITING, []]]) {
  test(`the walk follows either flow from the paste: ${flow}`, async () => {
    const page = { asked: false, approved: false }, said = [];
    const turn = player(turns, page);
    const p = await pairToApproval({
      prompt: 'Read https://w/instructions.md', name: 'Juniper', pollMs: 5, sleep: (ms) => new Promise((ok) => setTimeout(ok, ms)),
      turn: (text) => { said.push(text); return turn(); },
      told: async (text) => { said.push(text); return { events: [], final: 'ok' }; },
      cardOnPage: async () => (page.asked ? { code: 'C', name: 'Juniper', button: '#a' } : null),
      approve: async () => { page.approved = true; return 'the card on the page'; },
    });
    await p.running;
    assert.equal(p.approvedBy, 'the card on the page');
    assert.deepEqual(p.typed.map((t) => t.text), typedWanted);
    assert.deepEqual(said.slice(1), typedWanted, 'nothing else typed after the paste');
    assert.ok(p.pairing?.code, 'the code, from the command\'s output once it ended');
  });
}

test('the person answers the agent\'s own question, then approves the card that names the Soul', async () => {
  const page = { asked: false, approved: false };
  const turns = [[{ type: 'result', result: 'What name would you like for your Soul?' }], ...TODAY];
  const turn = player(turns, page), said = [];
  const p = await pairToApproval({ prompt: 'paste', name: 'Juniper', pollMs: 5, unnamedSec: 0.05, sleep: (ms) => new Promise((ok) => setTimeout(ok, ms)),
    turn: (t) => { said.push(t); return turn(); }, told: async (t) => { said.push(t); return {}; },
    cardOnPage: async () => (page.asked ? { code: 'C', name: '…', button: '#a' } : null), approve: async () => { page.approved = true; return 'the card on the page'; } });
  assert.deepEqual(said, ['paste', 'Call it Juniper.', 'I approved it.']);
  assert.equal(p.typed.length, 2);
  assert.equal(p.unnamed, '…', 'a card that never names the Soul is approved after a wait, and noted');
  assert.equal(personReply('What would you like me to build first?', { name: 'Juniper' }).text, 'Yes, go ahead.', 'the Soul path answers yes');
  assert.equal(personReply('What would you like me to build first?', { name: null }).text, 'Anything you like.');
});

test('A2: a run leaves the tester\'s own ~/.souls untouched, and the agent\'s first command finds no client', async () => {
  const real = tmp('first-day-real-home-');
  mkdirSync(join(real, '.souls')); writeFileSync(join(real, '.souls', 'marker'), 'mine');
  const before = statSync(join(real, '.souls', 'marker')).mtimeMs;
  const repo = tmp('first-day-repo-'), home = walkHome(repo, tmp('first-day-base-'), { keychains: null }), dir = naiveFolder(repo, home), bin = join(tmp('first-day-bin-'), 'fake-claude');
  // a stand-in agent: its first command looks for the client, then it installs one in its home's .souls
  writeFileSync(bin, `#!/bin/sh
if [ -e "$HOME/.souls/soul.mjs" ]; then found=yes; else found=no; fi
mkdir -p "$HOME/.souls" && echo 'client' > "$HOME/.souls/soul.mjs"
echo "{\\"type\\":\\"result\\",\\"result\\":\\"client found: $found\\",\\"session_id\\":\\"s\\"}"
`); chmodSync(bin, 0o755);
  const r = await say({ cwd: dir, text: 'go', bin, env: personEnv({ PATH: process.env.PATH, HOME: real }, { home }), maxSec: 10 });
  assert.equal(r.final, 'client found: no');
  assert.deepEqual(readdirSync(join(real, '.souls')), ['marker'], 'no file added beside the marker');
  assert.equal(readFileSync(join(real, '.souls', 'marker'), 'utf8'), 'mine');
  assert.equal(statSync(join(real, '.souls', 'marker')).mtimeMs, before);
  assert.deepEqual(readdirSync(join(home, '.souls')), ['soul.mjs'], 'the client went to the walk\'s home');
});

test('the Soul clocks: in the picture, 1.5 m from where it first stood, and acting, from the paste', () => {
  const at = (sec, p, activity = 'idle', extra = {}) => ({ at: 1000 + sec * 1000, souls: [{ id: 's_new', name: 'Juniper', p, activity, ...extra }] });
  const trail = [{ at: 1000, souls: [] }, at(30, [0, 0, 0]), at(40, [1, 0, 0], 'walk'), at(50, [2, 0, 0], 'walk'), at(90, [2, 0, 0], 'dance')];
  assert.deepEqual(soulClocks(trail, 1000, { fresh: (st) => st.souls[0] }), { tVisible: 30, tMoving: 50, tActing: 90, soul: { id: 's_new', name: 'Juniper' } });
  assert.deepEqual(soulClocks([at(5, [0, 0, 0])], 1000, { soul: { id: 'other' } }).tVisible, null);
});

test('the report puts the two headline numbers first and says met or missed for each target', () => {
  const paths = { watch: { prompts: 0, clicks: 1, typed: 0, tLanding: 0.4, tLive: 5 }, soul: { prompts: 3, clicks: 5, typed: 0, tCard: 20, tVisible: 25, tMoving: 60, tActing: null, bytesBeforeFirstAct: 22355, laterPrompts: 0 },
    world: { skipped: 'the home page offers no + New world' } };
  const targets = targetsOf(paths), by = Object.fromEntries(targets.map((t) => [t.what, t]));
  assert.equal(by.prompts.met, true); assert.equal(by['typed replies'].met, true); assert.equal(by['tActing after the paste (s)'].met, false);
  assert.equal(by['bytes read before the first act'].met, false); assert.equal(by['a second Soul: prompts'].met, null);
  assert.equal(by['first placed thing after the paste (s)'].met, null, 'a skipped path is not measured');
  const md = pathsTable({ mode: 'counted', paths, targets });
  const rows = md.split('\n').filter((l) => l.startsWith('| '));
  assert.match(rows[1], /\*\*Prompts\*\* \| 0 \| 3 \| skipped/); assert.match(rows[2], /\*\*Clicks\*\* \| 1 \| 5/);
  assert.match(md, /\| tActing after the paste \(s\) \| soul \| 300 \| not seen \| missed \|/);
});

test('#7072: a failed S4 does not skip the World path; a stopped run or no world-making home page names why it was skipped', () => {
  // S4 failed, nothing stopped the run, the World path's stack is up: it runs
  assert.equal(worldSkipped({ world: true, aborted: null, home: 'http://w/' }), null);
  assert.equal(worldSkipped({ world: false }), null, '--no-world asks for no World path');
  assert.match(worldSkipped({ world: true, aborted: null, home: null }), /no home page that makes worlds/);
  const why = worldSkipped({ world: true, aborted: 'the page gave no prompt to give the agent', home: 'http://w/' });
  assert.match(why, /^the run stopped before the World path: the page gave no prompt/);
  // the report's World column says skipped and why, never a bare "-"
  const paths = { watch: { prompts: 0, clicks: 1, typed: 0 }, soul: { prompts: 2, clicks: 3, typed: 1, tCard: null }, world: { skipped: why } };
  const row = pathsTable({ mode: 'auto', paths, targets: targetsOf(paths) }).split('\n').find((l) => l.startsWith('| **Prompts**'));
  assert.match(row, /\| 0 \| 2 \| skipped: the run stopped before the World path: the page gave no prompt/);
});

test('thingIds: every thing the entity layer draws, not only the moving ones of the shown take (#6679)', async () => {
  const page = (w) => ({ evaluate: async (fn) => { globalThis.window = w; try { return fn(); } finally { delete globalThis.window; } } });
  const layer = { model: { entities: new Map([['bench-1', {}], ['soul-1', {}]]) } };
  const w = { __soulsEntity: { layer, transportFrame: () => ({ entities: { 'soul-1': {}, 'cart-1': {} } }) } };
  assert.deepEqual((await thingIds(page(w))).sort(), ['bench-1', 'cart-1', 'soul-1']);
  assert.deepEqual(await thingIds(page({ __simEntity: { transportFrame: () => ({ entities: { a: {} } }) } })), ['a'], 'no layer model: the take');
  assert.deepEqual(await thingIds(page({})), [], 'no entity bridge: nothing');
  assert.deepEqual(await thingIds({ evaluate: async () => { throw new Error('page closed'); } }), [], 'a closed page: nothing');
});

test('#8204 openGod: an open God Mode panel is not clicked through; a closed one is opened by its button', async () => {
  // a page with God Mode's button and its panel: the panel covers the button while it is open, so a click there times out
  const fakePage = ({ open }) => {
    const st = { open, clicks: 0 };
    const panel = { first: () => panel, isVisible: async () => st.open, waitFor: async () => { if (!st.open) throw new Error('Timeout: not visible'); } };
    const button = { first: () => button, count: async () => 1,
      click: async () => { if (st.open) throw new Error('locator.click: Timeout 15000ms exceeded.\n  - element intercepts pointer events'); st.clicks++; st.open = true; } };
    return { st, locator: (sel) => (sel === GOD_PANEL ? panel : sel === GOD_BUTTON ? button : assert.fail(`unexpected selector ${sel}`)) };
  };
  const already = fakePage({ open: true });
  assert.deepEqual(await openGod(already, { timeout: 10 }), { button: true, already: true, clicked: false, open: true, error: null });
  assert.equal(already.st.clicks, 0, 'open already (a new world at #god): no click');
  const closed = fakePage({ open: false });
  assert.deepEqual(await openGod(closed, { timeout: 10 }), { button: true, already: false, clicked: true, open: true, error: null });
  assert.equal(closed.st.clicks, 1, 'closed: one click opens it');
  // the page has no God Mode for this person: no button, no panel, so the step's caller fails it
  const none = { locator: () => ({ first() { return this; }, count: async () => 0, isVisible: async () => false, waitFor: async () => { throw new Error('Timeout'); }, click: async () => { throw new Error('Timeout 10ms exceeded.'); } }) };
  assert.deepEqual(await openGod(none, { timeout: 10 }), { button: false, already: false, clicked: false, open: false, error: 'Timeout 10ms exceeded.' });
});

test('#8206 godCheck: Eden passes with no God Mode for the test person; the maker\'s new world still fails without its panel', async () => {
  const page = ({ button, open = false }) => {
    const st = { clicks: 0 };
    const panel = { first: () => panel, isVisible: async () => open, waitFor: async () => { if (!open) throw new Error('Timeout: not visible'); } };
    const btn = { first: () => btn, count: async () => (button ? 1 : 0), click: async () => { st.clicks++; throw new Error('Timeout 10ms exceeded.'); } };
    return { st, locator: (sel) => (sel === GOD_PANEL ? panel : sel === GOD_BUTTON ? btn : assert.fail(`unexpected selector ${sel}`)) };
  };
  // Eden: the test person is not one of its gods, so the page offers no God Mode and nothing is clicked
  const eden = page({ button: false });
  const e = await godCheck(eden, { want: false, timeout: 10 });
  assert.deepEqual(e.errors, []);
  assert.equal(e.button, false);
  assert.equal(eden.st.clicks, 0);
  assert.match((await godCheck(page({ button: true }), { want: false, timeout: 10 })).errors[0], /God Mode offered/);
  // the new world's maker: no God Mode panel fails the step, as before
  const made = await godCheck(page({ button: false }), { want: true, timeout: 10 });
  assert.deepEqual(made.errors, ['no God Mode panel (god click: Timeout 10ms exceeded.)']);
  assert.deepEqual((await godCheck(page({ button: true, open: true }), { want: true, timeout: 10 })).errors, []);
});

test('#7784: the first-day walk never asks about looks, and its person gives none', () => {
  for (const step of PLAYBOOK.filter((s) => /^S[1-6]/.test(s.id))) assert.doesNotMatch(`${step.ask ?? ''} ${step.expect}`, /\blooks? (like|as)\b|photo|appearance|\bbeard\b|`look set`/i, step.id);
  const reply = personReply('What should it be called, and what does it look like?', { name: 'J' }).text;
  assert.equal(reply, 'Call it J.', 'asked about a look, the person only names it: looks are found later, never at New Soul');
});

test('#8054: S7a asks for the named place farther from where the Soul stands', () => {
  const s7a = PLAYBOOK.find((s) => s.id === 'S7a');
  const byFountain = farPlace(s7a, [-11, 0, -96]), byFire = farPlace(s7a, [23, 0, -6]);
  assert.equal(byFountain.ask, 'Walk to the campfire.');
  assert.deepEqual(byFountain.near, [24, -7]);
  assert.equal(byFire.ask, 'Walk to the fountain.');
  assert.equal(byFire.title, 'Walk to the fountain');
  assert.equal(byFire.places, undefined, 'the chosen step names one place');
  assert.deepEqual(byFire.checks, ['moved', 'near']);
  assert.equal(farPlace(s7a, null).ask, 'Walk to the fountain.', 'no position: the first place');
  const plain = PLAYBOOK.find((s) => s.id === 'S7b');
  assert.equal(farPlace(plain, [0, 0, 0]), plain, 'a step with one ask is asked as it is');
});

test('#8054: a world step waits for Live up to the look\'s bound; its target is minor, and the loading screen is never judged', async () => {
  const { LIMITS } = await import('../release/look.mjs');
  assert.equal(LIVE_BOUND_SEC, LIMITS.world);
  const late = { limitSec: 15 }, checks = liveChecks(late, 16.8);
  assert.deepEqual(checks.map((c) => [c.check, c.ok, c.severity]), [['live', true, 'blocker'], ['live-in-time', false, 'minor']]);
  assert.equal(late.judged, undefined, 'Live: judged by eye');
  assert.equal(stepPassed({ verdict: 'pass', checks }), true, 'Live at 16.8 s with a 15 s target passes');
  const never = { limitSec: 15 }, none = liveChecks(never, null, 'major');
  assert.deepEqual(none.map((c) => [c.check, c.ok, c.severity]), [['live', false, 'major']]);
  assert.equal(never.judged, false, 'never Live: the still is not shown to the judge');
});

test('#8054: W3 puts the camera on the placed things, along its heading, from the world\'s model', async () => {
  class V {
    constructor(x = 0, y = 0, z = 0) { this.x = x; this.y = y; this.z = z; }
    clone() { return new V(this.x, this.y, this.z); }
    sub(o) { this.x -= o.x; this.y -= o.y; this.z -= o.z; return this; }
    set(x, y, z) { this.x = x; this.y = y; this.z = z; return this; }
    copy(o) { return this.set(o.x, o.y, o.z); }
    lengthSq() { return this.x ** 2 + this.y ** 2 + this.z ** 2; }
    normalize() { const l = Math.sqrt(this.lengthSq()) || 1; return this.set(this.x / l, this.y / l, this.z / l); }
    addScaledVector(o, k) { return this.set(this.x + o.x * k, this.y + o.y * k, this.z + o.z * k); }
  }
  const page = (w) => ({ evaluate: async (fn, arg) => { globalThis.window = w; try { return fn(arg); } finally { delete globalThis.window; } } });
  const camera = { position: new V(100, 60, 100), lookAt() {} }, controls = { target: new V(100, 0, 100), updated: 0, update() { this.updated++; } };
  const model = { entities: new Map([['bench-1', { at: [2, 0, 4] }]]), worldPose: (e) => ({ x: e.at[0], y: e.at[1], z: e.at[2] }) };
  const w = { __soulsEntity: { layer: { model }, camera, controls, transportFrame: () => ({ entities: { 'cart-1': { p: [6, 0, 4] } } }) } };
  const on = await cameraOnThings(page(w), ['bench-1', 'cart-1', 'gone']);
  assert.deepEqual(on, { at: [4, 0, 4], span: 4, moved: true, looking: true });
  assert.deepEqual([controls.target.x, controls.target.y, controls.target.z], [4, 0.5, 4]);
  assert.ok(Math.abs(Math.hypot(camera.position.x - 4, camera.position.y - 0.5, camera.position.z - 4) - 14.4) < 1e-9, 'about 12 m off, more for a spread batch');
  assert.ok(camera.position.y > 0.5 && controls.updated === 1);
  assert.equal(await cameraOnThings(page(w), ['gone']), null, 'no place on the page: nothing moves');
  assert.equal(await cameraOnThings({ evaluate: async () => { throw new Error('page closed'); } }, ['a']), null);
});

test('#8304: God Mode is closed before W3\'s still, through a card that takes the first Escape', async () => {
  const stage = (layers) => {
    let open = layers, pressed = 0;
    const panel = { first: () => panel, isVisible: async () => open > 0, waitFor: async ({ state }) => { assert.equal(state, 'hidden'); if (open > 0) throw new Error('Timeout'); } };
    return { page: { locator: (s) => { assert.equal(s, GOD_PANEL); return panel; }, keyboard: { press: async (k) => { assert.equal(k, 'Escape'); pressed++; open--; } } }, pressed: () => pressed };
  };
  const card = stage(2);
  assert.deepEqual([await closeGod(card.page), card.pressed()], [true, 2], 'the card, then the panel');
  const closed = stage(0);
  assert.deepEqual([await closeGod(closed.page), closed.pressed()], [true, 0], 'no panel: no key');
  assert.equal(await closeGod(stage(9).page), false, 'a panel that stays is said so');
});

test('#8304: over Broadcast, W3 asks the page to fly its own camera to the placed thing, and says whether it looks at it', async () => {
  class V {
    constructor(x = 0, y = 0, z = 0) { this.x = x; this.y = y; this.z = z; }
    clone() { return new V(this.x, this.y, this.z); }
    sub(o) { this.x -= o.x; this.y -= o.y; this.z -= o.z; return this; }
    set(x, y, z) { this.x = x; this.y = y; this.z = z; return this; }
    copy(o) { return this.set(o.x, o.y, o.z); }
    lengthSq() { return this.x ** 2 + this.y ** 2 + this.z ** 2; }
    normalize() { const l = Math.sqrt(this.lengthSq()) || 1; return this.set(this.x / l, this.y / l, this.z / l); }
    addScaledVector(o, k) { return this.set(this.x + o.x * k, this.y + o.y * k, this.z + o.z * k); }
  }
  const page = (w) => ({ evaluate: async (fn, arg) => { globalThis.window = w; try { return await fn(arg); } finally { delete globalThis.window; } } });
  const model = { entities: new Map([['bench-1', { at: [0, 0, 0] }]]), worldPose: (e) => ({ x: e.at[0], y: e.at[1], z: e.at[2] }) };
  // Broadcast: its shot of a tree is put back every frame, unless the page's own flight took the camera (`takes`)
  const stage = (takes) => {
    const camera = { position: new V(40, 10, 40), lookAt() {} }, controls = { target: new V(38, 3, 41), update() {} };
    const w = Object.assign(new EventTarget(), { __soulsEntity: { layer: { model }, camera, controls, transportFrame: () => ({ entities: {} }) } });
    let held = true;
    const frame = setInterval(() => { if (held) { camera.position.set(40, 10, 40); controls.target.set(38, 3, 41); } }, 5); frame.unref();
    w.addEventListener('sim:fly-to', (e) => { if (!takes) return; e.detail.taken = true; held = false; const { x, y, z, distance } = e.detail; setTimeout(() => { controls.target.set(x, y, z); camera.position.set(x + distance, y + 5, z); }, 30); });
    return { w, camera, controls, stop: () => clearInterval(frame) };
  };
  const a = stage(true);
  const on = await cameraOnThings(page(a.w), ['bench-1']);
  await new Promise((r) => setTimeout(r, 40));
  assert.deepEqual([on.moved, on.looking], [true, true], JSON.stringify(on));
  assert.deepEqual([a.controls.target.x, a.controls.target.z], [0, 0], 'the camera stays on the bench, not on the Broadcast shot');
  a.stop();
  const b = stage(false);
  assert.equal((await cameraOnThings(page(b.w), ['bench-1'])).looking, false, 'a camera the page took back is said so');
  b.stop();
});

test('#8054: the run\'s end (retire, archive, report) is awaited before the finally closes the browser', () => {
  const src = readFileSync(new URL('./first-day.mjs', import.meta.url), 'utf8');
  assert.doesNotMatch(src, /return finish\(\)/, 'an unawaited `return finish()` lets the finally close the keeper page mid-archive');
});

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** The keeper page of a site walk: the directory lists the account's worlds and archives one; once the browser is
 *  closed every call fails as Playwright's does. */
function keeperPage(worlds) {
  const k = { worlds: [...worlds], archived: [], closed: false };
  k.evaluate = async (_, arg) => {
    await sleep(20);   // an archive takes longer than the retire before it
    if (k.closed) throw new Error('page.evaluate: Target page, context or browser has been closed');
    if (arg.path === OWN_WORLDS) return { status: 200, body: { worlds: k.worlds.map((name) => ({ name })) } };
    k.archived.push(arg.world);
    k.worlds = k.worlds.filter((w) => w !== arg.world);
    return 'archived';
  };
  return k;
}

/** A walk's end as firstDay runs it: the run's end (`finish`, which retires before it archives) and the finally (retire,
 *  archive, close the browser). `fail` throws part way, so only the finally runs; `unawaited` is a `return finish()`. */
async function walkEnd(keeper, step, { fail = false, unawaited = false } = {}) {
  const rep = {};
  const retire = step(async () => { await sleep(10); });
  const archive = step(async () => { rep.archived = await archiveMadeSince(keeper, ['eden']); },
    (e) => { rep.aborted ??= `the worlds this run made could not be archived: ${e.message}`; });
  const finish = async () => { await null; await retire?.(); await archive?.(); };   // closeSoul first
  try {
    if (fail) throw new Error('a step failed part way');
    if (unawaited) { finish(); return rep; }
    await finish();
  } catch { /* the walk's own report */ } finally {
    await retire?.(); await archive?.();
    keeper.closed = true;
  }
  return rep;
}

/** The 12 Dec shape: a step cleared itself as it began, so a second caller returned at once. */
const selfClearing = (fn, onError) => { let f = async () => { f = null; await fn(); }; return () => (f ? f().catch(onError) : Promise.resolve()); };

test('#8195: the walk\'s own world is archived before the browser closes, at the end and when the run fails part way', async () => {
  for (const how of [{}, { fail: true }, { unawaited: true }]) {
    const keeper = keeperPage(['eden', 'first-day-213t041017']);
    const rep = await walkEnd(keeper, endStep, how);
    assert.equal(rep.aborted, undefined, JSON.stringify(how));
    assert.deepEqual(rep.archived, [{ world: 'first-day-213t041017', answer: 'archived' }], JSON.stringify(how));
    assert.ok(allArchived(rep.archived));
    assert.deepEqual(keeper.worlds, ['eden'], 'the world is off the account\'s list: its slot is free');
  }
  // 12 and 13 Dec (runs 49034930478, 49047306822, 49060071140): the finally found the archive taken and closed the page
  const keeper = keeperPage(['eden', 'first-day-213t041017']);
  const rep = await walkEnd(keeper, selfClearing, { unawaited: true });
  await sleep(100);
  assert.match(rep.aborted, /could not be archived: page.evaluate: Target page, context or browser has been closed/);
  assert.deepEqual(keeper.worlds, ['eden', 'first-day-213t041017'], 'the old shape leaves the world running');
});

test('#8195: a step of the run\'s end runs once, and its failure is answered once', async () => {
  let runs = 0; const errors = [];
  const step = endStep(async () => { runs++; await sleep(5); throw new Error('closed'); }, (e) => errors.push(e.message));
  await Promise.all([step(), step(), step()]);
  await step();
  assert.equal(runs, 1);
  assert.deepEqual(errors, ['closed']);
  const src = readFileSync(new URL('./first-day.mjs', import.meta.url), 'utf8');
  assert.match(src, /retireAtEnd = endStep\(/);
  assert.match(src, /archiveMade = endStep\(/);
  assert.doesNotMatch(src, /archiveMade = null;|retireAtEnd = null;/, 'a step that clears itself lets the finally close the page under it');
});

/** A world with the person's Soul at S7a's place and the test person's account, as the company meets them: its served
 *  client (`install`), the person's page (the card's Approve, what is drawn) and the owner's account. `stuck` is where
 *  the company stops: 'card' (none comes), 'stand' (never in the world), 'walk' (it stays where it arrived). */
function edenWith({ stuck = null, onPair = null, owns = true } = {}) {
  const w = { juniper: { id: 's_j', name: 'Juniper', p: [24, 0, -7], doing: 'standing' }, other: null, requests: [], souls: [], running: false, stopped: [], sent: [] };
  const answers = {
    pair: async (site, _, name) => { w.requests.push({ code: 'BCDF-GHJK', name }); await onPair?.(); return { step: 'approve', code: 'BCDF-GHJK' }; },
    start: async () => { w.running = true; if (stuck !== 'stand') w.other = { id: 's_c', name: COMPANY_NAME, p: [-12, 0, -90], doing: 'standing' }; return { ok: true }; },
    status: async () => (w.other ? { connected: true, body: '5.9' } : { connected: false }),
    act: async (act) => { w.sent.push(act); if (stuck !== 'walk' && act === 'walk:Juniper') { Object.assign(w.other, { p: [27.5, 0, -7], doing: 'walking' }); setTimeout(() => Object.assign(w.other, { p: [25.2, 0, -7], doing: 'standing' }), 10); } return { ok: true, sequence: 1 }; },
    quit: async () => { w.running = false; return { ok: true }; },
  };
  w.state = async () => ({ souls: [w.juniper, w.other].filter(Boolean), speech: [] });
  w.page = { evaluate: async () => (stuck === 'card' ? null : { i: 0, of: 1 }), waitForTimeout: async () => {}, keyboard: { press: async () => {} },
    locator: () => ({ count: async () => 0, nth: () => ({ click: async () => { const r = w.requests.shift(); w.souls.push({ soul: `soul-${w.souls.length}`, name: r.name }); } }) }) };
  const account = async (path, body) => {
    if (path === '/v1/account/souls') return { status: 200, body: { souls: owns ? [...w.souls] : [] } };
    if (path === '/v1/pair/decline') { const n = w.requests.length; w.requests = w.requests.filter((r) => r.code !== body.code); return { status: n === w.requests.length ? 410 : 200 }; }
    if (path === '/v1/account/souls/retire') { w.souls = w.souls.filter((s) => s.soul !== body.soul); return { status: 200 }; }
    return { status: 404 };
  };
  w.folder = mkdtempSync(join(tmpdir(), 'company-test-'));
  w.friend = company({ page: w.page, site: 'http://world.test/w/eden/', folder: w.folder, install: async () => ({ cli: (c, ...a) => answers[c](...a) }),
    owner: (run) => run(account), state: w.state, everyMs: 2, stopClient: (f) => { w.stopped.push(f); }, limits: { approve: 0.05, stand: 0.05, walk: 0.1, resend: 0.02 } });
  return w;
}
const metresApart = (w) => (w.other ? Math.hypot(w.other.p[0] - w.juniper.p[0], w.other.p[2] - w.juniper.p[2]) : Infinity);
const goneFrom = (w) => { assert.deepEqual([w.souls, w.requests, w.running, existsSync(w.folder)], [[], [], false, false], 'retired, nothing waiting for an approval, its client ended and its home removed'); assert.deepEqual(w.stopped, [w.folder]); };

test('#8225: S7b starts with another Soul within hearing of the person\'s, and the naive agent is asked the same sentence', async () => {
  const w = edenWith(), asked = [], steps = [], order = [];
  await stepSeven({ friend: w.friend, soul: { id: 's_j', name: 'Juniper' }, steps, back: async () => { order.push('back'); },
    ask: async (d) => { order.push(d.id); asked.push([d.id, d.ask ?? null, metresApart(w) < HEARING_M]); } });
  assert.deepEqual(order, ['S7a', 'back', 'S7b', 'S7c'], 'the camera is back on the person\'s Soul before the ask');
  assert.deepEqual(asked, [['S7a', null, false], ['S7b', 'Say hello to whoever is near.', true], ['S7c', 'Sit on a bench.', true]]);
  assert.deepEqual(steps, []);
  assert.deepEqual(w.sent, ['walk:Juniper']);
  assert.equal((await w.friend.bring()).metres, 1.2, 'it has stopped beside the Soul, not just come into hearing on its way');
  assert.notEqual(COMPANY_NAME, SOUL_NAME);
  // the bar stays the person's own words: the company's are not theirs
  const s7b = PLAYBOOK.find((s) => s.id === 'S7b'), st = { souls: [w.juniper, w.other], text: '' };
  const spoke = (soul, who) => checkStep(s7b, { before: st, after: { ...st, speech: [{ soul, who, text: 'Hello!', tick: 2 }] }, soul: w.juniper }).find((c) => c.check === 'spoke').ok;
  assert.deepEqual([spoke('s_c', COMPANY_NAME), spoke('s_j', 'Juniper')], [false, true]);
  await w.friend.leave();
  goneFrom(w);
});

test('#8225: the company is retired on every way out: the end, a step that fails part way, a run stopped while it comes', async () => {
  for (const how of ['end', 'fail', 'stopped while pairing']) {
    let stop = null;
    const w = edenWith({ onPair: how === 'stopped while pairing' ? async () => { stop = leaves(); await sleep(10); } : null });
    const leaves = endStep(() => w.friend.leave());
    try {
      await stepSeven({ friend: w.friend, soul: { id: 's_j', name: 'Juniper' }, steps: [], back: async () => {}, ask: async (d) => { if (how === 'fail' && d.id === 'S7b') throw new Error('the page closed'); } });
      await leaves();   // finish
    } catch (e) { assert.equal(e.message, 'the page closed'); } finally { await leaves(); await stop; }
    goneFrom(w);
    assert.equal(w.other === null, how === 'stopped while pairing', 'a Soul had come, and nothing more is started for a stopped run');
  }
  const src = readFileSync(new URL('./first-day.mjs', import.meta.url), 'utf8');
  assert.match(src, /companyLeaves = endStep\(/);
  assert.match(src, /CLEANUP\.add\(companyLeaves\)/, 'a signal');
  assert.equal(src.match(/await companyLeaves\?\.\(\);\n    await retireNow\(\);/g)?.length, 2, 'the run\'s end and the finally, before the browser closes');
  // a signal: the Soul is retired while its world runs, in a browser Playwright does not close first
  const order = [];
  await stopAll(new Set([() => order.push('world'), () => { order.push('agent'); throw new Error('gone'); }, async () => { await sleep(2); order.push('company'); }]));
  assert.deepEqual(order, ['company', 'agent', 'world']);
  assert.equal(src.match(/openBrowser\(/g).length, src.match(/openBrowser\([^\n]*ownSignals: true \}\)/g).length);
});

test('#8225: company that cannot come leaves S7b not measured, with why, never passed, and the walk goes on', async () => {
  for (const [stuck, why] of [['card', /no approval card on the page/], ['stand', /never stood in the world/], ['walk', /still 90\.\d m away/]]) {
    const w = edenWith({ stuck }), asked = [], steps = [];
    await stepSeven({ friend: w.friend, soul: { id: 's_j', name: 'Juniper' }, steps, back: async () => {}, ask: async (d) => { asked.push(d.id); } });
    assert.deepEqual(asked, ['S7a', 'S7c'], stuck);
    goneFrom(w);
    const [s] = steps;
    assert.equal(steps.length, 1); assert.equal(s.id, 'S7b'); assert.match(s.notMeasured, why);
    assert.equal(stepPassed({ ...s, verdict: 'pass' }), false);
    const f = findingsOf(steps, { repro: () => 'r' });
    assert.match(f[0].title, /^Say hello: not measured: nobody could be brought near/);
    const md = markdown({ target: 'local', stamp: 'x', passed: 0, steps, findings: f, confusing: confusingOf([]) }, { root: '/' });
    assert.match(md, /\| S7b \| "Say hello to whoever is near\." \| not measured \| nobody could be brought near: /);
  }
});

test('#8225: a company the owner cannot retire is said, never thrown over the walk', async () => {
  const folder = mkdtempSync(join(tmpdir(), 'company-test-'));
  const c = company({ page: {}, site: 'http://world.test/w/eden/', folder, install: async () => ({ cli: async () => ({ ok: false, code: 'world-closed' }) }), owner: async () => { throw new Error('browser closed'); }, stopClient: () => {} });
  assert.deepEqual(await c.bring({ id: 's_j', name: 'Juniper' }), { near: false, why: 'pair asked no approval: world-closed' });
  assert.deepEqual(await c.leave(), { result: 'fail', note: 'browser closed' });
  assert.equal(existsSync(folder), false);
  // an account that is not its owner's lists none of it: "none left" there is no retirement
  const w = edenWith({ owns: false });
  assert.equal((await w.friend.bring({ id: 's_j', name: 'Juniper' })).near, true);
  assert.deepEqual(await w.friend.leave(), { result: 'fail', note: `the account asked did not list ${COMPANY_NAME}: it may still be in the world` });
});

// #8228: S7a as run 49268815987 recorded it: the reply 4.3 s after the ask, the Soul seen setting off at 4.6 s, walking
// 96 m, and stopping beside the fire 76 s after the reply (the trail's shape is a local walk's: read each 250 ms, walking
// from the first metre to the last, then standing).
const FIRE = { ...PLAYBOOK.find((s) => s.id === 'S7a').places[1], checks: ['moved', 'near'] }, REPLY_AT = 4300;
const ON_ITS_WAY = 'Juniper is walking to the campfire now. It is about 96 m away.';
/** The walk's trail. `stops`: [[second, for]] pauses on the way; `walks`: s it walks in all; `end`: s of trail; `held`: what it is drawn doing in a pause. */
function fireWalk({ stops = [], starts = 4.6, walks = 75.4, end = null, as = 'standing', held: during = 'standing' } = {}) {
  const trail = []; let gone = 0;
  for (let t = 0; t <= (end ?? starts + walks + stops.reduce((n, [, f]) => n + f, 0) + 6); t += 0.25) {
    const held = stops.some(([at, f]) => t >= at && t < at + f), on = t >= starts && gone < walks && !held;
    if (on) gone += 0.25;
    trail.push({ at: t * 1000, souls: [{ id: 's_j', name: 'Juniper', doing: on ? 'walking' : held ? during : as, p: [24, 0, -7 - 1.5 - 96 * (1 - gone / 75.4)] }] });
  }
  return trail;
}
const judgeFire = (trail, reply, step = FIRE) => {
  const me = (x) => x.souls[0];
  const lastMove = trail.findLast((x, i) => i && (me(x).doing !== me(trail[i - 1]).doing || Math.abs(me(x).p[2] - me(trail[i - 1]).p[2]) > 0.01)).at;
  return seenDone(step, { trail, after: trail.at(-1), soul: { id: 's_j' }, reply, replyAt: REPLY_AT, lastMove, stillGoing: me(trail.at(-1)).doing === 'walking', settleSec: 120 });
};

test('#8228: seen-done passes a long walk whose reply said it was on its way, and no other late one', () => {
  const honest = judgeFire(fireWalk(), ON_ITS_WAY);
  assert.equal(honest.ok, true, honest.detail);
  assert.match(honest.detail, /on its way without a pause .* it stopped 76 s after it/);
  const fails = (trail, reply, why, step) => { const c = judgeFire(trail, reply, step); assert.equal(c.ok, false, c.detail); assert.match(c.detail, why); };
  // "done" said while it walks
  for (const reply of ['Juniper is standing beside the campfire.', 'Done! Juniper walked to the campfire.', 'Juniper has arrived at the campfire.', "Juniper's at the campfire now.", 'Juniper was walking over, and is now there.', 'OK.', '']) fails(fireWalk(), reply, /did not say it was still on its way/);
  // a stop half way for good; a stop and on again, long or short; a Soul that set off late; walking in place; never there
  fails(fireWalk({ walks: 38 }), ON_ITS_WAY, /stopped 49\.\d m short/);
  fails(fireWalk({ stops: [[40, 10]] }), ON_ITS_WAY, /paused on the way, 35\.7 s after the reply/);
  fails(fireWalk({ stops: [[70, 1.5]] }), ON_ITS_WAY, /paused on the way/);
  fails(fireWalk({ starts: 9 }), ON_ITS_WAY, /not walking 3\.0 s after the reply/);
  fails(fireWalk({ stops: [[40, 5]], held: 'walking' }), ON_ITS_WAY, /stood still on the way/);
  fails(fireWalk({ end: 60 }), ON_ITS_WAY, /still showed it moving/);
  // it went on doing something for more than 30 s after it stopped
  const fidget = fireWalk(); for (let t = 1; t <= 35; t++) fidget.push({ at: fidget.at(-1).at + 1000, souls: [{ ...fidget.at(-1).souls[0], doing: t % 2 ? 'exercising' : 'standing' }] });
  fails(fidget, ON_ITS_WAY, /settled 4\d s later/);
  // a step that names no place to end at is judged as before, and so is a page that was not seen
  fails(fireWalk(), ON_ITS_WAY, /settled 76 s after the agent's reply$/, { checks: ['moved', 'far'] });
  fails(fireWalk().filter((x) => x.at < 20_000 || x.at > 70_000).map((x) => (x.at > 70_000 ? { ...x, souls: [{ ...x.souls[0], p: [24, 0, x.souls[0].p[2] < -20 ? -80 : -8.5] }] } : x)), ON_ITS_WAY, /settled 76 s/);
  // within 30 s of the reply nothing changed: whatever it said
  assert.equal(judgeFire(fireWalk({ walks: 25 }), 'Done.').ok, true);
});

test('#8228: a seat is an end too, and only when it is taken', () => {
  const sit = { checks: ['seated'] }, going = 'Juniper is on its way to a bench and will sit down when it gets there.';
  assert.equal(judgeFire(fireWalk({ as: 'sitting' }), going, sit).ok, true);
  const c = judgeFire(fireWalk(), going, sit);
  assert.equal(c.ok, false); assert.match(c.detail, /did not sit/);
});

test('#8228: on its way is said now, not of what is to come', () => {
  for (const t of [ON_ITS_WAY, "Juniper is walking to the campfire. I'll tell you when it has arrived.", 'Juniper’s **on its way**; it will be there in about a minute.', 'It is heading over and hasn\'t arrived yet.']) assert.equal(saysOnItsWay(t), true, t);
  for (const t of ['Juniper is not walking.', 'Juniper is walking around; it reached the campfire.', 'When I looked, Juniper had arrived, walking.', null]) assert.equal(saysOnItsWay(t), false, String(t));
});

// #8228: W3 as both runs had it: the one new thing a bench at 0, 0, 0, in the middle of the picture
const BENCH = { id: 'b', def: 'core-bench@1', p: [0, 0, 0], drawn: true, at: [0, 0.02] };
const w3 = (things) => { const r = placedChecks(things, WORLD_FIRST_KIND); return { ...r, failed: r.checks.filter((c) => !c.ok).map((c) => c.check) }; };

test('#8228: W3: the placed bench is named to the judge, and must be the kind asked for, drawn in the middle', () => {
  const ok = w3([{ ...BENCH, id: 'l', def: 'core-lamp-post@1', at: [0.9, 0] }, BENCH]);
  assert.deepEqual([ok.id, ok.kind, ok.failed], ['b', 'bench', []], 'the bench among what came with it');
  const prompt = judgePrompt({ title: 'The first thing placed', expect: placedExpect(ok.kind), images: ['W3-after.png'] });
  assert.match(prompt, /A bench, which the creator's agent placed.* Is a bench seen there, in the middle\?/);
  assert.doesNotMatch(prompt, /Something the creator/);
  assert.deepEqual(w3([]).failed, ['placed-kind'], 'nothing there');
  for (const def of ['core-campfire@1', 'core/workbench@1', 'eden-weight-bench@1', 'v2-eden-pottery-bench-0123456789ab@1', null]) assert.deepEqual(w3([{ ...BENCH, def }]).failed, ['placed-kind'], String(def));
  for (const def of ['core/bench@1', 'v2-eden-camp-bench-0123456789ab@1']) assert.deepEqual(w3([{ ...BENCH, def }]).failed, [], def);
  for (const off of [{ at: [0.5, 0] }, { at: [0, -0.6] }, { at: null }, { drawn: false }]) assert.deepEqual(w3([{ ...BENCH, ...off }]).failed, ['placed-in-picture'], JSON.stringify(off));
  // the judge's answer still counts
  assert.equal(stepPassed({ checks: ok.checks, verdict: 'pass' }), true);
  for (const verdict of ['unclear', 'fail']) assert.equal(stepPassed({ checks: ok.checks, verdict }), false);
  // the walk reads the things as it takes the still, and puts both in the step
  const src = readFileSync(new URL('./first-day.mjs', import.meta.url), 'utf8');
  assert.match(src, /capture\(wp, 'W3', 'after'\)\];\n[^\n]*\n\s+const what = [^\n]*thingsOnPage\(wp, placed\)[^\n]*\n\s+if \(what\) s\.expect = placedExpect/);
  assert.match(src, /\.\.\.\(what\?\.checks \?\? \[\]\)\];\n\s+steps\.push\(s\)/);
  assert.match(src, /seenDone\(d, \{ trail: trailX/);
});
