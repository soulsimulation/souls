// The always-on checks' money and loop stops (always-on.mjs, meter.mjs), with no world and no model.
import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { CHECKS, TOTAL_CAP, causeOf, meterShim, mostInMinute, ownerText } from './always-on.mjs';
import { ledger, refusal, resultIn, spent, stepOf, stopOf } from './meter.mjs';

test('the four checks are capped, together under $10', () => {
  assert.deepEqual(Object.keys(CHECKS).sort(), ['6096', '6207', '6428', '6443']);
  assert.ok(Object.values(CHECKS).every((c) => c.cap > 0));
  assert.ok(TOTAL_CAP < 10, `total $${TOTAL_CAP}`);
});

test('a resumed chat\'s running total is counted by its steps; an Away turn by its own total', () => {
  const calls = [{ session: 'a', total: 0.05, step: 0.05 }, { session: 'b', total: 0.02, step: 0.02 }];
  assert.equal(stepOf(calls, 'a', 0.08), 0.03);
  assert.equal(stepOf(calls, 'c', 0.04), 0.04);
  assert.equal(stepOf(calls, 'a', null), 0);
  assert.equal(resultIn('{"type":"assistant"}\n{"type":"result","total_cost_usd":0.1}\n').total_cost_usd, 0.1);
  assert.equal(resultIn('{"result":"done","total_cost_usd":0.2,"session_id":"x"}').total_cost_usd, 0.2);
});

test('a call is refused at the cap and on a loop sign, never otherwise', () => {
  const now = 10 * 60_000;
  assert.equal(refusal([{ step: 0.5, started: 0 }], { cap: 1, now }), null);
  assert.match(refusal([{ step: 0.6, started: 0 }, { step: 0.4, started: 1 }], { cap: 1, now }), /^cap/);
  const burst = Array.from({ length: 6 }, (_, k) => ({ step: 0.01, started: now - 5_000 * k }));
  assert.match(refusal(burst, { cap: 1, now, loopMost: 6 }), /^loop: 6 calls/);
  assert.equal(refusal(burst.slice(0, 5), { cap: 1, now, loopMost: 6 }), null);
  assert.equal(mostInMinute(burst), 6);
});

test('the shim meters a binary: passes its output, records its cost, refuses past the cap with no spend', () => {
  const dir = mkdtempSync(join(tmpdir(), 'meter-'));
  const fake = join(dir, 'fake');
  writeFileSync(fake, '#!/bin/sh\necho \'{"type":"result","session_id":"s1","total_cost_usd":0.6}\'\n');
  chmodSync(fake, 0o755);
  const shim = meterShim(dir, { cap: 1, loopMost: 6, bin: fake });
  const a = spawnSync(shim.file, ['-p', 'hi'], { encoding: 'utf8' });
  assert.equal(a.status, 0); assert.match(a.stdout, /0\.6/);
  spawnSync(shim.file, ['-p', 'hi'], { encoding: 'utf8' }); // the same session, the same running total
  assert.equal(spent(ledger(join(dir, 'meter'))), 0.6, 'the same session: its step is 0');
  writeFileSync(fake, '#!/bin/sh\necho \'{"type":"result","session_id":"s2","total_cost_usd":0.5}\'\n');
  spawnSync(shim.file, ['-p', 'hi'], { encoding: 'utf8' });
  assert.equal(spent(ledger(join(dir, 'meter'))), 1.1);
  const c = spawnSync(shim.file, ['-p', 'hi'], { encoding: 'utf8' });
  assert.equal(c.status, 1); assert.match(c.stdout, /stopped by the check's meter: cap/);
  assert.equal(ledger(join(dir, 'meter')).length, 3, 'the refused call ran nothing');
  assert.ok(existsSync(join(dir, 'meter', 'stop.json'))); assert.match(stopOf(join(dir, 'meter')).why, /^cap/);
});

test('owner words and causes', () => {
  const t = ownerText(CHECKS[6443].owner[0], new Date(2026, 11, 9, 21, 0).getTime());
  assert.match(t, /at 00:00 tonight/);
  assert.equal(causeOf([{ kind: 'mail' }, { kind: 'plan' }]), 'mail+plan');
  assert.equal(causeOf([]), 'other');
});
