// #6366: a step that pipes into `tee` takes `tee`'s status unless bash runs it with `pipefail`, so a failed command
// passes. Every `run:` under .github/workflows holding `| tee` must run with pipefail: from the step's `shell:`, its
// job's or the workflow's `defaults.run.shell`, or the script's own `set -o pipefail` / `set -euo pipefail` /
// `PIPESTATUS`. The repo job runs this file without installing anything, so it reads the small part of YAML that
// workflows use itself.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const WORKFLOWS = fileURLToPath(new URL('../workflows/', import.meta.url));
const LINE = Symbol('line');
const KEY = /^((?:"[^"]*"|'[^']*'|[^\s:#'"][^:#]*?)):(?:\s+(.*))?$/;

/** A YAML subset reader: block mappings and sequences, block scalars, plain or flow scalars kept as raw text. Each
 *  mapping keeps the 1-based line of each key under LINE; a block scalar is { text, line } (line of its first row). */
export function readYaml(text) {
  const rows = text.split('\n').map((raw, i) => ({ raw, i, indent: raw.length - raw.trimStart().length }));
  let at = 0;
  const significant = () => {
    while (at < rows.length && (rows[at].raw.trim() === '' || rows[at].raw.trim().startsWith('#'))) at++;
    return rows[at];
  };
  const block = min => {
    const row = significant();
    if (!row || row.indent < min) return null;
    return row.raw.trimStart().startsWith('- ') || row.raw.trim() === '-' ? sequence(row.indent) : mapping(row.indent);
  };
  const sequence = indent => {
    const out = [];
    for (let row = significant(); row && row.indent === indent && /^-(\s|$)/.test(row.raw.trimStart()); row = significant()) {
      // The item's content starts after the dash: read it as a block at that column.
      const rest = row.raw.trimStart().slice(1);
      const pad = rest.length - rest.trimStart().length;
      if (rest.trim() === '') { at++; out.push(block(indent + 1)); continue; }
      row.raw = ' '.repeat(indent + 1 + pad) + rest.trimStart();
      row.indent = indent + 1 + pad;
      out.push(KEY.test(rest.trim()) ? mapping(row.indent) : scalar(row, rest.trim(), indent));
    }
    return out;
  };
  const scalar = (row, value, indent) => {
    at = row.i + 1;
    if (/^[|>][-+0-9]*\s*(#.*)?$/.test(value)) {
      const body = [];
      while (at < rows.length && (rows[at].raw.trim() === '' || rows[at].indent > indent)) body.push(rows[at++].raw);
      while (body.length && body.at(-1).trim() === '') body.pop();
      const cut = Math.min(...body.filter(l => l.trim()).map(l => l.length - l.trimStart().length));
      return { text: body.map(l => l.slice(cut)).join('\n'), line: row.i + 2 };
    }
    // A plain or flow scalar may continue on more-indented rows.
    const parts = [value];
    while (at < rows.length && rows[at].raw.trim() !== '' && rows[at].indent > indent && !rows[at].raw.trim().startsWith('#')) parts.push(rows[at++].raw.trim());
    return parts.join(' ');
  };
  const mapping = indent => {
    const out = { [LINE]: {} };
    for (let row = significant(); row && row.indent === indent && !/^-(\s|$)/.test(row.raw.trimStart()); row = significant()) {
      const m = KEY.exec(row.raw.trim());
      if (!m) throw new Error(`line ${row.i + 1}: not a key: ${row.raw.trim()}`);
      const key = m[1].replace(/^["']|["']$/g, '');
      out[LINE][key] = row.i + 1;
      const value = (m[2] ?? '').replace(/^#.*/, '').trim();
      if (value === '') { at = row.i + 1; out[key] = block(indent) ?? ''; }
      else out[key] = scalar(row, value, indent);
    }
    return out;
  };
  return block(0) ?? {};
}

/** The shell a `defaults:` (block or flow) names, or undefined. */
const defaultShell = defaults => typeof defaults === 'string'
  ? /shell:\s*(?:'([^']*)'|"([^"]*)"|([^,}]+))/.exec(defaults)?.slice(1).find(s => s !== undefined).trim()
  : defaults?.run?.shell;
/** GitHub runs a bare `shell: bash` as `bash --noprofile --norc -eo pipefail {0}`; an unset shell is `bash -e {0}`. */
const pipefails = shell => shell !== undefined && (/\bpipefail\b/.test(shell) || shell.replace(/^['"]|['"]$/g, '').trim() === 'bash');
const TEE = /(^|[^|])\|\s*tee\b/;
const OWN = /\bset\s+-[a-z]*o\s+pipefail\b|\bPIPESTATUS\b/;

/** Every `| tee` row of a workflow whose step runs without pipefail: [{ line, step, text }]. */
export function unguardedTees(text) {
  const wf = readYaml(text);
  const out = [];
  for (const [jobName, job] of Object.entries(wf.jobs ?? {})) {
    for (const step of Array.isArray(job?.steps) ? job.steps : []) {
      if (!step || step.run === undefined) continue;
      const shell = step.shell ?? defaultShell(job.defaults) ?? defaultShell(wf.defaults);
      const script = typeof step.run === 'string' ? { text: step.run, line: step[LINE].run } : step.run;
      if (pipefails(shell) || OWN.test(script.text)) continue;
      script.text.split('\n').forEach((row, k) => {
        if (TEE.test(row)) out.push({ line: script.line + k, step: `${jobName}: ${step.name ?? step.id ?? '(unnamed)'}`, text: row.trim() });
      });
    }
  }
  return out;
}

const FAILING = `on: push
jobs:
  ship:
    runs-on: ubuntu-latest
    steps:
      - name: Bundle
        run: |
          echo start
          ./bundle.sh | tee -a "$GITHUB_STEP_SUMMARY"
      - name: Guarded by its own set
        run: |
          set -o pipefail
          ./bundle.sh | tee out.txt
      - name: Or
        run: ./a.sh || ./b.sh
`;

test('a step that pipes into tee without pipefail is named at the tee row', () => {
  assert.deepEqual(unguardedTees(FAILING), [{ line: 9, step: 'ship: Bundle', text: './bundle.sh | tee -a "$GITHUB_STEP_SUMMARY"' }]);
});

test('a pipefail default, an explicit bash shell, set -euo pipefail or PIPESTATUS passes the step', () => {
  const steps = `    steps:
      - name: Bundle
        run: ./bundle.sh | tee out.txt
`;
  assert.deepEqual(unguardedTees(`defaults:\n  run:\n    shell: bash -eo pipefail {0}\njobs:\n  ship:\n${steps}`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n    defaults:\n      run:\n        shell: bash -eo pipefail {0}\n${steps}`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n    defaults: { run: { shell: 'bash -eo pipefail {0}' } }\n${steps}`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n${steps}        shell: bash\n`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n${steps}        shell: "bash"\n`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n${steps}        shell: sh -e {0}\n`).map(t => t.line), [5]);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n    steps:\n      - run: |\n          set -euo pipefail\n          a | tee b\n`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n    steps:\n      - run: >-\n          a | tee b;\n          exit "\${PIPESTATUS[0]}"\n`), []);
  assert.deepEqual(unguardedTees(`jobs:\n  ship:\n${steps}`).map(t => t.line), [5]);
});

test('every workflow that pipes into tee runs that step with pipefail', () => {
  const found = readdirSync(WORKFLOWS).filter(f => /\.ya?ml$/.test(f)).sort()
    .flatMap(f => unguardedTees(readFileSync(WORKFLOWS + f, 'utf8')).map(t => `.github/workflows/${f}:${t.line} (${t.step}) ${t.text}`));
  assert.equal(found.join("\n"), "", "steps that pipe into tee without pipefail");
});
