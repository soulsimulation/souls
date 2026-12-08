// node --test tools/world-launcher/creator-auth.test.mjs
// #2839 A: the creator check as the launcher runs it (a child per check, the Clerk env file by path, the token on
// stdin), through the launcher's own verify-session.mjs: an account for a good session, null for bad ones; with the
// JWKS unavailable it refuses (fails closed). A synthetic issuer and the test-only JWKS preload: no network.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { verifiedCreator } from './creator-auth.mjs';
import { clerkKeys, ISSUER, PUBLISHABLE_KEY } from '../lib/clerk-fixture.ts';

const root = new URL('../../', import.meta.url).pathname;
const preload = new URL('../lib/clerk-jwks-preload.mjs', import.meta.url).pathname;
const ORIGIN = 'https://sim.example.test';
const dir = mkdtempSync(join(tmpdir(), 'creator-auth-'));
test.after(() => rmSync(dir, { recursive: true, force: true }));
const keys = await clerkKeys(ORIGIN);
const jwks = join(dir, 'jwks.json');
writeFileSync(jwks, JSON.stringify({ keys: [keys.jwk] }));
const envFile = join(dir, 'clerk.env');
writeFileSync(envFile, [`CLERK_PUBLISHABLE_KEY=${PUBLISHABLE_KEY}`, `CLERK_ISSUER_URL=${ISSUER}`, `CLERK_AUTHORIZED_PARTIES=${ORIGIN}`,
  `SIM_TEST_JWKS_FILE=${jwks}`, `NODE_OPTIONS=--import=${preload}`, ''].join('\n'));
const auth = { envFile, registryPath: join(dir, 'accounts.sqlite') };
const check = (token) => verifiedCreator(token === undefined ? undefined : `Bearer ${token}`, auth, ORIGIN + '/', root);

test('a good session gives its account, the same one each time; bad ones give null', async () => {
  const now = Math.floor(Date.now() / 1000), good = await keys.sign('user_alice');
  const bad = {
    expired: await keys.sign('user_alice', { exp: now - 1 }),
    'wrong issuer': await keys.sign('user_alice', {}, 'https://other.example.test'),
    'wrong authorized party': await keys.sign('user_alice', { azp: 'https://evil.example.test' }),
    tampered: (() => { const [h, p, s] = good.split('.'); const c = JSON.parse(Buffer.from(p, 'base64url')); return `${h}.${Buffer.from(JSON.stringify({ ...c, sub: 'user_mallory' })).toString('base64url')}.${s}`; })(),
    'another key': await (await clerkKeys(ORIGIN)).sign('user_alice'),
  };
  const id = await check(good);
  assert.match(id, /^acct_/, 'a good session');
  assert.equal(await check(good), id, 'the same registry row again');
  for (const [name, t] of Object.entries(bad)) assert.equal(await check(t), null, name);
  assert.equal(await check(undefined), null);
});

test('the JWKS unavailable: the new check fails closed', async () => {
  const good = await keys.sign('user_bob');
  writeFileSync(jwks, 'not json');
  assert.equal(await check(good), null, 'unreadable JWKS');
  writeFileSync(jwks, JSON.stringify({ keys: [] }));
  assert.equal(await check(good), null, 'no keys');
  writeFileSync(jwks, JSON.stringify({ keys: [keys.jwk] }));
  assert.match(await check(good), /^acct_/, 'and back');
});
