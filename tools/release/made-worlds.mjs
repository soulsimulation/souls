// Worlds a check made on the live site, archived before the check passes (memory M1, #5481). A world made by a
// release's post-check or a first-day run is an empty world that otherwise runs, and holds about 1.9 GB, for ever
// (28 Nov: walk-0148 to walk-0151 and fd-god-a were 9.5 GB of the 19.9 GB the worlds held; unlisting stopped none).
//
// Archive is the creator's own: the directory's `POST /v1/worlds/archive` {world, confirm} (God Mode's Forsake world
// sends the same, apps/web/src/god-ui/v2-forsake.ts), which the placement oneshot `v2/tools/ops/archive-world.mjs`
// carries out: it fences the world, stops its world and gateway and keeps all its data (v2/docs/runbook/world-archive.md).
// An archived world is off the list and holds no memory. Nothing here deletes.
//
// Every call runs in a page of the site, signed in with that page's own session (the page's provider token as the
// bearer, as the page itself sends it); the directory is the site's own origin (the page config's `v2Directory` is "/").

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Where the signed-in creator's own worlds are listed, unlisted ones too: the directory's `POST /v1/worlds/mine`, which
 *  the site sends to it (v2/tools/ops/proxy/front-paths.json, directory.worlds). Never the public list: `GET /v1/worlds`
 *  is the launcher's, not the directory's, and leaves unlisted worlds out (#7589). */
export const OWN_WORLDS = '/v1/worlds/mine';

/** The world the test person keeps for the release look's God Mode row (#8017): made once on the live site through the
 *  ordinary New World flow, and never archived by a check's clean-up (`madeSince` and `archiveWorld` leave it out by name). */
export const STANDING_WORLD = 'release-look';

/** How long a page may take to load the provider's script before its session is read: on soul.game it can still be
 *  loading 16 s after `domcontentloaded`, and read early a signed-in page says signed out (#8017). */
export const CLERK_WAIT_MS = 30_000;

/** The names of the worlds the signed-in account made and still holds (directoryd `Worlds::mine`). */
export async function ownWorlds(page, { clerkWaitMs = CLERK_WAIT_MS } = {}) {
  const r = await page.evaluate(async ({ path, waitMs }) => {
    // the provider's script loads after the page: wait for it (or the time) before reading the session
    const until = Date.now() + waitMs;
    while (!window.Clerk?.loaded && Date.now() < until) await new Promise((r) => setTimeout(r, 250));
    const token = await window.Clerk?.session?.getToken?.().catch(() => null);
    if (!token) return { signedOut: true, loaded: !!window.Clerk?.loaded };
    const res = await fetch(path, { method: 'POST', headers: { authorization: `Bearer ${token}` }, cache: 'no-store' });
    return { status: res.status, body: await res.json().catch(() => null) };
  }, { path: OWN_WORLDS, waitMs: clerkWaitMs });
  if (r.signedOut) throw new Error(`made-worlds.signed-out: the profile is not signed in${r.loaded ? '' : ` (the provider's script did not load in ${Math.round(clerkWaitMs / 1000)} s)`}`);
  if (r.status !== 200 || !Array.isArray(r.body?.worlds)) throw new Error(`made-worlds.list-refused: ${r.status}`);
  return r.body.worlds.map((w) => w.name).filter((n) => typeof n === 'string');
}

/** One archive ask: 'archived', 'pending' (the world is stopping), or the directory's refusal name. */
async function askArchive(page, world, clerkWaitMs) {
  return page.evaluate(async ({ world, waitMs }) => {
    const until = Date.now() + waitMs;
    while (!window.Clerk?.loaded && Date.now() < until) await new Promise((r) => setTimeout(r, 250));
    const token = await window.Clerk?.session?.getToken?.().catch(() => null);
    if (!token) return 'signed-out';
    const res = await fetch('/v1/worlds/archive', { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
      body: JSON.stringify({ world, confirm: world }), cache: 'no-store' });
    const d = await res.json().catch(() => ({}));
    return d.archived === true ? 'archived' : d.pending === true ? 'pending' : typeof d.refused === 'string' ? d.refused : `http-${res.status}`;
  }, { world, waitMs: clerkWaitMs });
}

/** Archives `world` and waits until the directory says it is archived (asking again reads the same request; it never
 *  starts a second one). At most `waitMs` (the operator command waits 90 s for its own result). → the last answer;
 *  'standing-world', unasked, for the release look's own world (`STANDING_WORLD`). */
export async function archiveWorld(page, world, { waitMs = 120_000, everyMs = 3000, clerkWaitMs = CLERK_WAIT_MS } = {}) {
  if (world === STANDING_WORLD) return 'standing-world';
  const until = Date.now() + waitMs;
  let answer = await askArchive(page, world, clerkWaitMs);
  while (answer === 'pending' && Date.now() < until) { await sleep(everyMs); answer = await askArchive(page, world, clerkWaitMs); }
  return answer;
}

/** #8240: takes `world` off the public list, as its creator: the site's `POST /__sim/worlds/<world>/unlisted`
 *  {unlisted: true} (the launcher sets the directory's row, `routeOnlyUnlisted`), which keeps it served at its address.
 *  The standing world is unlisted when it is made, so the home page never shows it. → 'unlisted', or the refusal's code. */
export async function unlistWorld(page, world, { clerkWaitMs = CLERK_WAIT_MS } = {}) {
  return page.evaluate(async ({ path, waitMs }) => {
    const until = Date.now() + waitMs;
    while (!window.Clerk?.loaded && Date.now() < until) await new Promise((r) => setTimeout(r, 250));
    const token = await window.Clerk?.session?.getToken?.().catch(() => null);
    if (!token) return 'signed-out';
    const res = await fetch(path, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
      body: JSON.stringify({ unlisted: true }), cache: 'no-store' });
    const d = await res.json().catch(() => ({}));
    return d.ok === true && d.unlisted === true ? 'unlisted' : typeof d.code === 'string' ? d.code : `http-${res.status}`;
  }, { path: `/__sim/worlds/${encodeURIComponent(world)}/unlisted`, world, waitMs: clerkWaitMs });
}

/** The worlds in `after` that were not in `before`, in order; never the standing world (`STANDING_WORLD`). */
export const madeSince = (before, after) => { const had = new Set(before); return after.filter((w) => !had.has(w) && w !== STANDING_WORLD); };

/** Archives every world the account holds now that it did not hold in `before` (an `ownWorlds` list). A world handed to
 *  it meanwhile is its own too; the directory refuses any it is not the creator of (`not-the-creator`). → [{world, answer}] */
export async function archiveMadeSince(page, before) {
  const out = [];
  for (const world of madeSince(before, await ownWorlds(page))) out.push({ world, answer: await archiveWorld(page, world) });
  return out;
}

/** Whether every answer leaves no world of the check's running: archived, gone (`world-missing`), or not the
 *  check's to archive (`not-the-creator`). */
export const allArchived = (rows) => rows.every((r) => ['archived', 'world-missing', 'not-the-creator'].includes(r.answer));

/** The names the release's checks give the worlds they make: the first-day walk (`first-day-<stamp>`), the post-check
 *  (`walk-<run>`), God Mode's walk (`god-walk-<n>`) and the recovery check (`recovery-release-<n>`). A film's or the
 *  rack-bay stage's world, or any other, is not a check's and stays. Never the standing world. */
export const CHECK_WORLD = /^(first-day|walk|god-walk|recovery-release)-[a-z0-9-]+$/;
export const isCheckWorld = (name) => name !== STANDING_WORLD && CHECK_WORLD.test(name);

/** Archives the check worlds a check left behind (#8195): every check's world the account still holds, and each world
 *  named in `again` (one whose archive is pending is off the account's list, so only its name can ask for it again; the
 *  directory then runs that same request, v2/docs/runbook/world-archive.md). A named world that is not a check's, and
 *  the standing world, are never asked. → {rows: [{world, answer}], kept: [{world, why}], others}: `kept` names only the
 *  standing world and the named ones; `others` counts the listed worlds that are not a check's (never named: one may be
 *  unlisted). */
export async function archiveLeftovers(page, { again = [], waitMs = 240_000, everyMs = 5000 } = {}) {
  const held = await ownWorlds(page);
  const kept = [], asked = [];
  for (const world of [...held.filter(isCheckWorld), ...again]) {
    if (asked.includes(world)) continue;
    if (world === STANDING_WORLD) { kept.push({ world, why: 'the release look\'s standing world' }); continue; }
    if (!isCheckWorld(world)) { kept.push({ world, why: 'not a check\'s world' }); continue; }
    asked.push(world);
  }
  if (held.includes(STANDING_WORLD) && !kept.some((k) => k.world === STANDING_WORLD)) kept.push({ world: STANDING_WORLD, why: 'the release look\'s standing world' });
  const rows = [];
  for (const world of asked) rows.push({ world, answer: await archiveWorld(page, world, { waitMs, everyMs }) });
  return { rows, kept, others: held.filter((w) => w !== STANDING_WORLD && !isCheckWorld(w)).length };
}
