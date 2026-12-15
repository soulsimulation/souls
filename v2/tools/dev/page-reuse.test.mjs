// #8388: a built page is reused while what it was built from keeps its bytes and its options; any change builds it again.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { configFiles, fresh, record } from './page-reuse.mjs';

const dir = mkdtempSync(join(tmpdir(), 'page-reuse-'));
after(() => rmSync(dir, { recursive: true, force: true }));

test('#8388: reused while its modules, its package and its options are as they were; built again when one changes', () => {
  const state = join(dir, 'state'), dist = join(dir, 'dist'), pkg = join(dir, 'pkg'), mod = join(dir, 'main.ts');
  for (const d of [state, dist, pkg]) mkdirSync(d, { recursive: true });
  writeFileSync(join(dist, 'index.html'), '<html></html>');
  writeFileSync(join(pkg, 'replica_bg.wasm'), 'wasm 1');
  writeFileSync(mod, 'export const a = 1;');
  const env = { V2_REPLICA_PKG: pkg }, opts = { env, state };
  assert.equal(fresh(dist, pkg, opts), false, 'no build recorded: build it');
  writeFileSync(join(state, 'inputs.json'), JSON.stringify([mod]));
  record(pkg, opts);
  assert.equal(fresh(dist, pkg, opts), true, 'nothing changed: reuse it');
  writeFileSync(mod, 'export const a = 2;');
  assert.equal(fresh(dist, pkg, opts), false, 'a module changed');
  record(pkg, opts);
  assert.equal(fresh(dist, pkg, opts), true);
  writeFileSync(join(pkg, 'replica_bg.wasm'), 'wasm 2');
  assert.equal(fresh(dist, pkg, opts), false, 'the replica package changed');
  record(pkg, opts);
  assert.equal(fresh(dist, pkg, { env: { ...env, V2_BODY_ASSETS: join(dir, 'bodies') }, state }), false, 'another option');
  rmSync(mod);
  assert.equal(fresh(dist, pkg, opts), false, 'a module gone');
  writeFileSync(mod, 'export const a = 2;');
  assert.equal(fresh(dist, pkg, opts), true);
  rmSync(join(dist, 'index.html'));
  assert.equal(fresh(dist, pkg, opts), false, 'no built page');
});

test('#8388: the config and what it imports are inputs, the bodies and kinds code it runs included', () => {
  const names = configFiles().map((f) => f.replace(/\\/g, '/'));
  for (const f of ['v2/web/vite.config.ts', 'v2/web/body-assets.ts', 'v2/web/kind-entries.ts', 'v2/web/src/changelog/page.ts', 'mars/viewer/engine/bodies/models.ts'])
    assert.ok(names.some((n) => n.endsWith(f)), f);
});
