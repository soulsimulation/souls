// Camera C08 (#5348, tracking #5340 §4.2): the subject the camera films. A subject is a set of Souls plus the things
// they use: one walker, a pair talking, a rider with its ride. This file turns what the page knows each frame (where
// each member is, the roughly one second of its future the page already holds, the things in use) into one centre, a
// size, a front and a short forecast. Plain data in, plain data out: no page, no three.js, no clock (time is passed in).
//
// Frame: metres, x east, z south, y up. Angles are radians in the ground plane, measured as atan2(z, x).
//
// The centre is smoothed without lag: it is the mean of the raw centre from WINDOW seconds ago to WINDOW seconds
// ahead, which the future positions make possible. So a turn is seen before it shows, and the camera that rides on
// this centre never steps with a gait or a sample seam. Past the known future the forecast goes straight on at the
// speed in hand.

import type { ShotKind } from './shots.ts';

export type Vec3 = [number, number, number];

export type MemberIn = {
  id: string;
  /** Feet, now. */
  p: Vec3;
  /** The way the body faces (radians, atan2(z, x)), when the page knows it; used while it stands still. */
  facing?: number | null;
  /** Its future, flat `[s, x, y, z, …]`: seconds from now (ascending, greater than 0) and where it will be. */
  future?: ArrayLike<number>;
  /** Standing height, metres (1.75 without). */
  height?: number;
  /** How much a partner counts in the centre and the size, 0 to 1 (1 without): the page fades a far partner out. */
  weight?: number;
  /** C19: how much it is doing (0 to 1; the page: 1 while its drawn activity is not plain standing or walking). Its
   *  face counts `1 + active` times. Unset: 0. */
  active?: number;
};
/** A thing in use (a bench, a load, a ride): framed with the subject, never a wall. */
export type ThingIn = { id: string; p: Vec3; radius: number; height: number };
export type SubjectKind = 'soul' | 'group' | 'ride';
/** The first member is the one followed; the rest are its partners. */
export type SubjectIn = {
  kind: SubjectKind; members: readonly MemberIn[]; things?: readonly ThingIn[];
  /** A ride that carries the members (C10): the subject's centre is the ride's own (its base, with its future from its
   *  course), so the camera frames the ride and travels as it does, whatever its riders do aboard. */
  carrier?: { p: Vec3; future?: ArrayLike<number> };
  /** A Soul aboard a ride that is framed for the rider (rides.ts: a ride at rest, or a cabin): the widest framing is
   *  left out. `down`: the look down from which it shows (radians): a rider sat in an open car is seen over the car's
   *  side, from above; 0 where it shows from eye level. */
  rider?: { down: number };
  /** Where the followed member is walking to, when the world says (C15: the thing it has reserved and not yet
   *  reached, a ride it is about to board): a destination worth showing from behind as it arrives. */
  goal?: Vec3 | null;
  /** What the followed member is doing, as any key that changes when an activity or a conversation begins or ends
   *  (C15). The members, the company and the things in use are part of the key already: a change of any is a beat. */
  doing?: string;
  /** Others it is with (C15; the owner, 29 Nov: Follow stays on one Soul): its partners in a conversation or an
   *  activity. They are never the subject: not in its centre, its size or its forecast. A shot that keeps them in
   *  frame is preferred where it costs the followed Soul nothing. `weight` fades a far one out. */
  company?: readonly MemberIn[];
  /** #7906: the other bodies standing near, by where each stands (its ground point): anyone who is not the subject,
   *  company included. The camera frames the subject from where none of them stands between (shots.ts `inFront`). */
  others?: readonly Vec3[];
  /** C19: the scene this subject belongs to (planner/subject-group.ts `Group.scene`): its id (the group's), its line
   *  of action (radians, undirected; null for a circle) and centre (x, z), and whether to open on a high wide. A group,
   *  or one of its members filmed closer, carries it; the planner keeps to one side of the line across the scene's
   *  shots. Unset everywhere but there: Follow of one Soul never has it. */
  scene?: SceneIn;
  /** C21: set down by Broadcast, which cuts from one subject to the next: no opening high wide (it would be most of
   *  every shot), unless the scene asks for one (`scene.wide`). Unset in Follow. */
  direct?: true;
  /** C21 fix round: with `direct`, every Soul of this subject is in the picture already (Broadcast's stage looks): it
   *  is what is on screen, so a new lead is never cut to (#5771: a cut is for a new subject or scene); the camera moves
   *  to its shot from the view in hand. */
  same?: true;
  /** #5708: with `direct`, on one frame: the framing on screen has been held long enough (Broadcast's 30 s limit). The
   *  shot is chosen afresh among those that frame the subject clearly differently from the view in hand, and moved to
   *  (#5771: a new angle on the same subject is a move, not a cut). */
  fresh?: true;
  /** #6939: with `direct`: the close shot is asked (Broadcast's close, head and shoulders): the planner frames the subject
   *  from near (shots.ts `CLOSE`), not from where it stands with a narrower lens. Unset in Follow. */
  close?: true;
  /** #6512: with `direct` only (Broadcast sets it; Follow never does): the shot the stage would like. `kind`: a
   *  travelling shot of that kind for a walker, `side` the side of its line of travel to stand on (where the view rose
   *  shows room); `move`: the planner's own slow move round a still subject, an arc of 20 to 40 degrees or a push. A
   *  preference that fails the planner's own checks is ignored, and the planner says why (`FollowPlanner.preferred`). */
  prefer?: Prefer;
};
export type Prefer = { kind?: ShotKind; side?: 'left' | 'right'; move?: 'arc' | 'push' };
export type SceneIn = { id: string; line: number | null; at: [number, number]; wide?: boolean };

