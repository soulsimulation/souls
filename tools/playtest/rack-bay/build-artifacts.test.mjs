import assert from 'node:assert/strict';
import test from 'node:test';
import {mkdtempSync, mkdirSync, writeFileSync, chmodSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {prebuiltArtifacts} from './build-artifacts.mjs';

test('joined runtime requires existing engine and replica artifacts without building them', () => {
  const scratch = fileURLToPath(new URL('../../../.local/', import.meta.url));
  const root = mkdtempSync(join(scratch, 'prebuilt-fixture-'));
  try {
    assert.throws(() => prebuiltArtifacts(root, {}));
    const bin = join(root, '.local/bin'), pkg = join(root, '.local/pkg');
    mkdirSync(bin, {recursive: true}); mkdirSync(pkg, {recursive: true});
    for (const name of ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check']) {
      writeFileSync(join(bin, name), 'fixture'); chmodSync(join(bin, name), 0o700);
    }
    assert.throws(() => prebuiltArtifacts(root, {bin, pkg}), /prebuilt/);
    writeFileSync(join(pkg, 'replica.js'), 'fixture');
    writeFileSync(join(pkg, 'replica_bg.wasm'), 'fixture');
    assert.deepEqual(prebuiltArtifacts(root, {bin, pkg}), {bin, pkg, pinnedArtifacts: true});
    chmodSync(join(bin, 'worldd'), 0o600);
    assert.throws(() => prebuiltArtifacts(root, {bin, pkg}), /prebuilt/);
  } finally { rmSync(root, {recursive: true, force: true}); }
});
