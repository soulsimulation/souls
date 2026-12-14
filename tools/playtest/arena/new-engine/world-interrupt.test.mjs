// #8262: a runner interrupted by a signal that ends it through a served run never reaches its own `finally`; the
// world it started (run.sh's process group, which outlives the runner) is stopped all the same.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { processesNaming } from '../../lib/served-run.mjs';

test('a runner interrupted through its served run leaves no world program running', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'world-int-'));
  try {
    const p = spawn(process.execPath, [join(import.meta.dirname, 'world-interrupt.fixture.mjs'), dir], { stdio: ['ignore', 'pipe', 'inherit'] });
    let text = '';
    p.stdout.on('data', (d) => { text += d; });
    const code = await new Promise((ok, no) => {
      p.on('exit', (c) => ok(c));
      const t = setInterval(() => { if (/^running$/m.test(text)) { clearInterval(t); p.kill('SIGINT'); } }, 50);
      setTimeout(() => { clearInterval(t); p.kill('SIGKILL'); no(new Error(`no world: ${text}`)); }, 60_000);
    });
    await new Promise((r) => setTimeout(r, 500));
    const left = processesNaming(dir);
    for (const { pid } of left) { try { process.kill(pid, 'SIGKILL'); } catch { /* gone */ } }
    assert.equal(code, 130, text);
    assert.deepEqual(left.map((x) => x.command), []);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
