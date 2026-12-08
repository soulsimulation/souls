/**
 * Camera log (camera tranche C03, #5343): with `?camera-log=1` the page keeps one row of flat numbers per drawn frame,
 * the fields of `log` in tools/camera-reel/catalogue.json (format camera-reel-log/1). `tools/camera-reel/score.mjs`
 * turns saved logs into the scorecard. Without the flag this chunk never loads and the page pays one null check at each
 * of its three call sites.
 *
 * Getter (for the reel runner, C02): `window.__soulsCameraLog`, set once the chunk has loaded (wait for it).
 *   - `drain()` returns `{ format, frame, subject, shots, reasons, bodies, every, dropped, rows }` and empties the ring.
 *     `rows` is an array of number arrays. The tables (`shots`, `reasons`, `bodies`) are whole on every drain, so their
 *     indices stay valid across drains: concatenate the drains' rows in order and keep the last drain's tables.
 *     `dropped` counts rows the ring (36,000 rows, ten minutes at 60 fps) overwrote since the last drain.
 *   - `peek()`: the same without emptying. `stats()`: the log's own cost per frame (see below).
 *   The runner saves the drain as JSON and adds `scene` (catalogue id), `variant` (old, new, ...) and `bodies_by_seat`
 *   (seat letter to the Soul client's body id, `{ a: "<hex>-0" }`); score.mjs matches those to the page's body ids and
 *   uses them for a scene's subject and group, else each row's first subject.
 *
 * Row layout (the `frame` fields, then `n` blocks of the `subject` fields; units as catalogue.json `log`):
 *   t, dt, tick, ex, ey, ez, lx, ly, lz, fov, aspect, mode, user, shot, reason, high, cut, cost, sky, blocked, past, n,
 *   then per subject: id, px, py, pz, fx, fz, hx, hy, hd, tx, ty, td, bx, by, hh, th, riding, indoors.
 * The primary subject comes first (the followed Soul, Broadcast's subject, or the selected Soul), then the nearest to
 * the look point, eight at most. -1 means not sampled this frame (sky, blocked, hh, th, indoors).
 *
 * Sampling and sources on today's page:
 *   - hh, th, sky, blocked and indoors are sampled every `EVERY`-th frame. The hidden test (WorldRenderedVisibility:
 *     prepare, then one ray from the eye to the head and one to the torso of each subject) costs more than 0.3 ms on a
 *     sampled frame, the escape hatch of #5343. `blocked` is the segment from the previous sampled eye to this one.
 *   - sky and blocked cast against the camera's render roots without wide flat ground (sky meets the ground through
 *     cameraGround's height march): a ray through the 500,000 triangles of a terrain mesh costs 15 ms or more.
 *   - riding and indoors come from the world's tree where the page holds it (world-facts.ts, C05, kept by the new
 *     Follow's stream reader, `?camera=new`): riding is 1 when the body is a child of a thing on a course or with
 *     moving seats (`facts.of(body).ride.moving`; a bench's seat is not a ride), indoors is 1 when a room holds it
 *     (`place.room`). Where the tree does not know the body, riding is the page's own ride test (a ride activity or
 *     inside a carrier). Otherwise indoors is 1 when something solid lies within 40 m over the body's middle (a roof; a
 *     tree's crown counts too), tested at most every 0.5 s.
 *   - head and torso are the body's Head and Torso bones, else 1.62 m and 1.1 m over its root; front is its travel when
 *     faster than 0.2 m/s, else the body's facing (+x of its drawn object, checked against its travel on arrival).
 *   - user is 1 while a pointer is down on the canvas or for 0.5 s after a wheel turn, and while a pulled-out Follow
 *     keeps the viewer's view. high and cut are 0 unless a camera marks them.
 *
 * For the new Follow (C08) and Broadcast: call `mark({ shot, reason, high, cut, past })` before the frame is drawn. It applies
 * to the next row only (so a planner marks every frame); without a mark the row takes the page's own shot and reason,
 * high 0, cut 0 and past 0. `cost` is the time between `begin()` and `end()` in the page's render loop (from controls.update to
 * the viewport's projection); keep new camera code inside that span.
 */
import * as THREE from 'three';
import { WorldRenderedVisibility } from '../WorldRenderedVisibility.ts';
import { cameraGround } from '../WorldCameraGround.ts';
import { entityOf } from '../v2-engine/bridge.ts';
import type { PartRec, SnapshotRec } from '../v2-engine/source/source.ts';
import { logTakesStream, takeCameraStream } from './stream-tap.ts';
import { WorldFacts } from './world-facts.ts';

