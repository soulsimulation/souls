// tools/playtest's own unit tests (#6669): every tools/playtest/**/*.test.mjs runs in ci, in the `playtest` job when a
// file under tools/playtest changes and in the daily full run, except the slow ones (NIGHTLY: the `playtest-nightly`
// job, daily full run only) and the ones left out (LEFT_OUT, each with why). A new test file runs in the `playtest` job
// by default.
// CLI: `node .github/scripts/playtest-tests.mjs ci|nightly` prints that set, one file per line, relative to the repo root.
import { readdirSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const PLAYTEST_DIR = 'tools/playtest';

/** Over a minute each on a workstation. None today: the two that booted the old engine's Eden went with it (#6562). */
export const NIGHTLY = [];

/** Red today, and the fix is not a one-line one: a task of its own, then the file comes off this list. */
export const LEFT_OUT = {};

/** The media tools' tests that read a recording with ffmpeg and skip without it (#7684): the playtest job installs
 *  ffmpeg, so they run there with tools/playtest's own, and a change to them picks the job (ci-scope.mjs). */
export const MEDIA = ['tools/camera-reel/recording-meta.test.mjs', 'tools/launch-video/black-frames.test.mjs',
  'tools/launch-video/recording-meta.test.mjs', 'tools/proof/clip-meta.test.mjs', 'tools/recording-meta/meta.test.mjs',
  'tools/stream/stream.test.mjs',
  // these read the shipped models, which the job pulls (#8840)
  'tools/cdn/cdn.test.mjs', 'tools/cdn/manifest-integrity.test.mjs', 'tools/mars-fidelity/drop-node.test.mjs',
  'tools/mesh-floors/tops.test.mjs'];

/** The proof tools' tests that read text in a real page (#6497): the playtest job installs Playwright's Chromium, so
 *  they run there too, and a change to them picks the job (ci-scope.mjs). */
export const BROWSER = ['tools/camera-reel/reel.test.mjs', 'tools/proof/clip-privacy.test.mjs'];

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

/** The files one set runs: `ci` (all but NIGHTLY and LEFT_OUT, then MEDIA and BROWSER) or `nightly`. */
export function playtestSet(set, root = '.') {
  const all = playtestTestFiles(root);
  if (set === 'nightly') return all.filter(f => NIGHTLY.includes(f));
  if (set === 'ci') return [...all.filter(f => !NIGHTLY.includes(f) && !(f in LEFT_OUT)), ...MEDIA, ...BROWSER];
  throw Error(`unknown playtest set: ${set}`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = relative(process.cwd(), resolve(fileURLToPath(new URL('../..', import.meta.url)))) || '.';
  console.log(playtestSet(process.argv[2], root).join('\n'));
}
