#!/usr/bin/env node
// Start one local world for development or tests on the new engine (#7780), as v2/tools/dev/run.sh starts it: worldd,
// gatewayd and directoryd with the dev sign-in and no model, the page and the front door, all on loopback
// (tools/playtest/arena/new-engine/world.mjs). It uses four ports from <port> (page, directory, gateway, origin), and
// serves its one world at /w/dev/ whatever the slug; the slug names its folder.
//
//   node tools/god-skill/dev-world.mjs <slug> <port> [--data <dir>] [--genesis <template>] [--fresh]
//
// `--genesis` is a committed template (worlds/templates/*.json); none seeds run.sh's own test world. Returns when run.sh
// is ready; prints the page's URL. Nothing here starts the old server (apps/server).
import { isMain } from '../lib/is-main.mjs';
import { rmSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { startWorld as startV2 } from '../playtest/arena/new-engine/world.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
/** → {child, base (the world's page, no trailing slash), page, dataDir, pid, ...}: run.sh's process group is `child`. */
export async function startWorld({ slug, port, data, genesis, fresh = false, log, checkout, onSpawn,
  signal, timeoutMs = 180000, env = {} } = {}) {
  signal?.throwIfAborted();
  if (!/^[a-z][a-z0-9-]{0,31}$/.test(slug ?? '')) throw new Error('slug: lowercase letters, digits, dashes');
  const target = resolve(checkout === undefined ? root : checkout), dataDir = resolve(data ?? `${target}/.local/data-${slug}`);
  if (fresh) rmSync(dataDir, { recursive: true, force: true });
  const w = await startV2({ template: genesis ? resolve(target, genesis) : null, dir: dataDir, port, log, readyMs: timeoutMs,
    env: { ...env, BRAIN_MODE: 'fake' }, checkout: target, onSpawn, signal });
  return { ...w, base: w.page.replace(/\/$/, ''), dataDir };
}

if (isMain(import.meta.url)) {
  const [slug, port, ...rest] = process.argv.slice(2);
  const flag = (k) => { const i = rest.indexOf(`--${k}`); return i >= 0 ? rest[i + 1] : undefined; };
  const { child, page } = await startWorld({ slug, port: Number(port), data: flag('data'), genesis: flag('genesis'), fresh: rest.includes('--fresh'), log: `${root}/.local/${slug}.log` });
  child.unref(); child.stdout?.destroy();
  console.log(`${page}  (run.sh pid ${child.pid}, log .local/${slug}.log)`);
  process.exit(0);
}
