// #6363: every check script in apps/web/test is run by someone. `web-checks.json` says who: `cpu` (the web leg,
// web-suite.sh, runs each after the unit tests), `browser` (the smoke job of ci.yml) and `unrun` (file -> the issue that
// will run or delete it). A file directly in apps/web/test that is not a `.test.` file, that no other file there names
// (a fixture, a helper, a golden) and that is missing from the list fails here, so a new script cannot go unrun unseen.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const ROOT = new URL('../../', import.meta.url).pathname;
const TESTS = join(ROOT, 'apps/web/test');
const LIST = JSON.parse(readFileSync(new URL('./web-checks.json', import.meta.url), 'utf8'));

/** The files directly in `dir` that are checks of their own: not `.test.` files and named by no other file there. */
export function checksIn(dir) {
  const files = readdirSync(dir).filter((f) => statSync(join(dir, f)).isFile());
  const text = new Map(files.map((f) => [f, readFileSync(join(dir, f), 'utf8')]));
  return files.filter((f) => !/\.test\./.test(f) && !files.some((g) => g !== f && text.get(g).includes(f.replace(/\.[^.]+$/, ''))));
}

/** Of `dir`'s checks, those `list` does not name; and the files `list` names that `dir` does not hold. */
export function unlisted(dir, list) {
  const named = [...list.cpu, ...list.browser, ...Object.keys(list.unrun)];
  const there = new Set(readdirSync(dir));
  return { missing: checksIn(dir).filter((f) => !named.includes(f)), gone: named.filter((f) => !there.has(f)) };
}

test('every check script in apps/web/test is in web-checks.json, and every file it names is there', () => {
  assert.deepEqual(unlisted(TESTS, LIST), { missing: [], gone: [] });
});

test('each file is listed once, and each unrun file names the issue that will run or delete it', () => {
  const named = [...LIST.cpu, ...LIST.browser, ...Object.keys(LIST.unrun)];
  assert.equal(new Set(named).size, named.length);
  for (const [f, issue] of Object.entries(LIST.unrun)) assert.match(issue, /^#\d+$/, f);
  for (const f of LIST.cpu) assert.doesNotMatch(f, /\.browser\./, `${f}: the web leg has no browser`);
});

test('a new check script added without a line in the list fails; a fixture another file names does not', () => {
  const dir = mkdtempSync(join(tmpdir(), 'web-checks-'));
  mkdirSync(join(dir, 'fixtures'));
  writeFileSync(join(dir, 'a.cpu.mjs'), "import './helper.mjs';");
  writeFileSync(join(dir, 'helper.mjs'), '');
  writeFileSync(join(dir, 'b.test.ts'), '');
  const list = { cpu: ['a.cpu.mjs'], browser: [], unrun: {} };
  assert.deepEqual(unlisted(dir, list), { missing: [], gone: [] });
  writeFileSync(join(dir, 'x.cpu.mjs'), '');
  assert.deepEqual(unlisted(dir, list), { missing: ['x.cpu.mjs'], gone: [] });
  assert.deepEqual(unlisted(dir, { ...list, unrun: { 'x.cpu.mjs': '#1', 'y.browser.mjs': '#2' } }), { missing: [], gone: ['y.browser.mjs'] });
});
