// Pairing a Soul to this machine's agent (Engine v2 W2, #2705): the daemon's side of the device grant (RFC 8628).
// It keeps a secret and sends the directory only its hash, prints a link and a short code for the owner to approve
// signed in, polls every `interval` seconds (5 more on "slow_down"), and writes the token it is handed once into
// credentials.json (mode 0600), the one file the daemon (R6) reads it from. The token is never printed or logged.
// It also writes the world's `history` into config.json, from what the world advertises (R16b, #3480): its
// `views/world.json` (`--advert`, else `<directory>/w/<world>/views/world.json`, where the origin serves a placed
// world), whose `history` is relative to the world's folder. No advert, no `history`; the pairing still succeeds.
// Then it fetches the world's kind entries into `<home>/kinds/` from the gateway (#3760, `refreshEntries`), which
// the daemon does again at each sign-in, so a restarted or changed world's kinds reach the client's own checks. A
// world's creator also gets the world's kinds text, `<home>/kinds/<world>.kinds` (`refreshKindsText`, #1960), which
// its edits are checked against: without it every library kind is `edit.kind-unknown`.
//
//   node v2/client/src/pair/pair.mjs --directory <origin> --world <key> --gateway <ws url> --device <name>
//        --label <agent label> [--soul <grant> | --creator <creator grant>] [--force] [--advert <url of world.json>]
//        [--name <the Soul's name>]
//   --name is what the new Soul is called: kept in config.json and on its owner's page, and carried by the daemon's own
//   first `life:join`, so it is born named. It never starts the Soul's daemon (N13): the agent's `start` does, after
//   telling its person. `souls.mjs pair` runs `pair` in the foreground (`here.mjs`); this program is the creator's.
//   With --creator (G7, #2796) it asks for the world's creator scope: `creator-<scope hex>-<n>`, kept as `c_<...>`.
//   Prints one JSON line with the link and code, then one with the outcome: `{ok, soul, history}` or `{ok: false, code}`.
//   The home is SOULS_HOME, else the nearest .souls, else ./.souls.

