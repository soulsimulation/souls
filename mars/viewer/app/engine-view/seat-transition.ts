import { postureKind, SIT_DOWN, STAND_UP, type PostureChange } from './posture-transition.ts';

/** The same seat clips and durations, retargeted from their attained fraction. */
export function seatTransition(c: PostureChange | undefined, activity: string, base?: string): { activity: 'sit-down' | 'stand-up'; since: number; end: number; fraction: number } | null {
  return seatPlan(c, activity, base, 0);
}

/** P5d D1b: of the seat clip's travel (0 standing, 1 seated), the share drawn while the world glides the body between its
 *  stand point and its seat; the rest is settling into (or leaning out of) the seat. */
const TRAVEL = 0.8;
/** #7742: how long a rise leans out of its seat after its contact (s), the clip's own time for its travel. A longer step
 *  off is drawn upright for the rest of it, and walked (#7746, take-gestures.ts `glideOf`). */
export const RISE_LEAN = TRAVEL * STAND_UP;
const clamp01 = (x: number) => Math.max(0, Math.min(1, x));

function seatPlan(c: PostureChange | undefined, activity: string, base: string | undefined, offset: number): ReturnType<typeof seatTransition> {
  if (!c || c.age - offset < 0) return null;
  const age = c.age - offset;
  const from = postureKind(c.from, c.fromBase), to = postureKind(activity, base);
  if (from === to || !['stand', 'seat'].includes(from) || !['stand', 'seat'].includes(to)) return null;
  let start = from === 'seat' ? 1 : 0;
  if (c.before) {
    // Keep recorded ages immutable; the preceding change is sampled at this boundary.
    const origin = seatPlan(c.before, c.before.to, c.fromBase, c.age);
    if (origin) start = origin.fraction;
  }
  const entering = to === 'seat', duration = entering ? SIT_DOWN : STAND_UP;
  if (c.timing) {
    // P5d D1b: played over the world's record, not from the contact. A sit travels 0 .. 0.8 over [S, C] and settles
    // 0.8 .. 1 over [C, E]; a rise leans 1 .. 0.8 in the seat over [S, C] and travels 0.8 .. 0 over [C, L]. A record
    // with no time in the seat (a sit cut before contact, gliding back) travels from where the clip had got to.
    // #7742: a rise's travel out of the seat (0.8 .. 0) takes at most the clip's own time for it: a longer step off (a
    // boat's, at walking pace, #6951) is drawn upright for the rest, never bent forward at seat height while the world
    // holds the body upright off its seat.
    const { start: s, contact: k } = c.timing, l = entering ? c.timing.land : Math.min(c.timing.land, k + RISE_LEAN);
    let q: number;
    if (entering) {
      const at = Math.max(start, TRAVEL);
      q = age < k && k > s ? start + (at - start) * clamp01((age - s) / (k - s)) : at + (1 - at) * (l > k ? clamp01((age - k) / (l - k)) : 1);
    } else {
      const at = k > s ? Math.min(start, TRAVEL) : start;
      q = age < k && k > s ? start + (at - start) * clamp01((age - s) / (k - s)) : at * (1 - (l > k ? clamp01((age - k) / (l - k)) : 1));
    }
    return { activity: entering ? 'sit-down' : 'stand-up', since: (entering ? q : 1 - q) * duration, end: Math.max(0, l), fraction: q };
  }
  const since = (entering ? start : 1 - start) * duration + age;
  return { activity: entering ? 'sit-down' : 'stand-up', since, end: (entering ? 1 - start : start) * duration,
    fraction: Math.max(0, Math.min(1, entering ? since / duration : 1 - since / duration)) };
}