/** Forecast samples: every STEP seconds from now to HORIZON. */
export const STEP = 0.25, HORIZON = 4, SAMPLES = HORIZON / STEP + 1;
const WINDOW = 0.4, KEEP = 1.2;
/** Walking starts above and stops below these speeds (m/s): a shuffle on the spot is standing. */
const MOVING_ON = 0.45, MOVING_OFF = 0.25;
/** A raw centre that moves this far in one update was moved, not walked (a seek, a new Soul): a discontinuity. */
const JUMP = 6;
/** A ride is framed whole up to this height and half this across (metres); a larger one is framed as if it were this. */
export const RIDE_MOST = 14;
const AIM_RATE = 0.6;
/** A ride's look point, as a share of its height over its base (C12: at its middle, 0.5, a sailor sat at the bottom
 *  edge of the frame under the mast). */
const RIDE_AIM = 0.42;

export type Subject = {
  kind: SubjectKind;
  /** The followed member's id. */
  id: string;
  /** Smoothed centre at ground level, and the height of that ground. */
  centre: Vec3;
  /** Radius round the centre that holds every member and thing, and the tallest of them (metres). */
  radius: number;
  height: number;
  /** A ride's look point over its centre's base, metres (its middle; rising to it at AIM_RATE after boarding, as the
   *  camera draws back, so the rider is never pushed to the frame's edge). Unset for other subjects. */
  aim?: number;
  /** Things in use reach this far from the centre: sight tests stop that short of it, so a thing in use is no wall. */
  shell: number;
  /** The way it travels when moving, the way it faces when still. */
  front: number;
  /** Ground speed (m/s) and velocity. */
  speed: number;
  vel: [number, number];
  moving: boolean;
  /** Seconds of the forecast that are real future positions; beyond, it is a straight line. */
  known: number;
  /** The forecast: SAMPLES rows of x, y, z, at STEP seconds each from now. */
  path: Float64Array;
  /** True on the update that found the subject somewhere else entirely. */
  jumped: boolean;
  /** A Soul aboard a ride, framed for the rider (`SubjectIn.rider`). */
  rider?: { down: number };
  /** C15. The members whose front is known, flat `x, z, front, weight` each (the followed one first, counting double):
   *  what the face term counts. */
  faces: number[];
  /** The things in use that stand apart from the centre, flat `x, z, radius` each. */
  props: number[];
  /** Its company (`SubjectIn.company`), flat `x, z, front, weight` each (front NaN when not known). */
  company: number[];
  /** The other bodies standing near (`SubjectIn.others`), flat `x, y, z` each. */
  others: number[];
  /** The line of action (§3, the 180° rule), radians: the line of travel when moving, the line to its partners or
   *  its company when still with any; null when there is none. A cut keeps to its side of it. */
  line: number | null;
  /** Where it is walking to, when known (`SubjectIn.goal`), and how far that is (metres; Infinity without). */
  goal: Vec3 | null;
  goalDist: number;
  /** The time of the latest beat: an activity or a conversation began (`beatKind` 'begin': a partner joined, a thing
   *  came into use, `doing` gained) or ended ('end'). -Infinity before the first. */
  beat: number;
  beatKind: 'begin' | 'end';
  /** The time of the latest natural moment for a change of shot: a turn, a start or a stop. */
  moment: number;
  /** Seconds it has been walking (0 while it stands), and seconds it has stood (0 while it walks). */
  walked: number;
  stood: number;
  /** Set while it moves without going anywhere (a tennis player, a dancer: it turned back twice or more in the last
   *  ROAM seconds and stayed within reach of one spot): the middle of where it has been, `x, y, z`, and how far from
   *  it it went. A standing camera fits it better than one that copies every turn (C12's note). */
  roam: [number, number, number, number] | null;
};
const ROAM = 8, ROAM_STEP = 0.5, ROAM_REACH = 7;

