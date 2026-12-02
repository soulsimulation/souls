// Camera C18 (#5358, tracking #5340 §4.2, §4.11): several Souls doing one thing are one subject. This file finds those
// groups each update, gives each a name that survives a member leaving or joining, and turns each into a `Subject`
// (kind 'group') the planner can film like any other. It only observes: it feeds C19 and changes no camera behaviour.
// Plain data in, plain data out: no page, no three.js, no clock (time is passed in).
//
// Where a group comes from:
// - **A published joint activity** (C05, `world-facts.ts`): a carry, a game, a talk. Its present members within
//   ACT_REACH of their median are the group, whatever the distance between them; roles come with it. Activities that
//   share a body are one group. A Soul in an activity is never grouped by nearness besides.
// - **Nearness, where no activity is published**: two Souls are bound when they stay within NEAR_ON of each other and
//   move alike (both standing, or velocities within ALIKE_ON) for FORM seconds; the bond holds out to NEAR_OFF and
//   ALIKE_OFF and breaks after BREAK seconds beyond. A group is the Souls bonds connect, so a line walking in single
//   file is one group. Velocity is read from the buffered future where the page has it.
//
// Identity, from the talk circles of C07 (`WorldDirector.normalizeTalk`): a group this update takes the name of a
// group last update when they share at least two members. C07 gives a split or a merge new names; here the side with
// the most of the old members keeps the name (ties: the older name), so a pair stepping away together does not rename
// the four who stay. A group of two that loses one is gone; its name is not reused.
//
// Geometry: each group's centre is the plain mean of its members, smoothed without lag over their buffered futures by
// the same `SubjectModel` as a single Soul (the group's own point is passed as its first member, so the model's
// double weight on that member leaves the mean as it is). Its front is the direction of travel when moving; when
// still, the way its members face when they mostly face one way, else the open side: the widest gap between members
// seen from the centre (for two people, square to the line between them). Both keep the side they had until another
// is clearly better, so a circle with no gap does not spin.
//
// C19 (#5359): each group is also a scene the planner can film (`input`): the group as a subject, with a ring round its
// centre that is no wall (a fire, a table or a load in the middle is never between the camera and the group), its line
// of action (the long axis of where its members are: a court, two at a table; none for a circle) and its cast, the
// most active first. Souls who have all stood a while bond at a wider reach (STILL_ON): the benches round a fire seat
// people farther apart than a pair standing to talk.
import { HORIZON, SubjectModel, memberAt, type MemberIn, type SceneIn, type Subject, type SubjectIn, type Vec3 } from './subject.ts';

/** A joint activity as `world-facts.ts` gives it (an `Activity` fits): its node id, plain name, state and members. */
export type GroupActivity = {
  id: string;
  name?: string | null;
  /** False while only proposed: not a group yet. */
  started?: boolean | null;
  members: readonly { body: string; role?: string | null }[];
};
/** Every Soul the page has this update (ids as the activities name them), and the published activities. */
export type GroupIn = { bodies: readonly MemberIn[]; activities?: readonly GroupActivity[] };
export type GroupMember = { id: string; role: string | null };
export type Group = {
  /** `group:<n>`: the same for as long as the group lasts. */
  id: string;
  /** Behind it: a published activity, or Souls near each other and moving alike. */
  source: 'activity' | 'near';
  /** The activities' node ids (none for 'near'), and the first one's plain name (`carry`, `chess` …). */
  activities: string[];
  name: string | null;
  /** By id. */
  members: GroupMember[];
  /** When this name was first given (the caller's clock). */
  since: number;
  /** Centre, size, front, forecast: `subject.id` is the group's id, `kind` is 'group'. */
  subject: Subject;
  /** C19. The group as a scene for the planner: what `subject` was made from, with a ring round the centre that is
   *  no wall, and `scene` (its `wide` unset: the caller says whether to open wide). */
  input: SubjectIn;
  /** The long axis of the members' places (radians, undirected), or null for a circle. */
  line: number | null;
  scene: SceneIn;
  /** Member ids, the most active first, then by id. */
  cast: string[];
};

