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
};
/** A thing in use (a bench, a load, a ride): framed with the subject, never a wall. */
export type ThingIn = { id: string; p: Vec3; radius: number; height: number };
export type SubjectKind = 'soul' | 'group' | 'ride';
/** The first member is the one followed; the rest are its partners. */
export type SubjectIn = { kind: SubjectKind; members: readonly MemberIn[]; things?: readonly ThingIn[] };

/** Forecast samples: every STEP seconds from now to HORIZON. */
export const STEP = 0.25, HORIZON = 4, SAMPLES = HORIZON / STEP + 1;
const WINDOW = 0.4, KEEP = 1.2;
/** Walking starts above and stops below these speeds (m/s): a shuffle on the spot is standing. */
const MOVING_ON = 0.45, MOVING_OFF = 0.25;
/** A raw centre that moves this far in one update was moved, not walked (a seek, a new Soul): a discontinuity. */
const JUMP = 6;

export type Subject = {
  kind: SubjectKind;
  /** The followed member's id. */
  id: string;
  /** Smoothed centre at ground level, and the height of that ground. */
  centre: Vec3;
  /** Radius round the centre that holds every member and thing, and the tallest of them (metres). */
  radius: number;
  height: number;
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
};

/** Where a member is `s` seconds from now (its future, held at the last sample; before now, where it is). */
export function memberAt(m: MemberIn, s: number, out: Vec3): Vec3 {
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
  private readonly shift: Vec3 = [0, 0, 0];
  private readonly tmp: Vec3 = [0, 0, 0];
  private readonly raw = new Float64Array(3);

  reset(): void { this.past.length = 0; this.hasFront = false; this.moving = false; this.ground = null; this.id = ''; this.who = ''; this.shift.fill(0); }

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
    const n = p.length, who = input.members.map((m) => m.id).join(' '), decay = Math.exp(-dt / 0.6);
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
    for (const m of input.members) { const f = m.future; if (f && f.length >= 4) known = Math.max(known, f[f.length - 4]); }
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
    let vx = 0, vz = 0;
    if (span > 0.1) { vx = (b[0] - a[0]) / span; vz = (b[2] - a[2]) / span; }
    const speed = Math.hypot(vx, vz);
    this.moving = speed > (this.moving ? MOVING_OFF : MOVING_ON);
    // the velocity at the end of what is known carries the forecast on (a walker about to stop is already slowing there)
    let ex = vx, ez = vz;
    if (last > 0 && solid > 0.3) {
      const k = last * 3, s0 = Math.max(0, last - 2), d = (last - s0) * STEP;
      if (d > 0) { ex = (path[k] - path[s0 * 3]) / d; ez = (path[k + 2] - path[s0 * 3 + 2]) / d; }
    }
    if (!this.moving) ex = ez = 0;
    for (let i = last + 1; i < SAMPLES; i++) {
      const k = i * 3, d = (i - last) * STEP;
      path[k] = path[last * 3] + ex * d; path[k + 1] = path[last * 3 + 1]; path[k + 2] = path[last * 3 + 2] + ez * d;
    }
    // the ground height eases (a step, a kerb): the camera rides on it
    const gy = path[1];
    this.ground = this.ground === null ? gy : this.ground + (gy - this.ground) * (1 - Math.exp(-dt / 0.35));

    if (this.moving) { this.front = Math.atan2(vz, vx); this.hasFront = true; }
    else if (typeof lead.facing === 'number' && Number.isFinite(lead.facing)) { this.front = lead.facing; this.hasFront = true; }
    else if (!this.hasFront) { this.front = 0; }

    let radius = 0.45, height = 0, shell = 0.35;
    const cx = path[0], cz = path[2];
    input.members.forEach((m, k) => { radius = Math.max(radius, (Math.hypot(m.p[0] - cx, m.p[2] - cz) + 0.45) * (k ? Math.max(0, Math.min(1, m.weight ?? 1)) : 1)); height = Math.max(height, m.height ?? 1.75); });
    for (const th of input.things ?? []) {
      const reach = Math.hypot(th.p[0] - cx, th.p[2] - cz) + th.radius;
      radius = Math.max(radius, reach); shell = Math.max(shell, reach + 0.3); height = Math.max(height, Math.min(th.height, 6));
    }
    return {
      kind: input.kind, id: lead.id, centre: [cx, this.ground, cz], radius, height, shell, front: this.front,
      speed, vel: [vx, vz], moving: this.moving, known, path, jumped,
    };
  }
}
