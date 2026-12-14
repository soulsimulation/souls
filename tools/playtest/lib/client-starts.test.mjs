// #8262: a runner under tools/playtest that starts a Soul client ends it through the shared helper (served-run.mjs).
// A client is started for a home: a module that names one for a child process (`SOULS_HOME` as an environment key or
// a shell assignment, or seat.mjs's `seatEnv`, which builds that environment) starts clients, and must make a served
// run (`servedRun(`) or tell the process's shared one (`sharedRun(`) the homes it starts. seat.mjs's `pairSeat` does
// that for every seat it pairs, so a runner that pairs only through it names no home and is not asked. A line that
// names a home another run owns and ends (a seat's own driver over the home its parent paired) says so where it names
// it: a `client-home: <whose>` comment on that line or the one above.
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { test } from 'node:test';
import { REPO_ROOT } from '../../lib/paths.mjs';

const PLAYTEST = join(REPO_ROOT, 'tools/playtest');

/** The source without its comments (a comment that names SOULS_HOME starts nothing). Strings stay: a shell line in a
 *  string is a start. */
export function code(text) {
  return text.replace(/\/\*[\s\S]*?\*\//g, '').replace(/(^|[^:'"`\\])\/\/.*$/gm, '$1');
}

const START = /\bSOULS_HOME\s*[:=]|\bseatEnv\s*\(/;
/** Whether a module's code names a client's home for a child process (seatEnv: seat.mjs's, imported from it). */
export const startsClients = (src) => /\bSOULS_HOME\s*[:=]/.test(src) || (/\bseatEnv\s*\(/.test(src) && /import\s*{[^}]*\bseatEnv\b[^}]*}\s*from\s*['"][^'"]*\/seat\.mjs['"]/.test(src));
/** The lines of `text` that name a home and do not say whose it is (`client-home:` on the line or the one above). */
export function unsaid(text) {
  const lines = text.split('\n');
  return lines.map((l, i) => [i + 1, l]).filter(([i, l]) => START.test(code(l)) && !/client-home:/.test(l) && !/client-home:/.test(lines[i - 2] ?? '')).map(([i]) => i);
}
/** Whether it ends what it starts through the helper. */
export const usesHelper = (src) => /\b(?:servedRun|sharedRun)\s*\(/.test(src);

/** Every module under tools/playtest that starts clients and does not use the helper, relative to the repository. */
export function unended(root = PLAYTEST) {
  const out = [];
  const walk = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const p = join(dir, e.name);
      if (e.isDirectory()) { if (e.name !== 'node_modules') walk(p); continue; }
      if (!/\.m?js$/.test(e.name) || /\.test\.m?js$/.test(e.name)) continue;
      const text = readFileSync(p, 'utf8'), src = code(text);
      if (startsClients(src) && !usesHelper(src) && unsaid(text).length) out.push(`${relative(REPO_ROOT, p)}:${unsaid(text).join(',')}`);
    }
  };
  walk(root);
  return out.sort();
}

test('every runner that starts a Soul client ends it through the shared helper', () => {
  assert.deepEqual(unended(), [], 'these start a client and do not end it through tools/playtest/lib/served-run.mjs (servedRun, or sharedRun().home)');
});

test('the check sees a start by environment, by shell line and by seatEnv, and not one in a comment', () => {
  assert(startsClients(code('const env = { SOULS_HOME: home };')));
  assert(startsClients(code('exec(`SOULS_HOME=$PWD/.souls node eden.mjs`)')));
  assert(!startsClients(code('// set SOULS_HOME: the seat\'s home\n/* SOULS_HOME=x */ const url = "http://a/b";')));
  assert(usesHelper('const run = servedRun({ log });') && usesHelper('sharedRun().home(home, quit);'));
  assert(!usesHelper('import { servedRun } from "./served-run.mjs";'));
  assert(!startsClients(code('export function seatEnv(src) { return {}; }\nconst env = seatEnv();')), 'another module\'s seatEnv is not the client\'s');
  assert(startsClients(code("import { pairSeat, seatEnv } from './seat.mjs';\nspawn(n, a, { env: seatEnv(home) });")));
  assert.deepEqual(unsaid('a\nconst env = { SOULS_HOME: h };\n// client-home: the parent run\'s\nconst e2 = seatEnv(h);\nconst e3 = seatEnv(h); // client-home: the parent\'s'), [2]);
});