/** Nearness bond (metres, m/s, seconds): forms inside NEAR_ON and ALIKE_ON after FORM, holds to NEAR_OFF and ALIKE_OFF,
 *  breaks after BREAK beyond. Below STILL a Soul is standing, and two standing Souls move alike. */
export const NEAR_ON = 2.5, NEAR_OFF = 4, ALIKE_ON = 0.5, ALIKE_OFF = 0.9, FORM = 1.5, BREAK = 1, STILL = 0.3;
/** An activity's members farther than this from their median are elsewhere, not in the shot. */
export const ACT_REACH = 10;
/** Still front: members' facings agree when their mean unit vector is longer than SHARED_ON (kept above SHARED_OFF);
 *  the side in hand is kept while its gap is at least KEEP_GAP of the widest. */
const SHARED_ON = 0.55, SHARED_OFF = 0.45, KEEP_GAP = 0.75;
/** C19, gathered and still: two Souls that have both stood STILL_FORM seconds bond within STILL_ON, held to STILL_OFF
 *  (the four benches round a campfire seat Souls 4.6 m apart). */
export const STILL_FORM = 4, STILL_ON = 5, STILL_OFF = 6.5;
/** C19, the line of action: the ratio of the long spread to the short one is over LINE_ON, kept down to LINE_OFF. */
export const LINE_ON = 1.6, LINE_OFF = 1.3;
const TAU = Math.PI * 2;

type Bond = { age: number; bad: number; seen: boolean };
type Track = { x: number; z: number; t: number; vx: number; vz: number };
type Held = { id: string; seq: number; since: number; members: Set<string>; model: SubjectModel; front: number | null; shared: boolean; lined: boolean };

const wrap = (a: number) => ((a % TAU) + TAU) % TAU;

/** Union-find over indices. */
function finder(n: number): { find(i: number): number; join(a: number, b: number): void } {
  const up = Array.from({ length: n }, (_, i) => i);
  const find = (i: number): number => { while (up[i] !== i) { up[i] = up[up[i]]; i = up[i]; } return i; };
  return { find, join: (a, b) => { const ra = find(a), rb = find(b); if (ra !== rb) up[Math.max(ra, rb)] = Math.min(ra, rb); } };
}

export class GroupFinder {
  private bonds = new Map<string, Bond>();
  private tracks = new Map<string, Track>();
  /** When each Soul last began to stand (C19). */
  private stood = new Map<string, number>();
  private held: Held[] = [];
  private seq = 0;
  private byBody = new Map<string, Group>();
  private readonly tmp: Vec3 = [0, 0, 0];

  reset(): void { this.bonds.clear(); this.tracks.clear(); this.stood.clear(); this.held = []; this.byBody.clear(); }

  /** The group `body` is in after the last update, or null. */
  of(body: string): Group | null { return this.byBody.get(body) ?? null; }

  /** Ground velocity: from the buffered future (up to 0.6 s ahead) where there is one, else from the last updates. */
  private velocity(m: MemberIn, t: number): [number, number] {
    const f = m.future, tr = this.tracks.get(m.id);
    let vx = 0, vz = 0;
    if (f && f.length >= 4 && f[f.length - 4] >= 0.2) {
      const s = Math.min(0.6, f[f.length - 4]), q = memberAt(m, s, this.tmp);
      vx = (q[0] - m.p[0]) / s; vz = (q[2] - m.p[2]) / s;
    } else if (tr && t > tr.t) {
      const k = 1 - Math.exp(-(t - tr.t) / 0.5);
      vx = tr.vx + ((m.p[0] - tr.x) / (t - tr.t) - tr.vx) * k; vz = tr.vz + ((m.p[2] - tr.z) / (t - tr.t) - tr.vz) * k;
    }
    this.tracks.set(m.id, { x: m.p[0], z: m.p[2], t, vx, vz });
    return [vx, vz];
  }

