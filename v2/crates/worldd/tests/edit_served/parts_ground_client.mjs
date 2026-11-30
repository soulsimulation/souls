// Copied for #5583 from #5612's probe (v2/crates/worldd/tests/edit_served/put_next_client.mjs at dfbd6312d), unchanged below.
// #5612 probe: the walks the client's own `carry to <crew> <stand> <slot>` sends, from a snapshot on stdin.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
// and `carry grip <thing> front|back`.
const { carryIntents } = await import(pathToFileURL(process.argv[2]).href);
const s = JSON.parse(readFileSync(0, 'utf8'));
const row = new Map(s.rows.map((r) => [r.id, r]));
const placeOf = (id) => { const r = row.get(id); return r ? { pos: r.pos, rot: r.rot } : null; };
const ctx = {
  ns: 'eden', ground: s.ground, kinds: s.kinds, me: s.me, placeOf,
  kindOf: (id) => row.get(id)?.kind, parentOf: (id) => row.get(id)?.parent ?? null,
  crewMiddle: () => { if (s.ends.length < 2) return null; const [a, b] = s.ends.map((e) => placeOf(e).pos); return [(a[0] + b[0]) / 2, (a[2] + b[2]) / 2]; },
  crewEnds: () => (s.ends.length < 2 ? null : { ids: s.ends, at: s.ends.map((e) => [placeOf(e).pos[0], placeOf(e).pos[2]]) }),
  crewSize: () => 2, crewBodies: () => s.ends,
  loose: () => s.rows.filter((r) => r.parent === s.ground && !/(carry_activity|humanoid)/.test(r.kind)).map((r) => r.id),
  seated: (id) => s.rows.filter((r) => r.parent === id && r.slot != null).map((r) => ({ id: r.id, slot: r.slot })),
  heldBy: () => s.held, served: null,
};
const req = s.clear === false ? { ...s.req, clear: false } : s.req;
const out = carryIntents(req, ctx);
console.log(JSON.stringify(Array.isArray(out) ? { walks: out.map((w) => w.params), via: out.via ?? null, then: Boolean(out.then), clear: out.clear ?? null } : { refused: out }));
