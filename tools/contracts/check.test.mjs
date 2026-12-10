// node --test tools/contracts/check.test.mjs
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { check, declared, parseContracts } from './check.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const SCRIPT = join(ROOT, 'tools/contracts/check.mjs');
const contracts = parseContracts(readFileSync(join(ROOT, 'docs/architecture/contracts.md'), 'utf8'));

function run(args, env = {}) {
  try {
    const opts = { encoding: 'utf8', stdio: 'pipe', env: { ...process.env, GITHUB_STEP_SUMMARY: '', ...env } };
    return { code: 0, out: execFileSync(process.execPath, [SCRIPT, ...args], opts) };
  } catch (e) {
    return { code: e.status, out: `${e.stdout}${e.stderr}` };
  }
}

test('the real table parses: sixteen contracts with names and owners', () => {
  assert.equal(contracts.length, 16);
  const c3 = contracts.find((c) => c.id === 'C3');
  assert.equal(c3.name, 'Intents and receipts');
  assert.equal(c3.owner, 'engine');
  assert.ok(c3.paths.includes('v2/docs/intents.md'));
});

test('no contract touched', () => {
  assert.deepEqual(check(contracts, ['apps/web/src/main.ts', 'README.md'], ''), []);
  const r = run(['--files', 'README.md', '--body', '']);
  assert.equal(r.code, 0);
  assert.match(r.out, /No contract files changed/);
});

test('one touched, with its line', () => {
  const found = check(contracts, ['v2/docs/intents.md'], 'Closes #1\n\nContract: C3\n');
  assert.equal(found.length, 1);
  assert.equal(found[0].declared, true);
  const r = run(['--files', 'v2/docs/intents.md', '--body', 'Contract: C3']);
  assert.equal(r.code, 0);
  assert.match(r.out, /C3 Intents and receipts \(owner lane: engine\): has "Contract: C3"/);
});

test('one touched without its line: red, naming the owner lane', () => {
  const r = run(['--files', 'v2/docs/intents.md', '--body', 'Closes #1\nContract: C4']);
  assert.equal(r.code, 1);
  assert.match(r.out, /C3 Intents and receipts \(owner lane: engine\): MISSING "Contract: C3"/);
  assert.match(r.out, /Owner lane: engine\./);
});

test('a directory entry covers the files below it', () => {
  const found = check(contracts, ['v2/crates/replica/fixtures/intents/a.json', 'tools/proof/tier.mjs'], 'Contracts: C3, C14');
  assert.deepEqual(found.map((f) => [f.id, f.declared]), [['C3', true], ['C14', true]]);
});

test('a soul path is ignored', () => {
  assert.ok(contracts.every((c) => c.paths.every((p) => !p.startsWith('soul:'))));
  // C1's `soul: src/cli/` must not catch this repository's src/cli/.
  assert.deepEqual(check(contracts, ['src/cli/skill.mjs', 'kit.pin.json'], ''), []);
});

test('the table missing: a clear error, exit 2', () => {
  assert.throws(() => parseContracts('# Contracts\n\nNo table here.\n'), /Files that define each contract/);
  const dir = mkdtempSync(join(tmpdir(), 'contracts-'));
  const doc = join(dir, 'contracts.md');
  writeFileSync(doc, '# Contracts\n\n### Files that define each contract\n\nGone.\n\n## Next\n');
  const r = run(['--doc', doc, '--files', 'v2/docs/intents.md']);
  assert.equal(r.code, 2);
  assert.match(r.out, /no table "Files that define each contract"/);
});

test('declared reads Contract lines in common forms', () => {
  assert.deepEqual([...declared('Contract: C3\n- **Contract:** C14 and C5\nContracts: changes C1')], ['C3', 'C14', 'C5', 'C1']);
  assert.deepEqual([...declared('This touches C3 but says nothing.')], []);
});

test('--json prints the same findings', () => {
  const r = run(['--files', 'v2/docs/intents.md,docs/testing.md', '--body', 'Contract: C14', '--json']);
  assert.equal(r.code, 1);
  const out = JSON.parse(r.out);
  assert.equal(out.ok, false);
  assert.deepEqual(out.contracts.map((c) => [c.id, c.owner, c.declared]), [['C3', 'engine', false], ['C14', 'release', true]]);
});

test('--advice (the CI job) never fails: a missing line is a warning naming the contract and owner lane', () => {
  const dir = mkdtempSync(join(tmpdir(), 'contracts-'));
  const sum = join(dir, 'summary.md');
  writeFileSync(sum, '');
  const r = run(['--advice', '--files', 'v2/docs/intents.md,docs/testing.md', '--body', 'Contract: C14'], { GITHUB_STEP_SUMMARY: sum });
  assert.equal(r.code, 0);
  assert.match(r.out, /^::warning::C3 Intents and receipts \(owner lane: engine\): MISSING/m);
  assert.doesNotMatch(r.out, /::warning::C14/);
  const text = readFileSync(sum, 'utf8');
  assert.match(text, /C3 Intents and receipts \(owner lane: engine\): MISSING "Contract: C3"/);
  assert.match(text, /C14 Checks, proof and publication \(owner lane: release\): has "Contract: C14"/);
});

test('--advice with the table missing: a warning, exit 0', () => {
  const dir = mkdtempSync(join(tmpdir(), 'contracts-'));
  const doc = join(dir, 'contracts.md');
  writeFileSync(doc, '# Contracts\n');
  const r = run(['--advice', '--doc', doc, '--files', 'v2/docs/intents.md']);
  assert.equal(r.code, 0);
  assert.match(r.out, /^::warning::contracts: no table/m);
});
