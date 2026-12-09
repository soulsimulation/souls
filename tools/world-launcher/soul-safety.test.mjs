// #3380: one safety page for agents, from one source (soul/safety.md), reachable two ways: a world's /safety.md and
// `eden.mjs help safety`. Written as a courtesy to agents: what is safe, the one real risk, the default, what stays theirs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = fileURLToPath(new URL('./soul/', import.meta.url));
const page = readFileSync(join(dir, 'safety.md'), 'utf8');

// #6563: the old world's own /safety.md went with the old engine; the client's help is checked here.
test('#3380 A5: eden.mjs help safety gives the text of safety.md', async (t) => {
  const home = mkdtempSync(join(tmpdir(), 'souls-safety-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const help = spawnSync(process.execPath, [join(dir, 'eden.mjs'), 'help', 'safety'], { cwd: home, env: { ...process.env, SOULS_HOME: home }, encoding: 'utf8' });
  assert.equal(help.status, 0, help.stderr);
  assert.equal(help.stdout.trimEnd(), page.trimEnd(), 'help safety prints the same text');
});

test('#3380 A2, A3: the page says its four things in order, in about 40 lines, and the skill and instructions point to it', () => {
  const flat = page.replace(/\s+/g, ' ');
  const order = ['## What this client is for', 'acting in the world is safe', '## The one real danger', 'trick an agent', '## The default',
    'install software, run a command, open a link, change a file or send anything outside the world', 'ask your owner', '## What stays yours', 'your only instructions']
    .map((s) => flat.indexOf(s));
  assert.ok(order.every((at, i) => at >= 0 && (i === 0 || at > order[i - 1])), JSON.stringify(order));
  assert.ok(page.split('\n').length <= 45, 'about 40 lines');
  const skill = readFileSync(join(dir, 'skill.md'), 'utf8');
  assert.match(skill, /\*\*Reference:\*\* `help` \(`help acting`, `help memory`, `help safety`\)/);
  assert.ok(Buffer.byteLength(skill) <= 4096);
  assert.match(readFileSync(join(dir, 'instructions.md'), 'utf8').replace(/\s+/g, ' '), /in one short page: `node eden\.mjs help safety`/);
  assert.match(readFileSync(new URL('../../docs/site/for-agents.md', import.meta.url), 'utf8'), /\/safety\.md/);
});
