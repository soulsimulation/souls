// #6555: Caddy serves /mars-assets/* from the blobs folder before the launcher, so the 0.158 release's cleaned static and
// campus manifests never went live. activate.sh now restages, after a production activation, every staged /mars-assets
// file the release changed (deploy/blobs-follow.mjs).
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { follow, stale } from './deploy/blobs-follow.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const STAGE = join(HERE, '../blobs/eden2-stage.mjs');
const sha = (b) => createHash('sha256').update(b).digest('hex');
const put = (f, b) => { mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, b); };

// a blobs root staged the way the host's was (eden2-stage.mjs: the legacy name a hardlink into the store), and a release
function setup() {
  const t = mkdtempSync(join(tmpdir(), 'blobs-follow-'));
  const root = join(t, 'blobs'), web = join(t, 'release/mars-web'), src = join(t, 'src');
  const staged = { 'static-manifest.json': '{"files":[],"sourcePath":"old"}', 'campus-manifest.json': '{"localPath":"old"}', 'draco/draco_decoder.js': 'decoder', 'only-staged.json': '{}' };
  const rows = Object.entries(staged).map(([r, b]) => { put(join(src, r), b); return `${sha(b)}\t/mars-assets/${r}\t${join(src, r)}`; });
  execFileSync(process.execPath, [STAGE], { input: rows.join('\n') + '\n', env: { ...process.env, BLOBS_ROOT: root }, stdio: ['pipe', 'ignore', 'inherit'] });
  put(join(web, 'static-manifest.json'), '{"files":[]}');
  put(join(web, 'campus-manifest.json'), '{"files":[1]}');
  put(join(web, 'draco/draco_decoder.js'), 'decoder');
  put(join(web, 'index.html'), '<html>');
  return { root, web, legacy: join(root, 'legacy/mars-assets'), staged };
}

test('a staged /mars-assets file the release changed is restaged from the release; the rest is left alone', () => {
  const { root, web, legacy, staged } = setup();
  // an old sidecar would be served in place of the new bytes to a client that accepts it
  put(join(legacy, 'static-manifest.json.br'), 'old br');
  const draco = statSync(join(legacy, 'draco/draco_decoder.js')).ino;
  assert.deepEqual(stale(web, root), ['campus-manifest.json', 'static-manifest.json']);
  assert.deepEqual(follow(web, root), ['campus-manifest.json', 'static-manifest.json']);
  for (const f of ['static-manifest.json', 'campus-manifest.json']) assert.equal(readFileSync(join(legacy, f), 'utf8'), readFileSync(join(web, f), 'utf8'), f);
  assert.equal(existsSync(join(legacy, 'static-manifest.json.br')), false, 'the stale sidecar is gone');
  // same bytes: untouched; a name the release lacks: untouched; the old bytes stay in the content-addressed store
  assert.equal(statSync(join(legacy, 'draco/draco_decoder.js')).ino, draco);
  assert.equal(readFileSync(join(legacy, 'only-staged.json'), 'utf8'), '{}');
  const old = staged['static-manifest.json'];
  assert.equal(readFileSync(join(root, 'assets', sha(old).slice(0, 2), sha(old) + '.json'), 'utf8'), old);
  // the new legacy name is the store's file for the new bytes
  const now = readFileSync(join(web, 'static-manifest.json'));
  assert.equal(statSync(join(legacy, 'static-manifest.json')).ino, statSync(join(root, 'assets', sha(now).slice(0, 2), sha(now) + '.json')).ino);
  assert.deepEqual(follow(web, root), [], 'a second run finds nothing to do');
});

test('--only keeps to the named files, and --dry-run names them and changes nothing', () => {
  const { root, web, legacy, staged } = setup();
  const run = (...a) => execFileSync(process.execPath, [join(HERE, 'deploy/blobs-follow.mjs'), web, '--root', root, ...a], { encoding: 'utf8' }).trim();
  assert.equal(run('--only', 'static-manifest.json', '--dry-run'), 'blobs-follow: {"dryRun":true,"stale":["static-manifest.json"]}');
  assert.equal(readFileSync(join(legacy, 'static-manifest.json'), 'utf8'), staged['static-manifest.json'], 'a dry run changes nothing');
  assert.equal(run('--only', 'static-manifest.json'), 'blobs-follow: {"restaged":["static-manifest.json"]}');
  assert.equal(readFileSync(join(legacy, 'static-manifest.json'), 'utf8'), '{"files":[]}');
  assert.equal(readFileSync(join(legacy, 'campus-manifest.json'), 'utf8'), staged['campus-manifest.json'], 'a name not asked for is left alone');
  // a folder that is not a release's mars-web is refused, so a wrong path never reads as "nothing stale"
  assert.throws(() => execFileSync(process.execPath, [join(HERE, 'deploy/blobs-follow.mjs'), join(web, 'none'), '--root', root], { stdio: 'pipe' }));
});

test('no blobs folder: nothing to follow', () => {
  const t = mkdtempSync(join(tmpdir(), 'blobs-follow-'));
  assert.deepEqual(follow(join(t, 'mars-web'), join(t, 'none')), []);
});

test('activate.sh follows the blobs after a production activation and after its rollback, never failing on it', () => {
  const sh = readFileSync(join(HERE, 'deploy/activate.sh'), 'utf8');
  assert.match(sh, /follow_blobs "\$REL"\necho "activated/);
  assert.match(sh, /follow_blobs "\$prev"\n {2}echo "rolled back/);
  assert.match(sh, /\[ "\$STAGE" = production \] \|\| return 0/);
  assert.match(sh, /blobs-follow\.mjs" "\$1\/mars-web" \|\| echo "WARNING/);
});
