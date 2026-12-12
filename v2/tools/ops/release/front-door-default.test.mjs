// #6004: a release installs the front door unless it is told only to compare. The owner said yes to releases installing
// it (7 Dec 2026, #6558's rule: the default is his answer); releases 0.173 to 0.175 ran with the old default, compare.
// The install itself (checks, reload, put back on a failed check, `unchanged` with no reload) is release.test.mjs's and
// frontdoor-install.test.mjs's; this holds the workflows to handing it `install`.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (name) => readFileSync(new URL(`../../../../.github/workflows/${name}`, import.meta.url), 'utf8');
/** The block of one `on.workflow_dispatch` input: its lines up to the next input or the next top-level key. */
function input(yml, name) {
  const m = yml.match(new RegExp(`\\n {6}${name}:\\n((?: {8}.*\\n)+)`));
  assert.ok(m, `no input ${name}`);
  return m[1];
}

test('release.yml: front_door defaults to install, with compare still offered', () => {
  const block = input(read('release.yml'), 'front_door');
  assert.match(block, /^ {8}default: install$/m);
  assert.match(block, /^ {8}options: \[compare, install\]$/m);
});

test('release.yml hands its front_door to both engine jobs, and the move hands it to release.sh', () => {
  const yml = read('release.yml');
  for (const job of ['v2', 'v2-move']) {
    const m = yml.match(new RegExp(`\\n  ${job}:\\n((?:(?: {4}.*)?\\n)+)`));
    assert.ok(m, `no job ${job}`);
    assert.match(m[1], /^ {6}front_door: \$\{\{ inputs\.front_door \}\}$/m, `${job} does not pass front_door`);
  }
  const v2 = read('release-v2.yml');
  assert.match(v2, /RELEASE_FRONT_DOOR: \$\{\{ inputs\.front_door \|\| '[a-z]+' \}\}/);
  assert.match(v2, /FRONT_DOOR: \$\{\{ inputs\.front_door \|\| '[a-z]+' \}\}/);
});
