// The `soul` repository's first tree (K36a, #6087): staged into a new temporary folder, which the test removes.
import { strict as assert } from 'node:assert';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, posix, relative } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { mapPath, movedFiles, rewrite, stage, WALK } from './stage.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const dir = mkdtempSync(join(tmpdir(), 'soul-stage-'));
after(() => rmSync(dir, { recursive: true, force: true }));   // this test's own folder
const out = join(dir, 'soul');
const staged = stage(out, { kitVersion: '2.1', kitSha256: 'ab'.repeat(32) });
const read = (f) => readFileSync(join(out, f), 'utf8');
const files = (d, base = d) => readdirSync(d, { withFileTypes: true })
  .flatMap((e) => e.isDirectory() ? files(join(d, e.name), base) : [relative(base, join(d, e.name))]);

test('paths keep their shape: the client to the root, the kit\'s files to kit/, what stays here to nothing', () => {
  assert.equal(mapPath('v2/client/src/cli/souls.mjs'), 'src/cli/souls.mjs');
  assert.equal(mapPath('v2/client/skill/SKILL.md'), 'skill/SKILL.md');
  assert.equal(mapPath('v2/tools/creator-eval/eval.mjs'), 'tools/creator-eval/eval.mjs');
  assert.equal(mapPath('packages/ground/src/index.ts'), 'kit/share/packages/ground/src/index.ts');
  assert.equal(mapPath('content/kinds/body/humanoid.json'), 'kit/share/content/kinds/body/humanoid.json');
  assert.equal(mapPath('v2/client/served/serve.mjs'), 'kit/share/v2/client/served/serve.mjs');
  assert.equal(mapPath('v2/target/wasm-load/pkg'), 'kit/lib');
  assert.equal(mapPath('v2/client/served/served.test.mjs'), null);
  assert.equal(mapPath('v2/client/test/compat/upgrade-compat.test.mjs'), null);
  assert.equal(mapPath('mars/engine/src/index.ts'), null);
});

