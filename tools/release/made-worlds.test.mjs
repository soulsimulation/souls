import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { madeSince, archiveWorld, unlistWorld, archiveMadeSince, allArchived, ownWorlds, OWN_WORLDS, STANDING_WORLD, archiveLeftovers, isCheckWorld } from './made-worlds.mjs';

/** A page whose evaluate answers the archive and list asks in turn, as the directory would. */
const fakePage = (answers, listed) => {
  const asked = [];
  return { asked, evaluate: async (fn, arg) => {
    if (arg.path === OWN_WORLDS) return { status: 200, body: { worlds: listed.map((name) => ({ name })) } };
    asked.push(arg.world);
    const a = answers.shift();
    return a;
  } };
};

test('madeSince is the worlds seen now that were not seen before', () => {
  assert.deepEqual(madeSince(['eden', 'a'], ['eden', 'a', 'fd-god-a', 'walk-0152']), ['fd-god-a', 'walk-0152']);
  assert.deepEqual(madeSince(['eden'], ['eden']), []);
});

test('#8017: the standing world is never cleaned up, even when it was not there before', async () => {
  assert.deepEqual(madeSince([], ['eden', STANDING_WORLD, 'walk-0152']), ['eden', 'walk-0152']);
  const page = fakePage(['archived'], ['eden', STANDING_WORLD, 'walk-0152']);
  assert.deepEqual(await archiveMadeSince(page, ['eden']), [{ world: 'walk-0152', answer: 'archived' }]);
  assert.equal(await archiveWorld(page, STANDING_WORLD), 'standing-world', 'asked by name, it is not archived');
  assert.deepEqual(page.asked, ['walk-0152'], 'the directory was never asked to archive it');
});

test('archiveWorld asks again while the world is stopping, and returns the last answer', async () => {
  const page = fakePage(['pending', 'pending', 'archived'], []);
  assert.equal(await archiveWorld(page, 'walk-0152', { everyMs: 1 }), 'archived');
  assert.deepEqual(page.asked, ['walk-0152', 'walk-0152', 'walk-0152']);
  assert.equal(await archiveWorld(fakePage(['pending', 'pending'], []), 'w', { everyMs: 1, waitMs: 0 }), 'pending', 'bounded');
});

test('archiveMadeSince archives only the new worlds; a refusal stays visible', async () => {
  const page = fakePage(['archived', 'not-the-creator'], ['eden', 'fd-god-a', 'someone-else']);
  const rows = await archiveMadeSince(page, ['eden']);
  assert.deepEqual(rows, [{ world: 'fd-god-a', answer: 'archived' }, { world: 'someone-else', answer: 'not-the-creator' }]);
  assert.equal(allArchived(rows), true);
  assert.equal(allArchived([{ world: 'w', answer: 'pending' }]), false);
  assert.equal(allArchived([{ world: 'w', answer: 'archive-unavailable' }]), false);
});

/** soul.game as its front door routes it (v2/tools/ops/proxy/front-paths.json, production's file): the directory's
 *  paths go to a stand-in directory, every other path to the launcher, which serves no `/v1/worlds` (404, #6791). */
const FRONT = JSON.parse(readFileSync(new URL('../../v2/tools/ops/proxy/front-paths.json', import.meta.url), 'utf8'));
const DIRECTORY_PATHS = [...FRONT.directory.agent, ...FRONT.directory.worlds.paths, ...FRONT.directory.site['soul-game-moved.caddy']];
const toDirectory = (path) => DIRECTORY_PATHS.some((p) => (p.endsWith('/*') ? path.startsWith(p.slice(0, -1)) : path === p));

/** A signed-in page of that site: `evaluate` runs the clean-up's own code against it. The stand-in directory holds
 *  `rows` ({name, creator, unlisted?}) and answers as directoryd does: its own worlds to their creator, unlisted ones
 *  too, and an archive by the creator alone. */
