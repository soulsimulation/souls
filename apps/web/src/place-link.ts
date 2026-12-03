// REC3 (#5781): a link to a place and a time in a world. The page's address names the world; the link adds where to
// look and, for recorded history, when:
//
//   /w/<world>?at=<x>,<z>#t=<world time, µs>      or      /w/<world>?place=<place id>#t=<world time, µs>
//
// `?at=` is the shot camera's key (with `&eye=` it still places the eye exactly, as `god look` does); alone it names the
// point the camera looks at. `#t=` is the moment link's key (v2-engine/moment-link.ts). A value the page cannot use
// (off the map, a place the world does not have, a time not yet reached or not kept) opens the world as usual and
// says so once, in plain words.
import { TICK_US } from './v2-engine/takes.ts';

export type LinkPlace = { readonly at: readonly [number, number] } | { readonly place: string } | { readonly bad: string };

export const LINK_NOTES = {
  offMap: 'That place is off the map, so the world opens as usual.',
  unknownPlace: 'This world has no place by that name, so it opens as usual.',
  future: 'That time has not happened yet, so the world opens live.',
  noHistory: 'History for that time is not available, so the world opens live.',
} as const;

/** The place a link names, or null when it names none (or names a shot camera: `?at=` with `&eye=`). */
export function linkPlace(search: string): LinkPlace | null {
  const q = new URLSearchParams(search), at = q.get('at'), place = q.get('place');
  if (q.has('eye')) return null;
  if (at !== null) {
    const v = at.split(',').map((s) => (s.trim() === '' ? NaN : Number(s)));
    if ((v.length === 2 || v.length === 3) && v.every(Number.isFinite)) return { at: v.length === 2 ? [v[0], v[1]] : [v[0], v[2]] };
    return { bad: LINK_NOTES.offMap };
  }
  if (place !== null) return place.trim() ? { place: place.trim() } : { bad: LINK_NOTES.unknownPlace };
  return null;
}

/** How far back and up the camera stands from a linked point, m: a person there fills a fair part of the picture. */
const BACK = 22, UP = 12;

/** The camera looking at (x, z) on the ground, or null when the point is off a world `extent` m across. */
export function pointPose(x: number, z: number, ground: number | null, extent: number | null): { target: [number, number, number]; eye: [number, number, number] } | null {
  const half = extent !== null && Number.isFinite(extent) && extent > 0 ? extent / 2 : Infinity;
  if (Math.abs(x) > half || Math.abs(z) > half) return null;
  const y = ground ?? 0;
  return { target: [x, y, z], eye: [x, y + UP, z + BACK] };
}

/** What a link's time does once the page knows the world's now. `moment` and `now` are take ticks; `wallUs` the wall
 *  clock (µs); `v2` whether the world keeps its whole history (a moved world); `hourTicks` how far back an old world's
 *  recording reaches. A real-time world's time (µs since the epoch, after 2000) is in the future past the wall clock.
 *  'seek': open history there. 'future' and 'unavailable': open live and say so. */
export function linkTimeVerdict(moment: number, now: number, wallUs: number, v2: boolean, hourTicks: number): 'seek' | 'future' | 'unavailable' {
  const slack = 5e6 / TICK_US, wallTicks = wallUs / TICK_US;
  const realTime = moment * TICK_US >= 946_684_800e6;
  if (moment > (realTime ? Math.max(now, wallTicks) : now) + slack) return 'future';
  if (!v2 && moment < now - hourTicks) return 'unavailable';
  return 'seek';
}

// The note a link leaves: one at a time, each said once per page.
let note: string | null = null;
const said = new Set<string>(), listeners = new Set<(n: string | null) => void>();
export function sayLinkNote(text: string): void {
  if (said.has(text)) return;
  said.add(text); note = text;
  for (const f of listeners) f(note);
}
export function linkNote(): string | null { return note; }
export function onLinkNote(f: (n: string | null) => void): () => void { listeners.add(f); return () => { listeners.delete(f); }; }