export const LOG_FORMAT = 'camera-reel-log/1';
export const FRAME_FIELDS = ['t', 'dt', 'tick', 'ex', 'ey', 'ez', 'lx', 'ly', 'lz', 'fov', 'aspect', 'mode', 'user', 'shot', 'reason', 'high', 'cut', 'cost', 'sky', 'blocked', 'past', 'n'] as const;
export const SUBJECT_FIELDS = ['id', 'px', 'py', 'pz', 'fx', 'fz', 'hx', 'hy', 'hd', 'tx', 'ty', 'td', 'bx', 'by', 'hh', 'th', 'riding', 'indoors'] as const;
/** Ray-based fields every EVERY-th frame. */
export const EVERY = 5;
/** About ten minutes at 60 frames a second. */
const CAPACITY = 36_000;
const MAX_SUBJECTS = 8;
const MODES: Record<string, number> = { manual: 0, follow: 1, broadcast: 2 };
const UP = new THREE.Vector3(0, 1, 0);
const SKY_POINTS: readonly (readonly [number, number])[] = [[-0.6, 0.9], [0, 0.9], [0.6, 0.9]];

/** `past` (#5365): the planner filmed the past, the Soul alone, without the present's facts. */
export type CameraMark = { shot?: string; reason?: string; high?: boolean; cut?: boolean; past?: boolean };
type Vec = readonly number[];
/** What the page lends the log. Every getter is read once per drawn frame, after the draw. */
export type CameraLogSource = {
  camera: THREE.PerspectiveCamera;
  canvas: HTMLElement;
  look(): THREE.Vector3;
  tick(): number;
  mode(): string;
  /** The camera follows the viewer's hand (a pulled-out Follow). Pointer drags and wheel zooms are seen by the log. */
  held(): boolean;
  shot(): { shot: string; reason: string };
  /** The body the camera is about, if any (its body id). */
  primary(): string | null;
  /** Every Soul's body id. */
  bodies(): Iterable<string>;
  /** A body's root (feet), world metres; null when it is not drawn. */
  position(id: string): Vec | null;
  object(id: string): THREE.Object3D | null;
  /** #7054: a drawn body with no Head bone that floats (a floater): its drawn top and centre, which the log reads as its
   *  head and torso, not points over the ground it hovers above. Null for any other body. */
  floater?(id: string): { top: readonly [number, number, number]; centre: readonly [number, number, number] } | null;
  /** 1 aboard a ride or vehicle, 0 not, -1 unknown. */
  riding(id: string, p: Vec): number;
  roots(): readonly THREE.Object3D[];
};

/** The world's tree as the new Follow keeps it (follow-page.ts): its facts, and each body's node by its entity id. */
export type Tree = { facts: WorldFacts; nodeOf: ReadonlyMap<string, string> };
/** On the old camera the log keeps its own tree from the stream (C12), the way follow-page.ts `world()` builds one. */
let own: { facts: WorldFacts; nodeOf: Map<string, string> } | null = null;
function ownTree(): Tree | null {
  if (own || !logTakesStream()) return own;
  const w = own = { facts: new WorldFacts(), nodeOf: new Map<string, string>() };
  takeCameraStream((m, fresh) => {
    if (fresh) { w.facts = new WorldFacts(); w.nodeOf.clear(); }
    if (m.t === 'pointer') return;
    const nodes = m.t === 'snapshot' ? (m.s as SnapshotRec).nodes : (m.p as PartRec).nodes;
    for (const n of nodes) if (n.soul || /:(humanoid|body)$/.test(n.kind.split('@')[0])) w.nodeOf.set(entityOf(n.id), n.id);
    if (m.t === 'snapshot') w.facts.snapshot(m.s as SnapshotRec); else w.facts.part(m.p as PartRec);
  });
  return w;
}
const treeOfPage = (): Tree | null => (window as unknown as { __soulsNewFollow?: { world?: Tree } }).__soulsNewFollow?.world ?? ownTree();
/** What the tree says of the body the page draws as `entity` (with or without a look letter); null when it does not
 *  know the body. */
export function treeFacts(tree: Tree | null, entity: string): { riding: 0 | 1; room: boolean } | null {
  const node = tree ? tree.nodeOf.get(entity) ?? tree.nodeOf.get(entity.replace(/_[abc]$/, '')) : undefined;
  const f = node ? tree!.facts.of(node) : null;
  return f ? { riding: f.ride?.moving ? 1 : 0, room: !!f.place.room } : null;
}

type Bones = { head: THREE.Object3D | null; torso: THREE.Object3D | null };
const round = (v: number, k = 1000) => Math.round(v * k) / k;
const nearestRank = (sorted: readonly number[], p: number) => sorted.length ? sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(p * sorted.length) - 1))] : 0;

