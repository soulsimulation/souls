// #8468: a template's exported facts (v2/tools/import-eden/export) with `souls-named-batch/1` plans applied to them
// (worlds/patches/<plan>/batch.json, as `souls-god.mjs apply-batch` sends them to a live world): each `place`, `move`
// and `remove` changes the facts' things as the world's edit would change its tree, so the import makes the world the
// plans leave. Names resolve as apply-batch resolves them: a thing's name, `<building>/<thing or room>` inside a
// building, `ground`, or the name of a place earlier in the plans. What this does not apply is counted, never guessed:
// a name that matches nothing or more than one thing, a `place` in a thing's slot (`on`, `slot`), an `about`.
import { createHash } from 'node:crypto';

const MDEG = 180_000 / Math.PI;

/** A pose `[x, y, z, yaw]` (mm, millidegrees) as metres and radians, and back. */
const pose = (p) => ({ x: p[0] / 1000, y: p[1] / 1000, z: p[2] / 1000, yaw: p[3] / MDEG });
const facts = (p) => [Math.round(p.x * 1000), Math.round(p.y * 1000), Math.round(p.z * 1000), Math.round(p.yaw * MDEG)];
/** `l` in `f`'s frame, in the frame `f` is in (as the exporter composes poses), and its inverse. */
const compose = (f, l) => {
  const c = Math.cos(f.yaw), s = Math.sin(f.yaw);
  return { x: f.x + l.x * c + l.z * s, y: f.y + l.y, z: f.z - l.x * s + l.z * c, yaw: f.yaw + l.yaw };
};
const local = (f, w) => {
  const c = Math.cos(f.yaw), s = Math.sin(f.yaw), dx = w.x - f.x, dz = w.z - f.z;
  return { x: dx * c - dz * s, y: w.y - f.y, z: dx * s + dz * c, yaw: w.yaw - f.yaw };
};

/**
 * `f` (the facts, parsed) with each plan's ops applied, in order; `entries`: the content's entries by kind, each with
 * its text's SHA-256 (`sweep.mjs` `entriesIn`), for a placed thing's kind. Gives `{facts, applied, skipped: [{plan, op, what, why}]}`; each placed thing is marked with its `plan`, so the
 * sweep gives it what a live world gives a thing placed new (`standing_sweep::stand_placed`).
 */
export function applyPlans(f, plans, entries) {
  const things = f.things.map((t) => ({ ...t })), kinds = new Map(f.kinds.map((k) => [k.ref, k]));
  const byId = new Map(things.map((t) => [t.id, t])), placed = new Map();
  const skipped = [];
  let applied = 0, n = 0;
  const rootOf = (t) => { for (; t.parent && byId.get(t.parent); t = byId.get(t.parent)); return t; };
  const named = (name) => {
    if (placed.has(name)) return [placed.get(name)];
    const [a, b] = name.includes('/') ? name.split('/', 2) : [null, name];
    return things.filter((t) => byId.has(t.id) && t.name === b && (a === null || (t.parent && rootOf(t).name === a)));
  };
  // A thing's frame in the world: its parent's, composed with the room it stands in (its slot's), then its own pose.
  const worldOf = (t) => {
    if (!t.parent) return pose(t.pose);
    const p = byId.get(t.parent), room = t.slot?.room ? p.rooms?.find((r) => r.id === t.slot.room) : null;
    const base = room ? compose(worldOf(p), pose(room.pose)) : worldOf(p);
    return compose(base, pose(t.pose));
  };
  const write = (t) => { t.world = facts(worldOf(t)); };
  for (const { name: plan, batch } of plans) {
    for (const op of batch.ops ?? []) {
      const skip = (why) => skipped.push({ plan, op: op.op, what: op.name ?? op.node ?? null, why });
      if (op.op === 'about') { skip('words only'); continue; }
      if (op.op === 'remove') {
        const hit = named(op.node);
        if (hit.length !== 1) { skip(hit.length ? 'more than one thing' : 'names nothing'); continue; }
        const gone = new Set([hit[0].id]);
        for (let more = true; more;) { more = false; for (const t of things) if (!gone.has(t.id) && gone.has(t.parent)) { gone.add(t.id); more = true; } }
        for (const id of gone) byId.delete(id);
        applied++;
        continue;
      }
      if (op.op === 'move') {
        const hit = named(op.node);
        if (hit.length !== 1) { skip(hit.length ? 'more than one thing' : 'names nothing'); continue; }
        const t = hit[0], r = op.r ?? op.from_r ?? pose(t.pose).yaw, [x, y, z] = op.at;
        // in the room's frame when it names the room the thing stands in, else the world's
        if (op.room && t.slot?.room === op.room) t.pose = facts({ x, y, z, yaw: r });
        else {
          const p = t.parent ? byId.get(t.parent) : null, room = t.slot?.room ? p?.rooms?.find((q) => q.id === t.slot.room) : null;
          const base = !p ? { x: 0, y: 0, z: 0, yaw: 0 } : room ? compose(worldOf(p), pose(room.pose)) : worldOf(p);
          t.pose = facts(local(base, { x, y, z, yaw: r }));
        }
        write(t);
        applied++;
        continue;
      }
      if (op.op !== 'place') { skip(`op ${op.op}`); continue; }
      if (op.on !== undefined || op.slot !== undefined) { skip('in a thing\'s slot'); continue; }
      const made = entries.get(op.kind);
      if (!made) { skip(`kind ${op.kind} has no entry`); continue; }
      let parent = null, slot;
      if (op.in !== 'ground') {
        const [a, b] = op.in.includes('/') ? op.in.split('/', 2) : [null, op.in];
        const building = a === null ? null : things.find((t) => byId.has(t.id) && !t.parent && t.name === a);
        const room = building?.rooms?.find((r) => r.name === b || r.id === b);
        if (room) { parent = building; slot = { room: room.id }; } else {
          const hit = named(op.in);
          if (hit.length !== 1) { skip(`in ${op.in}: ${hit.length ? 'more than one thing' : 'names nothing'}`); continue; }
          parent = hit[0];
        }
      }
      const [x, y, z] = op.at ?? [0, 0, 0];
      const ref = `entry:${op.kind}`;
      if (!kinds.has(ref)) kinds.set(ref, { ref, hash: made.hash, name: op.kind, form: 'point', layer: null, door: false, mesh: false, slots: 0 });
      const id = `e_plan_${createHash('sha256').update(`${plan} ${op.name} ${++n}`).digest('hex').slice(0, 8)}`;
      const t = { id, def: op.kind, ref, parent: parent?.id ?? null, ...(slot ? { slot } : {}), pose: facts({ x, y, z, yaw: op.yaw ?? 0 }), scale_ppm: 1_000_000, name: op.name, entry: op.kind, plan };
      things.push(t);
      byId.set(id, t);
      placed.set(op.name, t);
      write(t);
      applied++;
    }
  }
  return { facts: { ...f, things: things.filter((t) => byId.has(t.id)), kinds: [...kinds.values()], entities: byId.size }, applied, skipped };
}
