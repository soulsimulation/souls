// #5612: what the client's own code (`carryIntents`, src/carry/carry.mjs) sends for a request, from a snapshot on
// stdin: `carry grip`, `carry to` a point, `part put <crew> here`. From the #5612 diagnosis's probe helper. It is that
// code alone, not the whole client (no daemon, no answer rewritten).
// The code is the pinned release's (v2/client/release.json, 0.5.0): its `src/carry/carry.mjs` and `spot.mjs`, copied
// unchanged into `client/` beside this file (#7360), so the test needs no read of soulsimulation/soul, their source.
// When the pin moves and the test should follow, copy that release's two files there.
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

const { carryIntents } = await import(pathToFileURL(process.argv[2]).href);
const s = JSON.parse(readFileSync(0, 'utf8'));
const row = new Map(s.rows.map((r) => [r.id, r]));
const placeOf = (id) => { const r = row.get(id); return r ? { pos: r.pos, rot: r.rot } : null; };
const ends = () => s.ends.map((e) => placeOf(e).pos);
const out = carryIntents(s.req, {
  ns: 'eden', ground: s.ground, kinds: s.kinds, me: s.me, placeOf, served: null,
  kindOf: (id) => row.get(id)?.kind, parentOf: (id) => row.get(id)?.parent ?? null,
  crewMiddle: () => { const [a, b] = ends(); return [(a[0] + b[0]) / 2, (a[2] + b[2]) / 2]; },
  crewEnds: () => ({ ids: s.ends, at: ends().map((p) => [p[0], p[2]]) }),
  crewSize: () => 2, crewBodies: () => s.ends, heldBy: () => s.held,
  loose: () => s.rows.filter((r) => r.parent === s.ground && !/(carry_activity|humanoid)/.test(r.kind)).map((r) => r.id),
  seated: (id) => s.rows.filter((r) => r.parent === id && r.slot != null).map((r) => ({ id: r.id, slot: r.slot })),
});
console.log(JSON.stringify(Array.isArray(out) ? { sends: out.map((w) => ({ verb: w.verb, params: w.params })) } : { refused: out }));