export class CameraLog {
  private rows: number[][] = [];
  private head = 0;
  private dropped = 0;
  private start = performance.now();
  private lastAt: number | null = null;
  private frames = 0;
  private table = { shots: new Map<string, number>(), reasons: new Map<string, number>(), bodies: new Map<string, number>() };
  private marked: CameraMark | null = null;
  private costStart = 0;
  private cost = 0;
  private selfMs: number[] = [];
  private sampledMs: number[] = [];
  private hiddenMs: number[] = [];
  private bones = new WeakMap<THREE.Object3D, Bones>();
  private seen = new Map<string, { p: number[]; at: number; v: [number, number] }>();
  private visibility = new WorldRenderedVisibility();
  private lastSampledEye: THREE.Vector3 | null = null;
  private coverAt = -Infinity;
  private solids: { mesh: THREE.Mesh; box: THREE.Box3 }[] = [];
  private solidsAt = -Infinity;
  private raycaster = new THREE.Raycaster();
  private hits: THREE.Intersection[] = [];
  private pointer = false;
  private wheelAt = -Infinity;
  private v = { a: new THREE.Vector3(), b: new THREE.Vector3(), c: new THREE.Vector3(), forward: new THREE.Vector3() };
  private readonly source: CameraLogSource;
  private readonly off: () => void;

  constructor(source: CameraLogSource) {
    this.source = source;
    const down = () => { this.pointer = true; }, up = () => { this.pointer = false; }, wheel = () => { this.wheelAt = performance.now(); };
    // capture phase: the page's camera controls stop the events they own
    const on = { capture: true, passive: true };
    source.canvas.addEventListener('pointerdown', down, on); window.addEventListener('pointerup', up, on); window.addEventListener('pointercancel', up, on); source.canvas.addEventListener('wheel', wheel, on);
    this.off = () => { source.canvas.removeEventListener('pointerdown', down, on); window.removeEventListener('pointerup', up, on); window.removeEventListener('pointercancel', up, on); source.canvas.removeEventListener('wheel', wheel, on); };
  }
  dispose() { this.off(); this.visibility.reset(); }

  mark(m: CameraMark) { this.marked = { ...this.marked, ...m }; }
  begin() { this.costStart = performance.now(); }
  end() { this.cost += performance.now() - this.costStart; }

  private index(map: Map<string, number>, key: string) { let i = map.get(key); if (i === undefined) map.set(key, (i = map.size)); return i; }
  private bonesOf(o: THREE.Object3D): Bones {
    let b = this.bones.get(o);
    if (!b) { b = { head: o.getObjectByName('Head') ?? null, torso: o.getObjectByName('Torso') ?? null }; if (b.head || b.torso) this.bones.set(o, b); }  // a model still loading is looked at again
    return b;
  }

