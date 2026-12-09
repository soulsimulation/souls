// node --test tools/world-launcher/old-engine-refusal.test.mjs
// #6380: production runs no old world, so the launcher starts no old-engine child. With no injected command and no
// `oldEngine` (the command line's --old-engine), a registry world is refused with 503 world.old-engine and no process
// starts. An injected command, or oldEngine, still runs.
// #6403: fork and shard are removed. A registry entry marked `fork` is refused the same way, even with oldEngine; the
// operator routes register-fork and remove-fork answer 410 world.old-engine; a New world with the directory unbound
// answers 503 world.old-engine and makes nothing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ChildPool } from './children.mjs';
import { openLauncher } from './launcher.mjs';
import { testPort } from '../lib/test-port.ts';

const P = await testPort(12);

test('the pool: no command and no oldEngine refuses a world with code old-engine', () => {
  const dir = mkdtempSync(join(tmpdir(), 'old-engine-pool-'));
  try {
    const pool = (o = {}) => new ChildPool({ root: dir, range: [P + 1, P + 2], logDir: join(dir, 'logs'), publicOrigin: 'http://sim.test', ...o });
    const world = { slug: 'old', dataDir: join(dir, 'old') };
    assert.equal(pool().refused(world)?.code, 'old-engine');
    assert.equal(pool({ oldEngine: true }).refused(world), null, '--old-engine runs it');
    assert.equal(pool({ command: () => ({ cmd: 'true', args: [] }) }).refused(world), null, 'an injected command runs it');
    const fork = { ...world, fork: { of: 'eden' } };
    assert.equal(pool().refused(fork)?.code, 'old-engine', 'a fork (#6403)');
    assert.equal(pool({ oldEngine: true }).refused(fork)?.code, 'old-engine', 'a fork, even with --old-engine');
    assert.equal(pool({ command: () => ({ cmd: 'true', args: [] }) }).refused(fork)?.code, 'old-engine', 'a fork, even with a command');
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

const openWith = async (at, worlds, o = {}) => {
  const dir = mkdtempSync(join(tmpdir(), 'old-engine-6403-')), data = join(dir, 'data');
  mkdirSync(data, { recursive: true });
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds }));
  const L = await openLauncher({ port: at, range: [at + 1, at + 2], dataDir: data, devAuth: true, publicOrigin: `http://127.0.0.1:${at}`, eager: 0, log: () => {}, ...o });
  return { L, data, done: async () => { await L.close(); rmSync(dir, { recursive: true, force: true }); } };
};

test('#6403: a registry entry marked fork answers 503 world.old-engine, even with --old-engine, and no child starts', async () => {
  const { L, done } = await openWith(P + 3, [{ slug: 'mars', name: 'Mars', template: 'fork', fork: { of: 'mars', descriptor: '/nonexistent/mars.json', accounts: '/nonexistent/accounts.sqlite' }, createdAt: 1 }], { oldEngine: true });
  try {
    for (const path of ['/w/mars/v1/config', '/w/mars/healthz']) {
      const r = await fetch(`${L.url}${path}`);
      assert.equal(r.status, 503, path);
      assert.equal((await r.json()).code, 'world.old-engine', path);
    }
    assert.ok(!L.pool.state('mars')?.child, 'no child process was started');
  } finally { await done(); }
});

test('#6403: register-fork and remove-fork answer 410 world.old-engine and change nothing', async () => {
  const { L, done } = await openWith(P + 6, [{ slug: 'mars', name: 'Mars', template: 'fork', fork: { of: 'mars' }, createdAt: 1 }]);
  try {
    for (const [op, body] of [['register-fork', { slug: 'eden', descriptor: '/nonexistent/eden.json' }], ['remove-fork', { slug: 'mars' }]]) {
      const r = await fetch(`${L.url}/__sim/op/${op}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
      assert.equal(r.status, 410, op);
      assert.equal((await r.json()).code, 'world.old-engine', op);
    }
    assert.deepEqual(L.registry.worlds.map((w) => w.slug), ['mars'], 'nothing registered, nothing removed');
    assert.equal(L.pool.kids.size, 0, 'no child process was started');
  } finally { await done(); }
});

test('#6403: a New world with the directory unbound answers 503 world.old-engine and makes nothing', async () => {
  const { L, data, done } = await openWith(P + 9, []);
  try {
    const r = await fetch(`${L.url}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: 'Fresh', template: 'empty' }) });
    assert.equal(r.status, 503);
    assert.equal((await r.json()).code, 'world.old-engine');
    assert.equal(L.registry.worlds.length, 0, 'no world registered');
    assert.ok(!existsSync(join(data, 'worlds')) || readdirSync(join(data, 'worlds')).length === 0, 'no world directory made');
    assert.equal(L.pool.kids.size, 0, 'no child process was started');
  } finally { await done(); }
});
