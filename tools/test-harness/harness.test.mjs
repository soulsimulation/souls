import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../../', import.meta.url));
test('raw package results keep an earlier failure even when the last package passes', t => {
  const dir = mkdtempSync(join(tmpdir(), 'souls-package-harness-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  for (const p of ['world-compiler', 'generators', 'ground', 'kernel', 'engine-contract', 'protocol', 'engine-native', 'conformance']) {
    mkdirSync(join(dir, 'packages', p, 'src'), { recursive: true });
    writeFileSync(join(dir, 'packages', p, 'src', 'stub.test.ts'), `import test from 'node:test'; test('${p}', () => { ${p === 'world-compiler' ? "throw Error('retained failure')" : ''} });\n`);
  }
  const env = { ...process.env };
  delete env.NODE_TEST_CONTEXT;
  const r = spawnSync('bash', [join(root, 'tools/test-harness/package-suite.sh')], { cwd: dir, encoding: 'utf8', env });
  assert.equal(r.status, 1);
  assert.match(r.stdout, /not ok 1 - world-compiler/);
  assert.match(r.stdout, /retained failure/);
  assert.match(r.stdout, /## world-compiler exit=1/);
  assert.match(r.stdout, /## conformance exit=0/);
});