  /** One row for the frame just drawn. */
  frame() {
    const started = performance.now(), s = this.source, cam = s.camera, look = s.look(), sampled = this.frames++ % EVERY === 0;
    const t = started - this.start, dt = this.lastAt === null ? 0 : started - this.lastAt; this.lastAt = started;
    const mark = this.marked; this.marked = null;
    const own = s.shot(), mode = MODES[s.mode()] ?? -1, tick = s.tick();
    const user = this.pointer || started - this.wheelAt < 500 || s.held() ? 1 : 0;
    cam.updateMatrixWorld(); const forward = cam.getWorldDirection(this.v.forward), eye = cam.position;
    // subjects: the primary first, then the nearest to the look point
    const primary = s.primary(), ids: string[] = [], where = new Map<string, Vec>();
    for (const id of s.bodies()) { const p = s.position(id); if (p) { where.set(id, p); ids.push(id); } }
    const d2 = (id: string) => { const p = where.get(id)!; return (p[0] - look.x) ** 2 + (p[2] - look.z) ** 2; };
    ids.sort((a, b) => (a === primary ? -1 : b === primary ? 1 : d2(a) - d2(b)));
    if (ids.length > MAX_SUBJECTS) ids.length = MAX_SUBJECTS;
    let sky = -1, blocked = -1;
    const hidStart = performance.now(), visible = sampled ? this.prepare() : false; let hidden = performance.now() - hidStart;
    if (sampled) {
      const scene = this.sceneOf();
      sky = 0;
      for (const [x, y] of SKY_POINTS) {
        const dir = this.v.a.set(x, y, 0.5).unproject(cam).sub(eye).normalize();
        if (dir.y > 0 && !(scene && cameraGround.along(scene, eye, dir, 500)) && !this.meets(eye, dir, 500, true)) { sky = 1; break; }
      }
      const last = this.lastSampledEye, step = last ? last.distanceTo(eye) : 0;
      blocked = last && step > 0.05 ? (this.meets(last, this.v.b.copy(eye).sub(last).normalize(), step, false) ? 1 : 0) : 0;
      this.lastSampledEye = (last ?? new THREE.Vector3()).copy(eye);
    }
    const row: number[] = [round(t, 100), round(dt, 100), round(tick), round(eye.x), round(eye.y), round(eye.z), round(look.x), round(look.y), round(look.z), round(cam.fov, 100), round(cam.aspect), mode, user,
      this.index(this.table.shots, mark?.shot ?? own.shot), this.index(this.table.reasons, mark?.reason ?? own.reason), mark?.high ? 1 : 0, mark?.cut ? 1 : 0, round(this.cost), sky, blocked, mark?.past ? 1 : 0, ids.length];
    this.cost = 0;
    const pose = { position: eye.toArray() as [number, number, number], target: look.toArray() as [number, number, number], fov: cam.fov };
    const cover = sampled && started - this.coverAt >= 500, seconds = tick * 0.05, tree = treeOfPage();
    for (const id of ids) {
      const p = where.get(id)!, o = s.object(id), bones = o ? this.bonesOf(o) : { head: null, torso: null };
      const fl = !bones.head && !bones.torso ? s.floater?.(id) ?? null : null;
      const head = bones.head ? bones.head.getWorldPosition(this.v.a) : fl ? this.v.a.set(...fl.top) : this.v.a.set(p[0], p[1] + 1.62, p[2]);
      const torso = bones.torso ? bones.torso.getWorldPosition(this.v.b) : fl ? this.v.b.set(...fl.centre) : this.v.b.set(p[0], p[1] + 1.1, p[2]);
      const [fx, fz] = this.front(id, p, seconds, o);
      const screen = (q: THREE.Vector3) => { const depth = this.v.c.copy(q).sub(eye).dot(forward); this.v.c.copy(q).project(cam); return [round(this.v.c.x, 1e4), round(this.v.c.y, 1e4), round(depth)]; };
      const [hx, hy, hd] = screen(head), [tx, ty, td] = screen(torso), [bx, by] = screen(this.v.c.set(p[0], p[1], p[2]).clone());
      let hh = -1, th = -1, indoors = -1;
      if (visible) {
        const at = performance.now();
        hh = this.visibility.seen(pose, ['s'], { s: { p: [p[0], p[1], p[2]], yaw: 0, points: [head.toArray()] } }) < 1 ? 1 : 0;
        th = this.visibility.seen(pose, ['s'], { s: { p: [p[0], p[1], p[2]], yaw: 0, points: [torso.toArray()] } }) < 1 ? 1 : 0;
        hidden += performance.now() - at;
      }
      const known = treeFacts(tree, id);
      if (cover) indoors = known?.room || this.meets(this.v.c.set(p[0], p[1] + 1.0, p[2]), UP, 40, true) ? 1 : 0;
      row.push(this.index(this.table.bodies, id), round(p[0]), round(p[1]), round(p[2]), fx, fz, hx, hy, hd, tx, ty, td, bx, by, hh, th, known ? known.riding : s.riding(id, p), indoors);
    }
    if (cover) this.coverAt = started;
    if (this.rows.length < CAPACITY) this.rows.push(row); else { this.rows[this.head] = row; this.head = (this.head + 1) % CAPACITY; this.dropped++; }
    const ms = performance.now() - started, keep = (a: number[], v: number) => { a.push(v); if (a.length > 6000) a.shift(); };
    keep(sampled ? this.sampledMs : this.selfMs, ms); if (visible) keep(this.hiddenMs, hidden);
  }

