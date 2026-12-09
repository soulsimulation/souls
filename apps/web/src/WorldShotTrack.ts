/** A planned camera (#1963; 0.135 P3 on the new engine). `?track=<url>` loads a `souls-shot/1` file: camera data, and
 *  either the recorded range it belongs to (`fromTick`, `toTick`, `dt`: take ticks, as `#t=` moments name them) or
 *  `live: true` with its length in `seconds`, for a take recorded as it happens (a staged scene). A range: while the
 *  viewer shows a tick inside it the camera is the track's pose at that tick. Live: from the capture's `play()` the
 *  camera is the pose at the seconds since, holding the last pose after the end. Outside either nothing changes.
 *  The camera only reads: the people come from the stream or the recording the viewer already plays. Loaded only when
 *  asked for. */
import { sampleTrack, type CameraTrackData } from '../../../mars/viewer/engine/camera/track.ts';
import type { CameraPose } from '../../../mars/viewer/engine/camera/shots.ts';

/** #6515: a camera the page films with itself, named in place of a track: its own Follow on a body (the planner, in the
 *  past too), one fixed wide pose from its own framing of a thing or a point (v2-engine/capture.ts `aimAt`), or
 *  Broadcast over the range, seeded from the range's first tick (the same file gives the same cuts twice). */
export type ShotCamera = { follow: string } | { wide: { thing: string } | { at: [number, number] } } | { broadcast: true };
export type ShotTrack = { schema: 'souls-shot/1'; fromTick?: number; toTick?: number; dt?: number; live?: boolean; seconds?: number; aspect?: number; move: string; track?: CameraTrackData; camera?: ShotCamera };
export type ShotPlayback = { seek(tick: number): Promise<void>; setPlaying(playing: boolean): boolean; tick(): number | null };

export function parseShotTrack(x: unknown): ShotTrack | null {
  const s = x as Partial<ShotTrack> | null, t = s?.track;
  if (!s || s.schema !== 'souls-shot/1') return null;
  if (s.live === true ? !(s.seconds! > 0) : !Number.isFinite(s.fromTick) || !Number.isFinite(s.toTick) || !(s.toTick! > s.fromTick!) || !(s.dt! > 0)) return null;
  // exactly one of a track and a named camera
  if ((t === undefined) === (s.camera === undefined)) return null;
  if (s.camera !== undefined) return cameraOk(s.camera) ? s as ShotTrack : null;
  if (!t || t.schema !== 'mars-camera-track/1' || !(t.hz > 0) || !Array.isArray(t.samples) || !t.samples.length) return null;
  if (!t.samples.every(p => [...p.position, ...p.target, p.fov].every(Number.isFinite))) return null;
  return s as ShotTrack;
}
const cameraOk = (c: unknown): c is ShotCamera => {
  const o = c as Record<string, unknown> | null;
  if (!o || typeof o !== 'object' || Object.keys(o).length !== 1) return false;
  if ('follow' in o) return typeof o.follow === 'string' && o.follow.length > 0;
  if ('broadcast' in o) return o.broadcast === true;
  const w = o.wide as Record<string, unknown> | null;
  if (!w || typeof w !== 'object' || Object.keys(w).length !== 1) return false;
  return typeof w.thing === 'string' ? w.thing.length > 0 : Array.isArray(w.at) && w.at.length === 2 && w.at.every(Number.isFinite);
};
/** The camera a shot names, or null for a track. */
export const shotCamera = (shot: ShotTrack): ShotCamera | null => shot.camera ?? null;
/** The track's pose at a shown tick, or null outside its range. The last pose holds for HOLD_SECONDS after the range, so a
 *  take that stops a frame late does not end on another camera. */
export const HOLD_SECONDS = 1;
export function shotPose(shot: ShotTrack, tick: number): CameraPose | null {
  if (shot.live || !shot.track) return null;
  return tick >= shot.fromTick! && tick <= shot.toTick! + HOLD_SECONDS / shot.dt! ? sampleTrack(shot.track, (tick - shot.fromTick!) * shot.dt!) : null;
}
/** A live track's pose `elapsed` seconds after its play(), or null before it; the last pose holds after its end. */
export function livePose(shot: ShotTrack, elapsed: number | null): CameraPose | null {
  return shot.live && shot.track && elapsed !== null && elapsed >= 0 ? sampleTrack(shot.track, Math.min(elapsed, shot.seconds!)) : null;
}
/** The pose for this frame: a range's at the shown tick (`tick`, null when the viewer is live), a live track's by the
 *  clock (`nowMs`, the page's performance.now()) since its play(). */
