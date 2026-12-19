// What the page's frame loop reads of the v2 bridge's newest chunks, copied to where it reads them. use-v2-souls.ts does
// it as the bridge makes a chunk (#8088: `onTakes`) and at each of its 200 ms looks; the freeze yardstick
// (tools/smooth/holds.mjs) does the same with the same function.
import type { LiveTakes } from '../WorldGeometry.ts';
import { liveDelay } from '../live-target.ts';
import type { V2Bridge } from './bridge.ts';
import { TICK_US } from './takes.ts';

/** The page's side: the Souls object the frame loop reads through a ref (useSouls.ts), or the yardstick's stand-in. */
export type HandedTo = { takes?: LiveTakes | null; conn: { replica: { tick: number }; anchor: { tick: number; at: number } | null } };

/** The bodies' names first: what draws a chunk looks its bodies up by them (carry-page.ts `setNativeBodyEntities`). */
export function handOver(bridge: V2Bridge, to: HandedTo, setBodies: (bodies: V2Bridge['nativeBodies']) => void): void {
  const { takes } = bridge.view;
  setBodies(bridge.nativeBodies);
  to.takes = takes;
  to.conn.replica.tick = takes.serverTick;
  to.conn.anchor = { tick: takes.serverTick, at: Date.now() - (performance.now() - takes.receivedAt) };
}

/** The world time (µs) the moving frames are drawn at now (K1, K5: the newest chunk's end less the live delay, and the time
 *  since it came). */
export const framesAt = (t: LiveTakes, now: number): number => (t.serverTick - liveDelay(t)) * TICK_US + (now - t.receivedAt) * 1000;