test('a path joined onto a folder above the file is read from that folder', () => {
  const src = "const v2 = resolve(here, '../../..');\nconst CLI = join(v2, 'client/src/cli/souls.mjs');\nconst K = resolve(v2, '../content/kinds');\n" +
    "import { x } from '../../../tools/teardown/stop.mjs';\nconst gone = join(v2, 'tools/ops/release/release.sh');\n" +
    'const kind = (p) => new URL(`../../../../content/kinds/${p}.json`, import.meta.url);\n';
  const r = rewrite(src, 'v2/client/src/cli/x.test.mjs', 'src/cli/x.test.mjs', (p) => p === 'v2/tools/ops/release/release.sh');
  assert.match(r.text, /const v2 = resolve\(here, '\.\.\/\.\.'\);/);
  assert.match(r.text, /join\(v2, 'src\/cli\/souls\.mjs'\)/);
  assert.match(r.text, /resolve\(v2, 'kit\/share\/content\/kinds'\)/);
  assert.match(r.text, /from '\.\.\/\.\.\/kit\/share\/v2\/tools\/teardown\/stop\.mjs'/);
  assert.match(r.text, /new URL\(`\.\.\/\.\.\/kit\/share\/content\/kinds\/\$\{p\}\.json`/);
  assert.deepEqual(r.unresolved, ['v2/tools/ops/release/release.sh']);
});

test('the tree: every moved file, the files only `soul` has, and nothing that stays here', () => {
  const tree = new Set(files(out));
  for (const [, to] of movedFiles()) assert.ok(tree.has(to), to);
  for (const f of ['package.json', 'kit.pin.json', '.gitignore', 'AGENTS.md', 'README.md', 'LICENSE', 'tools/kit.mjs', 'tools/test.mjs',
    'tools/release.mjs', '.github/workflows/check.yml', '.github/workflows/release.yml', 'src/cli/souls.mjs', 'served/build.mjs',
    'served/loader.mjs', 'skill/SKILL.md', 'skills/creator.md', 'test/compat/released/2.36.2/eden.mjs.gz', 'tools/lib/is-main.mjs', ...WALK]) {
    assert.ok(tree.has(f), f);
  }
  for (const f of ['served/serve.mjs', 'served/served.test.mjs', 'test/compat/upgrade-compat.test.mjs', 'test/compat/frozen-world.mjs']) assert.ok(!tree.has(f), f);
  assert.equal(staged.files.length, tree.size);
  assert.ok(readdirSync(out).every((f) => f !== 'v2' && f !== 'kit'), 'no v2/ and no kit/ in the tree');
});

test('every relative import in the tree lands on a file of the tree or of the world kit', () => {
  const dangling = [];
  for (const f of files(out).filter((f) => /\.(mjs|ts)$/.test(f))) {
    for (const m of read(f).matchAll(/(?:\bfrom|\bimport)\s*\(?\s*['"](\.\.?\/[^'"]+)['"]/g)) {
      const p = posix.normalize(posix.join(posix.dirname(f), m[1]));
      const ok = p.startsWith('kit/share/') ? existsSync(join(ROOT, p.slice('kit/share/'.length))) : existsSync(join(out, p));
      if (!ok) dangling.push(`${f}: ${m[1]}`);
    }
  }
  // Known: imports of files that stay in Souls, each listed by the stage as unresolved; `soul` changes them after the move
  assert.deepEqual(dangling.sort(), [
    'src/carry/carry.test.mjs: ../../../../tools/playtest/arena/new-engine/strangers-policy.mjs',
    'src/creator/creator.test.mjs: ../../../web/src/sky/record.ts',
    'src/upgrade/upgrade.test.mjs: ../../test/compat/frozen-world.mjs',
    'tools/client-eval/acts.mjs: ../playtest/arena/new-engine/seat.mjs',
    'tools/client-eval/acts.mjs: ../playtest/arena/new-engine/world.mjs',
  ]);
  for (const d of dangling) assert.ok(staged.unresolved[d.split(':')[0]], `${d} is listed as unresolved`);
});

test('the package, the kit pin, the checks and the tagged build: no Rust anywhere', () => {
  const pkg = JSON.parse(read('package.json'));
  assert.equal(pkg.name, 'soul');
  assert.equal(pkg.version, undefined, 'the version is stamped by the tag');
  assert.deepEqual(Object.keys(pkg.dependencies), ['zod']);
  assert.equal(pkg.scripts.test, 'node tools/test.mjs');
  assert.equal(pkg.scripts.walk, 'node tools/test.mjs --walk');
  const pin = JSON.parse(read('kit.pin.json'));
  assert.equal(pin.version, '2.1');
  assert.equal(pin.url, 'https://github.com/soulsimulation/souls/releases/download/kit-2.1/souls-kit-2.1.tar.gz');
  const check = read('.github/workflows/check.yml'), release = read('.github/workflows/release.yml');
  for (const w of [check, release]) {
    assert.doesNotMatch(w, /cargo|rustup|wasm-bindgen/);
    assert.match(w, /node tools\/kit\.mjs fetch/);
    assert.match(w, /node tools\/test\.mjs\n/);
    assert.match(w, /node tools\/test\.mjs --walk/);
  }
  assert.match(check, /pull_request:/);
  assert.match(release, /tags: \['v\[0-9\]\+\.\[0-9\]\+\.\[0-9\]\+'\]/);
  assert.match(release, /node tools\/release\.mjs build --version "\$\{GITHUB_REF_NAME#v\}"/);
  assert.match(release, /gh release create "\$GITHUB_REF_NAME" --verify-tag/);
  assert.match(read('served/build.mjs'), /export const REPOSITORY = 'https:\/\/github\.com\/soulsimulation\/soul';/);
  assert.match(read('served/build.mjs'), /export const ENTRY = 'src\/cli\/souls\.mjs';/);
  assert.match(read('AGENTS.md'), /fake/);
  assert.equal(read('LICENSE'), readFileSync(join(ROOT, 'LICENSE'), 'utf8'));
});

test('a folder that is not empty is refused, and a kit pin needs both its version and its hash', () => {
  stage(join(dir, 'x'));
  assert.throws(() => stage(join(dir, 'x')), /is not empty/);
  assert.throws(() => stage(join(dir, 'y'), { kitVersion: '2.1' }), /go together/);
});
