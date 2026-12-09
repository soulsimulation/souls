// node --test tools/world-launcher/launcher-auth.test.mjs
// The launcher in Clerk mode with stand-in worlds (fake-world.mjs) on a free block of ports. #6563: what the old world
// did with a signed-in creator (its god at birth, visitors, mint) went with the old engine.
// A synthetic Clerk issuer: the children get it from a test env file by path, plus a
// test-only preload that serves its JWKS (no network, no provider keys).
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readdirSync, rmSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { standIn } from './stand-in.mjs';
import { clerkKeys, ISSUER, PUBLISHABLE_KEY } from '../lib/clerk-fixture.ts';
import { testPort } from '../lib/test-port.ts';
const P0 = await testPort(10);

const PORT = P0 + 9, RANGE = [P0, P0 + 8], ORIGIN = `http://127.0.0.1:${PORT}`;
const PUBLIC_ORIGIN = 'https://satellite.example.test', PRIMARY = 'https://primary.example.test';
const satellite = { domain: 'satellite.example.test', signInUrl: PRIMARY + '/sign-in' };
const dir = mkdtempSync(join(tmpdir(), 'launcher-auth-test-'));
const templatesDir = join(dir, 'templates'); mkdirSync(templatesDir);
const preload = new URL('../../tools/lib/clerk-jwks-preload.mjs', import.meta.url).pathname;
let L, sign;
const api = (p, o = {}) => fetch(`${ORIGIN}${p}`, o);
const bearer = (t) => (t ? { authorization: `Bearer ${t}` } : {});
const create = (name, token) => api('/__sim/worlds', { method: 'POST', headers: { 'content-type': 'application/json', ...bearer(token) }, body: JSON.stringify({ name, template: 'empty' }) });
const getJson = async (p, token) => (await api(p, { headers: bearer(token) })).json();

before(async () => {
  const keys = await clerkKeys(PUBLIC_ORIGIN); sign = keys.sign;
  writeFileSync(join(dir, 'jwks.json'), JSON.stringify({ keys: [keys.jwk] }));
  const envFile = join(dir, 'clerk.env');
  writeFileSync(envFile, [`CLERK_PUBLISHABLE_KEY=${PUBLISHABLE_KEY}`, `CLERK_ISSUER_URL=${ISSUER}`, `CLERK_AUTHORIZED_PARTIES=${PUBLIC_ORIGIN},${PRIMARY}`,
    `SIM_TEST_JWKS_FILE=${join(dir, 'jwks.json')}`, `NODE_OPTIONS=--import=${preload}`, 'DEV_AUTH=1', 'WORLD_PATH=/w/eden', ''].join('\n'));
  L = await openLauncher({ port: PORT, range: RANGE, dataDir: join(dir, 'data'), templatesDir, authEnvFile: envFile, publicOrigin: PUBLIC_ORIGIN, clerkSatellite: satellite.domain, clerkSignInUrl: satellite.signInUrl, eager: 0, command: (w, port) => standIn(w, port), newAccountCreateLimit: 2, log: () => {} });
});
after(async () => { await L?.close(); rmSync(dir, { recursive: true, force: true }); });

test('Clerk launcher: homepage gets only the public Clerk settings; creating needs a sign-in', async () => {
  const list = await getJson('/__sim/worlds.json');
  assert.deepEqual(list.auth, { provider: 'clerk', clerkPublishableKey: PUBLISHABLE_KEY, clerkIssuer: ISSUER, authenticationOrigin: PUBLIC_ORIGIN, clerkSatellite: satellite });
  assert.equal(JSON.stringify(list).includes('jwks'), false);
  assert.equal((await create('Nobody World')).status, 401);
  assert.equal((await getJson('/__sim/worlds.json')).worlds.length, 0);
});

test('Clerk launcher: a dev token cannot allocate a first world', async () => {
  const r = await create('Dev World', 'dev:gene');
  assert.equal(r.status, 401); assert.match((await r.json()).message, /sign-in was not accepted/);
  assert.equal((await getJson('/__sim/worlds.json')).worlds.length, 0);
  assert.deepEqual(existsSync(join(dir, 'data', 'worlds')) ? readdirSync(join(dir, 'data', 'worlds')).filter((d) => d.startsWith('dev-world')) : [], []);
});

test('satellite primary bridge is no-store, CSP-protected, and rejects an external return address', async () => {
  const target = PUBLIC_ORIGIN + '/w/example/?__clerk_synced=false#join';
  const response = await api('/__sim/clerk-sign-in?redirect_url=' + encodeURIComponent(target));
  assert.equal(response.status, 200);
  assert.equal(response.headers.get('cache-control'), 'no-store');
  assert.equal(response.headers.get('referrer-policy'), 'no-referrer');
  assert.match(response.headers.get('content-security-policy'), /sha256-/);
  const html = await response.text();
  assert.ok(html.includes('clerk.browser.js')); // exact primary-origin behavior is covered by the bridge VM tests
  assert.equal((await api('/__sim/clerk-sign-in?redirect_url=https://attacker.test/')).status, 400);
});
