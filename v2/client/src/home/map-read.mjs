// #6110 (K45): the overhead map the dashboard draws for one Soul. It is asked of the Soul's own client on this computer
// (`status` with `map` and `peek`: a page's read, which takes nothing meant for the agent), and kept beside it as
// `runtime/map.json`, so a Soul whose client is not running still shows its last known copy. It reads only this home
// and the Soul's own socket, sends nothing anywhere and starts no client and no model turn.
import { existsSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { request } from '../daemon/client.mjs';
import { runtimeOf } from './home.mjs';

/** How often a live map is kept on disk at most: the page asks every few seconds; the last known copy can be older. */
export const MAP_KEEP_MS = 15_000;
const kept = new Map(); // file → when this process last wrote it

/**
 * `{ soul, source, running, connected, readAt, map }`: `source` is `client` (its running client's copy, now), `saved`
 * (the last one kept on this computer) or `none`. `running`: its client answered; `connected`: that client is connected
 * to its world. `map` is `map.mjs` `mapOf`'s, or null.
 */
export async function soulMap(home, soul, { within = 1500, now = Date.now() } = {}) {
  if (typeof soul !== 'string' || !existsSync(join(home, 'souls', soul))) return { ok: false, code: 'not-a-soul-here' };
  const rt = runtimeOf(home, soul), file = join(rt.dir, 'map.json');
  let st = null;
  try { st = await request(rt.socket, { op: 'status', peek: true, map: true }, within); } catch { /* not running */ }
  const running = !!(st?.ok && st.soul === soul);
  if (running && st.map) {
    const out = { soul, source: 'client', running, connected: !!st.connected, readAt: new Date(now).toISOString(), map: st.map };
    if (now - (kept.get(file) ?? -Infinity) >= MAP_KEEP_MS) {
      try { writeFileSync(`${file}.tmp`, JSON.stringify({ readAt: out.readAt, connected: out.connected, map: st.map }) + '\n', { mode: 0o600 }); renameSync(`${file}.tmp`, file); kept.set(file, now); } catch { /* shown, not kept */ }
    }
    return out;
  }
  let saved = null;
  try { saved = JSON.parse(readFileSync(file, 'utf8')); } catch { /* none kept */ }
  const old = running ? { older: true } : {}; // a running client that gives no map is older than this page
  if (saved?.map && typeof saved.readAt === 'string') return { soul, source: 'saved', running, connected: running && !!st.connected, readAt: saved.readAt, map: saved.map, ...old };
  return { soul, source: 'none', running, connected: running && !!st.connected, readAt: null, map: null, ...old };
}
