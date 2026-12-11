// A playtest world, provisioned on the new engine (#7780): a committed template served by v2/tools/dev/run.sh
// (arena/new-engine/world.mjs: worldd, gatewayd, directoryd, the dev sign-in, all on loopback). Nothing here starts the
// old server (apps/server); ci's .github/scripts/old-server-gone.test.mjs fails if anything under tools/ does.
// The callers keep their calls (startWorld, stopWorld, healthz, describeWorld, provision); only world.kind "dev" is
// supported; fork/template-eden2/live are refused; a frozen snapshot (the old engine's) is refused.
import { resolve, join } from 'node:path';
import { existsSync } from 'node:fs';
import { writeJson } from '../lib/jsonl.mjs';
import { sleep } from '../lib/clock.mjs';
import { startWorld as startV2, stopWorld as stopV2, ENGINE } from './new-engine/world.mjs';

export const RESERVED_KINDS = ['fork', 'template-eden2', 'live'];
export function assertKind(kind = 'dev') {
  if (kind === 'dev') return;
  if (RESERVED_KINDS.includes(kind)) throw new Error(`world.kind "${kind}" is reserved and not implemented at this stage; use "dev"`);
  throw new Error(`unknown world.kind "${kind}"`);
}

/** The world's bootstrap through its front door (as the new client reads it to pair), for a world or its page URL. */
export async function healthz(world) {
  const page = typeof world === 'string' ? `${world.replace(/\/+$/, '')}/` : world?.page;
  if (!page) return { ok: false, error: 'no world' };
  try { const r = await fetch(`${page}v1/bootstrap`, { signal: AbortSignal.timeout(15000) }); return { ok: r.ok, status: r.status, engine: ENGINE }; }
  catch (e) { return { ok: false, error: String(e?.message ?? e) }; }
}

/** Asset overlay for MARS_WEB_DIR, first that has modular/humanoid/kit.json: $PLAYTEST_MARS_WEB (a local overlay, e.g.
 *  the root worlds' immutable asset dir plus the humanoid kit mirrored from production), <serverRoot>/../mars-web (built from production URLs by arena/assets-overlay.mjs; the cloud runner's layout), then the
 *  server root's .lane/mars-web. Without an overlay the server proxies /modular and /browser to sim.mars.college. */
export function marsWebDir(serverRoot, { env = process.env, exists = existsSync } = {}) {
  const root = resolve(serverRoot);
  const cands = [env.PLAYTEST_MARS_WEB, join(root, '../mars-web')].filter(Boolean);
  return cands.find((d) => exists(join(d, 'modular/humanoid/kit.json'))) ?? join(root, '.lane/mars-web');
}

/** The public catalog can declare a startup barrier after healthz is already healthy. Keep this inside provisioning,
 * before seats or scenario clocks start. Only the declared transient is retried; no client cache or policy is changed. */
export async function waitForCatalog(base, { deadline, fetchImpl = fetch, now = Date.now, pause = sleep, exited = () => false } = {}) {
  let attempts = 0;
  while (now() < deadline) {
    if (exited()) throw new Error('world exited while waiting for its catalog');
    const response = await fetchImpl(`${base}/v1/edge/catalog`, { signal: AbortSignal.timeout(Math.max(1, Math.min(30000, Math.ceil(deadline - now())))) });
    attempts++;
    if (now() >= deadline) throw new Error('world catalog did not become ready within the boot deadline');
    // Older server roots have no catalog endpoint. This is explicitly unsupported, never a fabricated ready catalog.
    if (response.status === 404) return { status: 'unsupported', attempts };
    let body; try { body = await response.json(); } catch { throw new Error(`catalog startup returned non-JSON HTTP ${response.status}`); }
    if (now() >= deadline) throw new Error('world catalog did not become ready within the boot deadline');
    if (response.ok && body?.contract === 'soul-catalog/1') return { status: 'ready', attempts };
    if (response.status !== 503 || body?.error?.code !== 'world.starting') throw new Error(`catalog startup failed: HTTP ${response.status}${body?.error?.code ? ` ${body.error.code}` : ''}`);
    const seconds = Number(response.headers.get('retry-after'));
    const delay = Number.isFinite(seconds) && seconds > 0 ? seconds * 1000 : 500;
    await pause(Math.min(delay, Math.max(0, deadline - now())));
  }
  throw new Error('world catalog did not become ready within the boot deadline');
}

/** startWorld({serverRoot, slug, port, genesis, dataDir, log, onSpawn}) → {kind, engine, base, page, pid, child, dataDir, bootMs, ...}.
 *  `genesis` is a committed template (`worlds/templates/*.json`); the world's folder is `<dataDir>/v2`. */
export async function startWorld({ serverRoot, slug, port, genesis, snapshot, dataDir, log, fresh = true, kind = 'dev', bootTimeoutMs = 900000, onSpawn = null }) {
  assertKind(kind);
  if (snapshot) throw new Error('a frozen snapshot seeds the old engine; a new-engine world starts from a template (#7780)');
  if (!fresh) throw new Error('a new-engine playtest world is always fresh');
  const root = resolve(serverRoot);
  const w = await startV2({ template: genesis ? resolve(root, genesis) : null, dir: join(resolve(dataDir ?? join(root, `.local/data-${slug}`)), 'v2'), port, log, readyMs: bootTimeoutMs, checkout: root, onSpawn: onSpawn ? (child) => onSpawn(child) : undefined });
  return { ...w, engine: ENGINE, slug, base: w.page.replace(/\/$/, ''), build: null, healthz: await healthz(w), dataDir: w.dir };
}

/** Stops run.sh's process group (it stops everything it started). */
export async function stopWorld(world) { return stopV2(world); }

/** world.json: what a run's world was, and on which engine. */
export async function describeWorld({ base, slug, port, pid, build = null, kind = 'dev', startedAt }) {
  return { kind, engine: ENGINE, base, slug, port, pid, build, startedAt };
}

/** start + describe + write world.json. */
export async function provision({ runDir, serverRoot, world }) {
  const startedAt = new Date().toISOString();
  const w = await startWorld({ serverRoot, slug: world.slug, port: world.port, genesis: world.genesis, snapshot: world.snapshot, kind: world.kind, dataDir: join(runDir, 'server', 'data'), log: join(runDir, 'server', 'world.log') });
  writeJson(join(runDir, 'server', 'healthz-before.json'), w.healthz);
  const desc = { ...(await describeWorld({ ...w, slug: world.slug, port: world.port, kind: world.kind ?? 'dev', startedAt })), page: w.page };
  writeJson(join(runDir, 'world.json'), desc);
  return { ...desc, child: w.child, link: w.link };
}
