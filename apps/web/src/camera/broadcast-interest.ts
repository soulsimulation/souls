// Live director 2 (#6506): what is worth Broadcast's camera, read from the world's public facts, not from the word a
// body is drawn with. A story is something several Souls are doing together:
// - a published activity that has started with two or more of its members drawn within ACT_REACH of their median
//   (`activity:<its id>`), as the group finder takes it (planner/subject-group.ts): a member who walked off is no
//   longer in the story, and is filmed on its own;
// - a crowd forming: three or more Souls within CROWD_REACH metres of one of them, in no published activity, whose
//   number rose in the last CROWD_RISE seconds (`crowd:<its members' ids when it formed>`).
// Each story keeps when it was born and when it last developed (a member joined or left; a member spoke after SILENCE
// seconds of quiet), so the director can make it fresh. Only tier 1 (Souls together) is made here; tiers 2 and 4 (a
// Soul and a thing, a thing alone) are broadcast-events.ts's (#6510).
// Plain data in, plain data out: no page, no three.js, no clock (time is passed in). Kind names never appear here:
// what a story is worth comes from its members and its freshness.

/** A published activity as `groupsIn` (follow-page.ts) gives it: members in the page's entity ids, drawn ones only. */
export type StoryActivity = { id: string; started?: boolean | null; members: readonly { body: string }[] };
export type StoryBody = { id: string; p: readonly number[] };
export type Story = {
  key: string;
  tier: 1 | 2 | 3 | 4;
  /** #6510: tier 2 (a Soul and a thing: `change`, `made`, `arrival`, `going`) and tier 4 (`thing`, a thing alone) are
   *  made in broadcast-events.ts, with the stage. */
  kind: 'activity' | 'crowd' | 'change' | 'made' | 'arrival' | 'going' | 'thing';
  /** Every member drawn (the director films at most six). */
  members: string[];
  /** The things the story is about (none yet for tier 1). */
  things: string[];
  /** The members' mean, on the ground. */
  place: [number, number];
  /** When it was first seen, and when it last developed (-Infinity: never). */
  born: number;
  developed: number;
  /** What it is worth before freshness and air time. */
  base: number;
  /** When a member last spoke (-Infinity: not since it was born). */
  spoke: number;
  /** When its number of members last rose (a crowd is a story only for CROWD_RISE seconds after; -Infinity: it was
   *  already there when the page first looked). */
  rose: number;
  /** #6510: a tier-2 or tier-4 story is told until then (seconds). */
  ends?: number;
  /** #6510: a thing alone is filmed from here (the page's camera for a named thing; metres). */
  aim?: { eye: readonly [number, number, number]; target: readonly [number, number, number] };
};
export type StoriesIn = {
  activities: readonly StoryActivity[];
  bodies: readonly StoryBody[];
  /** Entity id → when it last spoke (seconds, the clock of `now`). */
  speaking: ReadonlyMap<string, { at: number }>;
  now: number;
  /** The last call's stories; null on the first look. */
  before: readonly Story[] | null;
};

/** The group finder's ACT_REACH (planner/subject-group.ts; not imported: the director, which loads with the page,
 *  imports this file, and the planner stays in its lazy chunk). */
export const ACT_REACH = 10;
export const CROWD_REACH = 6, CROWD_LEAST = 3, CROWD_RISE = 20, CROWD_BASE = 8, SILENCE = 20;
/** Freshness: +FRESH_GAIN at birth, falling in a line to 0 over FRESH_BIRTH seconds; a development, the same over
 *  FRESH_DEVELOP seconds. */
export const FRESH_GAIN = 4, FRESH_BIRTH = 10, FRESH_DEVELOP = 6;
const activityBase = (n: number) => Math.min(11, 9 + .3 * n);

/** Whether a story is on now: an activity while it lasts, a crowd while it is still forming, an event (#6510) until it ends. */
export const live = (s: Story, now: number) => s.ends !== undefined ? now < s.ends : s.kind !== 'crowd' || now - s.rose < CROWD_RISE;
/** Its freshness now (0 to FRESH_GAIN). */
export function freshness(s: Story, now: number): number {
  const line = (since: number, over: number) => since >= 0 && since < over ? FRESH_GAIN * (1 - since / over) : 0;
  return Math.max(line(now - s.born, FRESH_BIRTH), line(now - s.developed, FRESH_DEVELOP));
}