  /** `t`: seconds on the caller's steady clock; `dt`: seconds since the last update. */
  update(t: number, dt: number, input: GroupIn): Group[] {
    const bodies = input.bodies, n = bodies.length, index = new Map<string, number>();
    bodies.forEach((b, i) => index.set(b.id, i));
    for (const id of this.tracks.keys()) if (!index.has(id)) this.tracks.delete(id);
    for (const id of this.stood.keys()) if (!index.has(id)) this.stood.delete(id);
    const vel = bodies.map((b) => this.velocity(b, t));
    // (C19: seconds each has stood, for the wider bond of the gathered and still)
    const stood = bodies.map((b, i) => {
      if (Math.hypot(vel[i][0], vel[i][1]) >= STILL) { this.stood.delete(b.id); return 0; }
      let since = this.stood.get(b.id);
      if (since === undefined) this.stood.set(b.id, since = t);
      return t - since;
    });
    const uf = finder(n), inActivity = new Uint8Array(n);
    const acts = new Map<number, GroupActivity[]>(), roles = new Map<string, string | null>();

    // From activities: the present members near their median.
    const actOf: [GroupActivity, number][] = [];
    for (const a of input.activities ?? []) {
      if (a.started === false) continue;
      const here = a.members.map((m) => index.get(m.body)).filter((i): i is number => i !== undefined);
      if (here.length < 2) continue;
      const mid = (k: 0 | 2) => { const v = here.map((i) => bodies[i].p[k]).sort((x, y) => x - y), h = v.length >> 1; return v.length % 2 ? v[h] : (v[h - 1] + v[h]) / 2; };
      const mx = mid(0), mz = mid(2), near = here.filter((i) => Math.hypot(bodies[i].p[0] - mx, bodies[i].p[2] - mz) <= ACT_REACH);
      if (near.length < 2) continue;
      for (const i of near) { uf.join(near[0], i); inActivity[i] = 1; }
      for (const m of a.members) if (index.has(m.body) && !roles.has(m.body)) roles.set(m.body, m.role ?? null);
      actOf.push([a, near[0]]);
    }

    // From nearness: bonds between Souls in no activity, found through a grid of STILL_OFF cells (the wider reach).
    const cell = new Map<string, number[]>(), key = (x: number, z: number) => Math.floor(x / STILL_OFF) + ',' + Math.floor(z / STILL_OFF);
    for (let i = 0; i < n; i++) if (!inActivity[i]) { const k = key(bodies[i].p[0], bodies[i].p[2]); let c = cell.get(k); if (!c) cell.set(k, c = []); c.push(i); }
    for (const b of this.bonds.values()) b.seen = false;
    for (let i = 0; i < n; i++) {
      if (inActivity[i]) continue;
      const p = bodies[i].p, gx = Math.floor(p[0] / STILL_OFF), gz = Math.floor(p[2] / STILL_OFF);
      for (let dx = -1; dx <= 1; dx++) for (let dz = -1; dz <= 1; dz++) for (const j of cell.get(gx + dx + ',' + (gz + dz)) ?? []) {
        if (j <= i) continue;
        const q = bodies[j].p, d = Math.hypot(p[0] - q[0], p[2] - q[2]);
        if (d >= STILL_OFF) continue;
        const [ax, az] = vel[i], [bx, bz] = vel[j];
        const still = Math.hypot(ax, az) < STILL && Math.hypot(bx, bz) < STILL, dv = still ? 0 : Math.hypot(ax - bx, az - bz);
        // (C19: two standing hold to STILL_OFF, and two that have both stood STILL_FORM seconds bond within STILL_ON:
        // the bond's age runs from STILL_FORM - FORM, so it is formed at STILL_FORM)
        if (d >= (still ? STILL_OFF : NEAR_OFF)) continue;
        const gathered = still && d < STILL_ON && Math.min(stood[i], stood[j]) >= STILL_FORM - FORM;
        const id = bodies[i].id < bodies[j].id ? bodies[i].id + '\n' + bodies[j].id : bodies[j].id + '\n' + bodies[i].id;
        let b = this.bonds.get(id);
        if ((d < NEAR_ON && dv < ALIKE_ON) || gathered) { if (!b) this.bonds.set(id, b = { age: 0, bad: 0, seen: true }); b.age += dt; b.bad = 0; }
        else if (b && dv < ALIKE_OFF) { b.bad = 0; if (b.age < FORM) b.age = Math.max(0, b.age - dt); }
        else if (b) b.bad += dt;
        if (b) b.seen = true;
      }
    }
    for (const [id, b] of this.bonds) {
      const [a, c] = id.split('\n'), i = index.get(a), j = index.get(c);
      if (i === undefined || j === undefined || inActivity[i] || inActivity[j]) { this.bonds.delete(id); continue; }
      if (!b.seen) b.bad += dt;
      if (b.bad > (b.age >= FORM ? BREAK : 0)) { this.bonds.delete(id); continue; }
      if (b.age >= FORM) uf.join(i, j);
    }

    // The groups: everything joined, two or more.
    for (const [a, i] of actOf) { const r = uf.find(i); let l = acts.get(r); if (!l) acts.set(r, l = []); l.push(a); }
    const parts = new Map<number, number[]>();
    for (let i = 0; i < n; i++) { const r = uf.find(i); let l = parts.get(r); if (!l) parts.set(r, l = []); l.push(i); }
    const found = [...parts].filter(([, l]) => l.length >= 2).map(([r, l]) => ({ r, ids: l.map((i) => bodies[i].id).sort(), list: l }));
    found.sort((a, b) => (a.ids[0] < b.ids[0] ? -1 : 1));

    // Names: the biggest shares first, older names first among equals; at least two members in common.
    const pairs: [number, number, number][] = [];
    found.forEach((g, gi) => this.held.forEach((h, hi) => { let k = 0; for (const id of g.ids) if (h.members.has(id)) k++; if (k >= 2) pairs.push([k, hi, gi]); }));
    pairs.sort((a, b) => b[0] - a[0] || this.held[a[1]].seq - this.held[b[1]].seq || a[2] - b[2]);
    const heir = new Map<number, Held>(), taken = new Set<number>();
    for (const [, hi, gi] of pairs) if (!taken.has(hi) && !heir.has(gi)) { taken.add(hi); heir.set(gi, this.held[hi]); }

    const out: Group[] = [], next: Held[] = [];
    this.byBody.clear();
    found.forEach((g, gi) => {
      let h = heir.get(gi);
      if (!h) { const seq = ++this.seq; h = { id: 'group:' + seq, seq, since: t, members: new Set(), model: new SubjectModel(), front: null, shared: false, lined: false }; }
      h.members = new Set(g.ids);
      next.push(h);
      const members = g.list.map((i) => bodies[i]);
      const activities = acts.get(g.r) ?? [];
      const { subject, input: scene } = this.shape(h, t, dt, members);
      const cast = [...members].sort((a, b) => (b.active ?? 0) - (a.active ?? 0) || (a.id < b.id ? -1 : 1)).map((m) => m.id);
      const group: Group = {
        id: h.id, source: activities.length ? 'activity' : 'near', activities: activities.map((a) => a.id), name: activities[0]?.name ?? null,
        members: g.ids.map((id) => ({ id, role: roles.get(id) ?? null })), since: h.since, subject, input: scene, line: scene.scene!.line, scene: scene.scene!, cast,
      };
      out.push(group);
      for (const id of g.ids) this.byBody.set(id, group);
    });
    this.held = next;
    return out;
  }

