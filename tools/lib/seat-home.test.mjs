// #8238 (from #8239): a live test seat starts as a newcomer's default, in a home of its own with an empty `~/.claude`;
// nothing of the tester's Claude Code settings reaches it. A fake `claude` on PATH records the HOME and the
// CLAUDE_CONFIG_DIR it was started with, while the tester's own configuration is set in this process. No model is run.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { assertNewcomer, testerSettingsIn } from './seat-home.mjs';
import { personEnv, say, walkHome } from '../first-day/agent.mjs';
import * as headless from '../playtest/arena/adapters/claude-headless.mjs';
import { episodeEnv } from '../client-eval/errands.mjs';

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });
const tmp = (p) => { const d = mkdtempSync(join(tmpdir(), p)); made.push(d); return d; };
const TESTER = { tester: '/people/tester', testerConfig: '/people/tester/.claude-seat' };

test('a seat whose HOME or CLAUDE_CONFIG_DIR is the tester\'s is refused; one in its own home is not', () => {
  assert.deepEqual(testerSettingsIn({ HOME: '/seats/seat-1' }, TESTER), []);
  assert.deepEqual(testerSettingsIn({ HOME: '/seats/seat-1', CLAUDE_CONFIG_DIR: '/seats/seat-1/.claude' }, TESTER), []);
  assert.match(testerSettingsIn({ HOME: '/people/tester' }, TESTER).join(), /HOME is the tester's/);
  assert.match(testerSettingsIn({ HOME: '/people/tester/walk' }, TESTER).join(), /HOME is the tester's/);
  assert.match(testerSettingsIn({ HOME: '/' }, TESTER).join(), /HOME is the tester's/);
  assert.match(testerSettingsIn({ HOME: '/seats/seat-1', CLAUDE_CONFIG_DIR: '/people/tester/.claude' }, TESTER).join(), /not its own ~\/.claude/);
  assert.match(testerSettingsIn({ HOME: '/seats/seat-1', CLAUDE_CONFIG_DIR: '/elsewhere' }, TESTER).join(), /not its own ~\/.claude/);
  assert.match(testerSettingsIn({}, TESTER).join(), /no HOME/);
  assert.throws(() => assertNewcomer({ HOME: homedir() }), /newcomer's default/);
});

test('first-day\'s seat environment: the walk\'s home and no config folder of the tester\'s', () => {
  const home = walkHome(tmp('seat-home-repo-'), tmp('seat-home-base-'));
  const env = personEnv({ ...process.env, CLAUDE_CONFIG_DIR: join(homedir(), '.claude') }, { home });
  assert.equal(env.HOME, home); assert.equal('CLAUDE_CONFIG_DIR' in env, false);
  assert.deepEqual(testerSettingsIn(env), []);
  assert.deepEqual(readdirSync(join(home)).filter((n) => n === '.claude'), []);   // nothing there yet: the app starts empty
});

test('the errand runner\'s seats get no config folder of the tester\'s', () => {
  const env = episodeEnv({ HOME: '/h', PATH: '/bin', SEAT_CONFIG_DIR: '/people/tester/.claude', CLAUDE_CONFIG_DIR: '/people/tester/.claude' }, true);
  assert.equal(env.CLAUDE_CONFIG_DIR, undefined);
});

/** A fake `claude` that records the HOME and CLAUDE_CONFIG_DIR it was started with, then ends its turn. */
function recordingClaude(dir) {
  const bin = join(dir, 'claude'), log = join(dir, 'env.jsonl');
  writeFileSync(bin, `#!/usr/bin/env node
const fs = require('node:fs'), path = require('node:path');
const home = process.env.HOME;
fs.appendFileSync(${JSON.stringify(log)}, JSON.stringify({ HOME: home, CLAUDE_CONFIG_DIR: process.env.CLAUDE_CONFIG_DIR ?? null,
  settings: fs.existsSync(path.join(home, '.claude', 'settings.json')) }) + '\\n');
const sid = process.argv[process.argv.indexOf('--session-id') + 1] || process.argv[process.argv.indexOf('--resume') + 1];
process.stdout.write(JSON.stringify({ type: 'system', subtype: 'init', session_id: sid }) + '\\n');
process.stdout.write(JSON.stringify({ type: 'result', subtype: 'success', session_id: sid, result: 'ok', usage: {} }) + '\\n');
`);
  chmodSync(bin, 0o755);
  return () => readFileSync(log, 'utf8').trim().split('\n').map((l) => JSON.parse(l));
}

test('the arena\'s seat (onboard, live battery, conference, director, errands, entry find): its own home, even when the tester\'s configuration is set', async () => {
  const dir = tmp('seat-home-headless-'), saved = { PATH: process.env.PATH, CLAUDE_CONFIG_DIR: process.env.CLAUDE_CONFIG_DIR };
  const seen = recordingClaude(dir);
  process.env.PATH = `${dir}:${saved.PATH}`; process.env.CLAUDE_CONFIG_DIR = join(homedir(), '.claude');
  const sid = `seat-home-${process.pid}`;
  try {
    await headless.turn({ cwd: dir, sessionId: sid, text: 'hello', maxWallSec: 20, resultGraceMs: 10, ctxMax: 0 });
    await headless.turn({ cwd: dir, sessionId: sid, resume: true, text: 'again', maxWallSec: 20, resultGraceMs: 10, ctxMax: 0 });
  } finally {
    process.env.PATH = saved.PATH;
    if (saved.CLAUDE_CONFIG_DIR == null) delete process.env.CLAUDE_CONFIG_DIR; else process.env.CLAUDE_CONFIG_DIR = saved.CLAUDE_CONFIG_DIR;
    made.push(headless.seatHomeFor(sid));
  }
  const [first, second] = seen();
  assert.equal(first.CLAUDE_CONFIG_DIR, null, 'the tester\'s CLAUDE_CONFIG_DIR never reaches a seat');
  assert.notEqual(first.HOME, homedir()); assert.ok(!first.HOME.startsWith(`${homedir()}/`));
  assert.equal(first.settings, false, 'the seat\'s ~/.claude holds no settings of anyone\'s');
  assert.equal(second.HOME, first.HOME, 'a resumed turn finds its session in the same home');
});

test('first-day\'s say refuses to start the real app on the tester\'s home', async () => {
  await assert.rejects(async () => say({ cwd: tmp('seat-home-say-'), text: 'hi', bin: 'claude', env: { PATH: '/bin', HOME: homedir() }, maxSec: 5 }), /newcomer's default/);
  assert.ok(existsSync(homedir()));
});
