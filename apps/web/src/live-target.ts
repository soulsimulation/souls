// Where the live page means to be: the rule that gives the live clock (live-clock.ts) its target each frame, from the
// takes its source last handed over. Pure: the caller says what time it is. The frame loop (LiveWorld.tsx), the freeze
// yardstick (tools/smooth/holds.mjs) and the bridge's tests use this one rule.
import type { LiveClock } from './live-clock.ts';
import type { PlayDelay } from './play-delay.ts';

/** What the rule reads of a source's takes (WorldGeometry.ts `LiveTakes`). `receivedAt` is performance.now(). */
/** `quiet`: the newest chunk was completed by a still world's pointer, not by a part. */
export type TargetTakes = { serverTick: number; receivedAt: number; playDelay?: number; follow?: PlayDelay; quiet?: boolean };

/** Live playback sits this many ticks behind the server, so the next chunk has arrived before it is needed; a source
 *  with shorter chunks says how far (`playDelay`, the v2 bridge's, B3-4), or (#8093) has it follow the viewer's own
 *  connection (`follow`). What is drawn at the live moment reads it here, so a carried thing stays with its carrier. */
export const LIVE_DELAY = 30;
export const liveDelay = (t: TargetTakes | null): number => t?.follow?.ticks ?? t?.playDelay ?? LIVE_DELAY;

/** Best estimate of the server's tick at `now` (performance.now()), from the last chunk message: it runs on at `tps`
 *  ticks a second for at most 2 s. Null with no takes yet. */
export function serverTickAt(t: TargetTakes | null, tps: number, now: number): number | null {
  if (!t || typeof t.serverTick !== 'number') return null;
  return t.serverTick + Math.min(2, Math.max(0, (now - t.receivedAt) / 1000)) * tps;
}

/** One live frame: moves `clock` on by `realS` seconds toward the target, the server's tick at `now` less the live
 *  delay, within the chunks held. `tick` is what to draw, `newest` the newest chunk's end. */
export function stepLive(clock: LiveClock, realS: number, t: TargetTakes | null, chunks: readonly { fromTick: number; toTick: number }[], tps: number, now: number): { tick: number; target: number; newest: number | null } {
  const newest = chunks.at(-1)?.toTick ?? null;
  const target = (serverTickAt(t, tps, now) ?? newest ?? 0) - liveDelay(t);
  // live-clock.ts: by real time, not by frames (a slow frame never leaves it behind); a late chunk or a stalled
  // frame is caught up at most MAX_RATE fast, never skipped; only far off (a hidden tab) is it one cut
  if (clock.tick === null) t?.follow?.start(now);
  const tick = clock.step(realS, target, tps, chunks.length ? chunks[0].fromTick : null, newest);
  if (t?.follow) t.follow.frame(now, tick, newest, t.receivedAt, t.quiet);
  return { tick, target, newest };
}