let playedAt: number | null = null;
export function poseNow(shot: ShotTrack, tick: number | null, nowMs: number): CameraPose | null {
  return shot.live ? livePose(shot, playedAt === null ? null : (nowMs - playedAt) / 1000) : tick === null ? null : shotPose(shot, tick);
}
/** #6515: how long a shot's named Follow waits for its body to be drawn (it may not exist at the range's first tick)
 *  before it films a wide of the body's first known place instead. */
export const FOLLOW_WAIT_MS = 2000;
/** What the page lends a named camera: its own Follow, its own Broadcast, and its own framing. */
export type NamedCameraPage = {
  /** The page's Follow on that body (a body id as the client or the page names it); false while the page does not draw it. */
  follow(body: string): boolean;
  /** The camera on Broadcast, seeded. */
  broadcast(seed: number): void;
  /** The page's wide framing of a thing or a point (v2-engine/capture.ts `aimAt`), or null while it does not know the thing. */
  wide(of: { thing: string } | { at: [number, number] }): CameraPose | null;
  /** Where the page first knew the body to be ([x, z]), or null. */
  known(body: string): [number, number] | null;
};
/** A shot's named camera: set once its range is shown (a live take's once played), as the viewer sets one. A wide is a
 *  pose the page holds each frame (`pose`). `said` is what was set, as the canvas's `data-camera-shot` names it:
 *  `follow:<body>`, `wide:<thing or x,z>`, `broadcast:<seed>`, or `wide:fallback:<body>` (the body never drawn). */
export class NamedCamera {
  pose: CameraPose | null = null;
  said: string | null = null;
  private since: number | null = null;
  readonly shot: ShotTrack; readonly camera: ShotCamera;
  constructor(shot: ShotTrack, camera: ShotCamera) { this.shot = shot; this.camera = camera; }
  frame(tick: number | null, nowMs: number, page: NamedCameraPage): void {
    const s = this.shot;
    if (this.said || !(s.live ? playedAt !== null : tick !== null && tick >= s.fromTick! && tick <= s.toTick!)) return;
    this.since ??= nowMs;
    const c = this.camera;
    if ('broadcast' in c) { const seed = s.fromTick ?? 0; page.broadcast(seed); this.said = `broadcast:${seed}`; return; }
    if ('wide' in c) { this.pose = page.wide(c.wide); if (this.pose) this.said = `wide:${'thing' in c.wide ? c.wide.thing : c.wide.at.join(',')}`; return; }
    if (page.follow(c.follow)) { this.said = `follow:${c.follow}`; return; }
    if (nowMs - this.since < FOLLOW_WAIT_MS) return;
    const at = page.known(c.follow);
    this.pose = at ? page.wide({ at }) : null;
    if (this.pose) this.said = `wide:fallback:${c.follow}`;
  }
}
/** Same-origin paths only: a track is a file beside the page, never another site's. */
export const shotTrackUrl = (search: string) => { const v = new URLSearchParams(search).get('track'); return v && /^\/[^/\\]/.test(v) ? v : null; };

export async function loadShotTrack(url: string, signal: AbortSignal, playback: ShotPlayback): Promise<ShotTrack | null> {
  const r = await fetch(url, { signal }); if (!r.ok) return null;
  const shot = parseShotTrack(await r.json()); if (!shot) return null;
  playedAt = null;
  // The capture tool's handle: a range is cued paused on its first frame, then played at the world's own speed; a live
  // track is cued as it is and starts its clock at play().
  (globalThis as { __soulsShot?: unknown }).__soulsShot = shot.live
    ? { live: true, seconds: shot.seconds, move: shot.move, tick: playback.tick, cue: async () => true, play: () => { playedAt = performance.now(); return true; } }
    : {
      fromTick: shot.fromTick, toTick: shot.toTick, move: shot.move, tick: playback.tick,
      cue: async () => { await playback.seek(shot.fromTick!); return playback.setPlaying(false); },
      play: () => playback.setPlaying(true),
    };
  signal.addEventListener('abort', () => { delete (globalThis as { __soulsShot?: unknown }).__soulsShot; });
  return shot;
}
