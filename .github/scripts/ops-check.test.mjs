// The read-only production checks (.github/workflows/ops-check.yml): the workflow's own Check step, run here as the
// runner runs it, against a stand-in host. `ssh` is a stub that gives the host script to `bash -s` on stdin, as the
// real one does, with the host's two /etc paths pointed into a scratch folder; `date` is a stub, so the day is fixed.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const WORKFLOW = readFileSync(join(ROOT, '.github/workflows/ops-check.yml'), 'utf8');
const UNIT = readFileSync(join(ROOT, 'v2/tools/ops/units/souls-usage.service'), 'utf8');
const TODAY = '2026-12-14';
const COUNTS = '{ "day": "x", "acts": 4711 }\n';

/** The Check step's `run:` block, as bash gets it. */
const step = (() => {
  const from = WORKFLOW.indexOf('- name: Check (');
  const body = WORKFLOW.slice(WORKFLOW.indexOf('run: |\n', from) + 'run: |\n'.length);
  return body.split('\n').map((l) => l.replace(/^ {10}/, '')).join('\n');
})();

/** Every file and folder under `dir` with its size and change time: what a read-only check leaves as it was. */
const listing = (dir) => readdirSync(dir, { recursive: true }).sort().map((f) => { const s = statSync(join(dir, f)); return [f, s.isDirectory() ? 0 : s.size, s.mtimeMs]; });

/** Runs `check` against a host `lay` fills: `lay({etc, data, day})`. `say` replaces the host's answer. */
function run(check, lay, { say } = {}) {
  const base = mkdtempSync(join(tmpdir(), 'ops-check-')), bin = join(base, 'bin'), etc = join(base, 'etc'), data = join(base, 'data'), temp = join(base, 'runner');
  try {
    for (const d of [bin, etc, data, temp]) mkdirSync(d);
    const stub = (name, text) => { writeFileSync(join(bin, name), `#!/bin/bash\n${text}\n`); chmodSync(join(bin, name), 0o755); };
    stub('ssh', say === undefined ? `sed -e 's#/etc/sim-worlds#${etc}#' -e 's#/etc/systemd/system#${etc}#' | bash -s` : `cat > /dev/null; printf '%s\\n' ${JSON.stringify(say)}`);
    stub('date', `[ "$*" = "-u +%F" ] || exit 9\necho ${TODAY}`);
    lay({ etc, data, day: (d, text = COUNTS) => { mkdirSync(join(data, 'usage-counts'), { recursive: true }); writeFileSync(join(data, 'usage-counts', d), text); } });
    const before = listing(base), summary = join(base, 'summary');
    const r = spawnSync('bash', ['-e', '-c', step], { encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH}`, HOME: base, CHECK: check, RUNNER_TEMP: temp, GITHUB_STEP_SUMMARY: summary, SIM_DEPLOY_HOST: 'host.invalid', SIM_DEPLOY_USER: 'deploy' } });
    const after = listing(base).filter(([f]) => f !== 'summary' && f !== 'runner');
    assert.deepEqual(after, before.filter(([f]) => f !== 'runner'), 'the check changes nothing on the host');
    return { code: r.status, out: r.stdout + r.stderr, base };
  } finally { rmSync(base, { recursive: true, force: true }); }
}
/** The daily job's unit as the repository ships it, writing under this host's data folder. */
const unit = ({ etc, data }) => {
  assert.match(UNIT, /--out \/var\/lib\/souls /);
  writeFileSync(join(etc, 'souls-usage.service'), UNIT.replace('--out /var/lib/souls ', `--out ${data} `));
};
const says = (r, line) => { assert.equal(r.out, `${line}\n`); assert.equal(r.code, 0); };
const fails = (r, line) => { assert.equal(r.out, `${line}\n`); assert.equal(r.code, 1); };

test('usage-counts: present for a good file of yesterday or the day before', () => {
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-13.json'); h.day('2026-11-02.json'); }), 'usage-counts: present');
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-12.json'); }), 'usage-counts: present');
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-13.json', ''); h.day('2026-12-12.json'); }), 'usage-counts: present');
});

test('usage-counts: stale when only older files are good', () => {
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-11.json'); }), 'usage-counts: stale');
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-13.json', ''); h.day('2026-12-12.json', '{ "day":'); h.day('2026-12-01.json'); }), 'usage-counts: stale');
});

test('usage-counts: absent with no folder, no daily file, or none that parses', () => {
  says(run('usage-counts', unit), 'usage-counts: absent');
  says(run('usage-counts', (h) => { unit(h); h.day('notes.json'); h.day('2026-12-13.json.tmp'); }), 'usage-counts: absent');
  says(run('usage-counts', (h) => { unit(h); h.day('2026-12-13.json', ''); h.day('2026-12-01.json', 'no'); }), 'usage-counts: absent');
});

test('usage-counts: a host where the job is not installed is an error, never "absent"', () => {
  fails(run('usage-counts', () => {}), '::error::the host has no readable daily usage unit');
  fails(run('usage-counts', ({ etc }) => writeFileSync(join(etc, 'souls-usage.service'), '[Service]\nExecStart=/bin/true\n')), '::error::the daily usage unit names no --out');
  fails(run('usage-counts', ({ etc, data }) => unit({ etc, data: join(data, 'gone') })), "::error::the daily usage unit's --out is not a directory on the host");
});

test('creator-verifier: present or absent, from the production conf', () => {
  const conf = ({ etc, data }) => writeFileSync(join(etc, 'production.conf'), `SIM_WORLDS_ARGS=--port 1 --data ${data} --x\n`);
  says(run('creator-verifier', (h) => { conf(h); writeFileSync(join(h.data, 'creator-verifier'), ''); }), 'creator-verifier: present');
  says(run('creator-verifier', conf), 'creator-verifier: absent');
});

test('anything but a fixed line from the host is withheld', () => {
  for (const say of ['usage-counts: present /var/lib/souls', 'usage-counts: 2026-12-13', 'hostname.example', '']) {
    const r = run('usage-counts', () => {}, { say });
    fails(r, "::error::the check failed (ssh exit 0); the host's output is withheld");
  }
});

test('every check the workflow offers is one the host script knows', () => {
  const options = [...WORKFLOW.slice(WORKFLOW.indexOf('options:'), WORKFLOW.indexOf('default:')).matchAll(/- (\S+)/g)].map((m) => m[1]);
  assert.deepEqual(options, ['creator-verifier', 'usage-counts']);
  for (const o of options) assert.doesNotMatch(run(o, () => {}).out, /does not know/);
  fails(run('other', () => {}), '::error::the host script does not know this check');
});