export function stories(input: StoriesIn): Story[] {
  const { now, before } = input, byId = new Map(input.bodies.map((b) => [b.id, b]));
  const prior = new Map((before ?? []).map((s) => [s.key, s]));
  const out: Story[] = [], busy = new Set<string>();
  for (const a of input.activities) for (const m of a.members) busy.add(m.body);
  for (const a of input.activities) {
    if (a.started !== true) continue;
    const here = [...new Set(a.members.map((m) => m.body))].filter((id) => byId.has(id));
    const mid = (k: 0 | 2) => { const v = here.map((id) => byId.get(id)!.p[k]).sort((x, y) => x - y), h = v.length >> 1; return v.length % 2 ? v[h] : (v[h - 1] + v[h]) / 2; };
    const mx = here.length ? mid(0) : 0, mz = here.length ? mid(2) : 0;
    const members = here.filter((id) => Math.hypot(byId.get(id)!.p[0] - mx, byId.get(id)!.p[2] - mz) <= ACT_REACH);
    if (members.length < 2) continue;
    out.push(follow(prior.get('activity:' + a.id) ?? null, { key: 'activity:' + a.id, kind: 'activity', members, base: activityBase(members.length) }, input, byId));
  }
  // crowds: the free Soul with the most free Souls within reach, with them, until none has CROWD_LEAST - 1 near
  const free = input.bodies.filter((b) => !busy.has(b.id)).sort((x, y) => x.id < y.id ? -1 : x.id > y.id ? 1 : 0);
  const taken = new Set<string>(), clusters: string[][] = [];
  for (;;) {
    let best: string[] | null = null;
    for (const b of free) {
      if (taken.has(b.id)) continue;
      const near = free.filter((o) => !taken.has(o.id) && Math.hypot(o.p[0] - b.p[0], o.p[2] - b.p[2]) <= CROWD_REACH).map((o) => o.id);
      if (!best || near.length > best.length) best = near;
    }
    if (!best || best.length < CROWD_LEAST) break;
    best.forEach((id) => taken.add(id)); clusters.push(best.sort());
  }
  const crowds = (before ?? []).filter((s) => s.kind === 'crowd'), used = new Set<string>();
  for (const members of clusters.sort((a, b) => b.length - a.length)) {
    let was: Story | null = null, most = 1;
    for (const s of crowds) {
      if (used.has(s.key)) continue;
      const shared = s.members.filter((id) => members.includes(id)).length;
      if (shared > most) { most = shared; was = s; }
    }
    if (was) used.add(was.key);
    const s = follow(was, { key: was?.key ?? 'crowd:' + members.join(','), kind: 'crowd', members, base: CROWD_BASE }, input, byId);
    // (Souls who were all in one story a moment ago, an activity that has just ended, are no crowd forming)
    const ended = !was && (before ?? []).some((b) => b.kind === 'activity' && members.every((id) => b.members.includes(id)));
    s.rose = !was ? (before === null || ended ? -Infinity : now) : members.length > was.members.length ? now : was.rose;
    out.push(s);
  }
  return out;
}

/** A story this call, carried on from the same story last call (`was`). */
function follow(was: Story | null, s: { key: string; kind: Story['kind']; members: string[]; base: number }, input: StoriesIn, byId: Map<string, StoryBody>): Story {
  const { now } = input, at = s.members.map((id) => byId.get(id)!.p);
  const place: [number, number] = [at.reduce((a, p) => a + p[0], 0) / at.length, at.reduce((a, p) => a + p[2], 0) / at.length];
  const born = was?.born ?? now;
  const said = Math.max(-Infinity, ...s.members.map((id) => input.speaking.get(id)?.at ?? -Infinity));
  const spoke = Math.max(was?.spoke ?? -Infinity, said >= born ? said : -Infinity);
  let developed = was?.developed ?? -Infinity;
  if (was && (was.members.length !== s.members.length || s.members.some((id) => !was.members.includes(id)))) developed = now;
  if (was && said > was.spoke && said >= born && said - Math.max(was.spoke, born) >= SILENCE) developed = now;
  return { key: s.key, tier: 1, kind: s.kind, members: s.members, things: [], place, born, developed, base: s.base, spoke, rose: was?.rose ?? born };
}
