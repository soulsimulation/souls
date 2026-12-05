import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, rmSync, symlinkSync } from 'node:fs';
import { join } from 'node:path';
import { outputFolder, ROOT } from './run.mjs';

test('the actual inbox session entrypoint and error handler never write through an escaping ancestor', () => {
  const out = outputFolder(join(ROOT, '.local/away', `inbox-entry-${process.pid}`));
  try {
    const external = join(out, 'external'), escape = join(out, 'escape');
    mkdirSync(external); symlinkSync(external, escape);
    const result = spawnSync(process.execPath, [join(ROOT, 'tools/playtest/away/session.mjs'), '--manifest', join(out, 'not-a-manifest.json'), '--out', join(escape, 'new-run'), '--kept-inbox'], { encoding: 'utf8' });
    assert.notEqual(result.status, 0);
    assert.equal(existsSync(join(external, 'new-run')), false, 'neither initial setup nor error handling may create rejected output');
  } finally { rmSync(out, { recursive: true, force: true }); }
});
