// C06 (#5346): the page's side of the space map. It starts the map's worker, forwards it the stream's snapshot and
// parts (or an old world's scene), and keeps the SpaceMap the camera asks, filled as tiles arrive.
//
//   const space = startSpaceMap();
//   sourceWorker.addEventListener('message', (e) => space.feed(e.data));   // { t: 'snapshot' | 'part', … }
//   space.map.sight(ax, ay, az, bx, by, bz)

import { SpaceMap } from './space-map.ts';
import type { SpaceIn, SpaceOut } from './space-map.worker.ts';

export type SpaceMapClient = {
  map: SpaceMap;
  /** Hands the worker a stream message; other messages are ignored. */
  feed(msg: { t: string; s?: unknown; p?: unknown; scene?: unknown }): void;
  /** The last update's build time in the worker, ms, and how many updates arrived. */
  stats: { lastMs: number; updates: number };
  stop(): void;
};

export function startSpaceMap(make: () => Worker = () => new Worker(new URL('./space-map.worker.ts', import.meta.url), { type: 'module' })): SpaceMapClient {
  const map = new SpaceMap(), worker = make(), stats = { lastMs: 0, updates: 0 };
  worker.addEventListener('message', (e: MessageEvent<SpaceOut>) => {
    if (e.data?.t !== 'tiles') return;
    map.apply(e.data.u); stats.lastMs = e.data.ms; stats.updates++;
  });
  return {
    map, stats,
    feed(msg) { if (msg.t === 'snapshot' || msg.t === 'part' || msg.t === 'scene') worker.postMessage(msg as SpaceIn); },
    stop() { worker.terminate(); },
  };
}