/** A turn of the line of travel by this much is a natural moment (C15). */
const TURN = 30 * Math.PI / 180;

/** Where a member is `s` seconds from now (its future, held at the last sample; before now, where it is). */
export function memberAt(m: Pick<MemberIn, 'p' | 'future'>, s: number, out: Vec3): Vec3 {
  const f = m.future;
  let ps = 0, px = m.p[0], py = m.p[1], pz = m.p[2];
  if (f && s > 0) {
    for (let i = 0; i + 3 < f.length; i += 4) {
      const fs = f[i];
      if (fs >= s) {
        const u = fs > ps ? (s - ps) / (fs - ps) : 1;
        out[0] = px + (f[i + 1] - px) * u; out[1] = py + (f[i + 2] - py) * u; out[2] = pz + (f[i + 3] - pz) * u;
        return out;
      }
      ps = fs; px = f[i + 1]; py = f[i + 2]; pz = f[i + 3];
    }
  }
  out[0] = px; out[1] = py; out[2] = pz;
  return out;
}

export class SubjectModel {
  /** The raw centre's recent past: flat t, x, y, z. */
  private past: number[] = [];
  private front = 0;
  private hasFront = false;
  private moving = false;
  private ground: number | null = null;
  private id = '';
  /** Who the members were, and what is left of the step in the centre when they last changed (it eases away). */
  private who = '';
  private aim: number | null = null; private wasRide = false; private seen = false;
  private key: string | null = null; private keyN = 0; private beat = -Infinity; private beatKind: 'begin' | 'end' = 'begin';
  private moment = -Infinity; private ref: number | null = null; private since: number | null = null; private was = false;
  /** The raw centre every ROAM_STEP seconds for the last ROAM: flat t, x, z. */
  private trail: number[] = []; private roams = false;
  private readonly shift: Vec3 = [0, 0, 0];
  private readonly tmp: Vec3 = [0, 0, 0];
  private readonly raw = new Float64Array(3);

  reset(): void { this.past.length = 0; this.hasFront = false; this.moving = false; this.ground = null; this.id = ''; this.who = ''; this.shift.fill(0); this.aim = null; this.wasRide = false; this.seen = false; this.key = null; this.beat = this.moment = -Infinity; this.ref = null; this.since = null; this.was = false; this.trail.length = 0; this.roams = false; }