const sitePage = (me, rows, launcher = () => [404, { error: 'not found' }]) => {
  const asked = [];
  const directory = (method, path, body) => {
    if (method === 'POST' && path === '/v1/worlds/mine') return [200, { worlds: rows.filter((r) => r.creator === me).map(({ name, unlisted }) => ({ name, unlisted })) }];
    if (method === 'POST' && path === '/v1/worlds/archive') {
      const row = rows.find((r) => r.name === body.world);
      if (!row) return [404, { refused: 'world-missing' }];
      if (row.creator !== me) return [403, { refused: 'not-the-creator' }];
      rows.splice(rows.indexOf(row), 1);
      return [200, { archived: true }];
    }
    return [404, { refused: 'not-found' }];
  };
  const fetch = async (path, init = {}) => {
    const method = init.method ?? 'GET';
    asked.push(`${method} ${path}`);
    const [status, body] = (toDirectory(path) ? directory : launcher)(method, path, init.body ? JSON.parse(init.body) : {}, init.headers ?? {});
    return { status, json: async () => body };
  };
  return { asked, evaluate: async (fn, arg) => {
    const saved = { window: globalThis.window, fetch: globalThis.fetch };
    globalThis.window = { Clerk: { loaded: true, session: { getToken: async () => 'session-token' } } };
    globalThis.fetch = fetch;
    try { return await fn(arg); } finally { globalThis.window = saved.window; globalThis.fetch = saved.fetch; }
  } };
};

test("#7589: on the site's real routes the clean-up lists its own worlds, an unlisted one too, and archives the new ones", async () => {
  const rows = [{ name: 'eden', creator: 'someone' }, { name: 'kept', creator: 'checker' }];
  const page = sitePage('checker', rows);
  const before = ['kept'];
  rows.push({ name: 'fd-god-a', creator: 'checker', unlisted: true }, { name: 'walk-0152', creator: 'checker' }, { name: 'other-new', creator: 'someone' });
  const archived = await archiveMadeSince(page, before);
  assert.deepEqual(archived, [{ world: 'fd-god-a', answer: 'archived' }, { world: 'walk-0152', answer: 'archived' }]);
  assert.equal(allArchived(archived), true);
  assert.deepEqual(rows.map((r) => r.name), ['eden', 'kept', 'other-new'], 'its own older world and others\' worlds are left alone');
  assert.ok(page.asked.every((a) => !a.startsWith('GET ')), `never the public list: ${page.asked}`);
});

/** A page whose provider script loads `loadMs` after the clean-up first looks, signed in once it has. */
const loadingPage = (loadMs, rows = [{ name: 'fd-god-a' }]) => ({ evaluate: async (fn, arg) => {
  const saved = { window: globalThis.window, fetch: globalThis.fetch };
  const clerk = {};
  globalThis.window = { Clerk: clerk };
  const timer = setTimeout(() => Object.assign(clerk, { loaded: true, session: { getToken: async () => 'session-token' } }), loadMs);
  globalThis.fetch = async () => ({ status: 200, json: async () => ({ worlds: rows }) });
  try { return await fn(arg); } finally { clearTimeout(timer); globalThis.window = saved.window; globalThis.fetch = saved.fetch; }
} });

test('#8017: ownWorlds waits for the provider to load before reading the session; one that never loads is signed out', async () => {
  // on soul.game the provider's script can still be loading 16 s after domcontentloaded: read early, a signed-in run said
  // "signed out" and then archived none of the worlds it made
  assert.deepEqual(await ownWorlds(loadingPage(600), { clerkWaitMs: 5000 }), ['fd-god-a']);
  await assert.rejects(ownWorlds(loadingPage(5000), { clerkWaitMs: 300 }), /made-worlds\.signed-out: .*did not load in 0 s/);
});

/** The test person's account as the directory holds it on 14 Dec (#8195): three walks' worlds never asked, two god walks
 *  stuck archiving (off the account's list), the standing world and a film's world. An archive ask answers pending
 *  once, then archived; a world is off the list once asked. */