import { isMain } from '../../../../tools/lib/is-main.mjs';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, hostname } from 'node:os';
import { mkdir, readFile, rename, rm, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { writeGuide } from '../home/guide.mjs';
import { worldNameOf } from './address.mjs';
import { CREDENTIALS, Refused, findHome, makeHome } from '../home/home.mjs';

const SLOW_DOWN = 5;

function readJson(file) {
  try { return JSON.parse(readFileSync(file, 'utf8')); } catch (e) {
    if (e.code === 'ENOENT') return {};
    throw new Refused('home-unreadable', `${file.endsWith(CREDENTIALS) ? CREDENTIALS : file} cannot be read`);
  }
}

function writePrivate(file, value) {
  writeFileSync(`${file}.tmp`, JSON.stringify(value, null, 2) + '\n', { mode: 0o600 });
  chmodSync(`${file}.tmp`, 0o600);
  renameSync(`${file}.tmp`, file);
}

/** Where a world advertises itself by default: its folder under the origin's `w/` (as the page's `?world=`). */
export const advertOf = (directory, world) => new URL(`w/${encodeURIComponent(world)}/views/world.json`, `${new URL(directory).origin}/`).href;

/**
 * The history address a world advertises, as an absolute http(s) url ending in `/`, or null: `history` in its
 * `world.json`, relative to the world's folder (the advert's parent's parent).
 */
export async function advertisedHistory(advert, { within = 5000 } = {}) {
  try {
    const r = await fetch(advert, { signal: AbortSignal.timeout(within) });
    if (!r.ok) return null;
    const h = (await r.json())?.history;
    if (typeof h !== 'string') return null;
    const u = new URL(h.replace(/\/?$/, '/'), new URL('../', advert));
    return ['http:', 'https:'].includes(u.protocol) ? u.href : null;
  } catch {
    return null;
  }
}

/** The gateway's entries address from its socket address: `ws(s)://…/v2/ws` is `http(s)://…/v2/entries`. */
export function entriesOf(gateway) {
  const u = new URL(gateway);
  u.protocol = u.protocol === 'wss:' ? 'https:' : u.protocol === 'ws:' ? 'http:' : u.protocol;
  u.pathname = u.pathname.replace(/\/v2\/ws$/, '') + '/v2/entries';
  u.search = ''; u.hash = '';
  return u.href;
}

/**
 * The world's kind entries (#3760): fetched from the gateway's `GET /v2/entries` with the Soul's token, sent with the
 * tag of the last copy kept (`<home>/kinds/.entries-<world>.json`), so an unchanged world sends nothing. Each entry is
 * written as `<home>/kinds/<kind, : as .>.json`, where the checks read them (`check/state.mjs` `kindsIn`), and an
 * entry this world sent before and no longer does is removed. The world's activities as it serves them (one
 * `souls-activities/1` record after the entries: each one's served name, card, distance and place) go to
 * `<home>/kinds/.activities-<world>.json` (`activitiesServed`), removed when the world sends none. Resolves to
 * `{entries, changed}`; rejects on a refusal.
 */
export async function refreshEntries({ home, world, gateway, token, within = 10000 }) {
  const dir = join(home, 'kinds'), mark = join(dir, `.entries-${encodeURIComponent(world)}.json`);
  let held = {};
  try { held = JSON.parse(readFileSync(mark, 'utf8')); } catch { /* none kept yet */ }
  if (!(held.files ?? []).every((f) => existsSync(join(dir, f)))) held = { files: held.files }; // a file gone: fetch all
  // The served activities are in the same answer: a mark from before they were kept (no `activities`), or one whose
  // activities file is gone, is fetched again whole, not revalidated by its tag.
  if (held.activities === undefined || (held.activities && !existsSync(activitiesFile(home, world)))) held = { files: held.files };
  const r = await fetch(entriesOf(gateway), {
    headers: { authorization: `Bearer ${token}`, ...(held.etag ? { 'if-none-match': held.etag } : {}) },
    signal: AbortSignal.timeout(within),
  });
  if (r.status === 304) return { entries: held.files?.length ?? 0, changed: false };
  if (!r.ok) {
    let code = `entries-${r.status}`;
    try { const b = await r.json(); code = b.refused ?? b.code ?? code; } catch { /* not JSON */ }
    throw new Refused(code, `the gateway answered ${r.status} for the world's entries`);
  }
  const list = await r.json();
  if (!Array.isArray(list)) throw new Refused('entries-answer', 'the entries are not a list');
  await mkdir(dir, { recursive: true, mode: 0o700 });
  // Off the daemon's thread of control (fs/promises), and only the entries whose bytes changed: a world's 449 entries
  // written and renamed one by one, synchronously, held a new daemon's clock, sync and answers for 6 to 18 s on its
  // first sign-in, right after its pairing had written the same files (first run, 0.135).
  const files = [], served = activitiesFile(home, world);
  let written = 0;
  const activities = list.find((e) => e?.format === 'souls-activities/1' && Array.isArray(e.activities));
  if (activities) { await writeFile(`${served}.tmp`, JSON.stringify(activities)); await rename(`${served}.tmp`, served); } else await rm(served, { force: true });
  for (const e of list) {
    if (e?.format !== 'souls-entry/1' || typeof e.kind !== 'string' || !/^[\w.:@-]+$/.test(e.kind)) continue;
    const f = `${e.kind.replaceAll(':', '.')}.json`, text = JSON.stringify(e);
    files.push(f);
    if (await readFile(join(dir, f), 'utf8').then((t) => t === text, () => false)) continue;
    await writeFile(join(dir, `${f}.tmp`), text);
    await rename(join(dir, `${f}.tmp`), join(dir, f));
    written++;
  }
  const now = new Set(files);
  for (const f of held.files ?? []) if (!now.has(f) && /^[\w.@-]+\.json$/.test(f)) await rm(join(dir, f), { force: true });
  await writeFile(`${mark}.tmp`, JSON.stringify({ etag: r.headers.get('etag'), files, activities: Boolean(activities) }) + '\n');
  await rename(`${mark}.tmp`, mark);
  return { entries: files.length, changed: true, written };
}

const activitiesFile = (home, world) => join(home, 'kinds', `.activities-${encodeURIComponent(world)}.json`);

/** The world's activities as it serves them (`refreshEntries`), `{format, activities}`; null when none are kept. */
export function activitiesServed(home, world) {
  try { return JSON.parse(readFileSync(activitiesFile(home, world), 'utf8')); } catch { return null; }
}

/**
 * The world's kinds text for its creator (#1960): the gateway's `GET /v2/kinds` (the world's `world.kinds`, written at
 * each start) into `<home>/kinds/<world>.kinds`, where the creator's checks read it (`daemon.mjs` `kindsText`), sent
 * with the tag of the copy kept (`<home>/kinds/.kinds-<world>.json`), so an unchanged world sends nothing. Resolves to
 * `{changed}`; rejects on a refusal.
 */
export async function refreshKindsText({ home, world, gateway, token, within = 10000 }) {
  if (!/^[\w-][\w.-]*$/.test(world)) throw new Refused('kinds-world', 'the world\'s key cannot name a file');
  const dir = join(home, 'kinds'), file = join(dir, `${world}.kinds`), mark = join(dir, `.kinds-${world}.json`);
  let held = {};
  try { held = JSON.parse(readFileSync(mark, 'utf8')); } catch { /* none kept yet */ }
  const u = new URL(entriesOf(gateway));
  u.pathname = u.pathname.replace(/\/v2\/entries$/, '/v2/kinds');
  const r = await fetch(u, {
    headers: { authorization: `Bearer ${token}`, ...(held.etag && existsSync(file) ? { 'if-none-match': held.etag } : {}) },
    signal: AbortSignal.timeout(within),
  });
  if (r.status === 304) return { changed: false };
  if (!r.ok) {
    let code = `kinds-${r.status}`;
    // #6304 A5: a front door that sends /v2/kinds to the old server (not the world's gateway) answers its own
    // `{code: "world.new-engine"}`: named as it is, not as a bare 404
    try { const b = await r.json(); code = b.refused ?? b.code ?? code; } catch { /* not JSON */ }
    throw new Refused(code, `the gateway answered ${r.status} for the world's kinds`);
  }
  const text = await r.text();
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  writeFileSync(`${file}.tmp`, text);
  renameSync(`${file}.tmp`, file);
  writeFileSync(`${mark}.tmp`, JSON.stringify({ etag: r.headers.get('etag') }) + '\n');
  renameSync(`${mark}.tmp`, mark);
  return { changed: true };
}

/**
 * The local id the daemon knows a Soul by, from its grant: `soul-<scope>-<n>` is `s_<scope>-<n>`; a world's creator,
 * `creator-<scope>-<n>`, is `c_<scope>-<n>` (G7, #2796).
 */
export const localId = (grant) => grant.startsWith('creator-') ? `c_${grant.slice('creator-'.length)}` : `s_${grant.slice('soul-'.length)}`;

/** #6304 G3: what a refusal at `pair` means, in one plain sentence with what fixes it. */
export const ASK_REFUSED = {
  'not-a-creator': 'the creator grant is malformed: copy the line from God Mode\'s Connect your agent again',
  name: 'the device or agent name is not plain text of at most 64 characters',
  world: 'that world is not one this directory knows: check the world\'s address',
};

/**
 * Asks, waits for the owner's approval, and keeps the token. `onAsk({link, code})` is called once the directory has
 * given the code, after `onAsked({secret, link, code, interval, polled})`, which a caller that may wait again keeps
 * (N13); `unit` is the milliseconds in a second of polling interval (tests shorten it). `resume` (what `onAsked` gave,
 * with the last `polled`) waits for that request again instead of asking anew, its first poll a full interval after
 * the last. `until` (a time of `now()`) bounds the wait: a poll that would fall after it is not made, and the wait
 * resolves to `{pending: true, interval, polled}`. Resolves to `{soul, grant}`; rejects with a `Refused` naming why
 * (and the device, for `soul-connected`).
 */
export async function pair({ home, directory, world, gateway, device, label, soul, creator, force = false, replaces, onAsk, onAsked, unit = 1000, sleep, onPoll, advert, name, resume, until, now = Date.now }) {
  const wait = sleep ?? ((ms) => new Promise((r) => setTimeout(r, ms)));
  // The token comes back in the poll's answer: over https, or plain http to this machine only.
  const at = new URL(directory);
  const loopback = ['localhost', '127.0.0.1', '[::1]'].includes(at.hostname) || at.hostname.endsWith('.localhost');
  if (at.protocol !== 'https:' && !(at.protocol === 'http:' && loopback)) throw new Refused('directory-not-https', 'the directory must be https, or http on this machine');
  const post = async (path, body) => {
    const r = await fetch(new URL(path, directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
    return r.json();
  };
  const secret = resume?.secret ?? randomBytes(32).toString('hex');
  const asked = resume ? { link: resume.link, code: resume.code, interval: resume.interval } : await post('/v1/pair/request', {
    secret_hash: createHash('sha256').update(secret).digest('hex'),
    // A creator (G7) names the world's creator grant its account holds; the directory never makes one. Each request
    // names the world it is paired for (W11): a creator's grant is its account's, the same in every world it made, so
    // the directory needs the world to check that world's owner at the approval (a created world, 26 Nov).
    // A new Soul's name (`--name`) goes with the request, so the owner's approval card shows it (trial of 0.137).
    device, label, force, world, ...(creator ? { scope: 'creator', soul: creator } : { scope: 'soul', ...(soul ? { soul } : { new: true, ...(name ? { name } : {}) }) }),
    // #6304 A3: the request this home waited on before, which this one supersedes (its secret proves the same home)
    ...(replaces ? { replaces } : {}),
  });
  if (asked.refused) throw new Refused(asked.refused, ASK_REFUSED[asked.refused] ?? 'the directory refused the request');
  let interval = asked.interval ?? 5, polled = resume?.polled ?? now();
  if (!resume) onAsked?.({ secret, link: asked.link, code: asked.code, interval, polled });
  onAsk?.({ link: asked.link, code: asked.code });
  // A resumed request's first poll keeps the directory's interval from its last (sooner is answered slow_down).
  let next = resume ? Math.max(0, polled + interval * unit - now()) : interval * unit;
  for (;;) {
    if (until !== undefined && now() + next > until) return { pending: true, interval, polled };
    await wait(next);
    next = interval * unit;
    const got = await post('/v1/pair/poll', { secret });
    polled = now();
    onPoll?.({ interval, pending: got.pending, polled });
    if (got.pending === 'slow_down') { interval = Math.max(got.interval ?? 0, interval + SLOW_DOWN); next = interval * unit; continue; }
    if (got.pending) continue;
    if (got.refused) throw Object.assign(new Refused(got.refused, got.device ? `connected to ${got.device}` : 'refused'), { device: got.device ?? null });
    if (typeof got.token !== 'string' || typeof got.grant !== 'string') throw new Refused('pair-answer', 'no token in the answer');
    makeHome(home); // a new home gets its .gitignore (0.133 Q2)
    const id = localId(got.grant);
    const [history, worldName] = await Promise.all([advertisedHistory(advert ?? advertOf(directory, world)), worldNameOf(directory, world)]);
    const configFile = join(home, 'config.json');
    const config = readJson(configFile);
    config.worlds = { ...config.worlds, [world]: { ...config.worlds?.[world], url: directory, gateway, ...(history ? { history } : {}), ...(worldName ? { name: worldName } : {}) } };
    // The Soul's name, which its daemon's first join carries (it is born named) and `list` shows.
    if (name) config.souls = { ...config.souls, [id]: { ...config.souls?.[id], id, world, name } };
    // #6074: written whole and renamed over the old one, so a crash never leaves the home's config half written.
    writeFileSync(`${configFile}.${process.pid}.tmp`, JSON.stringify(config, null, 2) + '\n');
    renameSync(`${configFile}.${process.pid}.tmp`, configFile);
    // #3760: the world's kinds, so the client's own checks know them; the Soul is paired whether or not they came.
    // Fetched before the token is written: a daemon can start only once the token is there (an agent's `look` the
    // moment its owner approves), and one started while these were still being written fetched them all again over
    // the same files at its sign-in (first run, 0.135).
    let entries;
    try { entries = (await refreshEntries({ home, world, gateway, token: got.token })).entries; } catch (e) { entries = { failed: e.code ?? 'entries-unreachable' }; }
    // #1960: a creator's edits are checked against the world's kinds text.
    let kinds;
    if (got.grant.startsWith('creator-')) {
      try { await refreshKindsText({ home, world, gateway, token: got.token }); kinds = 'kept'; } catch (e) { kinds = { failed: e.code ?? 'kinds-unreachable' }; }
    }
    const credFile = join(home, CREDENTIALS);
    const creds = existsSync(credFile) ? readJson(credFile) : {};
    creds.souls = { ...creds.souls, [id]: { ...creds.souls?.[id], [world]: { token: got.token } } };
    writePrivate(credFile, creds);
    // R19: the folder's guide names who lives here now. The Soul is paired whether or not the guide could be written.
    // Its owner's page shows the same name; the Soul is paired whether or not the directory took it.
    let named;
    if (name) {
      try { const r = await post('/v1/pair/profile', { token: got.token, name }); named = r?.profile?.name ? 'kept' : { failed: r?.refused ?? 'profile' }; } catch { named = { failed: 'profile-unreachable' }; }
    }
    let guide;
    try { guide = writeGuide(home); } catch (e) { guide = { failed: String(e.message ?? e).slice(0, 120) }; }
    // #3702: the world's welcome, shown to the Soul as it arrives.
    return { soul: id, grant: got.grant, history, entries, ...(kinds ? { kinds } : {}), ...(name ? { name, named } : {}), guide, ...(typeof got.welcome === 'string' ? { welcome: got.welcome } : {}) };
  }
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const opt = (n) => { const k = args.indexOf(n); return k >= 0 ? args[k + 1] : undefined; };
  const say = (v) => console.log(JSON.stringify(v));
  try {
    for (const n of ['--directory', '--world', '--gateway']) if (!opt(n)) throw new Refused('usage', `${n} is needed`);
    // 0.133 Q2: a pairing never lands in a parent folder's home, unless `--home` names it
    const home = findHome({ cwd: process.cwd(), env: process.env, homedir: homedir(), adds: true, named: opt('--home') ?? null });
    const out = await pair({
      home, directory: opt('--directory'), world: opt('--world'), gateway: opt('--gateway'),
      device: opt('--device') ?? hostname().slice(0, 64), label: opt('--label') ?? 'agent',
      soul: opt('--soul'), creator: opt('--creator'), force: args.includes('--force'), advert: opt('--advert'), name: opt('--name')?.trim() || undefined,
      onAsk: ({ link, code }) => say({ ok: true, step: 'approve', link, code, say: `Open the link while signed in to ${new URL(link, opt('--directory')).host}, check the code matches, and approve. The card also appears on the world page if it is open.` }),
    });
    say({ ok: true, ...out });
  } catch (e) {
    say({ ok: false, code: e.code ?? 'failed', ...(e.device ? { device: e.device } : {}), detail: String(e.message ?? e).slice(0, 200) });
    process.exitCode = 1;
  }
}
