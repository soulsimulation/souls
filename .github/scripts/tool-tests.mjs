// The tools' own tests that need no Rust, media, ffmpeg or browser (`toolTests`: the soul-tools job runs them), the
// renderer's tests beside its sources (`rendererTests`: the mars-engine job), and the check that every test file is run by some job, on a pull request or in the daily run (`unrun`, #8840): a test nothing
// runs proves nothing. The check reads the commands themselves: the workflows that start on a change or on a schedule,
// and the scripts they call.
// A test file is run when one of those commands names it, by path or by a glob, or when it is in a list that a job reads
// from a script (the lists below, the web and launcher legs, tools/playtest, v2's page tests, each package's `test`).
// CLI: `node .github/scripts/tool-tests.mjs list` prints the tools' test files, `... renderer` the renderer's,
// `... nightly` the slow ones of both, `... unrun` the files that no job runs (it fails if there is one), one per line.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, posix, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { legTestFiles, webTestFiles } from './test-legs.mjs';
import { BROWSER, MEDIA, playtestSet } from './playtest-tests.mjs';

/** The folders whose test files, at any depth, the soul-tools job runs. A change to one picks the job (ci-scope.mjs). */
export const TOOL_DIRS = ['scripts', 'tools/bench', 'tools/camera-reel', 'tools/cdn', 'tools/coordinator', 'tools/docs', 'tools/launch-video', 'tools/lib',
  'tools/mars-fidelity', 'tools/mesh-floors', 'tools/proof', 'tools/recording-meta', 'tools/score', 'tools/speed', 'tools/test-harness', 'v2/tools/bench/stage2a',
  'v2/tools/creator-eval', 'worlds/patches'];
/** Single files that run beside them. */
const TOOL_FILES = ['.github/scripts/capacity-qualify.test.mjs', '.github/scripts/test-legs.test.mjs', '.github/scripts/timed-run.test.mjs'];
/** Read the built page: the types-web job runs them, after its build. */
const BUILT = /^tools\/test-harness\/bundle-budget\//;
/** Too slow for a pull request: the packages job runs them, daily. */
export const SLOW = ['tools/test-harness/release-gate.test.mjs',
  'mars/viewer/app/engine-view/humans-gesture-ground.test.ts', 'mars/viewer/app/engine-view/humans-gesture-jump.test.ts'];
/** Deleted by the next change of #8840, with the code they test; then this goes too. */
const GOING = /^(?:packages\/engine-native|tools\/(?:art|context-views|core|edge-skill|meaning|mars-rotation|parity|release-diagnostics|rename|template-upgrade)|worlds\/patches\/mars-chiba-seating-20261029)\/|^tools\/mars-fidelity\/patch\.test/;

export const toolTests = tracked => tracked.filter(f => /\.test\.mjs$/.test(f) && (TOOL_FILES.includes(f) || TOOL_DIRS.some(d => f.startsWith(`${d}/`)))
  && !BUILT.test(f) && !GOING.test(f) && ![...SLOW, ...MEDIA, ...BROWSER].includes(f));
/** They import the page's modules as the browser build reads them: `node --import=./tools/test-harness/web-loader.mjs`. */
export const rendererTests = tracked => tracked.filter(f => /^mars\/viewer\/(?:app|cinematography|lib)\/.*\.test\.ts$/.test(f) && !SLOW.includes(f));

const TEST = /\.test\.(?:mjs|cjs|js|ts|tsx)$/;
const NAMED = /[\w@.{},*/-]*\.test\.(?:mjs|cjs|js|ts|tsx)\b/g;

/** The lines of a workflow or shell script that do something: no comments. */
export const commands = text => text.split('\n').filter(l => !/^\s*#/.test(l)).map(l => l.replace(/\s#\s.*$/, '')).join('\n');

/** Whether a workflow starts by itself, on a change or by the clock (not only by hand or from another workflow). */
export const startsItself = text => /^on:(?:.*\b(?:pull_request|merge_group|push|schedule)\b|(?:\n(?: .*|\s*#.*|))*?\n  (?:pull_request|merge_group|push|schedule):)/m.test(text);

/** A path or glob as a shell with globstar reads it. */
export const glob = p => new RegExp(`^${p.replace(/[.+^$()|[\]\\]/g, '\\$&').replace(/\{([^}]*)\}/g, (_, x) => `(?:${x.replaceAll(',', '|')})`)
  .replace(/\*\*\/|\*/g, x => (x === '*' ? '[^/]*' : '(?:.*/)?'))}$`);

/** The paths and globs that `text` names, from the folders its commands run in. */
export const named = (text, dirs = ['.']) => [...commands(text).matchAll(NAMED)].flatMap(([p]) => dirs.map(d => posix.normalize(posix.join(d, p))));

/** The test files of `tracked` that no job runs. */
export function unrun(root, tracked) {
  const read = f => readFileSync(join(root, f), 'utf8');
  const script = (dir, name) => { const f = `${dir}/package.json`; return existsSync(join(root, f)) ? JSON.parse(read(f)).scripts?.[name] ?? '' : ''; };
  const globs = [
    ...readdirSync(join(root, '.github/workflows')).map(f => read(`.github/workflows/${f}`)).filter(startsItself).flatMap(t => named(t)),
    ...named(read('v2/tools/ci.sh'), ['v2', '.']), // it runs in v2/, and one step in the root
    ...named(read('v2/tools/import-body/prepare.mjs')), // ci.sh body-presets: `prepare.mjs --test`
    ...named(script('.', 'test:client')), ...named(script('mars/viewer', 'test:engine'), ['mars/viewer']),
    ...readdirSync(join(root, 'packages')).flatMap(p => named(script(`packages/${p}`, 'test'), [`packages/${p}`])),
    'v2/web/src/**/*.test.{ts,mjs}', // ci.sh web_tests
  ].map(glob);
  const listed = new Set([...webTestFiles(root), ...legTestFiles('launcher', root), ...playtestSet('ci', root), ...playtestSet('nightly', root), ...toolTests(tracked), ...rendererTests(tracked), ...SLOW]);
  return tracked.filter(f => TEST.test(f) && !GOING.test(f) && !listed.has(f) && !globs.some(g => g.test(f)));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = resolve(fileURLToPath(new URL('../..', import.meta.url)));
  const tracked = execFileSync('git', ['ls-files'], { cwd: root, encoding: 'utf8', maxBuffer: 64 << 20 }).split('\n');
  const what = { list: toolTests, renderer: rendererTests, nightly: () => SLOW, unrun: t => unrun(root, t) }[process.argv[2]];
  if (!what) throw Error('usage: tool-tests.mjs list|renderer|nightly|unrun');
  const files = what(tracked);
  for (const f of files) console.log(f);
  if (process.argv[2] === 'unrun' && files.length) process.exitCode = 1;
}
