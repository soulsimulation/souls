// tools/playtest's own unit tests (#6669): every tools/playtest/**/*.test.mjs runs in ci, in the `playtest` job when a
// file under tools/playtest changes and in the daily full run, except the slow ones (NIGHTLY: the `playtest-nightly`
// job, daily full run only) and the ones left out (LEFT_OUT, each with why). A new test file runs in the `playtest` job
// by default.
// CLI: `node .github/scripts/playtest-tests.mjs ci|nightly` prints that set, one file per line, relative to the repo root.
import { readdirSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const PLAYTEST_DIR = 'tools/playtest';

/** Over a minute each on a workstation (60 and 104 s): they boot Eden and walk native bodies. */
export const NIGHTLY = [
  'tools/playtest/scenarios/continuity/native-bandstand-greeter.test.mjs',
  'tools/playtest/scenarios/continuity/native-fixtures.test.mjs',
];

/** Red today, and the fix is not a one-line one: a task of its own, then the file comes off this list. */
export const LEFT_OUT = {
  'tools/playtest/review/test/near-targets.test.mjs': 'N1/N2: the hello-hamlet template moved, so checkNear no longer refuses an answer that names only the cottage',
  'tools/playtest/scenarios/continuity/garden-pool-v2.test.mjs': 'pins the eden-2026 template by hash; the template has changed since, and a pin moves only with proof',
  'tools/playtest/scenarios/unified/closed-entry-retention.test.mjs': 'diffs two commits of a branch that never reached main, so it cannot pass in any checkout of main',
};

/** Every tools/playtest test file, sorted, skipping node_modules. */
export function playtestTestFiles(root = '.') {
  const out = [];
  const walk = dir => {
    for (const e of readdirSync(join(root, dir), { withFileTypes: true })) {
      if (e.name === 'node_modules') continue;
      const p = `${dir}/${e.name}`;
      if (e.isDirectory()) walk(p);
      else if (e.isFile() && e.name.endsWith('.test.mjs')) out.push(p);
    }
  };
  walk(PLAYTEST_DIR);
  return out.sort();
}

/** The files one set runs: `ci` (all but NIGHTLY and LEFT_OUT) or `nightly`. */
export function playtestSet(set, root = '.') {
  const all = playtestTestFiles(root);
  if (set === 'nightly') return all.filter(f => NIGHTLY.includes(f));
  if (set === 'ci') return all.filter(f => !NIGHTLY.includes(f) && !(f in LEFT_OUT));
  throw Error(`unknown playtest set: ${set}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = relative(process.cwd(), resolve(fileURLToPath(new URL('../..', import.meta.url)))) || '.';
  console.log(playtestSet(process.argv[2], root).join('\n'));
}