function leftoverAccount() {
  const a = { listed: ['first-day-212t232427', 'first-day-213t014209', 'first-day-213t041017', STANDING_WORLD, 'mars-lab-7'],
    pending: new Set(['god-walk-6303', 'god-walk-6303-b']), asked: [] };
  a.page = { evaluate: async (_, arg) => {
    if (arg.path === OWN_WORLDS) return { status: 200, body: { worlds: a.listed.map((name) => ({ name })) } };
    a.asked.push(arg.world);
    if (a.listed.includes(arg.world)) { a.listed = a.listed.filter((w) => w !== arg.world); a.pending.add(arg.world); return 'pending'; }
    if (a.pending.delete(arg.world)) return 'archived';
    return 'world-missing';
  } };
  return a;
}

test('#8195: leftovers archives every check world the account holds and asks again for named pending ones; release-look stays', async () => {
  const a = leftoverAccount();
  const done = await archiveLeftovers(a.page, { again: ['god-walk-6303', 'god-walk-6303-b', STANDING_WORLD, 'mars-lab-7', 'first-day-213t041017'], everyMs: 1 });
  assert.deepEqual(done.rows, ['first-day-212t232427', 'first-day-213t014209', 'first-day-213t041017', 'god-walk-6303', 'god-walk-6303-b'].map((world) => ({ world, answer: 'archived' })));
  assert.equal(allArchived(done.rows), true);
  assert.deepEqual(done.kept, [{ world: STANDING_WORLD, why: 'the release look\'s standing world' }, { world: 'mars-lab-7', why: 'not a check\'s world' }]);
  assert.equal(done.others, 1, 'the film\'s world is counted, not named');
  assert.ok(!a.asked.includes(STANDING_WORLD) && !a.asked.includes('mars-lab-7'), 'the directory was never asked to archive them');
  assert.deepEqual(a.listed, [STANDING_WORLD, 'mars-lab-7']);
  // with nothing named, the standing world is still kept and said
  const b = leftoverAccount();
  const plain = await archiveLeftovers(b.page, { everyMs: 1 });
  assert.deepEqual(plain.rows.map((r) => r.world), ['first-day-212t232427', 'first-day-213t014209', 'first-day-213t041017']);
  assert.deepEqual(plain.kept, [{ world: STANDING_WORLD, why: 'the release look\'s standing world' }]);
  assert.ok(!b.asked.includes(STANDING_WORLD));
});

test('#8195: a check world is one a check names; never the standing world', () => {
  for (const w of ['first-day-213t041017', 'walk-0169b', 'walk-49201490117', 'god-walk-6303-b', 'recovery-release-175']) assert.ok(isCheckWorld(w), w);
  for (const w of [STANDING_WORLD, 'eden', 'mars-lab-7', 'rna-studio', 'first-day', 'walk-', 'Walk-1']) assert.ok(!isCheckWorld(w), w);
});

test('#8240: the standing world is unlisted by its creator through the site\'s own route, the launcher\'s, not the directory\'s', async () => {
  const rows = [{ name: STANDING_WORLD, creator: 'checker' }];
  // the launcher's owner route (launcher.mjs routeOnlyUnlisted): the creator's own sign-in, {unlisted}
  const launcher = (method, path, body, headers) => {
    if (method !== 'POST' || !/^\/__sim\/worlds\/[^/]+\/unlisted$/.test(path)) return [404, { error: 'not found' }];
    if (headers.authorization !== 'Bearer session-token') return [401, { ok: false, code: 'signin-required' }];
    const row = rows.find((r) => `/__sim/worlds/${r.name}/unlisted` === path);
    if (!row) return [404, { ok: false, code: 'not-found' }];
    row.unlisted = body.unlisted;
    return [200, { ok: true, slug: row.name, unlisted: body.unlisted }];
  };
  const page = sitePage('checker', rows, launcher);
  assert.equal(await unlistWorld(page, STANDING_WORLD), 'unlisted');
  assert.deepEqual(page.asked, [`POST /__sim/worlds/${STANDING_WORLD}/unlisted`]);
  assert.equal(rows[0].unlisted, true);
  assert.equal(await unlistWorld(page, 'nowhere'), 'not-found', 'a refusal is named');
});
