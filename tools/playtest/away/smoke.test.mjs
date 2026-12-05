import { test, mock } from 'node:test';
import { strict as assert } from 'node:assert';
import cp from 'node:child_process';
import { syncBuiltinESMExports } from 'node:module';
import { createHash } from 'node:crypto';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pinnedFixture } from './smoke.mjs';
import { outputFolder, ROOT } from './run.mjs';

test('served client and skill are required pins and either changed file refuses the fixture', () => {
  const out = outputFolder(join(ROOT, '.local/away', `served-pins-${process.pid}`));
  const revision = 'a'.repeat(40), hashes = {};
  try {
    for (const folder of ['bin', 'pkg', 'web', 'product', 'served']) mkdirSync(join(out, folder));
    const files = { worldd: 'bin/worldd', gatewayd: 'bin/gatewayd', directoryd: 'bin/directoryd', testworld: 'bin/testworld', 'assets-check': 'bin/assets-check', 'register-world': 'bin/register-world', replica: 'pkg/replica_bg.wasm', webIndex: 'web/index.html', productIndex: 'product/index.html', servedClient: 'served/eden.mjs', servedSkill: 'served/skill.md' };
    for (const [key, file] of Object.entries(files)) { writeFileSync(join(out, file), key); hashes[key] = createHash('sha256').update(key).digest('hex'); }
    writeFileSync(join(out, 'pkg/replica.js'), 'fixture');
    const manifest = join(out, 'fixture.json'), f = { schema: 'away-fixture/1', revision, checkout: out, bin: join(out, 'bin'), pkg: join(out, 'pkg'), web: join(out, 'web'), productWeb: join(out, 'product'), hashes };
    const save = () => writeFileSync(manifest, JSON.stringify(f)); save();
    // This unit fixture has no source checkout. Only source identity calls are
    // stubbed; file presence and every artifact digest use real filesystem data.
    const git = mock.method(cp, 'execFileSync', (command, args) => {
      assert.equal(command, 'git');
      if (args[0] === 'rev-parse') return revision;
      assert.equal(args[0], 'status'); return '';
    });
    syncBuiltinESMExports();
    try {
      assert.equal(pinnedFixture(manifest).revision, revision);
      for (const key of ['servedClient', 'servedSkill']) {
        writeFileSync(join(out, files[key]), 'changed');
        assert.throws(() => pinnedFixture(manifest), /served/i);
        writeFileSync(join(out, files[key]), key);
        const expected = hashes[key]; delete hashes[key]; save();
        assert.throws(() => pinnedFixture(manifest), /served/i);
        hashes[key] = expected; save();
      }
    } finally { git.mock.restore(); syncBuiltinESMExports(); }
  } finally { rmSync(out, { recursive: true, force: true }); }
});
