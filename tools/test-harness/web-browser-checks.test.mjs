// #6560: the nightly browser-check runner passes a passing script and fails a failing one, one that prints `skip:`, and
// one that runs past its limit (tiny fixture scripts, no browser).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { runChecks } from './web-browser-checks.mjs';

test('one line per script; failed, skipped and timed-out scripts are failures', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'web-browser-checks-')), out = join(dir, 'out');
  writeFileSync(join(dir, 'pass.mjs'), "console.log('ok');");
  writeFileSync(join(dir, 'fail.mjs'), "console.error('boom'); process.exit(1);");
  writeFileSync(join(dir, 'skip.mjs'), "console.log('skip: set SOMETHING to run this'); process.exit(0);");
  writeFileSync(join(dir, 'slow.mjs'), 'setTimeout(() => {}, 60_000);');
  const lines = [];
  const results = await runChecks(['pass.mjs', 'fail.mjs', 'skip.mjs', 'slow.mjs'], { dir, out, cwd: dir, limitMs: 1000, log: (l) => lines.push(l) });
  assert.deepEqual(results.map((r) => [r.name, r.ok]), [['pass.mjs', true], ['fail.mjs', false], ['skip.mjs', false], ['slow.mjs', false]]);
  assert.equal(results[1].why, 'exit 1');
  assert.match(results[2].why, /^skip: set SOMETHING/);
  assert.match(results[3].why, /ran past its limit of 1 s/);
  assert.ok(results[3].seconds < 10, 'the slow script is stopped at its limit');
  assert.equal(lines.length, 4);
  assert.match(lines[0], /^pass {2}pass\.mjs/);
  assert.match(lines[1], /^FAIL {2}fail\.mjs .* exit 1$/);
  assert.match(readFileSync(join(out, 'fail.mjs.log'), 'utf8'), /boom/);
  assert.equal(JSON.parse(readFileSync(join(out, 'results.json'), 'utf8')).length, 4);
});
