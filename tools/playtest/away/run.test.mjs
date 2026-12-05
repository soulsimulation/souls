import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { mkdtempSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { catalog, plan, outputFolder, ROOT } from './run.mjs';
import { mechanics } from './mechanics.mjs';
import { artifacts, plumbing } from './plumbing.mjs';

test('all nine scenes require two Claude Sonnet repeats and retain limited comparisons and Codex rows separately', () => {
  assert.equal(catalog.scenes.length, 9);
  const p = plan(); assert.equal(p.cells.length, 20);
  assert.ok(p.cells.every(c => c.status === 'UNKNOWN' && c.effort === 'high'));
  assert.ok(p.cells.every(c => c.model === 'claude-sonnet'));
  assert.deepEqual(p.comparisons.find(c => c.model === 'claude-opus').scenes, ['dinner-talk']);
  assert.equal(p.comparisons.find(c => c.model === 'claude-opus').repeats, 1);
  assert.equal(p.comparisons.find(c => c.model === 'gpt-6.1-sol').status, 'HISTORICAL');
  assert.equal(catalog.historicalModels[0].model, 'gpt-6.1-terra');
  assert.equal(p.comparisons.find(c => c.model === 'gpt-6-astra').status, 'DEFERRED');
  assert.equal(catalog.scenes.find(s => s.id === 'long-wake').appointments[0].due, 3600);
  assert.equal(catalog.world.souls, 8); assert.equal(catalog.world.scaleSouls, 20);
});
test('outputs cannot fall outside ignored scratch', () => {
  assert.throws(() => outputFolder(join(ROOT, 'tools/playtest/away/output')));
  assert.throws(() => outputFolder(join(ROOT, '.local')));
});
test('client-owned wake tests run through a subprocess and unobserved parts stay unknown', () => {
  const scratch = join(ROOT, '.local/away-tests'); mkdirSync(scratch, { recursive: true });
  const dir = mkdtempSync(join(scratch, 'parts-'));
  try {
    const report = mechanics(dir);
    assert.equal(report.layer, 'fake-clock-parts');
    assert.equal(report.rows.find(r => r.name === 'client fake-clock wake tests').status, 'PASS');
    assert.ok(report.rows.filter(r => r.status !== 'UNKNOWN').every(r => r.status === 'PASS'));
    for (const name of ['wake at 1 minute', 'wake at 5 minute', 'missed appointment told', 'idle hour parts', 'schedule remove']) assert.equal(report.rows.find(r => r.name === name).status, 'UNKNOWN');
    for (const name of ['dispatcher idle hour', 'right Soul world act', 'off and platform uninstall', 'three start failures stop quietly']) assert.equal(report.rows.find(r => r.name === name).status, 'UNKNOWN');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
test('real-world entry refuses builds and unconfirmed quiet windows before starting', async () => {
  assert.throws(() => artifacts({}), /Prebuilt/);
  await assert.rejects(plumbing({}), /quiet window/);
});