  private sceneOf(): THREE.Object3D | null {
    let o: THREE.Object3D | null = this.source.roots()[0] ?? null;
    while (o?.parent) o = o.parent;
    return o;
  }
  /** Drawn, opaque meshes under the page's camera roots with their world boxes, refreshed each second. Wide flat ground
   *  is left to cameraGround (a height march): a ray through a 500,000-triangle terrain mesh costs 15 ms or more. */
  private solidMeshes(now: number) {
    if (now - this.solidsAt < 1000) return this.solids;
    this.solidsAt = now; this.solids = [];
    for (const root of this.source.roots()) root.traverseVisible((o) => {
      const m = o as THREE.Mesh;
      if (!m.isMesh || !m.geometry || m.userData.cameraTransparent === true || m.name.startsWith('atmosphere')) return;
      const inst = m as unknown as THREE.InstancedMesh, box = new THREE.Box3();
      if (inst.isInstancedMesh) { if (!inst.boundingBox) inst.computeBoundingBox(); box.copy(inst.boundingBox!).applyMatrix4(m.matrixWorld); }
      else { if (!m.geometry.boundingBox) m.geometry.computeBoundingBox(); box.copy(m.geometry.boundingBox!).applyMatrix4(m.matrixWorld); }
      const span = Math.max(box.max.x - box.min.x, box.max.z - box.min.z);
      if (span >= 40 && box.max.y - box.min.y <= span * 0.6) return;
      this.solids.push({ mesh: m, box });
    });
    return this.solids;
  }
  /** Whether a ray from `origin` along unit `dir` meets something drawn and opaque within `far`; `upward`: skip what lies
   *  wholly below the origin (the ray rises). */
  private meets(origin: THREE.Vector3, dir: THREE.Vector3, far: number, upward: boolean) {
    const rc = this.raycaster; rc.set(origin, dir); rc.near = 0.05; rc.far = far;
    for (const { mesh, box } of this.solidMeshes(performance.now())) {
      if (upward && box.max.y < origin.y) continue;
      if (!rc.ray.intersectsBox(box)) continue;
      this.hits.length = 0;
      try { mesh.raycast(rc, this.hits); } catch { continue; }
      for (const h of this.hits) {
        if (h.distance > far) continue;
        const ms = mesh.material, mat = Array.isArray(ms) ? ms[h.face?.materialIndex ?? 0] : ms;
        if (mat && mat.visible && (!mat.transparent || mat.opacity >= 0.5)) { this.hits.length = 0; return true; }
      }
    }
    this.hits.length = 0; return false;
  }
  private prepare(): boolean {
    try { this.visibility.prepare(this.source.roots()); return true; } catch { this.visibility.reset(); return false; }
  }
  /** The way the body travels when faster than 0.2 m/s (over at least 0.2 s of world time), else the way it faces. */
  private front(id: string, p: Vec, seconds: number, o: THREE.Object3D | null): [number, number] {
    let k = this.seen.get(id);
    if (!k || seconds < k.at) { k = { p: [p[0], p[1], p[2]], at: seconds, v: [0, 0] }; this.seen.set(id, k); }
    else if (seconds - k.at >= 0.2) { const span = seconds - k.at; k.v = [(p[0] - k.p[0]) / span, (p[2] - k.p[2]) / span]; k.p = [p[0], p[1], p[2]]; k.at = seconds; }
    const speed = Math.hypot(k.v[0], k.v[1]);
    if (speed > 0.2) return [round(k.v[0] / speed), round(k.v[1] / speed)];
    if (!o) return [0, 0];
    const d = this.v.c.setFromMatrixColumn(o.matrixWorld, 0); const flat = Math.hypot(d.x, d.z);  // a body faces its local +x
    return flat > 1e-6 ? [round(d.x / flat), round(d.z / flat)] : [0, 0];
  }

  private ordered() { return this.rows.length < CAPACITY ? this.rows.slice() : [...this.rows.slice(this.head), ...this.rows.slice(0, this.head)]; }
  peek() {
    const names = (m: Map<string, number>) => [...m.keys()];
    return { format: LOG_FORMAT, frame: [...FRAME_FIELDS], subject: [...SUBJECT_FIELDS], shots: names(this.table.shots), reasons: names(this.table.reasons), bodies: names(this.table.bodies), every: EVERY, dropped: this.dropped, rows: this.ordered() };
  }
  drain() { const out = this.peek(); this.rows = []; this.head = 0; this.dropped = 0; return out; }
  /** The log's own cost, ms per frame: frames without rays, sampled frames (rays and probes), and the hidden test alone
   *  (preparing the visibility roots and the head and torso rays of every subject) on sampled frames. */
  stats() {
    const summary = (v: readonly number[]) => { const sorted = [...v].sort((a, b) => a - b); return { frames: v.length, mean: round(v.length ? v.reduce((a, b) => a + b, 0) / v.length : 0, 1e4), p50: round(nearestRank(sorted, 0.5), 1e4), p95: round(nearestRank(sorted, 0.95), 1e4) }; };
    return { rows: this.rows.length, frames: this.frames, plain: summary(this.selfMs), sampled: summary(this.sampledMs), hidden: summary(this.hiddenMs) };
  }
}

/** `?camera-log=1`: the log, published as `window.__soulsCameraLog`. */
export function startCameraLog(source: CameraLogSource): CameraLog {
  const log = new CameraLog(source);
  (window as unknown as { __soulsCameraLog?: CameraLog }).__soulsCameraLog = log;
  return log;
}
