// #5644: the client's own code on a served world's snapshot (stdin), as `set_down_onto_client.mjs` (#5623) gives it, with
// the held part's place too. With no `answer`: the walks its `carry to` sends. With one (a refusal): its exact next.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
const { carryIntents, clearNext } = await import(pathToFileURL(process.argv[2]).href);
const s = JSON.parse(readFileSync(0, 'utf8'));
const row = new Map(s.rows.map((r) => [r.id, r]));
const placeOf = (id) => { const r = row.get(id); return r ? { pos: r.pos, rot: r.rot } : null; };
const at = s.ends.map((e) => [placeOf(e).pos[0], placeOf(e).pos[2]]);
const ctx = {
  ns: 'eden', ground: s.ground, kinds: s.kinds, me: s.me, placeOf,
  kindOf: (id) => row.get(id)?.kind, parentOf: (id) => row.get(id)?.parent ?? null,
  crewMiddle: () => [(at[0][0] + at[1][0]) / 2, (at[0][1] + at[1][1]) / 2],
  crewEnds: () => ({ ids: s.ends, at }),
  crewSize: () => 2, crewBodies: () => s.ends,
  loose: () => s.rows.filter((r) => r.parent === s.ground && !/(carry_activity|humanoid)/.test(r.kind)).map((r) => r.id),
  seated: (id) => s.rows.filter((r) => r.parent === id && r.slot != null).map((r) => ({ id: r.id, slot: r.slot })),
  heldBy: () => s.held, served: null,
};
if (s.answer) {
  // As the daemon answers the client's `plan` (daemon.mjs): where its first step would be, from the same copy.
  const plan = async (req) => {
    const out = carryIntents(req, ctx);
    return Array.isArray(out) ? { ok: true, via: out.via ?? null, where: req.where, slot: req.slot } : out;
  };
  console.log(JSON.stringify({ next: await clearNext({ ...s.req, op: 'carry' }, s.answer, plan) }));
} else {
  const out = carryIntents(s.clear === false ? { ...s.req, clear: false } : s.req, ctx);
  console.log(JSON.stringify(Array.isArray(out) ? { walks: out.map((w) => w.params), via: out.via ?? null, then: Boolean(out.then), clear: out.clear ?? null } : { refused: out }));
}
