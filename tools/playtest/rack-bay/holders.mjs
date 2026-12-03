// How far each counted holder of a part is from its hands (#5442), from the public stream's nodes alone.
//
// The world's count of a part's holders is its crew's members and its kept shares (sim's `structure::holders`). It
// reads no place, so a counted holder may be anywhere. Here each member's body is measured, on the plan, to the middle
// of its own two hands as the crew's grips (`souls:carry-grips`, the crew node's field 6) put them on the part, the
// part where it is now. What the stream doesn't give is `null` with why ("not read"): nothing is guessed, and a count
// alone is never called holding.
//
//   holdersOf(nodes, slotMm) → [{crew, part, how: 'standing' | 'carried', counted, kept, members: [{body, mm, why?}]}]
//
// `nodes`: stream.mjs's `v.nodes`. `slotMm(kind, n)`: place n (from 1) of a kind's entry, mm, or null.


const ONE = 2 ** 30;
/** sim's `structure::F_KEPT`: the holders a crew still counts for after they left the world. */
export const F_KEPT = 5;
const isGround = (kind) => /(^|:)ground$/.test(plain(kind));
const plain = (kind) => String(kind ?? '').split('@')[0];
// Public kind label only: this diagnostic does not decide carry admission.
const isCrew = kind => /(^|:)carry_activity$/.test(plain(kind));

/** `v` turned by the quaternion `q` ([w, x, y, z], each in 2^30ths). */
export function turned(q, v) {
  const [w, x, y, z] = q.map((c) => c / ONE), [a, b, c] = v;
  const t = [2 * (y * c - z * b), 2 * (z * a - x * c), 2 * (x * b - y * a)];
  return [a + w * t[0] + y * t[2] - z * t[1], b + w * t[1] + z * t[0] - x * t[2], c + w * t[2] + x * t[1] - y * t[0]];
}
const times = (a, b) => {
  const [p, q] = [a, b].map((r) => r.map((c) => c / ONE));
  return [p[0] * q[0] - p[1] * q[1] - p[2] * q[2] - p[3] * q[3], p[0] * q[1] + p[1] * q[0] + p[2] * q[3] - p[3] * q[2],
    p[0] * q[2] - p[1] * q[3] + p[2] * q[0] + p[3] * q[1], p[0] * q[3] + p[1] * q[2] - p[2] * q[1] + p[3] * q[0]].map((c) => c * ONE);
};

/** Where a node is on its open ground, {pos µm, rot, ground}, through each parent's pose and slot point; null when a
 *  parent, its pose or a slot's point isn't known. */
export function poseOn(nodes, id, slotMm, depth = 0) {
  const n = nodes.get(id), up = n && nodes.get(n.parent);
  if (!up || depth > 8 || !Array.isArray(n.pos) || !Array.isArray(n.rot)) return null;
  let pos = n.pos;
  if (n.slot != null) {
    const mm = up.slots?.find((r) => r[0] === n.slot)?.slice(1, 4) ?? slotMm(plain(up.kind), n.slot);
    if (!Array.isArray(mm) || mm.length !== 3) return null;
    pos = pos.map((c, k) => c + mm[k] * 1000);
  }
  if (isGround(up.kind)) return { pos, rot: n.rot, ground: up.id };
  const at = poseOn(nodes, up.id, slotMm, depth + 1);
  return at && { pos: turned(at.rot, pos).map((c, k) => c + at.pos[k]), rot: times(at.rot, n.rot), ground: at.ground };
}

/** The middle of `body`'s two hands on `part`, on the ground (µm), as `crew`'s grips say; or why it isn't known. */
export function handsOf(nodes, crew, part, body, slotMm) {
  const g = crew.carryGrips;
  if (!g) return { why: crew.carryField === 'invalid' ? 'its crew\'s grips could not be read' : 'its crew has no grips' };
  if (g.load !== part.id) return { why: 'its crew\'s grips are on another part' };
  if (g.phase === 'souls:released') return { why: 'its crew\'s grips are let go' };
  const hold = g.holds.find((h) => h.body === body);
  if (!hold) return { why: 'the grips don\'t name it' };
  const at = poseOn(nodes, part.id, slotMm);
  if (!at) return { why: 'the part\'s place isn\'t known' };
  const mid = hold.handsUm[0].map((c, k) => (c + hold.handsUm[1][k]) / 2);
  return { ground: at.ground, at: turned(at.rot, mid).map((c, k) => c + at.pos[k]) };
}

/** Every crew that holds a part, each with its count and each member's distance from its hands. A crew holds the part
 *  its own node is under (one that stands), or the parts in its slot (carried). */
export function holdersOf(nodes, slotMm) {
  const out = [];
  for (const crew of nodes.values()) {
    if (!isCrew(crew.kind)) continue;
    const kept = Number(crew.fields?.[F_KEPT] ?? 0), members = Array.isArray(crew.crewMembers) ? crew.crewMembers : null;
    if (!members || (!members.length && !kept)) continue;
    const under = nodes.get(crew.parent), riding = [...nodes.values()].filter((n) => n.parent === crew.id && !isCrew(n.kind));
    // A build's membership activity lives under its plan but owns no load.
    // The caller's entry lookup identifies plans; missing grips on a real part
    // still produce the existing explicit "not read" observation.
    if (!riding.length && under && slotMm(plain(under.kind), 1)) continue;
    const parts = riding.length ? riding : under && !isGround(under.kind) && !isCrew(under.kind) ? [under] : [];
    for (const part of parts) {
      out.push({ crew: crew.id, part: part.id, how: riding.length ? 'carried' : 'standing', counted: members.length + kept, kept,
        members: members.map(({ body }) => {
          const h = handsOf(nodes, crew, part, body, slotMm), b = poseOn(nodes, body, slotMm);
          const why = h.why ?? (!b ? 'its body\'s place isn\'t known' : b.ground !== h.ground ? 'it is on another ground' : null);
          return why ? { body, mm: null, why: `not read: ${why}` } : { body, mm: Math.round(Math.hypot(b.pos[0] - h.at[0], b.pos[2] - h.at[2]) / 100) / 10 };
        }) });
    }
  }
  return out;
}
