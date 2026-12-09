import test from 'node:test';
import assert from 'node:assert/strict';
import { cdnState, stateLine } from './cdn-state.mjs';

// Recorded from https://soul.game on 8 Dec 2026 (release 0.157), signed out, cut to the fields the script reads.
const SLUGS = ['mars-college-2027', 'eden', 'verdelis-eden', 'rna-studio', 'godmode-lab', 'mars-college-2026', 'little-martians-arium'];
const LIST = { contract: 'local-worlds/1', worlds: SLUGS.map((slug) => ({ slug, key: slug, configPath: `/w/${slug}/v1/config`, engine: 'new' })) };
const config = (slug) => ({ worldKey: slug, v2Stream: `/s/w/${slug}/everyone/`, v2Replica: `/w/${slug}/v2/replica/603ce792b052003f/replica.js`,
  ...(slug === 'eden' ? { v2StreamOrigin: 'https://stream.soul.game' } : {}) });

const answers = (table) => async (url) => {
  const u = new URL(url), body = table[u.pathname];
  if (body === undefined) return new Response('not found', { status: 404 });
  if (body instanceof Error) throw body;
  return Response.json(body);
};

test('the recorded site: seven lines, the stream on the CDN for Eden only, code and library on the origin for all', async () => {
  const table = { '/__sim/worlds.json': LIST, ...Object.fromEntries(SLUGS.map((s) => [`/w/${s}/v1/config`, config(s)])) };
  const lines = await cdnState('https://soul.game', { fetcher: answers(table) });
  assert.equal(lines.length, 7);
  assert.equal(lines[1], 'eden stream: cdn  code: origin  library: origin');
  assert.deepEqual(lines.filter((l) => l.includes('stream: cdn')), [lines[1]]);
  assert.ok(lines.every((l) => l.endsWith('code: origin  library: origin')));
});

test('a world with the first-load copies named reads code and library from the CDN', () => {
  const c = { ...config('eden'), appCdn: 'https://cdn.soul.game/assets/app/', v2ReplicaCdn: 'https://cdn.soul.game/assets/replica/603ce792b052003f/replica.js' };
  assert.equal(stateLine('eden', c), 'eden stream: cdn  code: cdn  library: cdn');
});

test('a world whose config does not read is named, and the others still print', async () => {
  const table = { '/__sim/worlds.json': LIST, ...Object.fromEntries(SLUGS.filter((s) => s !== 'rna-studio').map((s) => [`/w/${s}/v1/config`, config(s)])) };
  const lines = await cdnState('https://soul.game', { fetcher: answers(table) });
  assert.equal(lines.length, 7);
  assert.equal(lines[3], 'rna-studio unreadable (HTTP 404)');
});

test('a list that does not read rejects', async () => {
  await assert.rejects(cdnState('https://soul.game', { fetcher: answers({}) }), /HTTP 404/);
  await assert.rejects(cdnState('https://soul.game', { fetcher: answers({ '/__sim/worlds.json': { worlds: null } }) }), /cdn-state.list-invalid/);
});
