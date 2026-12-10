#!/usr/bin/env node
// local-smoke — quick proof that the app works on this machine: starts the new engine's local world
// (v2/tools/dev/run.sh) with the page in front of it as on soul.game, makes a world through New world, pairs one Soul
// (its owner approves it on the world page's card) and joins it, opens the world in headless Chromium, checks that the Soul is drawn, writes a summary, and tears
// everything down. The scenario it runs: e2e/scenarios/local-smoke.md. How to run it: docs/testing/e2e.md#local-smoke.
//
//   node e2e/local-smoke.mjs [--port N] [--out <dir>] [--clip] [--build] [--mars-web <dir>] [--keep-data] [--timeout-seconds N]
//
// --port      the page's port (the front door); the run uses it and the next seven (SMOKE_PORTS). Default: $E2E_PORT,
//             else a free block.
// --out       the run directory. Default: .local/e2e/<UTC timestamp>/ (summary.json, shots/, start.log, clip).
// --clip      also record the whole browser session as one uncut, real-speed video (clip.webm; clip.mp4 with ffmpeg).
// --build     build missing web assets and, when selected, the viewer's static build (/modular).
// --mars-web  use this explicit complete static overlay; default: .lane/mars-web, then MARS_WEB_DIR or viewer build.
// --keep-data keep the run's data dir (<out>/data); by default it is removed after a pass.
// Exit 0: pass. 1: a check failed. 2: a precondition is missing (the message says which command fixes it).
//
// What it starts (tools/playtest/arena/new-engine/old-page.mjs `--create`, #6564): run.sh's world, gateway, directory
// with the dev sign-in and origin; the launcher with no old world (it serves the page, apps/web, and makes worlds through
// the directory); the front door (v2/tools/ops/proxy/soul-game.caddy) on the port. run.sh alone serves no page at
// /w/<slug>/. The engine's programs: V2_BIN and V2_REPLICA_PKG when set (CI builds them), else this engine version's
// shared build (v2/tools/dev/engine-build.mjs). Needs caddy on PATH (CADDY names another).
//
// Isolation: no model runs (the engine has no mind; the Soul is driven only by this script's commands); dev sign-in on
// loopback; data lives under the run directory; Chromium comes from PLAYWRIGHT_BROWSERS_PATH, /opt/pw-browsers, or this
// checkout's .e2e/browsers, never a personal profile. Teardown stops the Soul's client and every process group the
// start made, and checks each of the run's ports is free again.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { config } from './config.mjs';
import { pairSeat } from '../tools/playtest/arena/new-engine/seat.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const SCENARIO = 'local-smoke';
const WORLD = { name: 'Smoke Hamlet', template: 'hello-hamlet', slug: 'smoke-hamlet' };
/** The Soul: paired by the test person Ada (run.sh's world's creator, who makes the world on New world), approved on the
 *  world page's card, and named Ada. */
const SOUL = { name: 'Ada', owner: 'Ada', label: 'smoke' };
const DEV = `dev:${SOUL.owner}`;
/** The ports a run uses from its page port: the front door, the launcher, two spare, then run.sh's four (page,
 *  directory, gateway, origin), as old-page.mjs places them. */
export const SMOKE_PORTS = 8;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export function parseArgs(argv, env = process.env) {
  const a = { port: null, out: null, clip: false, build: false, keepData: false, marsWeb: null, timeoutSeconds: 90 };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i], v = () => { if (i + 1 >= argv.length) throw new UsageError(`${k} needs a value`); return argv[++i]; };
    if (k === '--port') a.port = v();
    else if (k === '--out') a.out = v();
    else if (k === '--clip') a.clip = true;
    else if (k === '--build') a.build = true;
    else if (k === '--keep-data') a.keepData = true;
    else if (k === '--mars-web') a.marsWeb = v();
    else if (k === '--timeout-seconds') a.timeoutSeconds = Number(v());
    else if (k === '-h' || k === '--help') a.help = true;
    else throw new UsageError(`unknown argument ${k}`);
  }
  if (a.port == null && env.E2E_PORT) a.port = env.E2E_PORT;
  if (a.port != null) a.port = checkPort(a.port, undefined, SMOKE_PORTS);
  if (!(a.timeoutSeconds > 0)) throw new UsageError('--timeout-seconds must be a positive number');
  return a;
}

export class UsageError extends Error {}

/** A port plus the `span - 1` after it (default: a launcher and its two world ports; the smoke's own: SMOKE_PORTS), inside
 *  1024–65535 and clear of the ports e2e/config.mjs reserves. */
