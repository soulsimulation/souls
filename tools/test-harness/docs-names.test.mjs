// The names AGENTS.md and docs/release.md give the workflows exist in them (#6368): every backticked name ending in
// `.yml` is a file in .github/workflows, and every name written as a job, an input or a repository variable
// (job `x`, jobs `x` and `y`, input `x`, variable `X`) is a job, a dispatch or call input, or a `vars.` name of some
// workflow there. A renamed job or input, or a removed workflow, fails here instead of leaving a doc that is wrong.
//   node --test tools/test-harness/docs-names.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const ROOT = new URL('../..', import.meta.url).pathname;
const WORKFLOWS = join(ROOT, '.github/workflows');
const DOCS = ['AGENTS.md', 'docs/release.md'];

/** What .github/workflows holds: file names, job names, input names and `vars.` names. */
export function workflowNames(dir = WORKFLOWS) {
  const files = new Set(readdirSync(dir).filter((f) => /\.ya?ml$/.test(f)));
  const jobs = new Set();
  const inputs = new Set();
  const vars = new Set();
  for (const f of files) {
    const lines = readFileSync(join(dir, f), 'utf8').split('\n');
    let inJobs = false;
    let inputsIndent = -1;
    for (const line of lines) {
      if (/^\S/.test(line)) inJobs = /^jobs:\s*$/.test(line);
      else if (inJobs) {
        const job = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
        if (job) jobs.add(job[1]);
      }
      const indent = line.search(/\S/);
      if (inputsIndent >= 0 && indent >= 0 && indent <= inputsIndent && !/^\s*#/.test(line)) inputsIndent = -1;
      if (inputsIndent >= 0 && indent === inputsIndent + 2) {
        const input = /^\s*([A-Za-z0-9_-]+):/.exec(line);
        if (input) inputs.add(input[1]);
      }
      if (/^\s+inputs:\s*$/.test(line)) inputsIndent = indent;
      for (const m of line.matchAll(/\bvars\.([A-Za-z0-9_]+)/g)) vars.add(m[1]);
    }
  }
  return { files, jobs, inputs, vars };
}

/** Each workflow name a text claims: [kind, name], kind one of file, job, input, variable. */
export function claimedNames(text) {
  const out = [];
  for (const m of text.matchAll(/`([^`\s]+\.yml)`/g)) out.push(['file', m[1].split('/').pop()]);
  const lists = [
    ['job', /\bjobs?\s+((?:`[^`]+`(?:\s*,\s*|\s+and\s+)?)+)/g],
    ['input', /\binputs?\s+((?:`[^`]+`(?:\s*,\s*|\s+and\s+)?)+)/g],
    ['variable', /\bvariables?\s+((?:`[^`]+`(?:\s*,\s*|\s+and\s+)?)+)/g],
  ];
  for (const [kind, re] of lists) {
    for (const m of text.matchAll(re)) for (const n of m[1].matchAll(/`([^`]+)`/g)) out.push([kind, n[1]]);
  }
  return out;
}

/** The claims of `text` that no workflow in `names` has. */
export function missing(text, names) {
  const has = { file: names.files, job: names.jobs, input: names.inputs, variable: names.vars };
  return claimedNames(text).filter(([kind, name]) => !has[kind].has(name));
}

const names = workflowNames();

for (const doc of DOCS) {
  test(`${doc} names only workflows, jobs, inputs and variables that exist`, () => {
    const text = readFileSync(join(ROOT, doc), 'utf8');
    assert.ok(claimedNames(text).length > 0, `${doc} names no workflow: the patterns no longer match it`);
    assert.deepEqual(missing(text, names), [], `${doc} names what .github/workflows does not have`);
  });
}

test('a name changed to one no workflow has fails', () => {
  const agents = readFileSync(join(ROOT, 'AGENTS.md'), 'utf8');
  assert.ok(agents.includes("`release.yml`'s job `ship`"), 'AGENTS.md names the job ship of release.yml');
  const changed = agents.replace("`release.yml`'s job `ship`", "`release.yml`'s job `ship-page`");
  assert.deepEqual(missing(changed, names), [['job', 'ship-page']]);
  assert.deepEqual(missing('see `relase.yml`', names), [['file', 'relase.yml']]);
  assert.deepEqual(missing('the input\n  `gates`, the variable `RELEASE_FROZEN`', names), [
    ['input', 'gates'],
    ['variable', 'RELEASE_FROZEN'],
  ]);
});
