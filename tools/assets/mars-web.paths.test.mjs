// node --test tools/assets/mars-web.paths.test.mjs
// MARS_WEB_OVERLAY=<dir> node --test tools/assets/mars-web.paths.test.mjs   (also every .json in a built overlay folder)
// #6555: the static and campus manifests the site serves at /mars-assets/ once carried a development machine's folder
// paths (keys sourcePath and localPath). They are committed, cleaned, in tools/assets/mars-web/ and copied into the
// release's overlay; this check fails on any device path in them, or in any JSON file of a built overlay.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { publicationFindings } from '../proof/publication.mjs';

const DIR = fileURLToPath(new URL('./mars-web/', import.meta.url));
export const REFUSED_KEYS = ['sourcePath', 'localPath'];

/** What is wrong with one served JSON value: a refused key anywhere, or a publication rule's finding. Never the values. */
export function servedJsonFindings(value) {
  const out = new Set();
  const visit = (v) => {
    if (Array.isArray(v)) v.forEach(visit);
    else if (v && typeof v === 'object') for (const [k, x] of Object.entries(v)) { if (REFUSED_KEYS.includes(k)) out.add(`key ${k}`); visit(x); }
  };
  visit(value);
  for (const f of publicationFindings(value, { denylist: [] })) out.add(f);
  return [...out];
}

const jsonFiles = (dir) => readdirSync(dir).flatMap((n) => {
  const p = join(dir, n), s = statSync(p);
  return s.isDirectory() ? jsonFiles(p) : n.endsWith('.json') ? [p] : [];
});

test('the committed static and campus manifests carry no device path', () => {
  const names = readdirSync(DIR).filter((n) => n.endsWith('.json')).sort();
  assert.deepEqual(names, ['campus-manifest.json', 'static-manifest.json']);
  for (const n of names) assert.deepEqual(servedJsonFindings(JSON.parse(readFileSync(join(DIR, n), 'utf8'))), [], n);
});

test('the check refuses the two path keys and a home-folder path in any string', () => {
  // a made-up user (placeholder words such as `someone` are skipped by the rules), joined at run time so no scanner
  // reads a home path in this source
  const home = (root, rest) => [root, 'marlowe', rest].join('/');
  const clean = JSON.parse(readFileSync(join(DIR, 'campus-manifest.json'), 'utf8'));
  assert.deepEqual(servedJsonFindings({ ...clean, sourcePath: 'viewer/public/browser/campus.glb' }), ['key sourcePath']);
  assert.deepEqual(servedJsonFindings({ files: [{ name: 'a.wasm', localPath: 'a.wasm' }] }), ['key localPath']);
  assert.ok(servedJsonFindings({ ...clean, source: home('/Users', 'mars/viewer/public/browser/campus.glb') }).length);
  assert.ok(servedJsonFindings({ files: [{ name: 'a.wasm', from: home('/home', 'draco/a.wasm') }] }).length);
  assert.ok(servedJsonFindings({ note: home('~', 'draco/a.wasm').replace('~/', '~') }).length);
});

const overlay = process.env.MARS_WEB_OVERLAY;
test('every JSON file in the built overlay carries no device path', { skip: !overlay && 'MARS_WEB_OVERLAY not set' }, () => {
  const files = jsonFiles(overlay);
  assert.ok(files.length >= 2, 'the overlay holds the two manifests');
  const bad = files.map((p) => [p.slice(overlay.length + 1), servedJsonFindings(JSON.parse(readFileSync(p, 'utf8')))]).filter(([, f]) => f.length);
  assert.deepEqual(bad, []);
});