export function checkPort(value, reserved = Object.values(config.ports), span = 3) {
  const port = Number(value);
  if (!Number.isInteger(port) || port < 1024 || port > 65535 - (span - 1)) throw new UsageError(`port ${value}: use an integer from 1024 to ${65535 - (span - 1)}`);
  const taken = Array.from({ length: span }, (_, k) => port + k).filter((p) => reserved.includes(p));
  if (taken.length) throw new UsageError(`port ${port}: ${taken.join(', ')} reserved by e2e/config.mjs for the client fixture`);
  return port;
}

export const portFree = (port) => new Promise((done) => {
  const s = createServer().once('error', () => done(false)).once('listening', () => s.close(() => done(true)));
  s.listen(port, '127.0.0.1');
});

const portsFree = async (port, span = SMOKE_PORTS) => { for (let k = 0; k < span; k++) if (!(await portFree(port + k))) return false; return true; };

/** A free port whose next SMOKE_PORTS - 1 ports are free too. */
async function freePort() {
  for (let i = 0; i < 20; i++) {
    const port = await new Promise((done, fail) => { const s = createServer().once('error', fail).listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => done(p)); }); });
    try { checkPort(port, undefined, SMOKE_PORTS); } catch { continue; }
    if (await portsFree(port)) return port;
  }
  throw new Error(`no free block of ${SMOKE_PORTS} ports`);
}

/** The engine's programs and replica's WASM package: V2_BIN and V2_REPLICA_PKG when both are set (CI builds them), else
 *  this engine version's shared build (engine-build.mjs builds it once per v2/ version on this machine). → {bin, pkg} */
export function enginePrograms(env = process.env, run = spawnSync) {
  if (env.V2_BIN && env.V2_REPLICA_PKG) return { bin: resolve(env.V2_BIN), pkg: resolve(env.V2_REPLICA_PKG) };
  if (env.CI) throw new UsageError('V2_BIN and V2_REPLICA_PKG: in CI the job builds the engine and names them (.github/workflows/ci.yml, smoke)');
  const r = run(process.execPath, [join(ROOT, 'v2/tools/dev/engine-build.mjs'), '--checkout', ROOT], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] });
  if (r.status !== 0) throw new UsageError('the engine\'s shared build failed: node v2/tools/dev/engine-build.mjs');
  const { bin, pkg } = JSON.parse(r.stdout);
  return { bin, pkg };
}

/** PLAYWRIGHT_BROWSERS_PATH when set, else /opt/pw-browsers (cloud images), else this checkout's .e2e/browsers. */
export function browsersDir(env = process.env, exists = existsSync) {
  if (env.PLAYWRIGHT_BROWSERS_PATH) return env.PLAYWRIGHT_BROWSERS_PATH;
  if (exists('/opt/pw-browsers')) return '/opt/pw-browsers';
  return join(ROOT, '.e2e/browsers');
}

const INSTALL = 'PLAYWRIGHT_BROWSERS_PATH="$PWD/.e2e/browsers" pnpm --filter mars-campus-viewer exec playwright install chromium';
const BUILDS = [
  { what: 'the web app', file: 'apps/web/dist/index.html', args: ['--filter', '@souls/web', 'build'] },
];

/** The static overlay (.lane/mars-web, MARS_WEB_DIR, else the viewer build), pinned so preflight and serving use one directory. */
export function smokeMarsWeb(root, explicit, env = process.env, exists = existsSync) {
  return resolve(explicit ?? (exists(join(root, '.lane/mars-web')) ? join(root, '.lane/mars-web') : env.MARS_WEB_DIR ?? join(root, 'mars/viewer/dist/client')));
}

export function missingSmokeKit(marsWeb, exists = existsSync) {
  return ['modular/humanoid/kit.json', 'modular/environment/clips-ual.glb'].filter((p) => !exists(join(marsWeb, p)));
}