  /** The raw centre `s` seconds from now (s may be negative, into the kept past): the followed member counts double. */
  private rawAt(input: SubjectIn, t: number, s: number): Float64Array {
    const out = this.raw;
    if (s < 0) {
      const p = this.past, at = t + s;
      let i = p.length - 4;
      while (i > 0 && p[i] > at) i -= 4;
      if (i < 0) { out[0] = out[1] = out[2] = NaN; return out; }
      const j = Math.min(p.length - 4, i + 4), u = p[j] > p[i] ? Math.min(1, Math.max(0, (at - p[i]) / (p[j] - p[i]))) : 0;
      out[0] = p[i + 1] + (p[j + 1] - p[i + 1]) * u; out[1] = p[i + 2] + (p[j + 2] - p[i + 2]) * u; out[2] = p[i + 3] + (p[j + 3] - p[i + 3]) * u;
      return out;
    }
    let x = 0, y = 0, z = 0, w = 0;
    if (input.carrier) { const q = memberAt(input.carrier, s, this.tmp); out[0] = q[0] + this.shift[0]; out[1] = q[1] + this.shift[1]; out[2] = q[2] + this.shift[2]; return out; }
    for (let k = 0; k < input.members.length; k++) {
      const q = memberAt(input.members[k], s, this.tmp), wk = k === 0 ? 2 : Math.max(0, Math.min(1, input.members[k].weight ?? 1));
      x += q[0] * wk; y += q[1] * wk; z += q[2] * wk; w += wk;
    }
    out[0] = x / w + this.shift[0]; out[1] = y / w + this.shift[1]; out[2] = z / w + this.shift[2];
    return out;
  }

  /** The smoothed centre `s` seconds from now: the raw centre's mean over s ± w, the widest w both sides have. */
  private smoothAt(input: SubjectIn, t: number, s: number, known: number, back: number, out: Float64Array, o: number): void {
    const w = Math.max(0, Math.min(WINDOW, known - s, s + back));
    if (w < 0.02) { const r = this.rawAt(input, t, s); out[o] = r[0]; out[o + 1] = r[1]; out[o + 2] = r[2]; return; }
    let x = 0, y = 0, z = 0;
    const n = 8;
    for (let i = 0; i <= n; i++) { const r = this.rawAt(input, t, s - w + (2 * w * i) / n); x += r[0]; y += r[1]; z += r[2]; }
    out[o] = x / (n + 1); out[o + 1] = y / (n + 1); out[o + 2] = z / (n + 1);
  }

