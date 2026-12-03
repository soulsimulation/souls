// recording-meta/moments.mjs — a world's notable moments (#5783, REC5), as JSON: gatherings, first meetings and
// arrivals, each with its place, world time span, the bodies there and the page's link to that place and time.
//
//   node tools/recording-meta/moments.mjs --world <slug> --history <its history: URL or folder> [--pkg <replica pkg>]
//        [--from-day <n>] [--to-day <n>] [--site https://soul.game] [--out <file>]
//
// It reads only the world's public history export, the objects the origin already serves to every viewer and the
// page's history worker reads (keys: apps/web/src/v2-engine/history-keys.ts): each day's bundle index and its bundles,
// checked and opened by the replica's own `historyTimeline`, nodes read by the page's `nodeRec` (history-nodes.ts),
// moments made by `momentsOf` (moments.ts). Nothing asks the world: the world's archiver wrote these objects anyway,
// so the feed costs its tick nothing. The form of the feed: docs/testing/recording-metadata.md#notable-moments.
//
// `--history` is the world's history base: on a served world the page's `/s/w/<world>/history/` (history.ts
// `historyBase`), or a world's own `history/` folder. Days are read from `--from-day` (default 0) to `--to-day`
// (default: on until seven days in a row have no bundle index). The replica package is `--pkg`, else
// SOULS_REPLICA_PKG, else v2/target/wasm-load/pkg; it must be the version that wrote the history.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { inflateRawSync } from 'node:zlib';
import { isMain } from '../lib/is-main.mjs';
import { hookOnce } from '../playtest/observer/new-engine/stream.mjs';
import { REPLICA_PKG } from '../playtest/arena/new-engine/seat.mjs';
import { dayIndexKey, headerKey } from '../../apps/web/src/v2-engine/history-keys.ts';
import { decode } from '../../apps/web/src/v2-engine/source/profile.ts';
import { nativeId } from '../../apps/web/src/v2-engine/source/carry-fields.ts';
import { nodeRec } from '../../apps/web/src/v2-engine/history-nodes.ts';
import { momentsOf } from '../../apps/web/src/v2-engine/moments.ts';

const num = (v) => (typeof v === 'bigint' ? Number(v) : v);
const text = new TextDecoder();
const STILL_DAYS = 7;

/** The base of a world's history as a URL: an http(s) address as given, a folder as a file: URL. */
export const historyUrl = (h) => (/^https?:\/\//.test(h) ? new URL(h.replace(/\/?$/, '/')) : pathToFileURL(resolve(h) + '/'));

/** feed({world, history, pkg, fromDay, toDay, site}) → {world, from, to, moments, read: {objects, bytes, ms}}. */
export async function feed({ world, history, pkg = REPLICA_PKG, fromDay = 0, toDay = null, site = '' }) {
  hookOnce(pkg);
  const replica = await import('replica');
  await replica.default();
  const base = historyUrl(history), started = performance.now();
  let objects = 0, bytes = 0;
  const get = async (key) => {
    const r = await fetch(new URL(key, base), { credentials: 'omit' });
    if (r.status === 404 || r.status === 403) return null;
    if (!r.ok) throw new Error(`the world's history said ${r.status} for ${key}`);
    const b = new Uint8Array(await r.arrayBuffer());
    objects++; bytes += b.length;
    return b;
  };
  const header = await get(headerKey());
  if (!header) throw new Error('no history header there');
  const timelines = [];
  let from = null, to = null;
  for (let day = fromDay, still = 0; toDay === null ? still < STILL_DAYS : day <= toDay; day++) {
    const ix = await get(dayIndexKey(day));
    if (!ix) { still++; continue; }
    still = 0;
    for (const r of decode(ix).get(3)) {
      const [, key, sha] = [num(r[0]), text.decode(r[1]), r[2]];
      const stored = await get(key);
      if (!stored) throw new Error(`no bundle ${key}`);
      const inflated = inflateRawSync(stored), extent = decode(inflated), a = num(extent.get(3)), b = a + num(extent.get(4));
      const out = decode(replica.historyTimeline(header, inflated, sha, BigInt(a), BigInt(b)));
      timelines.push({ from: num(out.get(1)), nodes: out.get(2).map(nodeRec),
        transitions: out.get(3).map((t) => ({ at: num(t.get(1)), nodes: t.get(2).map(nodeRec), removed: t.get(3).map(nativeId) })) });
      from ??= a; to = b;
    }
  }
  const moments = momentsOf({ world, timelines, until: to ?? undefined, site });
  return { world, from, to, moments, read: { objects, bytes, ms: Math.round(performance.now() - started) } };
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2), opt = (k) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : undefined; };
  const world = opt('world'), history = opt('history');
  if (!world || !history) { console.error('usage: moments.mjs --world <slug> --history <URL or folder> [--pkg <dir>] [--from-day n] [--to-day n] [--site <origin>] [--out <file>]'); process.exit(2); }
  const f = await feed({ world, history, pkg: opt('pkg') ?? REPLICA_PKG, fromDay: Number(opt('from-day') ?? 0), toDay: opt('to-day') === undefined ? null : Number(opt('to-day')), site: opt('site') ?? '' });
  const json = JSON.stringify(f, null, 2) + '\n';
  if (opt('out')) writeFileSync(opt('out'), json); else process.stdout.write(json);
  console.error(`moments: ${f.moments.length} from ${f.read.objects} objects, ${f.read.bytes} bytes, ${f.read.ms} ms`);
  process.exit(0);
}
