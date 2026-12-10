// #7317: the old copy of the Soul client (the folder under v2/client that held its source) is gone; the client's source
// lives in soulsimulation/soul and this repository runs the release v2/client/release.json pins (v2/client/pin.mjs,
// v2/client/test/compat/pinned/source.mjs). Nothing here may spawn, import, build or test from the old copy again: a
// path to it in any tracked file other than prose fails this test, with the file and line. CI's `client-moved` job
// refuses the folder itself coming back.
//   node --test .github/scripts/client-copy-gone.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../..', import.meta.url));

/** A path to the old copy: `v2/client/src…` from the root, `../client/src…` from inside v2, `client/src/…` run from
 *  v2 (a shell step), or the pieces `'client', 'src'` of a join; never another package's `…/client/src`. */
export const OLD_COPY = /(?:^|[^\w./-]|\bv2\/|\.\.\/)client\/src(?=$|[/'"`\s)])|['"`]client['"`]\s*,\s*['"`]src['"`]/m;

/** Prose and history, read by people, never run: docs, changelog fragments. */
const PROSE = /(^|\/)(CHANGELOG[^/]*|[^/]+\.md)$|^changes\//;

/** Files that may name the old copy, each with why: none of them runs or reads it. */
const ALLOWED = {
  '.github/scripts/client-copy-gone.test.mjs': 'this test: its examples of what it refuses',
  '.github/scripts/ci-scope.test.mjs': 'checks that client-moved refuses a file in the old copy coming back',
  'packages/conformance/conformance/dance-floor-20261202.json': 'a pin\'s note, history',
  'packages/conformance/conformance/hold-hands-card-20261124.json': 'a pin\'s note, history',
  'packages/conformance/conformance/labelled-part-20261205.json': 'a pin\'s note, history',
  'packages/conformance/conformance/together-places-20261123.json': 'a pin\'s note, history',
  'tools/test-harness/renames.json': 'a removed gate step\'s reason, history',
};

/** The tracked files that name the old copy, outside prose and the allowed list: [`file:line: text`]. */
export function readers(files, read) {
  const out = [];
  for (const f of files) {
    if (PROSE.test(f) || Object.hasOwn(ALLOWED, f)) continue;
    let text;
    try { text = read(f); } catch { continue; }
    if (text.includes('\0') || !OLD_COPY.test(text)) continue;
    text.split('\n').forEach((line, i) => { if (OLD_COPY.test(line)) out.push(`${f}:${i + 1}: ${line.trim().slice(0, 160)}`); });
  }
  return out;
}

test('#7317: the pattern finds every way a tool reached the old copy, and nothing else', () => {
  for (const line of ['node v2/client/src/cli/souls.mjs pair', "import { x } from '../../client/src/sync/library.mjs';",
    'node --test client/src/hatch/*.test.mjs', "const dir = join(ROOT, 'v2', 'client', 'src');", 'include_str!("../../../client/src/together/together.mjs")',
    'mcp/app/v2/client/src/mcp/server.mjs'])
    assert.ok(OLD_COPY.test(line), line);
  for (const line of ["import { anonymousHello } from '../../packages/client/src/hello.ts';", 'v2/client/served/serve.mjs',
    'v2/client/release.json', "join(m.root, 'packages/client/src/index.ts')", 'apps/client/srcset', 'client/srcmap'])
    assert.ok(!OLD_COPY.test(line), line);
});

test('#7317: no tracked file spawns, imports, builds or tests the old client copy', () => {
  const files = execFileSync('git', ['ls-files', '-z'], { cwd: ROOT, encoding: 'utf8', maxBuffer: 256 << 20 }).split('\0').filter(Boolean);
  const found = readers(files, (f) => readFileSync(join(ROOT, f), 'utf8'));
  assert.deepEqual(found, [], `the old client copy is gone (#7317): run the pinned release (v2/client/test/compat/pinned/source.mjs \`pinnedClient()\`) or a soul checkout (SOUL_CLIENT_SRC) instead:\n${found.join('\n')}`);
  for (const f of Object.keys(ALLOWED)) assert.ok(files.includes(f), `${f} is listed as allowed but is not tracked: take it off the list`);
});
