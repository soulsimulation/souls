#!/usr/bin/env node
// Which listed worlds a new viewer's page reads from the CDN (#6529), as one signed-out viewer sees it: the site's world
// list (`/__sim/worlds.json`), then each world's page config (`/v1/config`). One line per world:
//   <slug> stream: cdn|origin  code: cdn|origin  library: cdn|origin
// stream: the config names `v2StreamOrigin` (the live stream through stream.soul.game; apps/web stream-cdn.ts);
// code: it names `appCdn` (the web build's files from the asset CDN; apps/web app-cdn.ts);
// library: it names `v2ReplicaCdn` (the replica from the asset CDN; apps/web v2-engine/replica-cdn.ts).
// The launcher writes all three (tools/world-launcher/cutover.mjs `v2Fields`); why a world has none and the commands
// that change it: docs/operations/cdn.md, "Which worlds read from the CDN".
//   node tools/release/cdn-state.mjs https://soul.game
// Read-only: 1 + one request per listed world. It reports and never fails a release: exit 1 only when the list
// itself cannot be read (release.yml eden-check runs it with continue-on-error).
import { isMain } from '../lib/is-main.mjs';

const where = (v) => (typeof v === 'string' && v.startsWith('https://') ? 'cdn' : 'origin');

/** One world's line from its page config (null: the config could not be read, `why` says how). */
export function stateLine(slug, config, why = 'unreadable') {
  if (!config || typeof config !== 'object') return `${slug} ${why}`;
  return `${slug} stream: ${where(config.v2StreamOrigin)}  code: ${where(config.appCdn)}  library: ${where(config.v2ReplicaCdn)}`;
}

/** The lines for every world `<origin>/__sim/worlds.json` lists, in its order. `fetcher` is fetch's shape. */
export async function cdnState(origin, { fetcher = globalThis.fetch } = {}) {
  const base = new URL(origin);
  const json = async (path) => {
    const r = await fetcher(new URL(path, base), { headers: { accept: 'application/json' }, signal: AbortSignal.timeout(15_000) });
    if (r.status !== 200) throw Error(`HTTP ${r.status}`);
    return r.json();
  };
  const list = await json('/__sim/worlds.json');
  if (!Array.isArray(list?.worlds)) throw Error('cdn-state.list-invalid');
  const lines = [];
  for (const w of list.worlds) {
    const slug = String(w?.slug ?? w?.key ?? '?');
    const path = typeof w?.configPath === 'string' && w.configPath.startsWith('/') ? w.configPath : `/w/${slug}/v1/config`;
    let config = null, why = 'unreadable';
    try { config = await json(path); } catch (e) { why = `unreadable (${e.message})`; }
    lines.push(stateLine(slug, config, why));
  }
  return lines;
}

if (isMain(import.meta.url)) {
  const origin = process.argv[2];
  if (!origin) { console.error('usage: cdn-state.mjs <origin>'); process.exit(2); }
  cdnState(origin).then((lines) => console.log(lines.join('\n')), (e) => { console.error(`cdn-state: the world list at ${origin} did not read: ${e.message}`); process.exit(1); });
}
