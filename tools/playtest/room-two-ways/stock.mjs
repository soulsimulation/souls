// The stock world of the two-ways room (#8656): open ground, five furnishings lying in a yard, a pocket of three fixed
// counters with one way in, and a bench. No template: the ground is a committed test fixture's, the things are listed here.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../lib/paths.mjs';

const GROUND = 'v2/crates/worldd/tests/fixtures/party-benches.facts.json';
const ENTRY = { chair: 'seating/chair', bench: 'seating/bench', table: 'furniture/table', bowl: 'kitchen/bowl', lamp: 'lights/floor_lamp', crates: 'construction/pallet_crates', counter: 'furniture/shop_counter',
  workbench: 'furniture/workbench', desk: 'furniture/office_desk', longtable: 'furniture/long_table', picnic: 'furniture/picnic_table', bed: 'rest/bed',
  oldbench: 'repair/repairable_bench', pew: 'seating/pew', log: 'seating/log', pool: 'play/pool_table', piano: 'rest/piano', bunk: 'rest/bunk', shelving: 'storage/shop_shelving', canoe: 'vehicles/canoe', rowboat: 'vehicles/rowing_boat' };
const entryOf = (k) => JSON.parse(readFileSync(join(REPO_ROOT, 'content/kinds', `${ENTRY[k]}.json`), 'utf8'));

/** Where each thing starts: [x, z] metres and degrees about +y. */
export const STOCK = [
  { name: 'stock chair', is: 'chair', at: [-10, -4] },
  { name: 'stock table', is: 'table', at: [-10, 0] },
  { name: 'stock bowl', is: 'bowl', at: [-8, -4] },
  { name: 'stock lamp', is: 'lamp', at: [-8, -6] },
  { name: 'stock crates', is: 'crates', at: [-10, 5], yaw: 90 },
  { name: 'stock bench', is: 'bench', at: [-14, 0], yaw: 90 },
  // the pocket: 1.44 m wide inside, open to the north (-z) only
  { name: 'pocket west', is: 'counter', at: [-1.1, 12], yaw: 90 },
  { name: 'pocket east', is: 'counter', at: [1.1, 12], yaw: 90 },
  { name: 'pocket back', is: 'counter', at: [0, 13.45] },
];

/** The target layout, written down before anything moves: the room's middle is (10, 0), open ground. */
export const LAYOUT = [
  { what: 'table', is: 'table', at: [10, 0] },
  { what: 'chair', is: 'chair', at: [10, 1.2], facing: 'table' },
  { what: 'bowl', is: 'bowl', on: 'table' },
  { what: 'lamp', is: 'lamp', at: [12, -1.5] },
  { what: 'crates', is: 'crates', at: [8, -2.5] },
];
/** Inside the pocket, and its mouth. */
export const POCKET = { inside: [0, 12.2], mouth: [0, 10.6] };

/** What a crew of two carries (`room.mjs carry`, #8802): each alone in its own lane of open ground, its long side along x. */
export const CARRIED = [
  { name: 'stock bench', is: 'bench', at: [-6, 0] },
  { name: 'stock longtable', is: 'longtable', at: [-6, -5] },
  { name: 'stock bed', is: 'bed', at: [-6, 5], yaw: 90 },
  { name: 'stock workbench', is: 'workbench', at: [-6, -10] },
  { name: 'stock desk', is: 'desk', at: [-6, 10] },
  { name: 'stock picnic', is: 'picnic', at: [-6, 15] },
  { name: 'stock oldbench', is: 'oldbench', at: [10, 15] },
  { name: 'stock pew', is: 'pew', at: [10, 10] },
  { name: 'stock log', is: 'log', at: [10, 5] },
  { name: 'stock pool', is: 'pool', at: [10, 0] },
  { name: 'stock piano', is: 'piano', at: [10, -5] },
  { name: 'stock bunk', is: 'bunk', at: [10, -10], yaw: 90 },
  { name: 'stock shelving', is: 'shelving', at: [10, -15] },
  { name: 'stock canoe', is: 'canoe', at: [-6, -15], yaw: 90 },
  { name: 'stock rowboat', is: 'rowboat', at: [-6, -20], yaw: 90 },
];

/** A thing walked round has one box, its entry's bounds, as the world gives a thing its creator places. The bowl has none. */
const solidsOf = (k, e) => (k === 'bowl' ? [] : [[0, 0, Math.round(e.geometry.bounds_mm[0] / 2), Math.round(e.geometry.bounds_mm[2] / 2), 0, 0, e.geometry.bounds_mm[1], 0, 0]]);
const slotsOf = (e) => Object.entries(e.slots ?? {}).map(([id, s], i) => ({ n: i + 1, id, kind: s.posture === 'sit' ? 'seat' : s.admits, at: s.at_mm, yaw: s.yaw_mdeg ?? 0, capacity: s.most ?? 1 }));

export function stockFacts(stock = STOCK) {
  const base = JSON.parse(readFileSync(join(REPO_ROOT, GROUND), 'utf8')), used = [...new Set(stock.map((s) => s.is))];
  const entries = Object.fromEntries(used.map((k) => [k, entryOf(k)])), ref = (k) => `room-${k}@1`;
  const things = stock.map((s, i) => {
    const e = entries[s.is], pose = [s.at[0] * 1000, 0, s.at[1] * 1000, (s.yaw ?? 0) * 1000], solids = solidsOf(s.is, e), slots = slotsOf(e);
    return { id: `e_${String(i + 1).padStart(8, '0')}`, def: ref(s.is), ref: ref(s.is), parent: null, pose, world: pose, scale_ppm: 1_000_000, name: s.name, entry: e.kind, ...(solids.length ? { solids } : {}), ...(slots.length ? { slots } : {}) };
  });
  const kinds = used.map((k) => ({ ref: ref(k), hash: Buffer.from(`souls/playtest/room-two-ways/${k}`).toString('hex').padEnd(64, '0').slice(-64), name: entries[k].kind, form: 'point', layer: 'solid', door: false, mesh: false, slots: Object.keys(entries[k].slots ?? {}).length }));
  // flat ground, 25 m each way: four tiles of the fixture's one class of cover
  const n = Math.sqrt(Buffer.from(base.ground.tiles[0].classes, 'base64').length), heights = Buffer.alloc((n + 1) ** 2 * 4).toString('base64');
  const tiles = [-1, 0].flatMap((tx) => [-1, 0].map((tz) => ({ ...base.ground.tiles[0], tx, tz, heights })));
  const count = (f) => things.reduce((n, t) => n + (t[f]?.length ?? 0), 0);
  return { ...base, template: { path: 'tools/playtest/room-two-ways/stock.mjs', sha256: '0'.repeat(64), batches: 1 }, entities: things.length,
    bake: { ...base.bake, things: things.length, solids: count('solids'), slots: count('slots') },
    byRef: things.reduce((m, t) => ({ ...m, [t.ref]: (m[t.ref] ?? 0) + 1 }), {}), kinds, things, places: [], ground: { ...base.ground, tiles } };
}
