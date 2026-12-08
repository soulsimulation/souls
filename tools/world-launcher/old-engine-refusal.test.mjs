// node --test tools/world-launcher/old-engine-refusal.test.mjs
// #6380: production runs no old world, so the launcher starts no old-engine child. With no injected command and no
// `oldEngine` (the command line's --old-engine), a registry world is refused with 503 world.old-engine and no process
// starts. An injected command, or oldEngine, still runs; a fork is #6403's and is not refused here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ChildPool } from './children.mjs';
import { openLauncher } from './launcher.mjs';
import { testPort } from '../lib/test-port.ts';

const P = await testPort(3);

test('the pool: no command and no oldEngine refuses a world with code old-engine', () => {
  const dir = mkdtempSync(join(tmpdir(), 'old-engine-pool-'));
  try {
    const pool = (o = {}) => new ChildPool({ root: dir, range: [P + 1, P + 2], logDir: join(dir, 'logs'), publicOrigin: 'http://sim.test', ...o });
    const world = { slug: 'old', dataDir: join(dir, 'old') };
    assert.equal(pool().refused(world)?.code, 'old-engine');
    assert.equal(pool({ oldEngine: true }).refused(world), null, '--old-engine runs it');
    assert.equal(pool({ command: () => ({ cmd: 'true', args: [] }) }).refused(world), null, 'an injected command runs it');
    assert.equal(pool().refused({ ...world, fork: { from: 'eden' } }), null, 'a fork is #6403\'s');
    assert.equal(pool({ refuse: () => 'moved' }).refused(world)?.code, 'new-engine', 'a moved world keeps its own refusal');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the launcher: a registry world answers 503 world.old-engine and no child process exists', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'old-engine-launcher-')), data = join(dir, 'data');
  mkdirSync(data, { recursive: true });
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [{ slug: 'old', name: 'Old', template: 'empty', createdAt: 1 }] }));
  const L = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, devAuth: true, publicOrigin: `http://127.0.0.1:${P}`, eager: 0, log: () => {} });
  try {
    for (const path of ['/w/old/v1/config', '/w/old/healthz']) {
      const r = await fetch(`${L.url}${path}`);
      const body = await r.json();
      assert.equal(r.status, 503, path);
      assert.equal(body.code, 'world.old-engine', path);
    }
    const st = L.pool.state('old');
    assert.ok(!st?.child, 'no child process was started');
    assert.notEqual(L.pool.status('old').status, 'running');
  } finally { await L.close(); rmSync(dir, { recursive: true, force: true }); }
});