export function preflight(a, marsWeb, { root = ROOT, exists = existsSync, spawnCmd = spawnSync, env = process.env } = {}) {
  const missing = [];
  for (const b of BUILDS) {
    if (exists(join(root, b.file))) continue;
    if (!a.build) { missing.push(`${b.what} is not built (${b.file}): pnpm ${b.args.join(' ')}   (or pass --build)`); continue; }
    console.log(`[smoke] building ${b.what}: pnpm ${b.args.join(' ')}`);
    const r = spawnCmd('pnpm', b.args, { cwd: root, stdio: 'inherit' });
    if (r.status !== 0 || !exists(join(root, b.file))) missing.push(`building ${b.what} failed: pnpm ${b.args.join(' ')}`);
  }
  const viewer = join(root, 'mars/viewer/dist/client');
  if (missingSmokeKit(marsWeb, exists).length && marsWeb === viewer && a.build) {
    console.log('[smoke] building viewer static assets: pnpm build:viewer');
    const r = spawnCmd('pnpm', ['build:viewer'], { cwd: root, stdio: 'inherit' });
    if (r.status !== 0) missing.push('building viewer static assets failed: pnpm build:viewer');
  }
  const kit = missingSmokeKit(marsWeb, exists);
  if (kit.length) missing.push(`selected smoke overlay ${marsWeb} lacks ${kit.join(', ')}; pass --mars-web <complete isolated overlay> (or build the viewer and select it)`);
  const media = spawnCmd(process.execPath, ['tools/assets/pull.mjs', '--check', '--quiet', '--set', 'web,runtime'], { cwd: root, encoding: 'utf8' });
  if (media.status !== 0) missing.push('media is missing: pnpm assets:pull --set web,runtime');
  const caddy = env.CADDY ?? 'caddy';
  if (spawnCmd(caddy, ['version'], { encoding: 'utf8' }).status !== 0) missing.push(`caddy is not on PATH (${caddy} version failed; CADDY names another): https://caddyserver.com/docs/install`);
  return missing;
}

async function loadChromium() {
  process.env.PLAYWRIGHT_BROWSERS_PATH = browsersDir();
  const { resolvePlaywright, launchArgs } = await import(pathToFileURL(join(ROOT, 'tools/playtest/lib/platform.mjs')).href);
  const pw = resolvePlaywright({ serverRoot: ROOT });
  if (!pw) throw new UsageError('Playwright not found: pnpm install --frozen-lockfile (apps/web depends on @playwright/test)');
  const args = launchArgs({ gpu: 'swiftshader' }).args;
  // Headless runs use the headless shell when it is the only build installed (`playwright install --only-shell`).
  const launch = () => pw.chromium.launch({ headless: true, args }).catch((e) => {
    if (/Executable doesn't exist|playwright install/i.test(String(e?.message))) throw new UsageError(`Chromium is not installed in ${process.env.PLAYWRIGHT_BROWSERS_PATH}: ${INSTALL}`);
    throw e;
  });
  return { launch, from: pw.from };
}

const git = (...args) => { const r = spawnSync('git', ['-C', ROOT, ...args], { encoding: 'utf8' }); return r.status === 0 ? r.stdout.trim() : null; };
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };

async function waitFor(fn, ms, what) {
  const t0 = Date.now();
  for (;;) {
    try { const v = await fn(); if (v) return v; } catch { /* not yet */ }
    if (Date.now() - t0 > ms) throw new Error(`timed out after ${Math.round(ms / 1000)} s waiting for ${what}`);
    await sleep(200);
  }
}

/** New world as the page's dialog makes it: POST /__sim/worlds as the signed-in person, asked again with the key and
 *  slug the launcher gave back while it answers 202 world.starting (the directory places the world). → the 201 body */
async function newWorld(base, body, ms) {
  const until = Date.now() + ms;
  let ask = { ...body }, last = null;
  for (;;) {
    const r = await fetch(`${base}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${DEV}` }, body: JSON.stringify(ask) });
    last = { status: r.status, body: await r.json().catch(() => ({})) };
    if (r.status === 201) return last.body;
    if (r.status !== 202 && r.status !== 503) throw new Error(`POST /__sim/worlds → ${r.status} ${JSON.stringify(last.body).slice(0, 300)}`);
    if (!last.body.key) throw new Error(`POST /__sim/worlds → ${r.status} with no key to ask again with: ${JSON.stringify(last.body).slice(0, 300)}`);
    if (Date.now() > until) throw new Error(`POST /__sim/worlds still ${r.status} ${last.body.code} after ${Math.round(ms / 1000)} s`);
    ask = { ...body, key: last.body.key, slug: last.body.slug };
    await sleep(Math.min(2000, (last.body.retry_after ?? 1) * 1000));
  }
}

/** Each step collects asserts; `check` records one and throws on a red one so the run stops there. */
function stepper(summary) {
  return {
    start(name) { const s = { n: summary.steps.length + 1, name, asserts: [], startedAt: new Date().toISOString() }; summary.steps.push(s); console.log(`[smoke] ${s.n}. ${name}`); return s; },
    check(s, kind, ok, detail) {
      s.asserts.push({ kind, ok: !!ok, detail });
      console.log(`[smoke]    ${ok ? 'ok  ' : 'FAIL'} ${kind}: ${detail}`);
      if (!ok) throw Object.assign(new Error(`${kind}: ${detail}`), { assertion: true });
    },
  };
}