  /** `t`: seconds on any steady clock (the caller's); `dt`: seconds since the last update. */
  update(t: number, dt: number, input: SubjectIn): Subject {
    const lead = input.members[0], p = this.past;
    const n = p.length, ride = input.kind === 'ride', who = (input.carrier ? 'carried ' : '') + input.members.map((m) => m.id).join(' '), decay = Math.exp(-dt / 0.6);
    for (let i = 0; i < 3; i++) this.shift[i] *= decay;
    let now = this.rawAt(input, t, 0);
    // a partner joined or left: the centre does not step, it eases over from where it was
    if (who !== this.who && this.id === lead.id && n >= 4) { for (let i = 0; i < 3; i++) this.shift[i] += p[n - 3 + i] - now[i]; now = this.rawAt(input, t, 0); }
    let nx = now[0], ny = now[1], nz = now[2];
    const jumped = this.id !== lead.id || (n >= 4 && Math.hypot(nx - p[n - 3], nz - p[n - 1]) > Math.max(JUMP, 12 * dt));
    if (jumped) { this.reset(); this.id = lead.id; now = this.rawAt(input, t, 0); nx = now[0]; ny = now[1]; nz = now[2]; }
    this.who = who;
    p.push(t, nx, ny, nz);
    while (p.length > 8 && p[4] < t - KEEP) p.splice(0, 4);
    const back = t - p[0];
    let known = 0;
    for (const m of input.carrier ? [input.carrier] : input.members) { const f = m.future; if (f && f.length >= 4) known = Math.max(known, f[f.length - 4]); }
    known = Math.min(known, HORIZON);

    const path = new Float64Array(SAMPLES * 3);
    // the smoothed stretch, then straight on from its end
    const solid = Math.max(0, known - WINDOW * 0.5);
    let last = 0;
    for (let i = 0; i < SAMPLES; i++) {
      const s = i * STEP;
      if (s > solid && i > 0) break;
      this.smoothAt(input, t, s, known, back, path, i * 3); last = i;
    }
    // velocity: across the smoothed centre from WINDOW back to as far ahead as is known (at most 0.8 s)
    const a = new Float64Array(3), b = new Float64Array(3);
    const sb = -Math.min(WINDOW, back), sa = Math.min(0.8, solid);
    this.smoothAt(input, t, sb, known, back, a, 0); this.smoothAt(input, t, sa, known, back, b, 0);
    const span = sa - sb;
    let vx = 0, vy = 0, vz = 0;
    if (span > 0.1) { vx = (b[0] - a[0]) / span; vy = (b[1] - a[1]) / span; vz = (b[2] - a[2]) / span; }
    const speed = Math.hypot(vx, vz);
    // a ride also travels when it only rises (a balloon taking off, a wheel's cabin at its side)
    this.moving = (ride ? Math.hypot(speed, vy) : speed) > (this.moving ? MOVING_OFF : MOVING_ON);
    // the velocity at the end of what is known carries the forecast on (a walker about to stop is already slowing there)
    let ex = vx, ey = ride ? vy : 0, ez = vz;
    if (last > 0 && solid > 0.3) {
      const k = last * 3, s0 = Math.max(0, last - 2), d = (last - s0) * STEP;
      if (d > 0) { ex = (path[k] - path[s0 * 3]) / d; ez = (path[k + 2] - path[s0 * 3 + 2]) / d; if (ride) ey = (path[k + 1] - path[s0 * 3 + 1]) / d; }
    }
    if (!this.moving) ex = ey = ez = 0;
    for (let i = last + 1; i < SAMPLES; i++) {
      const k = i * 3, d = (i - last) * STEP;
      path[k] = path[last * 3] + ex * d; path[k + 1] = path[last * 3 + 1] + ey * d; path[k + 2] = path[last * 3 + 2] + ez * d;
    }
    // the ground height eases (a step, a kerb): the camera rides on it. A ride's does not: it is where its course has
    // it (under a balloon climbing at 6 m/s the eased height, and the camera on it, hung 2 m low until the climb ended,
    // level with the basket's rail, and then caught up)
    const gy = path[1];
    this.ground = this.ground === null || ride ? gy : this.ground + (gy - this.ground) * (1 - Math.exp(-dt / 0.35));

    // a ride's front is its line of travel over the ground, kept while it only rises or waits (its riders' facing is theirs)
    if (ride) { if (speed > MOVING_ON) { this.front = Math.atan2(vz, vx); this.hasFront = true; } else if (!this.hasFront) this.front = 0; }
    else if (this.moving) { this.front = Math.atan2(vz, vx); this.hasFront = true; }
    else if (typeof lead.facing === 'number' && Number.isFinite(lead.facing)) { this.front = lead.facing; this.hasFront = true; }
    else if (!this.hasFront) { this.front = 0; }

    let radius = 0.45, height = 0, shell = 0.35;
    const cx = path[0], cz = path[2];
    input.members.forEach((m, k) => { radius = Math.max(radius, (Math.hypot(m.p[0] - cx, m.p[2] - cz) + 0.45) * (k ? Math.max(0, Math.min(1, m.weight ?? 1)) : 1)); height = Math.max(height, m.height ?? 1.75); });
    const others: number[] = [];
    for (const o of input.others ?? []) others.push(o[0], o[1], o[2]);
    for (const th of input.things ?? []) {
      const reach = Math.hypot(th.p[0] - cx, th.p[2] - cz) + th.radius;
      radius = Math.max(radius, reach); shell = Math.max(shell, reach + 0.3); height = Math.max(height, Math.min(th.height, ride ? RIDE_MOST : 6));
    }
    if (ride) {
      radius = Math.min(radius, RIDE_MOST / 2); shell = Math.min(shell, RIDE_MOST / 2 + 0.3);
      const goal = RIDE_AIM * height;
      if (this.aim === null) this.aim = this.seen && !this.wasRide ? Math.min(goal, 0.62 * 1.75) : goal;
      this.aim += Math.max(-AIM_RATE * dt, Math.min(AIM_RATE * dt, goal - this.aim));
    } else this.aim = null;
    this.wasRide = ride; this.seen = true;
    // C15: beats and natural moments. A beat: who is in the subject, what it uses or what it does changed.
    const parts = [input.doing ?? '', ...[...input.members.slice(1), ...(input.company ?? [])].map((m) => m.id).sort(), ...(input.things ?? []).map((th) => th.id)].filter(Boolean), key = parts.join(' ');
    if (this.key !== null && key !== this.key) { this.beat = t; this.beatKind = parts.length >= this.keyN && key !== '' ? 'begin' : 'end'; }
    this.key = key; this.keyN = parts.length;
    // a moment: it started, it stopped, or its line of travel has turned
    this.since ??= t;
    if (this.moving !== this.was) { this.moment = t; this.since = t; this.ref = this.moving ? this.front : null; }
    else if (this.moving && this.ref !== null && Math.abs(Math.atan2(Math.sin(this.front - this.ref), Math.cos(this.front - this.ref))) > TURN) { this.moment = t; this.ref = this.front; }
    this.was = this.moving;
    // going nowhere: two turn-backs or more inside ROAM seconds, all within reach of their middle
    const tr = this.trail;
    if (!tr.length || t - tr[tr.length - 3] >= ROAM_STEP) tr.push(t, nx, nz);
    while (tr.length > 3 && tr[0] < t - ROAM) tr.splice(0, 3);
    let roam: Subject['roam'] = null;
    if (!ride && tr.length >= 12) {
      let mx = 0, mz = 0, turns = 0, far = 0, px = 0, pz = 0;
      const n = tr.length / 3;
      for (let i = 0; i < n; i++) { mx += tr[i * 3 + 1] / n; mz += tr[i * 3 + 2] / n; }
      for (let i = 0; i < n; i++) {
        far = Math.max(far, Math.hypot(tr[i * 3 + 1] - mx, tr[i * 3 + 2] - mz));
        if (!i) continue;
        const dx = tr[i * 3 + 1] - tr[i * 3 - 2], dz = tr[i * 3 + 2] - tr[i * 3 - 1], d = Math.hypot(dx, dz);
        if (d < 0.2) continue;
        if (px * dx + pz * dz < -0.2 * d * Math.hypot(px, pz)) turns++;
        px = dx; pz = dz;
      }
      this.roams = far <= ROAM_REACH && turns >= (this.roams ? 1 : 2);
      if (this.roams && this.moving) roam = [mx, this.ground, mz, far];
    } else this.roams = false;
    const faces: number[] = [], props: number[] = [];
    let lx = 0, lz = 0, lw = 0;
    input.members.forEach((m, k) => {
      const w = k ? Math.max(0, Math.min(1, m.weight ?? 1)) : 2, f = k === 0 ? this.front : typeof m.facing === 'number' && Number.isFinite(m.facing) ? m.facing : null;
      if (k && w > 0) { lx += (m.p[0] - lead.p[0]) * w; lz += (m.p[2] - lead.p[2]) * w; lw += w; }
      // (C19: the face of a member that is doing something counts more)
      if (f !== null && w > 0 && !ride) faces.push(m.p[0], m.p[2], f, m.active ? w * (1 + m.active) : w);
    });
    const company: number[] = [];
    for (const m of input.company ?? []) {
      const w = Math.max(0, Math.min(1, m.weight ?? 1));
      if (!(w > 0) || ride) continue;
      company.push(m.p[0], m.p[2], typeof m.facing === 'number' && Number.isFinite(m.facing) ? m.facing : NaN, w);
      lx += (m.p[0] - lead.p[0]) * w; lz += (m.p[2] - lead.p[2]) * w; lw += w;
    }
    for (const th of input.things ?? []) if (!ride && Math.hypot(th.p[0] - lead.p[0], th.p[2] - lead.p[2]) > 0.3) props.push(th.p[0], th.p[2], th.radius);
    const line = ride ? null : this.moving ? this.front : input.scene ? input.scene.line : lw > 0.5 && Math.hypot(lx, lz) > 0.3 * lw ? Math.atan2(lz, lx) : null;
    const goal = input.goal && !ride ? input.goal : null, goalDist = goal ? Math.hypot(goal[0] - cx, goal[2] - cz) : Infinity;
    return {
      faces, props, company, others, line, goal, goalDist, roam, beat: this.beat, beatKind: this.beatKind, moment: this.moment, walked: this.moving ? t - this.since : 0, stood: this.moving ? 0 : t - this.since,
      kind: input.kind, id: lead.id, centre: [cx, this.ground, cz], radius, height, ...(this.aim !== null ? { aim: this.aim } : {}), shell, front: this.front,
      speed, vel: [vx, vz], moving: this.moving, known, path, jumped, ...(input.rider ? { rider: input.rider } : {}),
    };
  }
}
