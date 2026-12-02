#!/usr/bin/env node
// JSON transport only: support, reach, ground and arrival verdicts belong to Rust.
import {spawnSync} from 'node:child_process';
import {mkdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {planInputPath} from './input-path.mjs';
import {fileURLToPath} from 'node:url';
import {libraryKinds} from '../../entry/plan.mjs';
import {isMain} from '../../lib/is-main.mjs';
const root = fileURLToPath(new URL('../../../', import.meta.url));
const scratch = join(root, '.local/5737-plan-check');
let built = false;
function call(input) {
  mkdirSync(scratch, {recursive: true});
  const env = {...process.env, BRAIN_MODE: 'fake', DATA_DIR: join(scratch, 'data'), TMPDIR: scratch, SOULS_HOME: scratch,
    CARGO_TARGET_DIR: join(scratch, 'target'), CARGO_BUILD_BUILD_DIR: join(scratch, 'build')};
  if (!built) {
    const build = spawnSync('cargo', ['build', '--locked', '--manifest-path', join(root, 'tools/playtest/rack-bay/checker/Cargo.toml')], {cwd: root, env, encoding: 'utf8'});
    if (build.status !== 0) throw new Error(build.stderr);
    built = true;
  }
  const result = spawnSync(join(env.CARGO_TARGET_DIR, 'debug/plan-check'), [], {cwd: root, env, input: JSON.stringify(input), encoding: 'utf8'});
  if (result.status !== 0) throw new Error(result.stderr);
  return JSON.parse(result.stdout);
}
export function checkPlan(plan, {kinds = libraryKinds()} = {}) {
  return call({plan, entries: Object.fromEntries(kinds)});
}
export const checkApproach = (entry, slot) => call({mode: 'approach', entry, slot});
export const checkArrival = (entry, slot, walls) => call({mode: 'arrival', entry, slot, walls});
export const checkEscape = walls => call({mode: 'escape', walls});
if (isMain(import.meta.url)) {
  const path = planInputPath(root, process.argv[2]);
  const result = checkPlan(JSON.parse(readFileSync(path, 'utf8')));
  console.log(JSON.stringify(result));
  process.exitCode = result.ok ? 0 : 1;
}