// What the page reports about the drawn scene: the Soul `soulId` among its residents and the figure drawn for that
// resident's body (named after it). Reads only; every action in the run is real input.
const SCENE_PROBE = (soulId) => {
  const e = window.__soulsEntity;
  if (!e?.scene) return { ready: false };
  const entityId = e.residents().find((r) => r.id === soulId)?.body;
  let figure = null;
  e.scene.traverse((o) => {
    if (figure || o.name !== entityId) return;
    let skinned = 0, visible = true; o.traverse((c) => { if (c.isSkinnedMesh) skinned++; });
    for (let p = o; p; p = p.parent) if (!p.visible) visible = false;
    const v = new o.position.constructor(); o.getWorldPosition(v); v.project(e.camera);
    figure = { skinned, visible, ndc: [v.x, v.y, v.z].map((x) => Math.round(x * 100) / 100) };
  });
  const canvas = e.renderer?.domElement;
  const gl = canvas?.getContext('webgl2') ?? canvas?.getContext('webgl');
  return { ready: true, residents: e.residents().length, body: entityId ?? null, figure, stats: e.stats(), webgl: !!gl && !gl.isContextLost() };
};

// Reports what the page had when its entry (main-*.js) finished, thrown or not, and counts the app's pages put in #root.
const FIRST_LOAD_PROBE = () => {
  window.__smokeApps = 0;
  new MutationObserver((ms) => { for (const m of ms) if (m.target.id === 'root') for (const n of m.addedNodes) if (n.classList?.contains('human-world')) window.__smokeApps++; })
    .observe(document, { childList: true, subtree: true });
  document.addEventListener('load', (e) => { if (/\/main-[\w-]+\.js$/.test(e.target.src ?? '')) window.__smokeEntryRan({ root: !!document.getElementById('root'), readyState: document.readyState }); }, true);
};