  /** The group as one subject: its own point (the members' mean, now and over their futures) leads. */
  private shape(h: Held, t: number, dt: number, members: readonly MemberIn[]): { subject: Subject; input: SubjectIn } {
    let known = 0;
    for (const m of members) { const f = m.future; if (f && f.length >= 4) known = Math.max(known, f[f.length - 4]); }
    known = Math.min(known, HORIZON);
    const mean = (s: number): Vec3 => {
      let x = 0, y = 0, z = 0;
      for (const m of members) { const q = memberAt(m, s, this.tmp); x += q[0]; y += q[1]; z += q[2]; }
      return [x / members.length, y / members.length, z / members.length];
    };
    const p = mean(0), future: number[] = [];
    for (let i = 1; i * 0.1 <= known + 1e-9; i++) future.push(i * 0.1, ...mean(i * 0.1));
    const lead: MemberIn = { id: h.id, p, future, facing: this.stillFront(h, members, p), height: Math.max(...members.map((m) => m.height ?? 1.75)) };
    // C19: a ring round the centre out to the members' mean distance, which the subject's shell reaches (so what stands
    // in the middle is no wall), and the scene: its line of action and centre
    const ring = members.reduce((a, m) => a + Math.hypot(m.p[0] - p[0], m.p[2] - p[2]), 0) / members.length;
    const line = this.lineOf(h, members);
    const input: SubjectIn = { kind: 'group', members: [lead, ...members], things: [{ id: h.id + ':ring', p, radius: ring, height: 0 }], scene: { id: h.id, line, at: [p[0], p[2]] } };
    return { subject: h.model.update(t, dt, input), input };
  }

