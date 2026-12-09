#!/usr/bin/env node
// #6560: runs the browser checks `web-checks.json` lists under `browser`, one after another, each from the repository
// root with no arguments and a time limit (three minutes by default). One line per script; exit 1 when any failed, ran
// past its limit, or printed `skip:` (a skipped check proves nothing). Each script's output goes to <out>/<name>.log,
// and the results to <out>/results.json. The smoke job of ci.yml runs it nightly, after "Start failures"; a script
// with its own step there (boot-failure.browser.mjs) is left out with --except.
//
//   node tools/test-harness/web-browser-checks.mjs [--out <dir>] [--except <name>]... [--limit-seconds N]
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));

/** Runs one script with `node`, killing its whole process group (the browser too) at `limitMs`. */
export function runOne(file, { cwd = ROOT, limitMs = 180_000 } = {}) {
  return new Promise((done) => {
    const t0 = Date.now();
    const child = spawn(process.execPath, [file], { cwd, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
    let output = '', timedOut = false;
    child.stdout.on('data', (b) => { output += b; });
    child.stderr.on('data', (b) => { output += b; });
    const timer = setTimeout(() => { timedOut = true; try { process.kill(-child.pid, 'SIGKILL'); } catch { /* gone */ } }, limitMs);
    child.on('close', (code, signal) => {
      clearTimeout(timer);
      const seconds = Math.round((Date.now() - t0) / 100) / 10;
      const skip = output.split('\n').find((l) => /^skip:/.test(l.trim()));
      const why = timedOut ? `ran past its limit of ${Math.round(limitMs / 1000)} s` : skip ? skip.trim() : code !== 0 ? `exit ${code ?? signal}` : null;
      done({ ok: !why, why, seconds, output });
    });
  });
}

export async function runChecks(names, { dir = join(ROOT, 'apps/web/test'), out, cwd = ROOT, limitMs = 180_000, log = console.log } = {}) {
  if (out) mkdirSync(out, { recursive: true });
  const results = [];
  for (const name of names) {
    const r = await runOne(join(dir, name), { cwd, limitMs });
    if (out) writeFileSync(join(out, `${name}.log`), r.output);
    log(`${r.ok ? 'pass' : 'FAIL'}  ${name}  ${r.seconds} s${r.why ? `  ${r.why}` : ''}`);
    results.push({ name, ok: r.ok, why: r.why, seconds: r.seconds });
  }
  if (out) writeFileSync(join(out, 'results.json'), JSON.stringify(results, null, 2) + '\n');
  return results;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const argv = process.argv.slice(2), except = [];
  let out = null, limitSeconds = 180;
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] === '--out') out = resolve(argv[++i]);
    else if (argv[i] === '--except') except.push(argv[++i]);
    else if (argv[i] === '--limit-seconds') limitSeconds = Number(argv[++i]);
    else { console.error(`unknown argument ${argv[i]}`); process.exit(2); }
  }
  const list = JSON.parse(readFileSync(new URL('./web-checks.json', import.meta.url), 'utf8'));
  const unknown = except.filter((n) => !list.browser.includes(n));
  if (unknown.length) { console.error(`--except names no browser check: ${unknown.join(', ')}`); process.exit(2); }
  const results = await runChecks(list.browser.filter((n) => !except.includes(n)), { out, limitMs: limitSeconds * 1000 });
  const failed = results.filter((r) => !r.ok);
  console.log(`${results.length - failed.length} of ${results.length} browser checks passed`);
  process.exit(failed.length ? 1 : 0);
}
