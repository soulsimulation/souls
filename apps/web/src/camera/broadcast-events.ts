// Live director 5 (#6510): eventful Souls. What the world says changed (world-facts.ts `changesSince`: a thing added,
// removed, or with a published state field changed) and who is near it, made into Broadcast's stories of tier 2 (a
// Soul and a thing) and tier 4 (a thing alone), beside broadcast-interest.ts's tier 1 (Souls together):
// - **change** (`change:<thing>`): a thing's state changed with a Soul within CHANGE_NEAR m, or holding its reservation;
// - **made or placed** (`made:<thing>`): a thing added or taken away with Souls within MADE_NEAR m;
// - **arrival** (`arrival:<body>`): a body new to the world (first drawn after the first look, or back after AWAY s);
// - **going somewhere** (`going:<body>`): a walker whose reserved thing is ahead of it, GOING_AHEAD m or more away;
// - **a thing alone** (`thing:<thing>`, tier 4): a thing added or changed with no Soul within MADE_NEAR m. Its camera is
//   the page's own for a named thing (v2-engine/capture.ts `aimOnThing`).
// From one part at most PER_PART stories are made, nearest to a Soul first (a creator's batch can carry hundreds of
// records). Which changes count: every published field of a thing's state; no kind or field is named here.
// Plain data in, plain data out (no page, no clock: time is passed in). It loads with the stage (`?broadcast=new`).
import type { Story } from './broadcast-interest.ts';
import type { Change } from './world-facts.ts';
import { aimOnThing } from '../v2-engine/capture.ts';

/** A drawn body: its entity id, where it is (metres), whether it walks, and the thing it has reserved (its node id and
 *  where it stands), if any. */
export type EventBody = { id: string; p: readonly number[]; walking: boolean; reserved: { id: string; p: readonly number[] | null } | null };
export type EventsIn = {
  /** What changed since the last call, oldest first. */
  changes: readonly Change[];
  bodies: readonly EventBody[];
  now: number;
};

export const CHANGE_NEAR = 3, MADE_NEAR = 10, AWAY = 20, GOING_AHEAD = 3, PER_PART = 3;
/** What each story is worth before freshness and air time, and how long it lives (seconds). */
export const EVENT = {
  change: { base: 7.5, life: 10 },
  made: { base: 8, life: 12 },
  arrival: { base: 8, life: 12 },
  going: { base: 3.5, life: 2 },
  thing: { base: 4, life: 10 },
} as const;
const flat = (a: readonly number[], x: number, z: number) => Math.hypot(a[0] - x, a[2] - z);

export class Events {
  /** The live stories of the last call, by key. */
  private told = new Map<string, Story>();
  /** Entity id → when it was last drawn; empty until the first look. */
  private seen = new Map<string, number>();
  private looked = false;

  /** This call's tier-2 and tier-4 stories. */
  update(input: EventsIn): Story[] {
    const { now } = input;
    for (const [k, s] of this.told) if (now >= (s.ends ?? -Infinity)) this.told.delete(k);
    // arrivals: a body drawn for the first time after the first look, or again after AWAY seconds
    for (const b of input.bodies) {
      const last = this.seen.get(b.id);
      if (this.looked && (last === undefined || now - last > AWAY)) this.tell(`arrival:${b.id}`, 'arrival', [b.id], [], [b.p[0], b.p[2]], now);
      this.seen.set(b.id, now);
    }
    this.looked = true;
    // changes, part by part (a part is one `at`): at most PER_PART stories each, nearest to a Soul first
    const parts = new Map<number, Change[]>();
    for (const c of input.changes) { let l = parts.get(c.at); if (!l) parts.set(c.at, l = []); l.push(c); }
    for (const list of parts.values()) {
      const made: { d: number; make: () => void }[] = [];
      for (const c of list) {
        if (!c.place) continue;
        const [x, , z] = c.place;
        const near = input.bodies.map((b) => ({ b, d: flat(b.p, x, z) })).filter((n) => n.d <= MADE_NEAR).sort((a, b) => a.d - b.d);
        const d = near[0]?.d ?? Infinity;
        if (c.what === 'state') {
          const holders = input.bodies.filter((b) => b.reserved?.id === c.id).map((b) => b.id);
          const members = [...new Set([...holders, ...near.filter((n) => n.d <= CHANGE_NEAR).map((n) => n.b.id)])];
          if (members.length) made.push({ d: holders.length ? 0 : d, make: () => this.tell(`change:${c.id}`, 'change', members, [c.id], [x, z], now) });
          else if (!near.length) made.push({ d, make: () => this.alone(c, now) });
        } else if (near.length) made.push({ d, make: () => this.tell(`made:${c.id}`, 'made', near.map((n) => n.b.id).slice(0, 6), [c.id], [x, z], now) });
        else if (c.what === 'added') made.push({ d, make: () => this.alone(c, now) });
      }
      made.sort((a, b) => a.d - b.d).slice(0, PER_PART).forEach((m) => m.make());
    }
    // going somewhere: a walker whose reserved thing stands ahead of it (lives while it walks there)
    for (const b of input.bodies) {
      const r = b.reserved, key = `going:${b.id}`;
      if (!b.walking || !r?.p || flat(b.p, r.p[0], r.p[2]) < GOING_AHEAD) { this.told.delete(key); continue; }
      const was = this.told.get(key);
      if (was?.things[0] === r.id) was.ends = now + EVENT.going.life;
      else this.tell(key, 'going', [b.id], [r.id], [r.p[0], r.p[2]], now);
    }
    return [...this.told.values()];
  }

  /** A story begins, or develops when it is still told (`developed` now, its life starts again). */
  private tell(key: string, kind: keyof typeof EVENT, members: string[], things: string[], place: [number, number], now: number, aim?: Story['aim']): void {
    const was = this.told.get(key), e = EVENT[kind];
    this.told.set(key, { key, tier: kind === 'thing' ? 4 : 2, kind, members, things, place, born: was?.born ?? now, developed: was ? now : -Infinity,
      base: e.base, spoke: -Infinity, rose: was?.rose ?? now, ends: now + e.life, ...(aim ? { aim } : {}) });
  }

  /** A thing alone: one shot of it from the page's camera for a named thing. */
  private alone(c: Change, now: number): void {
    const [x, y, z] = c.place!;
    this.tell(`thing:${c.id}`, 'thing', [], [c.id], [x, z], now, aimOnThing([x, y, z]));
  }
}
