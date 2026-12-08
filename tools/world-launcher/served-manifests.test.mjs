// #6555: the host serves /mars-assets/ from a folder no release writes; deploy/served-manifests.mjs replaces the static
// and campus manifests there that carry a path key with the committed ones, and nothing else.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync, existsSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { restage, servedRoots } from './deploy/served-manifests.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const CLEAN = join(HERE, '../assets/mars-web');
const put = (f, b, mode) => { mkdirSync(dirname(f), { recursive: true }); writeFileSync(f, b, mode ? { mode } : undefined); };

function setup() {
  const t = mkdtempSync(join(tmpdir(), 'served-manifests-'));
  const etc = join(t, 'etc'), served = join(t, 'srv/souls-assets'), other = join(t, 'srv/other'), outside = join(t, 'elsewhere');
  put(join(etc, 'site.caddy'), `handle /mars-assets/* {\n  root * ${served}\n  file_server\n}\nhandle /x/* {\n  root * ${outside}\n}\n`);
  put(join(etc, 'unrelated.caddy'), `handle /y/* {\n  root * ${other}\n}\n`);
  put(join(served, 'static-manifest.json'), '{"files":[],"sourcePath":"a-device-folder"}', 0o640);
  put(join(served, 'static-manifest.json.br'), 'old br');
  put(join(served, 'campus-manifest.json'), '{"sourcePath":"a-device-folder","localPath":"a-device-folder"}');
  put(join(served, 'draco/draco_decoder.js'), 'decoder');
  for (const d of [other, outside]) put(join(d, 'static-manifest.json'), '{"sourcePath":"a-device-folder"}');
  return { t, etc, served, other, outside, allow: new RegExp(`^${join(t, 'srv')}/`) };
}

test('only a folder a /mars-assets rule names, inside the allowed tree, is served', () => {
  const { etc, served, allow } = setup();
  assert.deepEqual(servedRoots(etc, allow), [served]);
  assert.match('/srv/souls-mars-assets', /^\/srv\/(sim|souls)-[A-Za-z0-9._/-]*$/);
});

test('a dry run counts the keys and changes nothing; a real run replaces the two manifests and nothing else', () => {
  const { etc, served, other, outside, allow } = setup();
  const before = readFileSync(join(served, 'static-manifest.json'), 'utf8');
  assert.deepEqual(restage(CLEAN, { etc, allow, dry: true }).map((r) => [r.file.slice(served.length + 1), r.keys, r.replaced]), [['static-manifest.json', 1, false], ['campus-manifest.json', 2, false]]);
  assert.equal(readFileSync(join(served, 'static-manifest.json'), 'utf8'), before);
  assert.equal(restage(CLEAN, { etc, allow }).filter((r) => r.replaced).length, 2);
  for (const n of ['static-manifest.json', 'campus-manifest.json']) assert.equal(readFileSync(join(served, n), 'utf8'), readFileSync(join(CLEAN, n), 'utf8'), n);
  assert.equal(statSync(join(served, 'static-manifest.json')).mode & 0o777, 0o640, 'the mode is kept');
  assert.equal(existsSync(join(served, 'static-manifest.json.br')), false, 'the old sidecar is gone');
  assert.equal(readFileSync(join(served, 'draco/draco_decoder.js'), 'utf8'), 'decoder');
  for (const d of [other, outside]) assert.equal(readFileSync(join(d, 'static-manifest.json'), 'utf8'), '{"sourcePath":"a-device-folder"}', 'a folder not served is left alone');
  assert.deepEqual(restage(CLEAN, { etc, allow }).map((r) => [r.keys, r.replaced]), [[0, false], [0, false]], 'a second run finds nothing to do');
});

test('the command prints counts and a summary line; a source that carries a path key is refused', () => {
  const { t, etc, allow } = setup();
  const out = execFileSync(process.execPath, [join(HERE, 'deploy/served-manifests.mjs'), CLEAN, '--etc', etc, '--allow', allow.source, '--dry-run'], { encoding: 'utf8' });
  assert.match(out, /static-manifest\.json: 1 path keys, would be replaced\n/);
  assert.match(out, /served-manifests: \{"dryRun":true,"found":2,"stale":2,"replaced":0\}\n$/);
  assert.doesNotMatch(out, /a-device-folder/);
  put(join(t, 'bad/static-manifest.json'), '{"localPath":"x"}'); put(join(t, 'bad/campus-manifest.json'), '{}');
  assert.throws(() => restage(join(t, 'bad'), { etc, allow }), /carries a path key/);
});