export async function run(a) {
  const startedAt = new Date();
  const stamp = startedAt.toISOString().replace(/[-:]/g, '').replace(/\.\d+Z$/, 'Z');
  const out = resolve(a.out ?? join(ROOT, '.local/e2e', stamp));
  const shots = join(out, 'shots'), data = join(out, 'data');
  mkdirSync(shots, { recursive: true });
  const rel = (p) => relative(ROOT, p) || '.';

  const summary = {
    id: SCENARIO, scenario: 'e2e/scenarios/local-smoke.md', status: 'running', commit: git('rev-parse', 'HEAD'),
    dirty: (git('status', '--porcelain', '--untracked-files=no') ?? '') !== '', startedAt: startedAt.toISOString(),
    node: process.version, platform: `${process.platform}-${process.arch}`, port: null, ports: null, url: null,
    world: { ...WORLD }, soul: { name: SOUL.name, owner: SOUL.owner }, dataDir: rel(data), fakeMinds: true, steps: [], timings: {},
    consoleErrors: [], pageErrors: [], failedRequests: [], cancelledRequests: [], httpErrors: [], screenshots: [], clip: null,
    processes: { engine: null }, teardown: null, error: null,
  };
  const write = () => writeFileSync(join(out, 'summary.json'), JSON.stringify(summary, null, 2) + '\n');
  const { start, check } = stepper(summary);

  let stack = null, seat = null, browser = null, context = null, page = null, tornDown = false;
  const teardown = async () => {
    if (tornDown) return; tornDown = true;
    const t = { browserClosed: false, soulClient: null, engineLeft: false, portsLeft: [] };
    try { if (context) await context.close(); if (browser) await browser.close(); t.browserClosed = true; } catch (e) { t.browserError = String(e.message ?? e); }
    if (seat) t.soulClient = (await seat.stop())?.ok === true ? 'quit' : 'no answer';   // the Soul's client daemon ends
    // the start's own stop: each process group it made (launcher, front door, run.sh's, which stops what it started)
    if (stack) { await stack.stop().catch((e) => { t.stopError = String(e?.message ?? e); }); t.engineLeft = alive(stack.world.pid); }
    if (summary.port) for (let k = 0; k < SMOKE_PORTS; k++) {            // nothing of the run still listens
      const p = summary.port + k;
      for (let i = 0; i < 50 && !(await portFree(p)); i++) await sleep(100);
      if (!(await portFree(p))) t.portsLeft.push(p);
    }
    summary.teardown = t;
  };
  const onSignal = (sig) => { console.error(`[smoke] ${sig}: tearing down`); summary.status = 'aborted'; void teardown().then(() => { write(); process.exit(130); }); };
  process.once('SIGINT', onSignal); process.once('SIGTERM', onSignal);

  const t0 = Date.now();
  try {
    let s = start('Preconditions: builds, media and Chromium are in place');
    const marsWeb = smokeMarsWeb(ROOT, a.marsWeb);
    const missing = preflight(a, marsWeb);
    if (missing.length) { s.asserts.push({ kind: 'preflight', ok: false, detail: missing.join('; ') }); throw new UsageError(missing.join('\n')); }
    check(s, 'preflight', true, `web build, selected overlay ${marsWeb} character kit and web+runtime media present`);
    const { launch, from: pwFrom } = await loadChromium();
    browser = await launch();
    summary.browser = `chromium ${browser.version()}`;
    check(s, 'browser', true, `${summary.browser} from ${pwFrom}; browsers in ${rel(process.env.PLAYWRIGHT_BROWSERS_PATH)}`);

    s = start('Start the new engine\'s local world with the page in front of it, make a world on New world, join one Soul');
    const port = a.port ?? await freePort();
    summary.port = port; summary.ports = [port, port + SMOKE_PORTS - 1];
    for (let k = 0; k < SMOKE_PORTS; k++) if (!(await portFree(port + k))) throw new UsageError(`port ${port + k} is in use; pick another --port (the run needs it and the next ${SMOKE_PORTS - 1})`);
    const { bin, pkg } = enginePrograms();
    Object.assign(process.env, { V2_BIN: bin, V2_REPLICA_PKG: pkg });   // what old-page.mjs's helpers read (register-world)
    const startLog = join(out, 'start.log');
    // Loaded here, not at the top: old-page.mjs reaches the world compiler (zod), and the repo job runs
    // local-smoke.test.mjs without the workspace's packages installed.
    const { startOldPage } = await import('../tools/playtest/arena/new-engine/old-page.mjs');
    stack = await startOldPage({ create: true, maker: SOUL.owner, dir: data, marsWeb, bin, pkg, port, log: (line) => writeFileSync(startLog, `${line}\n`, { flag: 'a' }) })
      .catch((e) => { throw new Error(`${e.message} (see ${rel(startLog)} and ${rel(join(data, 'world/logs'))})`); });
    summary.timings.startMs = Date.now() - t0;
    const base = stack.base;
    summary.url = `${base}/`;
    summary.processes.engine = { runSh: stack.world.pid, world: stack.world.world, page: stack.world.page };
    check(s, 'expect-api', true, `run.sh ready: world ${stack.world.world} at ${stack.world.page} (${(stack.world.bootMs / 1000).toFixed(1)} s); the page at ${base}/`);
    const health = await fetch(`${base}/__sim/healthz`).then((r) => r.json());
    check(s, 'expect-api', health.ok && health.auth === 'dev', `GET /__sim/healthz ok, auth ${health.auth}, build ${health.build}`);
    const t1 = Date.now();
    const made = await newWorld(base, { name: WORLD.name, template: WORLD.template }, a.timeoutSeconds * 1000);
    summary.timings.worldCreateMs = Date.now() - t1;
    summary.world.slug = made.slug; summary.world.engine = made.engine; summary.world.engineWorld = stack.world.world;
    check(s, 'expect-api', made.engine === 'new' && made.slug === WORLD.slug, `POST /__sim/worlds as ${SOUL.owner} → ${made.slug} on the ${made.engine} engine (${summary.timings.worldCreateMs} ms)`);
    write();
    const making = s;   // the Soul's pairing below is step 2's

    // #7530: a world with no Souls kept the camera on Broadcast for 4 s, then took it to Free by itself
    s = start('Open the world before any Soul is in it and give no input for 10 s: the camera stays on Broadcast');
    const quiet = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
    try {
      const p = await quiet.newPage();
      await p.goto(`${base}/w/${made.slug}/`, { waitUntil: 'domcontentloaded' });
      await p.waitForSelector('.viewer-camera-chip .camera-main:not([disabled])', { timeout: a.timeoutSeconds * 1000 });
      const modes = [];
      for (let i = 0; i < 10; i++) { await sleep(1000); modes.push(await p.evaluate(() => document.querySelector('.viewer-camera-chip')?.getAttribute('data-camera') ?? 'none')); }
      check(s, 'expect', modes.every((m) => m === 'broadcast'), `the camera each second for 10 s with no input: ${modes.join(' ')}`);
    } finally { await quiet.close(); }
    s = making;

    // #7772: the world's owner approves the Soul on the world page's card, in a browser that has not seen the world
    // before: God Mode never opens by itself, and the card's Approve takes the one click
    const t2 = Date.now();
    const owner = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
    let joined;
    try {
      await owner.addInitScript((name) => {
        try { localStorage.setItem('sim.dev', name); } catch { /* storage off: the check below fails */ }
        let open = false;
        window.__smokeGodOpened = 0;
        new MutationObserver(() => { const now = !!document.querySelector('dialog[data-god-modal][open]'); if (now && !open) window.__smokeGodOpened++; open = now; })
          .observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['open'] });
      }, SOUL.owner);
      const op = await owner.newPage();
      const slow = a.timeoutSeconds * 1000;
      seat = await pairSeat({ world: { ...stack.world, world: made.slug }, dir: join(data, 'seats'), label: SOUL.label, owner: SOUL.owner, name: SOUL.name, pkg, approveMs: slow,
        approve: async (code) => {
          await op.goto(`${base}/w/${made.slug}/`, { waitUntil: 'domcontentloaded' });
          const approve = op.locator(`[data-pair-approve="${code}"]`);
          await approve.waitFor({ state: 'visible', timeout: slow });
          // the page's own dialogs have come up by now (the God panel mounts once the world is drawn)
          await op.waitForFunction(() => !document.querySelector('.viewer-arrival') && !!document.querySelector('canvas'), null, { timeout: slow });
          await sleep(3000);
          const onTop = await approve.evaluate((b) => { const r = b.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === b; });
          const god = await op.evaluate(() => window.__smokeGodOpened);
          await op.screenshot({ path: join(shots, '1-owner-card.png'), timeout: 120_000 }).then(() => summary.screenshots.push(rel(join(shots, '1-owner-card.png'))), () => {});
          check(s, 'expect', god === 0, `God Mode opened ${god} time(s) while ${SOUL.owner}'s pairing card asked`);
          check(s, 'expect', onTop, `the card's Approve (code ${code}) is on top, nothing over it`);
          await approve.click({ timeout: 10_000 });
          await op.locator(`[data-pair-request="${code}"][data-pair-state="arriving"]`).waitFor({ state: 'visible', timeout: slow });
        } });
      joined = await seat.join({ ms: a.timeoutSeconds * 1000 });
      // approved, the card says the Soul is arriving until its body is in the owner's picture, then closes
      await op.locator('dialog[data-pair-dialog]').waitFor({ state: 'detached', timeout: slow });
      const god = await op.evaluate(() => window.__smokeGodOpened);
      check(s, 'expect', god === 0, `the card closed once ${SOUL.name} was in ${SOUL.owner}'s picture; God Mode opened ${god} time(s)`);
    } finally { await owner.close(); }
    summary.timings.soulJoinMs = Date.now() - t2;
    summary.soul = { ...summary.soul, id: seat.soul, body: joined.body };
    check(s, 'expect-api', joined.answer?.ok === true && !!joined.body, `${SOUL.name} approved by ${SOUL.owner} on the page (${seat.soul}) and joined: body ${joined.body ?? 'none'}`);
    write();

    s = start('Open the world with its code in before #root (main.css held back)');
    const first = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
    try {
      const p = await first.newPage(), errors = [];
      p.on('pageerror', (e) => errors.push(String(e?.message ?? e).slice(0, 200)));
      let entryRan; const ran = new Promise((r) => { entryRan = r; });
      await p.exposeFunction('__smokeEntryRan', (seen) => entryRan(seen));
      await p.addInitScript(FIRST_LOAD_PROBE);
      await p.route(/\/assets\/main-[\w-]+\.css$/, async (r) => { await ran; await r.continue(); });   // an entry that never runs: the check below fails
      await p.goto(`${base}/w/${made.slug}/`, { waitUntil: 'commit' });
      const seen = await Promise.race([ran, sleep(a.timeoutSeconds * 1000).then(() => null)]);
      entryRan(null);
      check(s, 'expect', seen && !seen.root && seen.readyState === 'loading', seen ? `the entry ran with #root ${seen.root ? 'there' : 'not parsed yet'} (${seen.readyState})` : 'the entry never ran while main.css was held');
      await p.waitForFunction(() => document.readyState !== 'loading', null, { timeout: a.timeoutSeconds * 1000 });
      if (errors.length) {                                                // what the visitor is left with
        await sleep(3000);
        const left = await p.evaluate(() => `${document.querySelector('#root')?.childElementCount ?? 'no'} element(s) in #root, loading screen ${document.getElementById('boot-arrival') ? 'still up' : 'gone'}`);
        const file = join(shots, '0-first-load-failed.png');
        if (await p.screenshot({ path: file, timeout: 60_000 }).then(() => true, () => false)) summary.screenshots.push(rel(file));
        check(s, 'expect', false, `${errors[0]} (3 s later: ${left})`);
      }
      check(s, 'expect', true, 'no page error');
      await p.getByRole('button', { name: 'New Soul' }).first().waitFor({ state: 'visible', timeout: a.timeoutSeconds * 1000 });
      await p.waitForFunction(() => !document.querySelector('.viewer-arrival') && !!document.querySelector('canvas'), null, { timeout: a.timeoutSeconds * 1000 });
      check(s, 'expect', errors.length === 0, errors[0] ?? 'New Soul shows, the loading screen is gone, no page error');
      const apps = await p.evaluate(() => window.__smokeApps);
      check(s, 'expect', apps === 1, `the app's page was put in #root ${apps} time(s)`);
    } finally { await first.close(); }
    write();

    context = await browser.newContext({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1, ...(a.clip ? { recordVideo: { dir: join(out, 'video'), size: { width: 1280, height: 720 } } } : {}) });
    page = await context.newPage();
    const since = () => +((Date.now() - t0) / 1000).toFixed(2);
    page.on('console', (m) => { if (m.type() === 'error') summary.consoleErrors.push({ at: since(), text: m.text().slice(0, 500), url: m.location()?.url }); });
    page.on('pageerror', (e) => summary.pageErrors.push({ at: since(), text: String(e?.stack ?? e).slice(0, 800) }));
    // net::ERR_ABORTED is the page cancelling its own request (an AbortController superseding a fetch, as
    // WorldContextViews does): recorded, not a failure. Every other failure is.
    page.on('requestfailed', (r) => { const error = r.failure()?.errorText; (error === 'net::ERR_ABORTED' ? summary.cancelledRequests : summary.failedRequests).push({ at: since(), url: r.url(), error }); });
    page.on('response', (r) => { if (r.status() >= 400) summary.httpErrors.push({ at: since(), status: r.status(), url: r.url() }); });
    const clean = (st, from) => {
      const errs = [...summary.consoleErrors, ...summary.pageErrors].filter((e) => e.at >= from);
      const reqs = [...summary.failedRequests, ...summary.httpErrors].filter((e) => e.at >= from);
      check(st, 'expect-console', errs.length === 0, errs.length ? `${errs.length} error(s): ${errs[0].text.slice(0, 200)}` : 'no console or page errors');
      check(st, 'expect-network', reqs.length === 0, reqs.length ? `${reqs.length} failed request(s): ${reqs[0].url} ${reqs[0].error ?? reqs[0].status}` : 'no failed requests');
    };
    // A screenshot waits for a fresh frame; software GL on a small CI runner can take tens of seconds for one.
    const shot = async (name) => { const p = join(shots, name), ts = Date.now(); await page.screenshot({ path: p, timeout: 120_000 }); (summary.timings.screenshotMs ??= {})[name] = Date.now() - ts; summary.screenshots.push(rel(p)); };

    s = start('Open the world and wait for the Soul to be drawn');
    let from = since();
    const t3 = Date.now();
    await page.goto(`${base}/w/${made.slug}/`, { waitUntil: 'domcontentloaded' });
    check(s, 'expect-url', true, `${new URL(page.url()).pathname}${new URL(page.url()).search}`);
    await page.locator('canvas').first().waitFor({ state: 'visible', timeout: 30_000 });
    const soulId = seat.soul;
    const drawn = await waitFor(async () => { const p = await page.evaluate(SCENE_PROBE, soulId); return p.ready && p.figure?.skinned > 0 && p; }, a.timeoutSeconds * 1000, `${SOUL.name}'s figure (Soul ${soulId}) in the scene`)
      .catch(async (e) => {
        await shot('2-world-failed.png').catch(() => {});
        const notice = await page.getByText(/could not be prepared/i).first().innerText({ timeout: 1000 }).catch(() => null);
        throw Object.assign(new Error(`${e.message}${notice ? `; the page says: ${notice.slice(0, 200)}` : ''}`), { assertion: true });
      });
    summary.timings.enterToPersonMs = Date.now() - t3;
    const prep = await page.getByText(/could not be prepared/i).count();
    check(s, 'expect', prep === 0, prep ? 'the page says the world could not be prepared' : 'no "could not be prepared" notice');
    check(s, 'expect', drawn.webgl, 'the world canvas has a live WebGL context');
    check(s, 'expect', drawn.residents >= 1 && drawn.figure.visible, `${drawn.residents} resident(s); ${SOUL.name}'s figure (${drawn.body}) has ${drawn.figure.skinned} skinned meshes, visible`);
    summary.scene = drawn.stats;
    check(s, 'expect', drawn.stats.entities > 0 && drawn.stats.draws > 0, `scene drawn: ${drawn.stats.entities} entities, ${drawn.stats.draws} draw calls, ${drawn.stats.tris} triangles`);
    await sleep(1000);
    await shot('2-world.png');
    clean(s, from);

    s = start(`Find ${SOUL.name} through Explore and follow them`);
    from = since();
    const slow = a.timeoutSeconds * 1000;                                 // software GL can starve the page's main thread
    await page.getByRole('button', { name: /Explore/ }).click();
    const explore = page.getByRole('dialog', { name: /Explore/ });
    const search = explore.getByRole('searchbox', { name: /Search locations and Souls/ });
    await search.waitFor({ state: 'visible', timeout: slow });
    await search.click();
    await page.keyboard.type(SOUL.name, { delay: 60 });
    await waitFor(async () => (await search.inputValue()) === SOUL.name, slow, 'the Explore search to hold the typed name');
    await explore.getByRole('region', { name: /Souls in/ }).getByText(SOUL.name, { exact: true }).first().waitFor({ state: 'visible', timeout: slow });
    check(s, 'expect', true, `Explore lists ${SOUL.name} under "Souls in ${WORLD.name}"`);
    await page.keyboard.press('Enter');                                   // picks the first result, as a click would
    await page.getByText(new RegExp(`Following\\s*${SOUL.name}`)).filter({ visible: true }).first().waitFor({ state: 'visible', timeout: slow });
    check(s, 'expect', true, `the "Following ${SOUL.name}" chip shows`);
    const framed = await waitFor(async () => { const p = await page.evaluate(SCENE_PROBE, soulId); const [x, y, z] = p.figure?.ndc ?? [9, 9, 9]; return Math.abs(x) < 0.9 && Math.abs(y) < 0.9 && z < 1 && p; }, slow, `${SOUL.name} in view`).catch(() => null);
    check(s, 'expect', !!framed, framed ? `${SOUL.name} is in frame (screen position ${framed.figure.ndc.slice(0, 2).join(', ')})` : `${SOUL.name} never came into view`);
    await sleep(1500);
    await shot('3-person.png');
    clean(s, from);

    summary.status = 'pass';
  } catch (e) {
    summary.status = e instanceof UsageError ? 'abort' : 'fail';
    summary.error = String(e?.message ?? e);
    if (!e.assertion) console.error(`[smoke] ${e instanceof UsageError ? 'precondition' : 'error'}: ${summary.error}`);
    if (page && summary.status === 'fail') {
      const p = join(shots, 'failure.png');
      if (await page.screenshot({ path: p, timeout: 60_000 }).then(() => true, () => false)) summary.screenshots.push(rel(p));
    }
  } finally {
    const video = page?.video?.();
    await teardown();
    if (a.clip && video) {
      const raw = await video.path().catch(() => null);
      if (raw && existsSync(raw)) {
        const mp4 = join(out, 'clip.mp4');
        const ff = spawnSync('ffmpeg', ['-y', '-loglevel', 'error', '-i', raw, '-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'veryfast', '-crf', '23', '-movflags', '+faststart', '-an', mp4]);
        if (ff.status === 0) { rmSync(join(out, 'video'), { recursive: true, force: true }); summary.clip = rel(mp4); }
        else { const webm = join(out, 'clip.webm'); spawnSync('mv', [raw, webm]); rmSync(join(out, 'video'), { recursive: true, force: true }); summary.clip = rel(webm); }
      }
    }
    if (summary.teardown && (summary.teardown.engineLeft || summary.teardown.portsLeft.length)) {
      summary.status = summary.status === 'pass' ? 'fail' : summary.status;
      summary.error = summary.error ?? `teardown left the run going: ${summary.teardown.engineLeft ? `run.sh pid ${summary.processes.engine?.runSh}; ` : ''}ports ${summary.teardown.portsLeft.join(', ') || 'none'} still answer`;
    }
    summary.durationSec = +((Date.now() - t0) / 1000).toFixed(1);
    if (summary.status === 'pass' && !a.keepData) { rmSync(data, { recursive: true, force: true }); summary.dataDir = null; }
    write();
    process.removeListener('SIGINT', onSignal); process.removeListener('SIGTERM', onSignal);
  }
  const shotsList = existsSync(shots) ? readdirSync(shots).length : 0;
  console.log(`[smoke] ${summary.status.toUpperCase()} in ${summary.durationSec} s — ${rel(join(out, 'summary.json'))} (${shotsList} screenshots${summary.clip ? `, ${summary.clip}` : ''})`);
  if (summary.error && summary.status !== 'pass') console.log(`[smoke] ${summary.error}`);
  return summary;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  let a;
  try { a = parseArgs(process.argv.slice(2)); } catch (e) { console.error(`[smoke] ${e.message}`); process.exit(2); }
  if (a.help) { console.log(readFileSync(fileURLToPath(import.meta.url), 'utf8').split('\n').slice(1, 17).map((l) => l.replace(/^\/\/ ?/, '')).join('\n')); process.exit(0); }
  const summary = await run(a);
  process.exit(summary.status === 'pass' ? 0 : summary.status === 'abort' ? 2 : 1);
}
