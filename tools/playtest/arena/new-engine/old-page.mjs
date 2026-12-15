#!/usr/bin/env node
// The old page (apps/web) on a local new-engine world, in one command (0.135 P5). Until the old page draws ground and
// buildings from the stream alone (0.135 W2), its shell comes from the world launcher's copy of the same template, and
// `tools/world-launcher/v2-switch.mjs` points that page at the new engine, as on soul.game:
//
//   1. `v2/tools/dev/run.sh --facts`: the new engine's world from the template (world.mjs), its gateway, directory and
//      origin; its Souls are paired and act there (seat.mjs).
//   2. the launcher (dev sign-in, fake minds, its data under this run's folder) makes the page's shell world: its row
//      and slug, with the stand-in world as its program (shell-launcher.mjs), served by the new engine once switched.
//   3. a second front door, the production one (`v2/tools/ops/proxy/soul-game.caddy`) with this run's addresses, routes
//      that world's page to the launcher and its stream, agents and pairing to run.sh's programs.
//   4. `v2-switch.mjs` binds the world to the new engine's stream (run.sh's routes file gains its entry).
//
// run.sh's programs are release builds, as on soul.game (`releaseBin`: built once, or V2_BIN's): a debug world does not
// keep real time on Eden on a busy laptop.
//
//   node tools/playtest/arena/new-engine/old-page.mjs [--template worlds/templates/hello-hamlet.json] [--dir <folder>] [--create [--maker <name>]] [--bodies <dir>]
//
// --bodies: a built body catalogue (`v2/tools/import-body/presets.ts --out <dir>`), served at the world's `v2/bodies/`
// as soul.game's binding `bodiesDir` serves it, so the page draws a body kind a Soul wears (`souls.mjs wear <preset>`;
// the engine's world needs the same `bodies.json` in its folder to admit the wear).
//
// --create (0.135 W1): no old world at all. The launcher makes worlds on the new engine (on wherever it has a binding): the
// home page's New world goes to the directory's create as the signed-in person, and the world is served at /w/<slug>/
// and listed once its route is registered. Locally the create and its placement are `localCreate` (below): the
// directory's create contract (`POST /v1/worlds`, `world-starting` until placed), the creator the person the directory
// signs in, and the world placed by routing its name like run.sh's world (its gateway and stream), as placement's
// route does on soul.game (v2/tools/ops/place-created-world.mjs). It prints `ready <url>`: the home page.
// Every world made is run.sh's one world under another name, and that world has one creator, fixed when it is seeded
// (its gateway's `--creator`, the directory's `--test-own`, worldd's record): `--maker` names that test person (run.sh's
// V2_CREATOR; default Ada). The page's dev sign-in lower-cases a name, so a person who makes worlds on the page signs
// in as a lower-case maker (`--maker newcomer`). A create by anyone else is refused `not-the-creator` (#6652: it made a
// world whose maker had no God mode).
//
// It prints `ready <url>` (the old page of the world), and runs until stopped (Ctrl-C or SIGTERM), which stops everything
// it started. A recorder sets its picture's time of day with `?hour=HH:MM` on that address (the light only; the world's
// clock is the engine's). Needs a built apps/web (`pnpm --filter web build`), the people's character set
// (`pnpm build:viewer`, or --mars-web), caddy and what run.sh needs. Loopback only, fake minds, never a production world.
import { spawn, execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, openSync, closeSync, readFileSync, renameSync, symlinkSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { sleep } from '../../lib/clock.mjs';
import { WORLD, freePorts, startWorld, stopWorld, runOwnedCommand } from './world.mjs';
import { REPLICA_PKG } from './seat.mjs';
import { publishCanonicalAppearance } from '../../../world-launcher/canonical-appearance.mjs';

export const FRONT_FILE = join(REPO_ROOT, 'v2/tools/ops/proxy/soul-game.caddy');
export const MARS_WEB = join(REPO_ROOT, 'mars/viewer/dist/client');
const LAUNCHER = join(REPO_ROOT, 'tools/world-launcher/launcher.mjs');
const SWITCH = join(REPO_ROOT, 'tools/world-launcher/v2-switch.mjs');

/** The client this run's world serves its agents: the pinned release's served set (`v2/client/pin.mjs served`, as a
 *  Souls release bundles it), fetched by hash, never a build of the carried tree under v2/client (#6932).
 *  SOUL_RELEASE_FROM takes the pinned file from a local build, as pin.mjs does; `opts` are pin.mjs `served`'s.
 *  SOUL_CLIENT_RELEASE=<dist>/release.json (a candidate built from soulsimulation/soul, `node tools/release.mjs build`)
 *  serves that release in the pin's place, pinned as a cut pins it: the only release served, and the floor (#7189). */
export async function pinnedClient(out, { checkout = REPO_ROOT, from = process.env.SOUL_RELEASE_FROM || undefined,
  candidate = process.env.SOUL_CLIENT_RELEASE || undefined, ...opts } = {}) {
  const { served, readPin } = await import(pathToFileURL(join(checkout, 'v2/client/pin.mjs')).href);
  if (candidate && !opts.pin) {
    const rel = JSON.parse(readFileSync(candidate, 'utf8'));
    const pin = { ...readPin(), version: rel.version, sha256: rel.sha256, bytes: rel.bytes, minVersion: rel.version, supported: [] };
    return served({ out, pin, from: join(resolve(candidate), '..', `soul-client-${rel.version}.tar`), ...opts });
  }
  return served({ out, from, ...opts });
}

/** The production front door with this run's addresses and folders in place of the install's (as check-0132 builds it). */
export function frontDoor(front, { base, launcher, directory, origin, web, slugs, caddyDir, checkout = REPO_ROOT }) {
  return `{\n\tadmin off\n\tauto_https off\n\tpersist_config off\n\tdefault_bind 127.0.0.1\n\tstorage file_system "${caddyDir}"\n}\n` + front
    .replaceAll('https://soul.game', base).replaceAll('localhost:@@PRODUCTION_PORT@@', `127.0.0.1:${launcher}`)
    .replaceAll('localhost:7310', directory).replaceAll('localhost:7320', origin).replaceAll('localhost:7330', origin)
    .replaceAll('/usr/local/lib/souls/web', web).replaceAll('/var/lib/souls-routes/slugs', slugs)
    // the pairing card (/pair) and its script files: this checkout's built old page, as soul.game serves its release's
    .replaceAll('/srv/sim-worlds/production/apps/web/dist', join(checkout, 'apps/web/dist'))
    .replaceAll('/srv/sim-worlds/production/tools/world-launcher/deploy/caddy', join(checkout, 'tools/world-launcher/deploy/caddy'));
}

/** run.sh's routes file with `slug` routed to its own world (`dev`)'s gateway, its stream and history under the slug's
 *  own name (`/s/w/<slug>/…`, served by `streamLinks`), as soul.game names a world's stream: the page takes the world's
 *  name from its stream path (owner-mailbox.ts `v2WorldName`), and asks the directory for that world's pairing requests
 *  and Souls under it, the name an agent pairs with (the bootstrap's `world`, the routes key). `dev` stays routed. */
export function withRoute(routes, slug, from = 'dev') {
  const dev = routes.worlds?.[from];
  if (!dev) throw new Error(`the routes file has no ${from}`);
  const own = (p) => (typeof p === 'string' ? p.replace(`/s/w/${from}/`, `/s/w/${slug}/`) : p);
  return { ...routes, worlds: { ...routes.worlds, [slug]: { ...dev, stream: own(dev.stream), ...(dev.history ? { history: own(dev.history) } : {}), canonical: false } } };
}

/** The origin's files for `slug`'s stream and history: run.sh's links for `dev` (`public/w/dev/{views,history}`), again
 *  under the slug's name. */
export function streamLinks(worldDir, slug) {
  const at = join(worldDir, 'public/w', slug);
  mkdirSync(at, { recursive: true });
  for (const f of ['views', 'history']) if (!existsSync(join(at, f))) symlinkSync(join(worldDir, 'world', f), join(at, f));
}

/** The name a template gives its world ("Eden 2026"), which the launcher shows; else its file's name. */
export const displayName = (template) => { try { const n = JSON.parse(readFileSync(template, 'utf8')).name; return typeof n === 'string' && n.trim() ? n.trim().slice(0, 40) : templateName(template); } catch { return templateName(template); } };

/** The template's name as the launcher knows it (`worlds/templates/<name>.json`). */
export const templateName = (template) => basename(template).replace(/\.json$/, '');

function start(name, cmd, args, ready, { dir, env = {}, checkout = REPO_ROOT, onSpawn, signal, remaining = () => 180000 }) {
  const log = join(dir, 'logs', `${name}.log`);
  signal?.throwIfAborted();
  let p, out;
  try { out = openSync(log, 'a'); p = spawn(cmd, args, { cwd: checkout, env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', out], detached: true }); } finally { if (out !== undefined) closeSync(out); }
  try { onSpawn?.(p, { processGroup: true }); } catch (error) { kill(p); throw error; }
  let text = '';
  p.stdout.on('data', (d) => { text += d; writeFileSync(log, text); });
  return new Promise((ok, no) => {
    const finish = fn => { signal?.removeEventListener('abort', abort); clearTimeout(t); clearInterval(check); fn(); };
    const late = (error) => finish(() => { kill(p); no(error); });  // #8220: the caller never gets this one to stop it
    const abort = () => late(signal.reason);
    const t = setTimeout(() => late(new Error(`${name} readiness timeout: ${text.slice(-300)}`)), remaining());
    const check = setInterval(() => { if (!ready || ready.test(text) || ready.test(safeRead(log))) { finish(() => ok(p)); } }, 100);
    signal?.addEventListener('abort', abort, { once: true });
    p.on('error', e => finish(() => no(e)));
    p.on('exit', (c) => finish(() => no(new Error(`${name} ended (${c}): ${safeRead(log).slice(-300)}`))));
  });
}
const safeRead = (f) => { try { return readFileSync(f, 'utf8'); } catch { return ''; } };

/** The programs run.sh runs (its `BIN`): V2_BIN, else the Cargo target's release folder (`releaseBin`). */
const v2Bin = () => process.env.V2_BIN ?? join(process.env.CARGO_TARGET_DIR ?? join(REPO_ROOT, 'v2/target'), 'release');

/** run.sh's programs as soul.game runs them, optimised (PR #4790's finding): a debug `worldd` keeps a third to half of
 *  real time on Eden on a laptop (its parts fall minutes behind the world's clock, and a 73 s walk is drawn over 150 to
 *  270 s), where a release one keeps it. This engine version's shared build (`engine-build.mjs`, #5500: built once per
 *  v2/ version on this machine, put into the Cargo target's release folder); in CI, built into that folder (incremental
 *  after); with V2_BIN set, nothing is built and those are run. → the folder */
export function releaseBin() {
  if (process.env.V2_BIN) return process.env.V2_BIN;
  // a program's answer, not an import: nothing outside v2/ imports from it (K14)
  if (!process.env.CI) return JSON.parse(execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/dev/engine-build.mjs'), '--checkout', REPO_ROOT], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] })).bin;
  const cargo = (...a) => execFileSync('cargo', ['build', '--release', '--locked', ...a], { cwd: join(REPO_ROOT, 'v2'), stdio: 'inherit' });
  cargo('-p', 'worldd', '-p', 'gatewayd', '-p', 'directoryd', '-p', 'testworld');
  cargo('-p', 'assets', '--bin', 'assets-check');
  cargo('-p', 'directoryd', '--bin', 'register-world');
  return v2Bin();
}

/** With history on, run.sh's world keeps its records in a folder store and reads its one creator from the directory's
 *  record there (worldd `serve.rs` `creator`), which nothing in a local run writes: every creator edit would be refused
 *  `edit.not-the-creator`. So the world is registered there (`register-world`, as an imported world is on soul.game)
 *  under `name` (run.sh's `dev`, or the old page's slug, with its `label`), its creator the one it was seeded with (Ada), and this waits until worldd has read it
 *  (it reads the record again every 30 s). */
export async function registerCreator(world, { name = WORLD, label = null, waitMs = 60_000, bin = v2Bin(), signal, onCommand, onSpawn } = {}) {
  const seeded = JSON.parse(readFileSync(join(world.dir, 'world/world.json'), 'utf8'));
  if (!seeded.name || !seeded.creator) throw new Error('the seeded world names no instance or creator');
  const register = join(bin, 'register-world');
  if (!existsSync(register)) throw new Error(`no ${register} (cargo build -p directoryd --bin register-world)`);
  signal?.throwIfAborted();
  const args = [name, '--instance', seeded.name, '--creator', seeded.creator, ...(label ? ['--label', label] : [])];
  const owner = onCommand?.({ phase: 'start', name: 'register-creator', executable: register, args });
  try { if (onSpawn) await runOwnedCommand(register, args, { env: { ...process.env, DIRECTORYD_WORLD_STORE: join(world.dir, 'store') }, timeoutMs: waitMs, signal, onSpawn, name: 'register-creator' });
    else execFileSync(register, args, { env: { ...process.env, DIRECTORYD_WORLD_STORE: join(world.dir, 'store') }, timeout: waitMs, stdio: ['ignore', 'ignore', 'pipe'] }); onCommand?.({ phase: 'end', owner, name: 'register-creator', ok: true }); }
  catch (error) { onCommand?.({ phase: 'end', owner, name: 'register-creator', ok: false }); throw error; }
  // worldd says `creator: <hex>:<n>` (the directory's form of the seeded `<hex>-<n>`) when it has read it
  const said = `creator: ${seeded.creator.replace(/-(\d+)$/, ':$1')}`, log = join(world.dir, 'logs/worldd.log');
  for (const end = Date.now() + waitMs; !safeRead(log).split('\n').includes(said);) {
    signal?.throwIfAborted();
    if (Date.now() > end) throw new Error(`worldd did not read its creator in ${waitMs / 1000} s: ${safeRead(log).slice(-300)}`);
    await sleep(250);
  }
}
const kill = (p) => { try { process.kill(-p.pid, 'SIGTERM'); } catch { /* gone */ } };

/** The genesis both sides start from. A committed template (`worlds/templates/<name>.json`) is used as it is; any other
 *  file, or a template with `add` (god ops, as a template's batches hold them: things placed before the world starts),
 *  is written into this run's own templates folder, which the launcher is given (`--templates-dir`).
 *  → {template: the file run.sh's export reads, name, templatesDir: null | the run's folder} */
export function genesisFor({ template, add = [], dir, checkout = REPO_ROOT }) {
  const file = resolve(checkout, template), name = templateName(file), g = JSON.parse(readFileSync(file, 'utf8'));
  // a committed template the launcher offers is used as it is; one it hides from creation (Eden 2026: `hidden`) is
  // offered from the run's own folder, unhidden, as the old clip worlds booted any template as their genesis
  if (!add.length && !g.hidden && resolve(file, '..') === join(checkout, 'worlds/templates')) return { template: file, name, templatesDir: null };
  delete g.hidden;
  if (add.length) g.batches = [...(g.batches ?? []), { note: 'a staged scene\'s things (0.135 P3)', ops: add }];
  const templatesDir = join(dir, 'templates');
  mkdirSync(templatesDir, { recursive: true });
  writeFileSync(join(templatesDir, `${name}.json`), JSON.stringify(g));
  // the templates' default pictures (the home page's cards), as the launcher finds them beside the committed templates
  const thumbs = join(checkout, 'worlds/templates/thumbs');
  if (existsSync(thumbs) && !existsSync(join(templatesDir, 'thumbs'))) symlinkSync(thumbs, join(templatesDir, 'thumbs'));
  return { template: join(templatesDir, `${name}.json`), name, templatesDir };
}

/** W1 locally: the directory's create (`POST /v1/worlds`, v2/crates/directoryd/src/worlds/list/http.rs) and placement in
 *  one stand-in in front of run.sh's directory. A create is answered `world-starting` once for its key (placement under
 *  way), then placed: its name routed like run.sh's world in the routes file (canonical) and activated in the front
 *  door's `slugs` folder, the row's creator the principal run.sh's directory signs that test person in as. `GET
 *  /v1/worlds` lists what was made and not unlisted (`POST /v1/worlds/settings`); every other ask goes to run.sh's
 *  directory as it is. Only `template` is offered.
 *  → {url, rows, close()} */
export async function localCreate({ directory, routesFile, slugs, template, from = WORLD, maker = 'Ada' }) {
  const rows = new Map(), placing = new Set();
  const answer = (res, status, body) => res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(body));
  const server = createServer(async (req, res) => {
    const chunks = []; for await (const c of req) chunks.push(c);
    const body = Buffer.concat(chunks);
    if (req.url === '/v1/worlds' && req.method === 'GET') return answer(res, 200, { worlds: [...rows.values()].map((m) => m.row).filter((r) => r.unlisted !== true), templates: [template] });
    // a world made here is this stand-in's row, which run.sh's directory does not have: its maker's own list, and the
    // switch that takes it off the public one (directoryd `Worlds::mine`, `settings`)
    const asker = /^Bearer test:(\S+)$/.exec(req.headers.authorization ?? '')?.[1];
    if (req.url === '/v1/worlds/mine' && asker === maker) return answer(res, 200, { worlds: [...rows.values()].map((m) => m.row) });
    if (req.url === '/v1/worlds/settings' && req.method === 'POST') {
      let ask; try { ask = JSON.parse(body.toString('utf8')); } catch { return answer(res, 400, { refused: 'bad-json' }); }
      const row = rows.get(ask.world)?.row;
      if (row && asker !== maker) return answer(res, 403, { refused: 'not-the-creator' });
      if (row) { if (typeof ask.unlisted === 'boolean') row.unlisted = ask.unlisted; return answer(res, 200, { world: row }); }
    }
    if (req.url !== '/v1/worlds' || req.method !== 'POST') {
      const r = await fetch(`${directory}${req.url}`, { method: req.method, headers: { ...(req.headers.authorization ? { authorization: req.headers.authorization } : {}), 'content-type': req.headers['content-type'] ?? 'application/json' },
        ...(body.length ? { body } : {}) }).catch(() => null);
      if (!r) return answer(res, 502, { refused: 'directory-unreachable' });
      return res.writeHead(r.status, { 'content-type': r.headers.get('content-type') ?? 'application/json' }).end(Buffer.from(await r.arrayBuffer()));
    }
    const person = /^Bearer test:(\S+)$/.exec(req.headers.authorization ?? '')?.[1];
    if (!person) return answer(res, 401, { refused: 'token-missing' });
    if (person !== maker) return answer(res, 403, { refused: 'not-the-creator', detail: `this local stack makes worlds for ${maker}, its one world's creator: sign in as ${maker}` });
    let ask; try { ask = JSON.parse(body.toString('utf8')); } catch { return answer(res, 400, { refused: 'bad-json' }); }
    if (ask.template !== template) return answer(res, 409, { refused: 'template-missing', detail: ask.template });
    if (!/^(?!-)[a-z0-9-]{1,40}(?<!-)$/.test(ask.name ?? '')) return answer(res, 409, { refused: 'name-not-allowed', detail: String(ask.name) });
    const made = rows.get(ask.name);
    if (made) return made.key === ask.key ? answer(res, 200, { world: made.row, epoch: 1 }) : answer(res, 409, { refused: 'name-taken', detail: ask.name });
    if (!placing.has(ask.key)) { placing.add(ask.key); return answer(res, 503, { refused: 'world-starting', detail: '' }); }
    const who = await fetch(`${directory}/v1/account/test-sign-in`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: person }) }).then((r) => r.json(), () => null);
    if (!who?.principal) return answer(res, 503, { refused: 'store-unreachable', detail: '' });
    const routes = JSON.parse(readFileSync(routesFile, 'utf8'));
    const next = { ...routes, worlds: { ...routes.worlds, [ask.name]: { ...routes.worlds[from], canonical: true } } };
    writeFileSync(`${routesFile}.tmp`, JSON.stringify(next)); renameSync(`${routesFile}.tmp`, routesFile);
    writeFileSync(join(slugs, ask.name), '');
    const row = { name: ask.name, label: ask.label, template, creator: who.principal, made: Math.floor(Date.now() / 1000), ready: true };
    rows.set(ask.name, { key: ask.key, row });
    return answer(res, 200, { world: row, epoch: 1 });
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  return { url: `http://127.0.0.1:${server.address().port}`, rows, close: () => server.close() };
}

/** Brings the old page up on a new-engine world of `template` (with `add`'s things placed), or of `facts` (the template's
 *  facts, edited: the engine's world; the template stays the page's shell). → {page, slug, world, stop()} */
/** One catalogue goes to native admission and the existing page binding; no option keeps both unchanged. */
export function oldPageBodyArgs(bodies) {
  if (!bodies) return { world: {}, launcher: [] };
  const directory=resolve(bodies);
  return { world: { bodies: join(directory,'bodies.json') }, launcher: ['--bodies',directory] };
}

/** Attach only this ordinary boot's immutable public appearance, after the normal switch wrote its binding. */
export function canonicalAppearanceNamed(text, appearance) {
  const match=/"v2Appearance"\s*:\s*(\{[^}]*\})/.exec(text);if(!match)return false;
  try { const d=JSON.parse(match[1]);return d.world===appearance.world&&d.stream===appearance.stream&&d.sha256===appearance.sha256&&d.url===`/w/${appearance.world}/v2/appearance/${appearance.sha256}.json`; }catch{return false;}
}
export function bindCanonicalAppearance(bindingFile, slug, appearance) {
  const binding=JSON.parse(readFileSync(bindingFile,'utf8'));
  const rows=Array.isArray(binding.worlds)?binding.worlds:[binding];
  const matches=rows.filter(row=>row.canonicalSlug===slug);
  if(matches.length!==1||appearance.world!==slug)throw Error('old-page.appearance-binding');
  matches[0].appearance=appearance;
  writeFileSync(bindingFile+'.tmp',JSON.stringify(binding));renameSync(bindingFile+'.tmp',bindingFile);
}

/** `childRange` ('<from>-<to>'): the ports the launcher may give the page's shell world; default 100 above its own. */
/** `shellWaitMs`: how long the launcher waits for that shell world to start, and lets its boot go without progress (its
 *  defaults, 90 s and 60 s, when not given). */
export async function startOldPage({ template = 'worlds/templates/hello-hamlet.json', add = [], facts = null, dir, marsWeb = MARS_WEB, pkg = REPLICA_PKG, history = true, create = false, maker = null, bodies = null, log = () => {}, checkout = REPO_ROOT, bin = null, port: requestedPort = null, signal, onSpawn, onCommand, timeoutMs = 180000, caddy = process.env.CADDY ?? 'caddy', pinnedArtifacts = false, childRange = null, shellWaitMs = null } = {}) {
  dir = resolve(dir);
  const bodyArgs=oldPageBodyArgs(bodies);
  if (create && checkout !== REPO_ROOT) throw Error('old-page: checkout binding requires ordinary world recipe');
  if (maker && !create) throw Error('old-page: --maker is for --create');
  let until = Date.now() + timeoutMs;
  const remaining = () => { signal?.throwIfAborted(); const ms = until - Date.now(); if (ms <= 0) throw Error('old-page: startup timeout'); return ms; };
  const command = async (name, executable, args, options) => onSpawn
    ? runOwnedCommand(executable, args, { cwd: checkout, ...options, onSpawn, onCommand, signal, timeoutMs: remaining(), name })
    : execFileSync(executable, args, { ...options, timeout: remaining() });
  const genesis = genesisFor({ template, add, dir, checkout });
  for (const [f, what] of [[join(checkout, 'apps/web/dist/index.html'), 'apps/web is not built (pnpm --filter web build)'],
    [join(marsWeb, 'modular/humanoid/kit.json'), `${marsWeb} has no people's character set (pnpm build:viewer)`], [join(pkg, 'replica.js'), `no replica package at ${pkg}`]]) {
    if (!existsSync(f)) throw new Error(what);
  }
  const front = readFileSync(join(checkout, 'v2/tools/ops/proxy/soul-game.caddy'), 'utf8');
  if (!/@pairing path \/v1\/pair\//.test(front)) throw new Error('the front door file is not the one that keeps the old home (#4248)');
  mkdirSync(join(dir, 'logs'), { recursive: true });
  const procs = [];
  let world = null;
  let creating = null;
  const stop = async () => { for (const p of procs.reverse()) kill(p); creating?.close(); if (world) await stopWorld(world); };
  try {
    // the front door's port first: the directory's pairing link (`<public url>/pair?code=…`, what an agent prints) is
    // the front door's, as on soul.game, where this page and its sign-in are, not run.sh's own page
    const port = await freePorts(requestedPort ?? undefined, requestedPort === null ? 50 : 1), launcher = port + 1, frontPort = port;
    world = await startWorld({ template: genesis.template, facts, ...bodyArgs.world, dir: join(dir, 'world'), history, port: await freePorts(port + 4, requestedPort === null ? 50 : 1),
      checkout, signal, onSpawn, onCommand, readyMs: remaining(), env: { V2_BIN: bin ?? releaseBin(), V2_REPLICA_PKG: pkg, ...(pinnedArtifacts ? { V2_WEB: join(checkout, 'v2/web/dist'), CADDY: caddy } : {}), V2_PUBLIC_URL: `http://127.0.0.1:${frontPort}`, ...(maker ? { V2_CREATOR: maker } : {}) } });
    log(`new engine: ${world.page} (${(world.bootMs / 1000).toFixed(1)} s)`);
    // The world's start (with an engine build, minutes on a cold target) had its own time: the page's start has its
    // own from here, so the creator's wait below never gets what a build left of it (#8271).
    until = Date.now() + timeoutMs;
    // --create's directory row is run.sh's own world's; the old page's is its slug's, once the launcher has made it (below)
    if (history && create) await registerCreator(world);
    const binding = join(dir, 'binding.json');
    if (create) return await withCreate({ world, genesis, maker: maker ?? 'Ada', dir, marsWeb, launcher, frontPort, binding, front, procs, stop, setMade: (m) => { creating = m; }, log });
    // the shell world's row: the launcher's create with the stand-in world as its program (shell-launcher.mjs, #7198)
    const range = (childRange ?? `${launcher + 100}-${launcher + 120}`).split('-').map(Number);
    procs.push(await start('launcher', process.execPath, [join(checkout, 'tools/playtest/arena/new-engine/shell-launcher.mjs'), JSON.stringify({ port: launcher, dataDir: join(dir, 'launcher'), devAuth: true,
      range, marsWebDir: marsWeb, ...(genesis.templatesDir ? { templatesDir: genesis.templatesDir } : {}) })], /\[launcher\] http/, { dir, checkout, signal, onSpawn, remaining, env: { BRAIN_MODE: 'fake', SOULS_CUTOVER_BINDING: binding, SOULS_V2_DIRECTORY: world.directory, ...(shellWaitMs ? { SIM_ENSURE_WAIT_MS: String(shellWaitMs) } : {}) } }));   // MS: My Souls reads a moved world's Souls there
    const made = await fetch(`http://127.0.0.1:${launcher}/__sim/worlds`, { signal: AbortSignal.any([signal, AbortSignal.timeout(remaining())].filter(Boolean)), method: 'POST', headers: { authorization: 'Bearer dev:Ada', 'content-type': 'application/json' },
      body: JSON.stringify({ name: displayName(genesis.template), template: genesis.name }) }).then((r) => r.json());
    if (!made?.slug) throw new Error(`the launcher made no world from ${genesis.name}: ${JSON.stringify(made).slice(0, 300)}`);
    const slug = made.slug;
    log(`old page's shell: /w/${slug}/`);
    // the world under its slug's own name end to end: the directory's row (its creator, its label), the stream's path
    if (history) await registerCreator(world, { name: slug, label: displayName(genesis.template), bin: bin ?? v2Bin(), signal, onCommand, onSpawn, waitMs: remaining() });
    streamLinks(world.dir, slug);

    const routesFile = join(world.dir, 'routes.json');
    const routes = withRoute(JSON.parse(readFileSync(routesFile, 'utf8')), slug);
    writeFileSync(`${routesFile}.tmp`, JSON.stringify(routes)); renameSync(`${routesFile}.tmp`, routesFile);
    const slugs = join(dir, 'slugs'), caddyDir = join(dir, 'caddy');
    mkdirSync(slugs, { recursive: true }); mkdirSync(caddyDir, { recursive: true }); writeFileSync(join(slugs, slug), '');
    const base = `http://127.0.0.1:${frontPort}`;
    writeFileSync(join(dir, 'Caddyfile'), frontDoor(front, { base, launcher, directory: world.directory.replace('http://', ''), origin: world.origin.replace('http://', ''),
      web: join(checkout, 'v2/web/dist'), slugs, caddyDir, checkout }));
    procs.push(await start('caddy', caddy, ['run', '--adapter', 'caddyfile', '--config', join(dir, 'Caddyfile')], null,
      { dir, checkout, signal, onSpawn, remaining, env: { XDG_CONFIG_HOME: caddyDir, XDG_DATA_HOME: caddyDir } }));
    for (let i = 0; i < 100; i++) { if (await fetch(`${base}/__sim/healthz`, { signal: AbortSignal.any([signal, AbortSignal.timeout(remaining())].filter(Boolean)) }).then((r) => r.ok, () => false)) break; await sleep(100); }

    // the client the switched page serves its agents (the launcher checks it before it routes the page)
    const client = join(dir, 'client');
    await pinnedClient(client, { checkout });
    const sw = JSON.parse(await command('switch-native-page', process.execPath, [join(checkout, 'tools/world-launcher/v2-switch.mjs'), '--binding', binding, '--slug', slug, '--stream', routes.worlds[slug].stream,
      '--routes', routesFile, '--client', client, '--static', join(dir, 'static'), '--no-unit', '--port', String(launcher), ...bodyArgs.launcher], { cwd: checkout, encoding: 'utf8' }));
    const appearance=await publishCanonicalAppearance({world:slug,stream:routes.worlds[slug].stream,directory:world.dir,factsFile:world.facts,pkg,out:join(dir,'canonical-appearance')});
    bindCanonicalAppearance(binding,slug,appearance);
    if (!sw.page?.v2Stream) throw new Error(`the switch did not take: ${JSON.stringify(sw).slice(0, 300)}`);
    const page = `${base}/w/${slug}/`;
    // the page's inline config names the stream once the launcher has the binding (within a second)
    let routed = false;
    const names = async (u) => canonicalAppearanceNamed(await fetch(u, { signal: AbortSignal.any([signal, AbortSignal.timeout(remaining())].filter(Boolean)), headers: { accept: 'text/html' } }).then((r) => r.text(), () => ''),appearance);
    for (let i = 0; i < 100 && !(routed = (await names(page)) || (await names(`${page}v1/config`))); i++) await sleep(200);
    if (!routed) throw new Error(`the page at /w/${slug}/ does not name the stream's canonical appearance: ${await fetch(`${page}v1/config`, { signal: AbortSignal.any([signal, AbortSignal.timeout(remaining())].filter(Boolean)) }).then((r) => r.text(), (e) => e.message).then((t) => t.slice(0, 200))}`);
    return { page, slug, base, world, stop };
  } catch (e) { await stop(); throw e; }
}

/** W1 (--create): the launcher with no old world, making worlds on the new engine through `localCreate`. Its binding
 *  binds run.sh's own world (so the launcher has the routes file and client a world with no old twin is served with);
 *  that world is not listed. → {page: the home page, slug: null, base, world, made, stop} */
async function withCreate({ world, genesis, maker, dir, marsWeb, launcher, frontPort, binding, front, procs, stop, setMade, log }) {
  const routesFile = join(world.dir, 'routes.json'), slugs = join(dir, 'slugs'), caddyDir = join(dir, 'caddy');
  mkdirSync(slugs, { recursive: true }); mkdirSync(caddyDir, { recursive: true });
  const made = await localCreate({ directory: world.directory, routesFile, slugs, template: genesis.name, maker });
  setMade(made);
  const client = join(dir, 'client');
  await pinnedClient(client);
  const routes = JSON.parse(readFileSync(routesFile, 'utf8'));
  execFileSync(process.execPath, [SWITCH, '--binding', binding, '--slug', WORLD, '--stream', routes.worlds[WORLD].stream, '--routes', routesFile, '--client', client,
    '--static', join(dir, 'static'), '--no-unit'], { cwd: REPO_ROOT, stdio: 'ignore' });
  // the New world dialog offers the directory's published templates (production's folder by default, absent here): the
  // one template localCreate makes, so the dialog has it to send (7 Dec, #6411: an empty list sent `empty`, refused)
  const offered = join(dir, 'new-engine-templates');
  mkdirSync(join(offered, genesis.name), { recursive: true }); writeFileSync(join(offered, genesis.name, 'template'), '');
  procs.push(await start('launcher', process.execPath, [LAUNCHER, '--port', String(launcher), '--data', join(dir, 'launcher'), '--dev-auth', '--new-engine-templates', offered,
    '--range', `${launcher + 100}-${launcher + 120}`, '--mars-web', marsWeb, ...(genesis.templatesDir ? ['--templates-dir', genesis.templatesDir] : [])], /\[launcher\] http/,
    { dir, env: { BRAIN_MODE: 'fake', SOULS_CUTOVER_BINDING: binding, SOULS_V2_DIRECTORY: made.url } }));
  const base = `http://127.0.0.1:${frontPort}`;
  writeFileSync(join(dir, 'Caddyfile'), frontDoor(front, { base, launcher, directory: world.directory.replace('http://', ''), origin: world.origin.replace('http://', ''),
    web: join(REPO_ROOT, 'v2/web/dist'), slugs, caddyDir }));
  procs.push(await start('caddy', process.env.CADDY ?? 'caddy', ['run', '--adapter', 'caddyfile', '--config', join(dir, 'Caddyfile')], null,
    { dir, env: { XDG_CONFIG_HOME: caddyDir, XDG_DATA_HOME: caddyDir } }));
  for (let i = 0; i < 100; i++) { if (await fetch(`${base}/__sim/healthz`).then((r) => r.ok, () => false)) break; await sleep(100); }
  log(`new worlds on the new engine: ${base}/ (New world, template ${genesis.name}, signed in as ${maker})`);
  return { page: `${base}/`, slug: null, base, world, made, stop };
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const run = await startOldPage({ template: opt('template'), dir: opt('dir', join(REPO_ROOT, '.local/old-page', stamp)), marsWeb: opt('mars-web', MARS_WEB), create: argv.includes('--create'), maker: opt('maker', null), bodies: opt('bodies', null), log: (s) => console.error(`old-page: ${s}`) })
    .catch((e) => { console.error(`old-page: ${e.message}`); process.exit(1); });
  const quit = async () => { await run.stop(); process.exit(0); };
  process.on('SIGINT', quit); process.on('SIGTERM', quit);
  console.log(`ready ${run.page}`);
  console.log(`new engine ${run.world.page}   directory ${run.world.directory}   gateway ${run.world.gateway}`);
  setInterval(() => {}, 1 << 30);
}
