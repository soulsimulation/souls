// #8220: no process a served run started outlives it, with the pinned release's own client, as the worlds serve it.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { pinnedClient } from '../arena/new-engine/old-page.mjs';
import { processesNaming } from './served-run.mjs';

mkdirSync(join(REPO_ROOT, '.local'), { recursive: true });
const root = mkdtempSync(join(REPO_ROOT, '.local/served-run-')), served = join(root, 'served');
before(() => pinnedClient(served));
after(() => {
  for (const { pid } of processesNaming(root)) { try { process.kill(pid, 'SIGKILL'); } catch { /* gone */ } }  // a failed test leaves none either
  rmSync(root, { recursive: true, force: true });
});

/** The fixture in `mode`, sent `signal` once its clients run, and `running(clients)` called then with their pids.
 *  → {code, text, left: the processes naming its folder} */
async function runs(mode, signal = null, running = null) {
  const dir = join(root, `${mode}-${signal}${running ? '-held' : ''}`);
  mkdirSync(dir);
  const p = spawn(process.execPath, [join(import.meta.dirname, 'served-run.fixture.mjs'), mode, dir, served], { stdio: ['ignore', 'pipe', 'inherit'] });
  let text = '';
  p.stdout.on('data', (d) => {
    text += d;
    if (!/^running 2$/m.test(text)) return;
    if (running) { running(processesNaming(dir).filter((l) => l.command.includes('daemon.mjs')).map((l) => l.pid)); running = null; }
    if (signal) { p.kill(signal); signal = null; }
  });
  const code = await new Promise((ok) => p.on('close', ok));
  assert.match(text, /^running 2$/m, 'both seats\' clients ran');
  return { code, text, left: processesNaming(dir).map((l) => l.command) };
}

test('a run that passes leaves no client running', async () => {
  const { code, text, left } = await runs('pass');
  assert.deepEqual([code, left], [0, []], text);
  assert.doesNotMatch(text, /did not end on quit/, 'the client\'s own quit ended each');
});

test('a run that fails leaves no client running', async () => {
  const { code, text, left } = await runs('fail');
  assert.deepEqual([code, left], [1, []], text);
});

for (const [signal, exit] of [['SIGINT', 130], ['SIGTERM', 143]]) test(`a run interrupted by ${signal} leaves no client running`, async () => {
  const { code, text, left } = await runs('hold', signal);
  assert.deepEqual([code, left], [exit, []], text);
});

test('a client the sent command does not end is stopped by the pid its home records', async () => {
  const { code, text, left } = await runs('deaf');
  assert.deepEqual([code, left], [0, []], text);
  assert.equal(text.match(/did not end on quit; stopped by its pid/g)?.length, 2, text);
});

// #8262: seats told to the process's shared run (seat.mjs's pairSeat tells it each one), by a runner that never stops it.
test('a runner that throws and never stops its shared run leaves no client running', async () => {
  const { code, text, left } = await runs('shared-throw');
  assert.deepEqual([code, left], [1, []], text);
});

// #8619: the exit only signals the clients, and the process went before a slow one had ended. Each client is held
// stopped as the runner throws, so its TERM waits: one is let go after a moment and ends on it, one never is and is
// killed. The process ends after both.
test('a runner that throws waits for its clients to end, and kills one that does not', async () => {
  const held = [];
  const { code, text, left } = await runs('shared-throw', null, (pids) => {
    for (const pid of pids) process.kill(pid, 'SIGSTOP');
    held.push(...pids);
    setTimeout(() => { try { process.kill(held[0], 'SIGCONT'); } catch { /* gone */ } }, 300);
  });
  assert.equal(held.length, 2, text);
  assert.deepEqual([code, left], [1, []], text);
});

test('a runner with no signal handler of its own, interrupted, leaves no client running', async () => {
  const { code, text, left } = await runs('shared-hold', 'SIGINT');
  assert.deepEqual([code, left], [130, []], text);
});

test('a runner whose own signal handler exits leaves no client running', async () => {
  const { code, text, left } = await runs('shared-own', 'SIGTERM');
  assert.deepEqual([code, left], [3, []], text);
});

