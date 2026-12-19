// The launcher and web test inventories split into parallel CI legs (ci-scope.mjs TEST_LEGS, ci.yml), balanced by
// measured seconds per file (test-leg-durations.json: launcher from one hosted run; web from one hosted run's CPU-check
// times and a local per-file run scaled to that run's unit total). The durations only balance the split: a missing or
// stale entry can make a leg slower but can never drop or repeat a file, because every leg reads the same listing and
// each file goes to exactly one leg.
// CLI: `node .github/scripts/test-legs.mjs <kind> <leg>` prints that leg's files, one per line, relative to the repo root.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

/** Each kind's leg count and its files: launcher, the files directly in `dirs` (like the shell glob
 * `<dir>/*.test.mjs`); web (#8363), what tools/test-harness/web-suite.sh runs: the unit test files git lists under
 * apps/web/src and apps/web/test, and the `cpu` check scripts of tools/test-harness/web-checks.json. */
export const TEST_LEGS = {
  launcher: { legs: 3, dirs: ['tools/world-launcher', 'tools/world-launcher/soul', 'tools/world-launcher/deploy', 'tools/world-launcher/deploy/caddy'], base: 'tools/world-launcher/' },
  web: { legs: 3, base: 'apps/web/' },
};

/** web-suite.sh's unit test files (its `git ls-files ... | grep -E` listing) and its CPU checks, as repo paths. */
export const WEB_UNIT = /\.test\.(ts|tsx|mjs|js)$/;
export function webTestFiles(root = '.') {
  const listed = execFileSync('git', ['ls-files', 'apps/web/src', 'apps/web/test'], { cwd: root, encoding: 'utf8', maxBuffer: 64 << 20 });
  const unit = listed.split('\n').filter(f => WEB_UNIT.test(f));
  const cpu = JSON.parse(readFileSync(join(root, 'tools/test-harness/web-checks.json'), 'utf8')).cpu.map(f => `apps/web/test/${f}`);
  return [...unit, ...cpu];
}

export function legTestFiles(kind, root = '.') {
  if (kind === 'web') return webTestFiles(root).sort();
  const { dirs } = TEST_LEGS[kind] ?? {};
  if (!dirs) throw Error(`no test legs for ${kind}`);
  return dirs.flatMap(d => readdirSync(join(root, d), { withFileTypes: true }).filter(e => e.isFile() && e.name.endsWith('.test.mjs')).map(e => `${d}/${e.name}`)).sort();
}

export function legDurations(kind, file = new URL('./test-leg-durations.json', import.meta.url)) {
  try { return JSON.parse(readFileSync(file, 'utf8')).seconds?.[kind] ?? {}; } catch { return {}; }
}

/** Every leg's files: longest first, each to the currently lightest leg (ties: lower index, then name); deterministic.
 *  Unmeasured files (new ones, and those under a second) weigh one second. */
export function testLegs(files, legs, seconds = {}, base = '') {
  if (!Number.isInteger(legs) || legs < 1) throw Error('Invalid leg count');
  const weight = f => seconds[f.slice(base.length)] ?? 1;
  const out = Array.from({ length: legs }, () => ({ files: [], seconds: 0 }));
  for (const f of [...files].sort((a, b) => weight(b) - weight(a) || (a < b ? -1 : 1))) {
    const i = out.reduce((best, x, j) => (x.seconds < out[best].seconds ? j : best), 0);
    out[i].files.push(f); out[i].seconds += weight(f);
  }
  for (const x of out) { if (!x.files.length) throw Error('Empty test leg'); x.files.sort(); }
  return out;
}

export function legFiles(kind, leg, root = '.') {
  const { legs, base } = TEST_LEGS[kind] ?? {};
  if (!Number.isInteger(leg) || leg < 0 || leg >= legs) throw Error(`Invalid ${kind} leg ${leg}`);
  return testLegs(legTestFiles(kind, root), legs, legDurations(kind), base)[leg].files;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [kind, leg] = process.argv.slice(2);
  process.stdout.write(legFiles(kind, Number(leg)).join('\n') + '\n');
}