  /** C19. The long axis of the members' places (from their spread: the angle of its 2×2 covariance), while the long
   *  spread is LINE_ON times the short one, kept down to LINE_OFF; null for a circle. Two people always have one. */
  private lineOf(h: Held, members: readonly MemberIn[]): number | null {
    const n = members.length;
    let mx = 0, mz = 0;
    for (const m of members) { mx += m.p[0] / n; mz += m.p[2] / n; }
    let sxx = 0, szz = 0, sxz = 0;
    for (const m of members) { const dx = m.p[0] - mx, dz = m.p[2] - mz; sxx += dx * dx; szz += dz * dz; sxz += dx * dz; }
    const mid = (sxx + szz) / 2, half = Math.hypot((sxx - szz) / 2, sxz), long = mid + half, short = Math.max(0, mid - half);
    const ratio = short > 1e-9 ? Math.sqrt(long / short) : long > 1e-9 ? Infinity : 0;
    h.lined = ratio > (h.lined ? LINE_OFF : LINE_ON);
    return h.lined ? 0.5 * Math.atan2(2 * sxz, sxx - szz) : null;
  }

  /** The front while still: the shared facing, else the open side; null when neither is known yet. */
  private stillFront(h: Held, members: readonly MemberIn[], c: Vec3): number | null {
    let fx = 0, fz = 0, nf = 0;
    for (const m of members) if (typeof m.facing === 'number' && Number.isFinite(m.facing)) { fx += Math.cos(m.facing); fz += Math.sin(m.facing); nf++; }
    const r = nf >= 2 ? Math.hypot(fx, fz) / nf : 0;
    h.shared = r > (h.shared ? SHARED_OFF : SHARED_ON);
    if (h.shared) return (h.front = Math.atan2(fz, fx));
    const bearings = members.filter((m) => Math.hypot(m.p[0] - c[0], m.p[2] - c[2]) > 0.25).map((m) => wrap(Math.atan2(m.p[2] - c[2], m.p[0] - c[0]))).sort((a, b) => a - b);
    if (bearings.length < 2) return h.front;
    let wide = 0, best = 0, keep = -1, keepAt = 0;
    const prev = h.front === null ? null : wrap(h.front);
    for (let i = 0; i < bearings.length; i++) {
      const a = bearings[i], gap = i + 1 < bearings.length ? bearings[i + 1] - a : bearings[0] + TAU - a, mid = wrap(a + gap / 2);
      if (gap > wide + 1e-9) { wide = gap; best = mid; }
      if (prev !== null && wrap(prev - a) < gap && gap > keep) { keep = gap; keepAt = mid; }
    }
    return (h.front = keep >= KEEP_GAP * wide ? keepAt : best);
  }
}
